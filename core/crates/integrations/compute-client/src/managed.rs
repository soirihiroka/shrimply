use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::{JsCast, closure::Closure};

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
    #[cfg(not(target_arch = "wasm32"))]
    notify: tokio::sync::Notify,
    #[cfg(target_arch = "wasm32")]
    waiter: std::sync::Mutex<Option<std::task::Waker>>,
}

#[derive(Clone)]
pub struct CancellationToken {
    state: Arc<State>,
}

impl CancellationToken {
    fn build(server_url: String) -> Self {
        Self {
            state: Arc::new(State {
                server_url,
                job_id: Uuid::new_v4(),
                cancelled: AtomicBool::new(false),
                finished: AtomicBool::new(false),
                heartbeat_started: AtomicBool::new(false),
                #[cfg(not(target_arch = "wasm32"))]
                notify: tokio::sync::Notify::new(),
                #[cfg(target_arch = "wasm32")]
                waiter: std::sync::Mutex::default(),
            }),
        }
    }

    pub fn new(server_url: &str) -> Result<Self, String> {
        let server_url = server_url.trim().trim_end_matches('/');
        if server_url.is_empty() {
            return Err("Server URL is empty".to_string());
        }
        Ok(Self::build(server_url.to_string()))
    }

    pub fn local() -> Self {
        Self::build(String::new())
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
        #[cfg(not(target_arch = "wasm32"))]
        self.state.notify.notify_waiters();
        #[cfg(target_arch = "wasm32")]
        if let Some(waiter) = self.state.waiter.lock().unwrap().take() {
            waiter.wake();
        }
        if !self.state.server_url.is_empty() {
            spawn_control(self.state.clone(), reqwest::Method::DELETE, "");
        }
    }

    pub fn manage(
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
    pub async fn until_cancelled<T>(
        &self,
        task: impl std::future::Future<Output = Result<T, String>>,
    ) -> Result<T, String> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            if self.is_cancelled() {
                return Err("Compute job cancelled".into());
            }
            let notified = self.state.notify.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if self.is_cancelled() {
                return Err("Compute job cancelled".into());
            }
            tokio::select! {
                biased;
                _ = notified => Err("Compute job cancelled".into()),
                result = task => result,
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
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
                    spawn_control(state.clone(), reqwest::Method::PUT, "/heartbeat");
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
            let handle = shrimply_rpc::spawn(async move {
                let mut ticker = tokio::time::interval(HEARTBEAT_INTERVAL);
                ticker.tick().await;
                loop {
                    ticker.tick().await;
                    if state.finished.load(Ordering::Acquire)
                        || state.cancelled.load(Ordering::Acquire)
                    {
                        break;
                    }
                    send_control(&state, reqwest::Method::PUT, "/heartbeat").await;
                }
            })
            .map_err(|error| format!("Could not start compute heartbeat: {error}"))?;
            Ok(ManagedJobGuard {
                state: self.state.clone(),
                heartbeat: handle.abort_handle(),
            })
        }
    }
}

async fn send_control(state: &State, method: reqwest::Method, suffix: &str) {
    let endpoint = format!(
        "{}/compute/jobs/{}{}",
        state.server_url, state.job_id, suffix
    );
    let result = async {
        crate::http_client()
            .request(method, endpoint)
            .timeout(REQUEST_TIMEOUT)
            .send()
            .await
            .map_err(|e| e.without_url().to_string())?
            .error_for_status()
            .map_err(|e| e.without_url().to_string())?
            .bytes()
            .await
            .map_err(|e| e.without_url().to_string())
    }
    .await;
    if let Err(error) = result {
        tracing::warn!(job_id = %state.job_id, %error, "Compute job control failed");
    }
}

fn spawn_control(state: Arc<State>, method: reqwest::Method, suffix: &'static str) {
    #[cfg(not(target_arch = "wasm32"))]
    let _ = shrimply_rpc::spawn(async move {
        send_control(&state, method, suffix).await;
    });
    #[cfg(target_arch = "wasm32")]
    wasm_bindgen_futures::spawn_local(async move {
        send_control(&state, method, suffix).await;
    });
}

pub struct ManagedJobGuard {
    #[cfg(target_arch = "wasm32")]
    timer: i32,
    #[cfg(target_arch = "wasm32")]
    _tick: Closure<dyn FnMut()>,
    state: Arc<State>,
    #[cfg(not(target_arch = "wasm32"))]
    heartbeat: tokio::task::AbortHandle,
}

impl Drop for ManagedJobGuard {
    fn drop(&mut self) {
        self.state.finished.store(true, Ordering::Release);
        #[cfg(target_arch = "wasm32")]
        if let Some(window) = web_sys::window() {
            window.clear_interval_with_handle(self.timer);
        }
        #[cfg(not(target_arch = "wasm32"))]
        self.heartbeat.abort();
    }
}

pub fn queued_status(position: usize) -> String {
    if position <= 1 {
        "Queued".to_string()
    } else {
        format!("Queued · {} ahead", position - 1)
    }
}
