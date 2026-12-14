//! Canonical async-capable background processing lifecycle and reactive change notification.
//!
//! All long-running local and server jobs (SAM2, Transparent Fill, Camera Reconstruction,
//! Stabilization, Visual/Audio Caches, Live Recording, TTS, Video Generation) share this
//! single revision + wakeup + cancellation + host-scheduling + async task primitive so the
//! Rust UI stays non-blocking and reacts immediately without busy polling.

use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::task::{Context, Poll, Waker};

use crate::CancelToken;

/// Canonical progress ratio (`-1.0` when indeterminate, `0.0..=1.0` when determinate).
pub fn progress_ratio(completed: u64, total: u64) -> f64 {
    if total == 0 {
        -1.0
    } else {
        (completed as f64 / total as f64).clamp(0.0, 1.0)
    }
}

/// Canonical processing state for any async or background modifier/media operation.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum ProcessState {
    #[default]
    Idle,
    Running {
        label: String,
        progress: f64,
    },
    Cancelling,
    Ready,
    Cancelled,
    Failed(String),
}

impl ProcessState {
    pub fn running(label: impl Into<String>, completed: u64, total: u64) -> Self {
        Self::Running {
            label: label.into(),
            progress: progress_ratio(completed, total),
        }
    }

    pub fn is_active(&self) -> bool {
        matches!(self, Self::Running { .. } | Self::Cancelling)
    }
}

static PROCESS_REVISION: AtomicU64 = AtomicU64::new(1);
static NEXT_OBSERVER_ID: AtomicU64 = AtomicU64::new(1);

type WakeCallback = Arc<dyn Fn() + Send + Sync>;

fn observers() -> &'static Mutex<Vec<(u64, WakeCallback)>> {
    static OBSERVERS: OnceLock<Mutex<Vec<(u64, WakeCallback)>>> = OnceLock::new();
    OBSERVERS.get_or_init(Mutex::default)
}

/// Monotonic revision bumped on every background process state change.
pub fn revision() -> u64 {
    PROCESS_REVISION.load(Ordering::Acquire)
}

/// Bump the process revision and wake all registered UI observers (never hold a job lock).
pub fn notify_change() {
    PROCESS_REVISION.fetch_add(1, Ordering::AcqRel);
    let callbacks: Vec<WakeCallback> = observers()
        .lock()
        .expect("process observers lock poisoned")
        .iter()
        .map(|(_, cb)| cb.clone())
        .collect();
    for cb in callbacks {
        cb();
    }
}

/// RAII registration for UI wakeups when any background process updates state.
pub struct ProcessObserver(u64);

impl Drop for ProcessObserver {
    fn drop(&mut self) {
        observers()
            .lock()
            .expect("process observers lock poisoned")
            .retain(|(id, _)| *id != self.0);
    }
}

pub fn subscribe_changes(wake: impl Fn() + Send + Sync + 'static) -> ProcessObserver {
    let id = NEXT_OBSERVER_ID.fetch_add(1, Ordering::Relaxed);
    observers()
        .lock()
        .expect("process observers lock poisoned")
        .push((id, Arc::new(wake)));
    ProcessObserver(id)
}

/// Context passed into an async-awaitable background process.
#[derive(Clone)]
pub struct ProcessContext {
    cancel: CancelToken,
    state: Arc<Mutex<ProcessState>>,
}

impl ProcessContext {
    pub fn cancellation(&self) -> &CancelToken {
        &self.cancel
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.is_cancelled()
    }

    pub fn set_progress(&self, label: impl Into<String>, completed: u64, total: u64) {
        if !self.is_cancelled() {
            *self.state.lock().expect("process state lock poisoned") =
                ProcessState::running(label, completed, total);
            notify_change();
        }
    }
}

struct TaskCompletion<T> {
    result: Option<Result<T, String>>,
    waker: Option<Waker>,
}

/// Non-blocking, cancellable, `Future`-implementing handle for any local or remote process.
pub struct ProcessTask<T> {
    cancel: CancelToken,
    cancel_on_drop: bool,
    state: Arc<Mutex<ProcessState>>,
    completion: Arc<Mutex<TaskCompletion<T>>>,
}

impl<T> ProcessTask<T> {
    /// Cancel the background work automatically if this task handle is dropped before completion.
    pub fn cancel_on_drop(mut self) -> Self {
        self.cancel_on_drop = true;
        self
    }

    pub fn cancel(&self) {
        self.cancel.cancel();
        let mut guard = self.state.lock().expect("process state lock poisoned");
        if matches!(*guard, ProcessState::Running { .. }) {
            *guard = ProcessState::Cancelling;
            drop(guard);
            notify_change();
        }
    }

    pub fn cancellation(&self) -> &CancelToken {
        &self.cancel
    }

    pub fn state(&self) -> ProcessState {
        self.state
            .lock()
            .expect("process state lock poisoned")
            .clone()
    }

    pub fn try_take(&self) -> Option<Result<T, String>> {
        self.completion
            .lock()
            .expect("process completion lock poisoned")
            .result
            .take()
    }
}

impl<T> Drop for ProcessTask<T> {
    fn drop(&mut self) {
        if self.cancel_on_drop {
            self.cancel();
        }
    }
}

impl<T> Future for ProcessTask<T> {
    type Output = Result<T, String>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let mut guard = self
            .completion
            .lock()
            .expect("process completion lock poisoned");
        if let Some(result) = guard.result.take() {
            Poll::Ready(result)
        } else {
            guard.waker = Some(cx.waker().clone());
            Poll::Pending
        }
    }
}

type BoxedJob = Box<dyn FnOnce() + Send + 'static>;

/// Execution host controlling concurrency for background processes:
/// - `Parallel`: every job runs concurrently immediately (e.g. multiple live recordings).
/// - `Bounded(max)`: up to `max` concurrent jobs with FIFO queueing (`queued()` = `bounded(1)`).
#[derive(Clone, Default)]
pub enum ProcessHost {
    #[default]
    Parallel,
    Bounded(Arc<BoundedHost>),
}

pub struct BoundedHost {
    max_concurrent: usize,
    state: Mutex<QueueState>,
}

struct QueueState {
    running: usize,
    pending: VecDeque<BoxedJob>,
}

impl ProcessHost {
    /// Serial FIFO execution host (at most one active job at a time, e.g. GPU or exclusive server).
    pub fn queued() -> Self {
        Self::bounded(1)
    }

    /// Concurrency-limited FIFO execution host.
    pub fn bounded(max_concurrent: usize) -> Self {
        Self::Bounded(Arc::new(BoundedHost {
            max_concurrent: max_concurrent.max(1),
            state: Mutex::new(QueueState {
                running: 0,
                pending: VecDeque::new(),
            }),
        }))
    }

    /// Schedule raw background work on this host according to its concurrency policy.
    pub fn schedule(&self, job: impl FnOnce() + Send + 'static) {
        match self {
            Self::Parallel => spawn_background(job),
            Self::Bounded(host) => host.enqueue(Box::new(job)),
        }
    }

    /// Spawn a non-blocking, cancellable, `Future`-implementing job on this host.
    pub fn spawn<T: Send + 'static>(
        &self,
        initial_label: impl Into<String>,
        work: impl FnOnce(&ProcessContext) -> Result<T, String> + Send + 'static,
    ) -> ProcessTask<T> {
        let cancel = CancelToken::default();
        let state = Arc::new(Mutex::new(ProcessState::running(initial_label, 0, 0)));
        let completion = Arc::new(Mutex::new(TaskCompletion {
            result: None,
            waker: None,
        }));
        let ctx = ProcessContext {
            cancel: cancel.clone(),
            state: state.clone(),
        };
        let done = completion.clone();
        notify_change();
        self.schedule(move || {
            let result = if ctx.is_cancelled() {
                Err("cancelled".into())
            } else {
                match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(&ctx))) {
                    Ok(res) => res,
                    Err(payload) => Err(crate::panic_message(payload)),
                }
            };
            let final_state = if ctx.is_cancelled() {
                ProcessState::Cancelled
            } else {
                match &result {
                    Ok(_) => ProcessState::Ready,
                    Err(err) => ProcessState::Failed(err.clone()),
                }
            };
            *ctx.state.lock().expect("process state lock poisoned") = final_state;
            let waker = {
                let mut guard = done.lock().expect("process completion lock poisoned");
                guard.result = Some(result);
                guard.waker.take()
            };
            if let Some(waker) = waker {
                waker.wake();
            }
            notify_change();
        });
        ProcessTask {
            cancel,
            cancel_on_drop: false,
            state,
            completion,
        }
    }
}

impl BoundedHost {
    fn enqueue(self: &Arc<Self>, job: BoxedJob) {
        let spawn_worker = {
            let mut state = self.state.lock().expect("process host lock poisoned");
            state.pending.push_back(job);
            if state.running < self.max_concurrent {
                state.running += 1;
                true
            } else {
                false
            }
        };
        if spawn_worker {
            let host = self.clone();
            spawn_background(move || host.worker_loop());
        }
    }

    fn worker_loop(&self) {
        loop {
            let next = {
                let mut state = self.state.lock().expect("process host lock poisoned");
                match state.pending.pop_front() {
                    Some(job) => job,
                    None => {
                        state.running -= 1;
                        return;
                    }
                }
            };
            next();
        }
    }
}

fn spawn_background(work: impl FnOnce() + Send + 'static) {
    #[cfg(not(target_arch = "wasm32"))]
    shrimply_rpc::spawn_blocking(work);
    #[cfg(target_arch = "wasm32")]
    std::thread::spawn(work);
}

/// Spawn a non-blocking parallel local or server processing job that can be `.await`ed.
pub fn spawn<T: Send + 'static>(
    initial_label: impl Into<String>,
    work: impl FnOnce(&ProcessContext) -> Result<T, String> + Send + 'static,
) -> ProcessTask<T> {
    ProcessHost::Parallel.spawn(initial_label, work)
}
