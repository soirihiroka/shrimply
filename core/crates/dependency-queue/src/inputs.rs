//! Dependencies discovered during synchronous work. A miss is tracked separately
//! from the returned value because a consumer can swallow or translate errors.
use super::runtime::queue;
use futures_util::FutureExt;
use shrimply_resource_pipeline::process::Wake;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::{
    any::{Any, TypeId},
    cell::RefCell,
    collections::HashMap,
    sync::{Arc, Mutex},
};

type Entries = HashMap<(TypeId, String), Arc<dyn Any + Send + Sync>>;

#[derive(Clone, Default)]
pub struct Inputs(Arc<Mutex<Entries>>);

enum OnMiss {
    Wake(Wake),
    Wait(Box<dyn Fn() -> bool>),
}

struct Scope {
    dependencies: Inputs,
    on_miss: OnMiss,
    pending: bool,
    error: Option<String>,
}

thread_local! {
    static CURRENT: RefCell<Option<Scope>> = const { RefCell::new(None) };
}

pub fn pending() -> bool {
    CURRENT.with_borrow(|s| s.as_ref().is_some_and(|s| s.pending))
}

impl Inputs {
    /// Retry the operation with this same set of inputs after the callback fires.
    pub fn with_wake<T>(&self, wake: Wake, work: impl FnOnce() -> T) -> (T, bool) {
        let (value, scope) = self.scoped(OnMiss::Wake(wake), work);
        (value, scope.pending)
    }

    /// Dedicated codec threads can suspend a read without unwinding the codec.
    /// Never use this on an executor or UI thread.
    pub fn with_wait<T>(
        &self,
        cancelled: impl Fn() -> bool + 'static,
        work: impl FnOnce() -> Result<T, String>,
    ) -> Result<T, String> {
        let (value, scope) = self.scoped(OnMiss::Wait(Box::new(cancelled)), work);
        // Demuxers may convert an interrupted or failed read into normal EOF.
        scope.error.map_or(value, Err)
    }

    fn scoped<T>(&self, on_miss: OnMiss, work: impl FnOnce() -> T) -> (T, Scope) {
        struct Restore(Option<Scope>);
        impl Drop for Restore {
            fn drop(&mut self) {
                CURRENT.set(self.0.take());
            }
        }
        let _restore = Restore(CURRENT.replace(Some(Scope {
            dependencies: self.clone(),
            on_miss,
            pending: false,
            error: None,
        })));
        let value = work();
        (value, CURRENT.take().expect("active dependency scope"))
    }
}

// A stable callback lets several requests share the same pending input.
// Notify retains completions that race the end of a preparation pass.
fn notifier() -> (Wake, Arc<tokio::sync::Notify>) {
    let ready = Arc::new(tokio::sync::Notify::new());
    let signal = ready.clone();
    (Arc::new(move || signal.notify_one()), ready)
}

/// Retry synchronous work on the calling executor when an input arrives.
pub async fn evaluate<T>(mut work: impl FnMut() -> T) -> T {
    let inputs = Inputs::default();
    let (wake, ready) = notifier();
    loop {
        let (value, pending) = inputs.with_wake(wake.clone(), &mut work);
        if !pending {
            return value;
        }
        ready.notified().await;
    }
}

/// Run CPU-bound preparation off the executor and retry when its inputs arrive.
pub async fn prepare<T: Send + 'static>(mut work: impl FnMut() -> T + Send + 'static) -> T {
    let dependencies = Inputs::default();
    let (wake, ready) = notifier();
    loop {
        let (scope, callback) = (dependencies.clone(), wake.clone());
        let (next, value, pending) = tokio::task::spawn_blocking(move || {
            let (value, pending) = scope.with_wake(callback, &mut work);
            (work, value, pending)
        })
        .await
        .expect("dependency preparation panicked");
        if !pending {
            return value;
        }
        work = next;
        ready.notified().await;
    }
}

/// Memoize a dynamically discovered dependency for the lifetime of this preparation.
pub fn defer<T: Clone + Send + Sync + 'static>(
    key: String,
    future: impl Future<Output = Result<T, String>> + Send + 'static,
) -> Result<T, String> {
    let deps = CURRENT
        .with_borrow(|s| s.as_ref().map(|s| s.dependencies.clone()))
        .ok_or("deferred input requires an active dependency scope")?;
    let slot = deps
        .0
        .lock()
        .expect("dependency cache poisoned")
        .entry((TypeId::of::<T>(), key))
        .or_insert_with(|| Arc::new(Deferred::<T>::default()))
        .clone();
    slot.downcast::<Deferred<T>>()
        .expect("dependency type")
        .get_or_start(|| future)?
        .ok_or_else(|| "dependency is loading".into())
}

enum State<T> {
    Idle,
    Pending(Vec<Wake>),
    Ready(Result<T, String>),
}

pub struct Deferred<T>(Arc<Mutex<State<T>>>);

impl<T> Default for Deferred<T> {
    fn default() -> Self {
        Self(Arc::new(Mutex::new(State::Idle)))
    }
}

impl<T: Clone + Send + 'static> Deferred<T> {
    /// A new attempt can retry failures while retaining in-flight and successful work.
    pub fn retry_failed(&self) -> bool {
        let mut state = self.0.lock().expect("dependency state poisoned");
        if matches!(*state, State::Ready(Err(_))) {
            *state = State::Idle;
            true
        } else {
            false
        }
    }

    /// Start speculative work without making it a dependency of this pass.
    pub fn prefetch<F>(&self, load: impl FnOnce() -> F)
    where
        F: Future<Output = Result<T, String>> + Send + 'static,
    {
        let _ = self.start(load, false);
    }

    pub fn get_or_start<F>(&self, load: impl FnOnce() -> F) -> Result<Option<T>, String>
    where
        F: Future<Output = Result<T, String>> + Send + 'static,
    {
        self.start(load, true).inspect_err(|error| {
            CURRENT.with_borrow_mut(|scope| {
                if let Some(scope) = scope
                    && matches!(scope.on_miss, OnMiss::Wait(_))
                {
                    scope.error.get_or_insert_with(|| error.clone());
                }
            });
        })
    }

    fn start<F>(&self, load: impl FnOnce() -> F, required: bool) -> Result<Option<T>, String>
    where
        F: Future<Output = Result<T, String>> + Send + 'static,
    {
        let mut state = self.0.lock().expect("dependency state poisoned");
        if let State::Ready(result) = &*state {
            return result.clone().map(Some);
        }
        if matches!(*state, State::Idle) {
            let target = self.0.clone();
            let future = load();
            let job = async move {
                let result = AssertUnwindSafe(future)
                    .catch_unwind()
                    .await
                    .unwrap_or_else(|_| Err("A dependency panicked".into()));
                let mut state = target.lock().expect("dependency state poisoned");
                let State::Pending(callbacks) = std::mem::replace(&mut *state, State::Idle) else {
                    unreachable!("dependency completed without a pending load");
                };
                // Retry only unobserved speculative failures. A demand read
                // that joined the prefetch must see the error on wake.
                if required || !callbacks.is_empty() || result.is_ok() {
                    *state = State::Ready(result);
                }
                drop(state);
                for wake in callbacks {
                    let _ = catch_unwind(AssertUnwindSafe(|| wake()));
                }
            };
            *state = State::Pending(Vec::new());
            queue()
                .inputs
                .try_send(Box::pin(job))
                .expect("async dependency queue stopped");
        }
        if !required {
            return Ok(None);
        }
        CURRENT.with_borrow_mut(|scope| {
            let Some(scope) = scope else { return Ok(None) };
            let State::Pending(callbacks) = &mut *state else {
                unreachable!()
            };
            match &scope.on_miss {
                OnMiss::Wake(wake) => {
                    scope.pending = true;
                    if !callbacks.iter().any(|cb| Arc::ptr_eq(cb, wake)) {
                        callbacks.push(wake.clone());
                    }
                    Ok(None)
                }
                OnMiss::Wait(cancelled) => {
                    use std::sync::mpsc;
                    use std::time::Duration;
                    const CANCEL_POLL: Duration = Duration::from_millis(16);
                    let (send, ready) = mpsc::channel();
                    callbacks.push(Arc::new(move || {
                        let _ = send.send(());
                    }));
                    drop(state);
                    while !cancelled() {
                        match ready.recv_timeout(CANCEL_POLL) {
                            Ok(()) => {
                                let state = self.0.lock().expect("dependency state poisoned");
                                if let State::Ready(result) = &*state {
                                    return result.clone().map(Some);
                                }
                                return Err("Dependency reset while waiting".into());
                            }
                            Err(mpsc::RecvTimeoutError::Timeout) => continue,
                            Err(mpsc::RecvTimeoutError::Disconnected) => break,
                        }
                    }
                    Err("Dependency wait cancelled".into())
                }
            }
        })
    }
}
