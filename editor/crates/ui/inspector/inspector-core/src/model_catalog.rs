use std::{
    collections::HashMap,
    sync::mpsc::{self, Receiver, Sender, TryRecvError},
    time::Duration,
};

use shrimply_compute_client::CancellationToken;
use shrimply_resource_pipeline::process::ProcessState;

#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;
#[cfg(target_arch = "wasm32")]
use web_time::Instant;

const RETRY_INTERVAL: Duration = Duration::from_secs(5);

type Models<T> = Result<Vec<T>, String>;
type Response<T> = (String, Models<T>);

pub(crate) fn advertised_capabilities(
    status: shrimply_compute_client::ServerStatus,
    prefix: &str,
    missing_error: &str,
) -> Result<Vec<String>, String> {
    let models: Vec<_> = status
        .capabilities
        .into_iter()
        .filter_map(|c| c.strip_prefix(prefix).map(str::to_owned))
        .collect();
    (!models.is_empty())
        .then_some(models)
        .ok_or_else(|| missing_error.to_string())
}

/// URL-scoped asynchronous catalogs survive inspector document rebuilds.
pub struct ModelCatalog<T = String> {
    states: HashMap<String, Option<Models<T>>>,
    failed_at: HashMap<String, Instant>,
    sender: Sender<Response<T>>,
    receiver: Receiver<Response<T>>,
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

    #[cfg(not(target_arch = "wasm32"))]
    pub fn request<F>(
        &mut self,
        server_url: &str,
        cached: Option<Models<T>>,
        load: impl FnOnce(String) -> F,
    ) -> Option<Models<T>>
    where
        F: std::future::Future<Output = Models<T>> + Send + 'static,
    {
        self.request_with(server_url, cached, move |url, sender| {
            let fut = load(url.clone());
            let tx = sender.clone();
            if let Err(error) = shrimply_rpc::spawn(async move {
                let result = fut.await;
                let _ = tx.send((url, result));
            }) {
                let _ = sender.send((server_url.to_string(), Err(error.to_string())));
            }
        })
    }

    #[cfg(target_arch = "wasm32")]
    pub fn request<F>(
        &mut self,
        server_url: &str,
        cached: Option<Models<T>>,
        load: impl FnOnce(String) -> F,
    ) -> Option<Models<T>>
    where
        F: std::future::Future<Output = Models<T>> + 'static,
    {
        self.request_with(server_url, cached, move |url, sender| {
            let fut = load(url.clone());
            wasm_bindgen_futures::spawn_local(async move {
                let result = fut.await;
                let _ = sender.send((url, result));
            });
        })
    }

    fn request_with(
        &mut self,
        server_url: &str,
        cached: Option<Models<T>>,
        spawn: impl FnOnce(String, Sender<Response<T>>),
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
                spawn(server_url.to_string(), self.sender.clone());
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
pub(crate) type ProgressCallback = Box<dyn Fn(&str) -> bool + Send + Sync>;

pub(crate) struct GenerationTask<T> {
    cancellation: CancellationToken,
    receiver: Option<Receiver<GenerationEvent<T>>>,
    #[cfg(not(target_arch = "wasm32"))]
    abort: Option<tokio::task::AbortHandle>,
}

fn progress_reporter<T: Send + 'static>(
    sender: Sender<GenerationEvent<T>>,
    token: CancellationToken,
) -> ProgressCallback {
    let sender = std::sync::Mutex::new(sender);
    Box::new(move |message| {
        sender.lock().is_ok_and(|tx| {
            tx.send(GenerationEvent::Progress(message.to_owned()))
                .is_ok()
        }) && !token.is_cancelled()
    })
}

impl<T: Send + 'static> GenerationTask<T> {
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn spawn<F>(
        server: &str,
        work: impl FnOnce(CancellationToken, ProgressCallback) -> F,
    ) -> Result<Self, String>
    where
        F: std::future::Future<Output = Result<T, String>> + Send + 'static,
    {
        Self::spawn_with_token(CancellationToken::new(server)?, work)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn spawn_with_token<F>(
        cancellation: CancellationToken,
        work: impl FnOnce(CancellationToken, ProgressCallback) -> F,
    ) -> Result<Self, String>
    where
        F: std::future::Future<Output = Result<T, String>> + Send + 'static,
    {
        let (worker_token, progress_token) = (cancellation.clone(), cancellation.clone());
        let (sender, receiver) = mpsc::channel();
        let fut = work(
            worker_token,
            progress_reporter(sender.clone(), progress_token),
        );
        let handle = shrimply_rpc::spawn(async move {
            let result = fut.await;
            let _ = sender.send(GenerationEvent::Done(result));
        })
        .map_err(|e| format!("Could not start generation task: {e}"))?;
        Ok(Self {
            cancellation,
            receiver: Some(receiver),
            abort: Some(handle.abort_handle()),
        })
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn spawn<F>(
        server: &str,
        work: impl FnOnce(CancellationToken, ProgressCallback) -> F,
    ) -> Result<Self, String>
    where
        F: std::future::Future<Output = Result<T, String>> + 'static,
    {
        Self::spawn_with_token(CancellationToken::new(server)?, work)
    }

    #[cfg(target_arch = "wasm32")]
    fn spawn_with_token<F>(
        cancellation: CancellationToken,
        work: impl FnOnce(CancellationToken, ProgressCallback) -> F,
    ) -> Result<Self, String>
    where
        F: std::future::Future<Output = Result<T, String>> + 'static,
    {
        let (worker_token, progress_token) = (cancellation.clone(), cancellation.clone());
        let (sender, receiver) = mpsc::channel();
        let fut = work(
            worker_token,
            progress_reporter(sender.clone(), progress_token),
        );
        wasm_bindgen_futures::spawn_local(async move {
            let result = fut.await;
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
                let result = result.and_then(|v| {
                    if self.is_cancelled() {
                        Err("Cancelled".into())
                    } else {
                        Ok(v)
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
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(abort) = self.abort.take() {
            abort.abort();
        }
    }
}

/// Shared job state & polling lifecycle for TTS and video generation.
pub(crate) struct GenerationJob<T, M> {
    task: Option<GenerationTask<T>>,
    pub(crate) meta: M,
    project: std::path::PathBuf,
    pub(crate) state: ProcessState,
}

impl<T: Send + 'static, M> GenerationJob<T, M> {
    pub(crate) fn new(task: GenerationTask<T>, meta: M) -> Self {
        Self {
            task: Some(task),
            meta,
            project: shrimply_project_document::project::active_project_path(),
            state: ProcessState::Running {
                label: "Sending request…".into(),
                progress: -1.0,
            },
        }
    }

    pub(crate) fn running(&self) -> bool {
        self.task.is_some()
    }

    pub(crate) fn cancelling(&self) -> bool {
        matches!(self.state, ProcessState::Cancelling)
    }

    pub(crate) fn status(&self) -> &str {
        match &self.state {
            ProcessState::Idle => "",
            ProcessState::Running { label, .. } => label,
            ProcessState::Cancelling => "Cancelling…",
            ProcessState::Ready => "Generated",
            ProcessState::Cancelled => "Cancelled",
            ProcessState::Failed(error) => error,
        }
    }

    pub(crate) fn cancel(&mut self, idle_err: &'static str) -> Result<(), String> {
        self.task.as_ref().ok_or(idle_err)?.cancel();
        self.state = ProcessState::Cancelling;
        Ok(())
    }

    pub(crate) fn poll(&mut self, apply: impl FnOnce(&M, T) -> Result<(), String>) -> bool {
        let Some(task) = &mut self.task else {
            return false;
        };
        let (mut changed, mut finished, mut apply) = (false, false, Some(apply));
        while let Some(event) = task.poll() {
            match event {
                GenerationEvent::Progress(msg) => {
                    if let ProcessState::Running { label, .. } = &mut self.state
                        && *label != msg
                    {
                        *label = msg;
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
                    self.state = if cancelled {
                        ProcessState::Cancelled
                    } else {
                        match result {
                            Ok(()) => ProcessState::Ready,
                            Err(error) => ProcessState::Failed(error),
                        }
                    };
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

const MAX_ASYNC_ASSET_CACHE: usize = 64;

/// Shared background cache keyed by asset snapshot + optional extra key (e.g. binary path).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) struct AsyncAssetCache<K, V> {
    results: HashMap<K, (shrimply_project_document::project::AssetSnapshot, V)>,
    order: std::collections::VecDeque<K>,
    pending: std::collections::HashSet<(K, shrimply_project_document::project::AssetSnapshot)>,
    sender: Sender<(K, shrimply_project_document::project::AssetSnapshot, V)>,
    receiver: Receiver<(K, shrimply_project_document::project::AssetSnapshot, V)>,
}

#[cfg(not(target_arch = "wasm32"))]
impl<K: Eq + std::hash::Hash, V> Default for AsyncAssetCache<K, V> {
    fn default() -> Self {
        let (sender, receiver) = mpsc::channel();
        Self {
            results: HashMap::new(),
            order: std::collections::VecDeque::new(),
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
                if self
                    .results
                    .insert(key.clone(), (snapshot, value))
                    .is_none()
                {
                    self.order.push_back(key);
                    while self.results.len() > MAX_ASYNC_ASSET_CACHE {
                        if let Some(old) = self.order.pop_front() {
                            self.results.remove(&old);
                        } else {
                            break;
                        }
                    }
                }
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
            shrimply_rpc::spawn_blocking(move || {
                let value = load();
                let _ = sender.send((key, snapshot, value));
            });
        }
        None
    }
}
