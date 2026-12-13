use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(not(target_arch = "wasm32"))]
use std::thread::{self, JoinHandle};
use std::time::Duration;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::{JsCast, closure::Closure};

#[cfg(not(target_arch = "wasm32"))]
use reqwest::blocking::RequestBuilder;
use uuid::Uuid;

const JOB_HEADER: &str = "Shrimply-Job-ID";
const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(5);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);

struct State {
    server_url: String,
    job_id: Uuid,
    cancelled: AtomicBool,
    finished: AtomicBool,
    heartbeat_started: AtomicBool,
    #[cfg(target_arch = "wasm32")]
    waiter: Mutex<Option<std::task::Waker>>,
    #[cfg(not(target_arch = "wasm32"))]
    heartbeat_thread: Mutex<Option<thread::Thread>>,
}

#[derive(Clone)]
pub struct CancellationToken {
    state: Arc<State>,
}

impl CancellationToken {
    pub fn new(server_url: &str) -> Result<Self, String> {
        let server_url = server_url.trim().trim_end_matches('/');
        if server_url.is_empty() {
            return Err("Server URL is empty".to_string());
        }
        Ok(Self {
            state: Arc::new(State {
                server_url: server_url.to_string(),
                job_id: Uuid::new_v4(),
                cancelled: AtomicBool::new(false),
                finished: AtomicBool::new(false),
                heartbeat_started: AtomicBool::new(false),
                #[cfg(target_arch = "wasm32")]
                waiter: Mutex::default(),
                #[cfg(not(target_arch = "wasm32"))]
                heartbeat_thread: Mutex::new(None),
            }),
        })
    }

    pub fn job_id(&self) -> Uuid {
        self.state.job_id
    }

    pub fn is_cancelled(&self) -> bool {
        self.state.cancelled.load(Ordering::Acquire)
    }

    pub fn cancel(&self) {
        if self.state.cancelled.swap(true, Ordering::AcqRel)
            || self.state.finished.load(Ordering::Acquire)
        {
            return;
        }
        #[cfg(target_arch = "wasm32")]
        {
            let waiter = self.state.waiter.lock().unwrap().take();
            if let Some(waiter) = waiter {
                waiter.wake();
            }
            send_control(&self.state, reqwest::Method::DELETE, "");
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            wake_heartbeat(&self.state);
            let state = self.state.clone();
            thread::Builder::new()
            .name(format!("compute-cancel:{}", state.job_id))
            .spawn(move || {
                let endpoint = format!("{}/compute/jobs/{}", state.server_url, state.job_id);
                match reqwest::blocking::Client::builder()
                    .connect_timeout(REQUEST_TIMEOUT)
                    .timeout(REQUEST_TIMEOUT)
                    .build()
                    .and_then(|client| client.delete(&endpoint).send())
                {
                    Ok(response) if response.status().is_success() => {
                        tracing::info!(job_id = %state.job_id, "Cancelled compute job");
                    }
                    Ok(response) => {
                        tracing::warn!(job_id = %state.job_id, status = %response.status(), "Compute cancellation was rejected");
                    }
                    Err(error) => {
                        tracing::warn!(job_id = %state.job_id, %error, "Could not send compute cancellation");
                    }
                }
            })
            .expect("failed to start compute cancellation thread");
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn manage(
        &self,
        request: RequestBuilder,
    ) -> Result<(RequestBuilder, ManagedJobGuard), String> {
        let guard = self.start()?;
        Ok((
            request.header(JOB_HEADER, self.state.job_id.to_string()),
            guard,
        ))
    }

    pub fn manage_async(
        &self,
        request: reqwest::RequestBuilder,
    ) -> Result<(reqwest::RequestBuilder, ManagedJobGuard), String> {
        let guard = self.start()?;
        Ok((
            request.header(JOB_HEADER, self.state.job_id.to_string()),
            guard,
        ))
    }

    // Dropping a pending reqwest fetch also aborts it. The server may no longer
    // be reachable when the user cancels, so do not wait for its response.
    #[cfg(target_arch = "wasm32")]
    pub async fn until_cancelled<T>(
        &self,
        task: impl Future<Output = Result<T, String>>,
    ) -> Result<T, String> {
        let mut task = std::pin::pin!(task);
        let result = std::future::poll_fn(|cx| {
            let mut waiter = self.state.waiter.lock().unwrap();
            if self.is_cancelled() {
                return std::task::Poll::Ready(Err("Compute job cancelled".into()));
            }
            *waiter = Some(cx.waker().clone());
            drop(waiter);
            task.as_mut().poll(cx)
        })
        .await;
        self.state.waiter.lock().unwrap().take();
        result
    }

    fn start(&self) -> Result<ManagedJobGuard, String> {
        if self.is_cancelled() {
            return Err("Compute job cancelled".to_string());
        }
        if self.state.heartbeat_started.swap(true, Ordering::AcqRel) {
            return Err("Compute cancellation token was already used".to_string());
        }
        let state = self.state.clone();
        #[cfg(target_arch = "wasm32")]
        {
            let window = web_sys::window().ok_or("Missing browser window")?;
            let tick = Closure::wrap(Box::new(move || {
                if !state.cancelled.load(Ordering::Acquire) {
                    send_control(&state, reqwest::Method::PUT, "/heartbeat");
                }
            }) as Box<dyn FnMut()>);
            let timer = window
                .set_interval_with_callback_and_timeout_and_arguments_0(
                    tick.as_ref().unchecked_ref(),
                    HEARTBEAT_INTERVAL.as_millis() as i32,
                )
                .map_err(|_| "Could not start compute heartbeat")?;
            Ok(ManagedJobGuard {
                state: self.state.clone(),
                timer,
                _tick: tick,
            })
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let thread = thread::Builder::new()
                .name(format!("compute-heartbeat:{}", state.job_id))
                .spawn(move || heartbeat_loop(state))
                .map_err(|error| format!("Could not start compute heartbeat: {error}"))?;
            Ok(ManagedJobGuard {
                state: self.state.clone(),
                thread: Some(thread),
            })
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn send_control(state: &State, method: reqwest::Method, suffix: &str) {
    let endpoint = format!(
        "{}/compute/jobs/{}{}",
        state.server_url, state.job_id, suffix
    );
    wasm_bindgen_futures::spawn_local(async move {
        let result = async {
            reqwest::Client::new()
                .request(method, endpoint)
                .timeout(REQUEST_TIMEOUT)
                .send()
                .await?
                .error_for_status()?
                .bytes()
                .await
        }
        .await;
        if let Err(error) = result {
            tracing::warn!(error=%error.without_url(),"Compute job control failed");
        }
    });
}

pub struct ManagedJobGuard {
    #[cfg(target_arch = "wasm32")]
    timer: i32,
    #[cfg(target_arch = "wasm32")]
    _tick: Closure<dyn FnMut()>,
    state: Arc<State>,
    #[cfg(not(target_arch = "wasm32"))]
    thread: Option<JoinHandle<()>>,
}

impl ManagedJobGuard {
    fn stop(&mut self) {
        self.state.finished.store(true, Ordering::Release);
        #[cfg(target_arch = "wasm32")]
        if let Some(window) = web_sys::window() {
            window.clear_interval_with_handle(self.timer);
        }
        #[cfg(not(target_arch = "wasm32"))]
        wake_heartbeat(&self.state);
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for ManagedJobGuard {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn wake_heartbeat(state: &State) {
    if let Some(thread) = state
        .heartbeat_thread
        .lock()
        .expect("compute heartbeat lock poisoned")
        .as_ref()
    {
        thread.unpark();
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn heartbeat_loop(state: Arc<State>) {
    *state
        .heartbeat_thread
        .lock()
        .expect("compute heartbeat lock poisoned") = Some(thread::current());
    while !state.finished.load(Ordering::Acquire) && !state.cancelled.load(Ordering::Acquire) {
        thread::park_timeout(HEARTBEAT_INTERVAL);
        if state.finished.load(Ordering::Acquire) || state.cancelled.load(Ordering::Acquire) {
            break;
        }
        let endpoint = format!(
            "{}/compute/jobs/{}/heartbeat",
            state.server_url, state.job_id
        );
        match reqwest::blocking::Client::builder()
            .connect_timeout(REQUEST_TIMEOUT)
            .timeout(REQUEST_TIMEOUT)
            .build()
            .and_then(|client| client.put(&endpoint).send())
        {
            Ok(response) if response.status().is_success() => {}
            Ok(response) => tracing::warn!(
                job_id = %state.job_id,
                status = %response.status(),
                "Compute heartbeat was rejected"
            ),
            Err(error) => tracing::warn!(
                job_id = %state.job_id,
                %error,
                "Compute heartbeat failed"
            ),
        }
    }
    *state
        .heartbeat_thread
        .lock()
        .expect("compute heartbeat lock poisoned") = None;
}

pub fn queued_status(position: usize) -> String {
    if position <= 1 {
        "Queued".to_string()
    } else {
        format!("Queued · {} ahead", position - 1)
    }
}
