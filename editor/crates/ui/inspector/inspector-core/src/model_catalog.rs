use std::{
    collections::HashMap,
    sync::{Arc, mpsc},
    time::Duration,
};

#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;
#[cfg(target_arch = "wasm32")]
use web_time::Instant;
const RETRY_INTERVAL: Duration = Duration::from_secs(5);

type Models<T> = Result<Vec<T>, String>;
type Response<T> = (String, Models<T>);

/// URL-scoped asynchronous catalogs survive inspector document rebuilds.
pub struct ModelCatalog<T = String> {
    states: HashMap<String, Option<Models<T>>>,
    failed_at: HashMap<String, Instant>,
    sender: mpsc::Sender<Response<T>>,
    receiver: mpsc::Receiver<Response<T>>,
}

impl<T> Default for ModelCatalog<T> {
    fn default() -> Self {
        let (sender, receiver) = mpsc::channel();
        Self {
            states: HashMap::new(),
            failed_at: HashMap::new(),
            sender,
            receiver,
        }
    }
}

impl<T: Clone + Send + 'static> ModelCatalog<T> {
    pub fn retry_failed(&mut self, server_url: &str) {
        if matches!(self.states.get(server_url), Some(Some(Err(_)))) {
            self.states.remove(server_url);
            self.failed_at.remove(server_url);
        }
    }

    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        while let Ok((url, result)) = self.receiver.try_recv() {
            if result.is_err() {
                self.failed_at.insert(url.clone(), Instant::now());
            } else {
                self.failed_at.remove(&url);
            }
            self.states.insert(url, Some(result));
            changed = true;
        }
        changed
    }

    pub fn request(
        &mut self,
        server_url: &str,
        cached: Option<Models<T>>,
        #[cfg(not(target_arch = "wasm32"))] load: fn(&str) -> Models<T>,
        #[cfg(target_arch = "wasm32")] load: impl AsyncFn(&str) -> Models<T> + 'static,
    ) -> Option<Models<T>> {
        self.request_with_waker(server_url, cached, load, None)
    }

    pub fn request_with_waker(
        &mut self,
        server_url: &str,
        cached: Option<Models<T>>,
        #[cfg(not(target_arch = "wasm32"))] load: fn(&str) -> Models<T>,
        #[cfg(target_arch = "wasm32")] load: impl AsyncFn(&str) -> Models<T> + 'static,
        wake: Option<Arc<dyn Fn() + Send + Sync>>,
    ) -> Option<Models<T>> {
        if self
            .failed_at
            .get(server_url)
            .is_some_and(|failed| failed.elapsed() >= RETRY_INTERVAL)
        {
            self.retry_failed(server_url);
        }
        self.states
            .entry(server_url.to_string())
            .or_insert_with(|| {
                if cached.is_some() {
                    return cached;
                }
                let url = server_url.to_string();
                let sender = self.sender.clone();
                let done = move |url, result| {
                    if sender.send((url, result)).is_ok()
                        && let Some(wake) = wake
                    {
                        wake();
                    }
                };
                #[cfg(not(target_arch = "wasm32"))]
                std::thread::spawn(move || {
                    let result = load(&url);
                    done(url, result);
                });
                #[cfg(target_arch = "wasm32")]
                wasm_bindgen_futures::spawn_local(async move {
                    let result = load(&url).await;
                    done(url, result);
                });
                None
            })
            .clone()
    }
}
