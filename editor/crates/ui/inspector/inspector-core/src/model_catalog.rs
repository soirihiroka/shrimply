use std::{
    collections::HashMap,
    sync::mpsc::{self, Receiver, TryRecvError},
    time::Duration,
};

use shrimply_compute_client::CancellationToken;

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
                #[cfg(not(target_arch = "wasm32"))]
                std::thread::spawn(move || {
                    let result = load(&url);
                    let _ = sender.send((url, result));
                });
                #[cfg(target_arch = "wasm32")]
                wasm_bindgen_futures::spawn_local(async move {
                    let result = load(&url).await;
                    let _ = sender.send((url, result));
                });
                None
            })
            .clone()
    }
}

pub(crate) enum GenerationEvent<T> {
    Progress(String),
    Done(Result<T, String>),
}

/// Shared cancellable background worker for TTS and video generation.
pub(crate) struct GenerationTask<T> {
    cancellation: CancellationToken,
    receiver: Option<Receiver<GenerationEvent<T>>>,
}

impl<T: Send + 'static> GenerationTask<T> {
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn spawn(
        server: &str,
        name: &str,
        work: impl FnOnce(CancellationToken, Box<dyn Fn(&str) -> bool>) -> Result<T, String>
        + Send
        + 'static,
    ) -> Result<Self, String> {
        let cancellation = CancellationToken::new(server)?;
        let worker_token = cancellation.clone();
        let (sender, receiver) = mpsc::channel();
        let progress_sender = sender.clone();
        let progress_token = cancellation.clone();
        std::thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                let progress: Box<dyn Fn(&str) -> bool> = Box::new(move |message| {
                    progress_sender
                        .send(GenerationEvent::Progress(message.to_owned()))
                        .is_ok()
                        && !progress_token.is_cancelled()
                });
                let result = work(worker_token, progress);
                let _ = sender.send(GenerationEvent::Done(result));
            })
            .map_err(|e| format!("Could not start {name}: {e}"))?;
        Ok(Self {
            cancellation,
            receiver: Some(receiver),
        })
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn spawn_local<F>(
        server: &str,
        work: impl FnOnce(CancellationToken, Box<dyn Fn(&str) -> bool>) -> F + 'static,
    ) -> Result<Self, String>
    where
        F: std::future::Future<Output = Result<T, String>> + 'static,
    {
        let cancellation = CancellationToken::new(server)?;
        let worker_token = cancellation.clone();
        let (sender, receiver) = mpsc::channel();
        let progress_sender = sender.clone();
        let progress_token = cancellation.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let progress: Box<dyn Fn(&str) -> bool> = Box::new(move |message| {
                progress_sender
                    .send(GenerationEvent::Progress(message.to_owned()))
                    .is_ok()
                    && !progress_token.is_cancelled()
            });
            let result = work(worker_token, progress).await;
            let _ = sender.send(GenerationEvent::Done(result));
        });
        Ok(Self {
            cancellation,
            receiver: Some(receiver),
        })
    }

    pub(crate) fn cancel(&self) {
        self.cancellation.cancel();
    }

    pub(crate) fn is_cancelled(&self) -> bool {
        self.cancellation.is_cancelled()
    }

    pub(crate) fn poll(&mut self) -> Option<GenerationEvent<T>> {
        match self.receiver.as_ref()?.try_recv() {
            Ok(event @ GenerationEvent::Progress(_)) => Some(event),
            Ok(GenerationEvent::Done(result)) => {
                self.receiver = None;
                let result = result.and_then(|value| {
                    if self.is_cancelled() {
                        Err("Cancelled".to_string())
                    } else {
                        Ok(value)
                    }
                });
                Some(GenerationEvent::Done(result))
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                self.receiver = None;
                Some(GenerationEvent::Done(Err(
                    "Generation worker stopped unexpectedly".into(),
                )))
            }
        }
    }
}

impl<T> Drop for GenerationTask<T> {
    fn drop(&mut self) {
        if self.receiver.is_some() {
            self.cancellation.cancel();
        }
    }
}

/// Shared job state & polling lifecycle for TTS and video generation.
pub(crate) struct GenerationJob<T, M> {
    pub(crate) task: Option<GenerationTask<T>>,
    pub(crate) meta: M,
    project: std::path::PathBuf,
    pub(crate) cancelling: bool,
    pub(crate) status: String,
}

impl<T: Send + 'static, M> GenerationJob<T, M> {
    pub(crate) fn new(task: GenerationTask<T>, meta: M) -> Self {
        Self {
            task: Some(task),
            meta,
            project: shrimply_project_document::project::active_project_path(),
            cancelling: false,
            status: "Sending request…".into(),
        }
    }

    pub(crate) fn running(&self) -> bool {
        self.task.is_some()
    }

    pub(crate) fn cancel(&mut self, idle_err: &'static str) -> Result<(), String> {
        self.task.as_ref().ok_or(idle_err)?.cancel();
        self.cancelling = true;
        self.status = "Cancelling…".into();
        Ok(())
    }

    pub(crate) fn poll(&mut self, apply: impl FnOnce(&M, T) -> Result<(), String>) -> bool {
        let Some(task) = &mut self.task else {
            return false;
        };
        let mut changed = false;
        let mut finished = false;
        let mut apply = Some(apply);
        while let Some(event) = task.poll() {
            match event {
                GenerationEvent::Progress(message) => {
                    if !self.cancelling && self.status != message {
                        self.status = message;
                        changed = true;
                    }
                }
                GenerationEvent::Done(result) => {
                    finished = true;
                    let cancelled = task.is_cancelled();
                    let result = result.and_then(|value| {
                        if self.project != shrimply_project_document::project::active_project_path()
                        {
                            return Err(
                                "Generation finished after the active project changed".into()
                            );
                        }
                        apply.take().expect("generation done once")(&self.meta, value)
                    });
                    self.status = if cancelled {
                        "Cancelled".into()
                    } else {
                        result.map_or_else(|e| e, |()| "Generated".into())
                    };
                    self.cancelling = false;
                    changed = true;
                }
            }
        }
        if finished {
            self.task = None;
        }
        changed
    }
}

/// Shared background cache keyed by asset snapshot + optional extra key (e.g. binary path).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) struct AsyncAssetCache<K, V> {
    results: HashMap<K, (shrimply_project_document::project::AssetSnapshot, V)>,
    pending: std::collections::HashSet<(K, shrimply_project_document::project::AssetSnapshot)>,
    sender: mpsc::Sender<(K, shrimply_project_document::project::AssetSnapshot, V)>,
    receiver: Receiver<(K, shrimply_project_document::project::AssetSnapshot, V)>,
}

#[cfg(not(target_arch = "wasm32"))]
impl<K: Eq + std::hash::Hash, V> Default for AsyncAssetCache<K, V> {
    fn default() -> Self {
        let (sender, receiver) = mpsc::channel();
        Self {
            results: HashMap::new(),
            pending: std::collections::HashSet::new(),
            sender,
            receiver,
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl<K: Clone + Eq + std::hash::Hash + Send + 'static, V: Clone + Send + 'static>
    AsyncAssetCache<K, V>
{
    pub(crate) fn poll(&mut self) -> bool {
        let mut changed = false;
        while let Ok((key, snapshot, value)) = self.receiver.try_recv() {
            self.pending.remove(&(key.clone(), snapshot.clone()));
            if snapshot.is_current() {
                self.results.insert(key, (snapshot, value));
                changed = true;
            }
        }
        changed
    }

    pub(crate) fn get_or_spawn(
        &mut self,
        key: K,
        snapshot: shrimply_project_document::project::AssetSnapshot,
        load: impl FnOnce() -> V + Send + 'static,
    ) -> Option<V> {
        self.poll();
        if let Some((saved, value)) = self.results.get(&key)
            && *saved == snapshot
        {
            return Some(value.clone());
        }
        if self.pending.insert((key.clone(), snapshot.clone())) {
            let sender = self.sender.clone();
            std::thread::spawn(move || {
                let value = load();
                let _ = sender.send((key, snapshot, value));
            });
        }
        None
    }
}
