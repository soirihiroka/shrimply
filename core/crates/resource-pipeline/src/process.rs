//! Canonical async-capable background processing lifecycle and reactive change notification.
//!
//! All long-running local and server jobs (SAM2, Transparent Fill, Camera Reconstruction,
//! Stabilization, Visual/Audio Caches, Live Recording, TTS, Video Generation) share this
//! single revision + wakeup + cancellation + host-scheduling + async task primitive so the
//! Rust UI stays non-blocking and reacts immediately without busy polling.

use std::future::Future;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::task::{Context, Poll};

#[cfg(not(target_arch = "wasm32"))]
use futures_util::{
    FutureExt,
    future::{AbortHandle, Abortable},
};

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

pub type Wake = Arc<dyn Fn() + Send + Sync>;

fn observers() -> &'static Mutex<Vec<(u64, Wake)>> {
    static OBSERVERS: OnceLock<Mutex<Vec<(u64, Wake)>>> = OnceLock::new();
    OBSERVERS.get_or_init(Mutex::default)
}

/// Monotonic revision bumped on every background process state change.
pub fn revision() -> u64 {
    PROCESS_REVISION.load(Ordering::Acquire)
}

/// Bump the process revision and wake all registered UI observers (never hold a job lock).
pub fn notify_change() {
    PROCESS_REVISION.fetch_add(1, Ordering::AcqRel);
    let callbacks: Vec<Wake> = observers()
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
    wake: Option<Box<dyn FnOnce() + Send>>,
}

/// Non-blocking, cancellable, `Future`-implementing handle for any local or remote process.
pub struct ProcessTask<T> {
    cancel: CancelToken,
    #[cfg(not(target_arch = "wasm32"))]
    abort: Option<AbortHandle>,
    state: Arc<Mutex<ProcessState>>,
    completion: Arc<Mutex<TaskCompletion<T>>>,
}

impl<T> ProcessTask<T> {
    pub fn cancel(&self) {
        self.cancel.cancel();
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(abort) = &self.abort {
            abort.abort();
        }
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

    fn poll_result(
        &self,
        register: impl FnOnce() -> Option<Box<dyn FnOnce() + Send>>,
    ) -> Poll<Result<T, String>> {
        let mut guard = self
            .completion
            .lock()
            .expect("process completion lock poisoned");
        if let Some(result) = guard.result.take() {
            Poll::Ready(result)
        } else {
            guard.wake = register();
            Poll::Pending
        }
    }

    /// A synchronous consumer subscribes atomically with checking the result.
    pub fn poll_with_wake(&self, wake: Option<&Wake>) -> Poll<Result<T, String>> {
        self.poll_result(|| wake.cloned().map(|wake| Box::new(move || wake()) as _))
    }

    pub fn has_result(&self) -> bool {
        self.completion
            .lock()
            .expect("process completion lock poisoned")
            .result
            .is_some()
    }

    /// Subscribers sharing one input can each retain the completed value.
    pub fn result(&self) -> Option<Result<T, String>>
    where
        T: Clone,
    {
        self.completion
            .lock()
            .expect("process completion lock poisoned")
            .result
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
        #[cfg(not(target_arch = "wasm32"))]
        if self.abort.is_some() {
            self.cancel();
        }
    }
}

impl<T> Future for ProcessTask<T> {
    type Output = Result<T, String>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        self.poll_result(|| {
            let waker = cx.waker().clone();
            Some(Box::new(move || waker.wake()))
        })
    }
}

fn start<T: Send + 'static>(
    initial_label: impl Into<String>,
) -> (
    ProcessTask<T>,
    ProcessContext,
    impl FnOnce(Result<T, String>) + Send + 'static,
) {
    let cancel = CancelToken::default();
    let state = Arc::new(Mutex::new(ProcessState::running(initial_label, 0, 0)));
    let completion = Arc::new(Mutex::new(TaskCompletion {
        result: None,
        wake: None,
    }));
    let ctx = ProcessContext {
        cancel: cancel.clone(),
        state: state.clone(),
    };
    let done = completion.clone();
    notify_change();
    let task = ProcessTask {
        cancel,
        #[cfg(not(target_arch = "wasm32"))]
        abort: None,
        state,
        completion,
    };
    let worker = ctx.clone();
    (task, worker, move |result: Result<T, String>| {
        let final_state = if ctx.is_cancelled() {
            ProcessState::Cancelled
        } else {
            match &result {
                Ok(_) => ProcessState::Ready,
                Err(err) => ProcessState::Failed(err.clone()),
            }
        };
        *ctx.state.lock().expect("process state lock poisoned") = final_state;
        let wake = {
            let mut guard = done.lock().expect("process completion lock poisoned");
            guard.result = Some(result);
            guard.wake.take()
        };
        if let Some(wake) = wake {
            wake();
        }
        notify_change();
    })
}

/// A cancellable task and its unpolled job, for an async executor to schedule.
#[cfg(not(target_arch = "wasm32"))]
pub fn async_task<T, F>(
    initial_label: impl Into<String>,
    work: impl FnOnce(ProcessContext) -> F + Send + 'static,
) -> (ProcessTask<T>, impl Future<Output = ()> + Send + 'static)
where
    T: Send + 'static,
    F: Future<Output = Result<T, String>> + Send + 'static,
{
    let (mut task, ctx, finish) = start(initial_label);
    let (abort, registration) = AbortHandle::new_pair();
    task.abort = Some(abort);
    let job = async move {
        let future = AssertUnwindSafe(async move {
            if ctx.is_cancelled() {
                return Err("cancelled".into());
            }
            work(ctx).await
        })
        .catch_unwind();
        let result = match Abortable::new(future, registration).await {
            Ok(Ok(value)) => value,
            Ok(Err(panic)) => Err(crate::panic_message(panic)),
            Err(_) => Err("cancelled".into()),
        };
        // A client callback must not take down the process-wide queue.
        let _ = catch_unwind(AssertUnwindSafe(|| finish(result)));
    };
    (task, job)
}

pub fn spawn_background(work: impl FnOnce() + Send + 'static) {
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
    let (task, ctx, finish) = start(initial_label);
    spawn_background(move || {
        let result = if ctx.is_cancelled() {
            Err("cancelled".into())
        } else {
            match catch_unwind(AssertUnwindSafe(|| work(&ctx))) {
                Ok(res) => res,
                Err(payload) => Err(crate::panic_message(payload)),
            }
        };
        finish(result);
    });
    task
}
