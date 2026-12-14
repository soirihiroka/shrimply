//! Futures stay on the UI thread. Only wake notifications cross threads.
use super::{Runtime, Scope, assert_write_phase};
use std::{
    cell::RefCell,
    pin::Pin,
    rc::Rc,
    task::{Context, Poll},
};

type Pending = Pin<Box<dyn Future<Output = ()>>>;

struct Task {
    future: RefCell<Option<Pending>>,
    #[cfg(not(target_arch = "wasm32"))]
    registration: native::Registration,
}

impl Task {
    fn poll(&self, cx: &mut Context<'_>) -> Poll<()> {
        let mut slot = self.future.borrow_mut();
        let result = slot
            .as_mut()
            .expect("polled completed UI task")
            .as_mut()
            .poll(cx);
        if result.is_ready() {
            slot.take();
        }
        result
    }
}

/// Drop to cancel. Captured UI state is released immediately, even if the
/// producer never wakes again. Completed tasks release their captures too.
#[must_use = "retain the task, or use Scope::spawn_local for component-owned work"]
pub struct LocalTask(Rc<Task>);

impl LocalTask {
    pub fn is_finished(&self) -> bool {
        // A call from inside the future itself is still in flight.
        self.0.future.try_borrow().is_ok_and(|slot| slot.is_none())
    }
}

impl Runtime {
    /// Run a non-Send future on the UI loop, outside dependency tracking.
    /// The body should yield at await points. Use a worker for blocking work.
    pub fn spawn_local(&self, future: impl Future<Output = ()> + 'static) -> LocalTask {
        assert_write_phase();
        let task = Rc::new(Task {
            future: RefCell::new(Some(Box::pin(future))),
            #[cfg(not(target_arch = "wasm32"))]
            registration: native::Registration::new(self),
        });
        #[cfg(target_arch = "wasm32")]
        {
            let weak = Rc::downgrade(&task);
            wasm_bindgen_futures::spawn_local(std::future::poll_fn(move |cx| {
                weak.upgrade().map_or(Poll::Ready(()), |task| task.poll(cx))
            }));
        }
        #[cfg(not(target_arch = "wasm32"))]
        self.0.futures.start(&task);
        LocalTask(task)
    }
}

impl Scope {
    /// Start work at mount and cancel it when the component is removed.
    pub fn spawn_local(&mut self, future: impl Future<Output = ()> + 'static) {
        let task = self.runtime.spawn_local(future);
        self.on_cleanup(move || drop(task));
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) mod native {
    use super::*;
    use std::{
        cell::Cell,
        collections::HashMap,
        rc::Weak,
        sync::{
            Arc, Mutex,
            atomic::{AtomicBool, Ordering},
        },
        task::{Wake, Waker},
    };

    #[derive(Default)]
    pub(crate) struct Queue {
        next: Cell<usize>,
        tasks: RefCell<HashMap<usize, Weak<Task>>>,
        ready: Arc<Mutex<Vec<usize>>>,
    }

    struct Notify {
        id: usize,
        queued: AtomicBool,
        ready: Arc<Mutex<Vec<usize>>>,
        wakeup: std::sync::Weak<crate::Wakeup>,
    }

    impl Wake for Notify {
        fn wake(self: Arc<Self>) {
            self.wake_by_ref();
        }
        fn wake_by_ref(self: &Arc<Self>) {
            if self.queued.swap(true, Ordering::AcqRel) {
                return;
            }
            let mut ready = self.ready.lock().unwrap();
            ready.push(self.id);
            let first = ready.len() == 1;
            drop(ready);
            if first && let Some(wakeup) = self.wakeup.upgrade() {
                wakeup.request();
            }
        }
    }

    pub(super) struct Registration {
        notify: Arc<Notify>,
        scheduler: Weak<crate::Scheduler>,
    }

    impl Registration {
        pub(super) fn new(runtime: &Runtime) -> Self {
            let queue = &runtime.0.futures;
            let id = queue.next.get();
            queue.next.set(id + 1);
            Self {
                scheduler: Rc::downgrade(&runtime.0),
                notify: Arc::new(Notify {
                    id,
                    queued: AtomicBool::new(false),
                    ready: queue.ready.clone(),
                    wakeup: Arc::downgrade(&runtime.0.wakeup),
                }),
            }
        }
    }

    impl Drop for Registration {
        fn drop(&mut self) {
            self.notify.queued.store(true, Ordering::Release);
            if let Some(scheduler) = self.scheduler.upgrade() {
                scheduler.futures.tasks.borrow_mut().remove(&self.notify.id);
            }
        }
    }

    impl Queue {
        pub(super) fn start(&self, task: &Rc<Task>) {
            let notify = &task.registration.notify;
            self.tasks
                .borrow_mut()
                .insert(notify.id, Rc::downgrade(task));
            notify.wake_by_ref();
        }

        pub(crate) fn poll_ready(&self) {
            // Snapshot before polling. Reentrant spawns and self-wakes belong
            // to the next event-loop turn, so input cannot be starved.
            // Drain stale wakes too, including self-wakes in a final poll.
            let mut ready = {
                let mut queue = self.ready.lock().unwrap();
                if queue.is_empty() {
                    return;
                }
                std::mem::take(&mut *queue)
            };
            let _tokio = shrimply_rpc::client_runtime().ok().map(|rt| rt.enter());
            for id in ready.drain(..) {
                let task = self.tasks.borrow().get(&id).and_then(Weak::upgrade);
                if let Some(task) = task {
                    let notify = &task.registration.notify;
                    // Acquire writes from wakes coalesced after the snapshot.
                    notify.queued.swap(false, Ordering::AcqRel);
                    let waker = Waker::from(notify.clone());
                    if task.poll(&mut Context::from_waker(&waker)).is_ready() {
                        notify.queued.store(true, Ordering::Release);
                        self.tasks.borrow_mut().remove(&id);
                    }
                }
            }
            let mut next = self.ready.lock().unwrap();
            if next.capacity() == 0 {
                *next = ready;
            }
        }
    }
}

// Polling temporarily owns a strong task reference. Keep completion tied
// to the caller's handle even if the future replaces itself during a poll.
#[derive(Default)]
struct Completion {
    #[cfg(target_arch = "wasm32")]
    queued: std::cell::Cell<Option<super::Work>>,
}

pub(super) struct Operation {
    task: LocalTask,
    _owner: Rc<Completion>,
}

impl Runtime {
    pub(super) fn operation<T: 'static>(
        &self,
        future: impl Future<Output = T> + 'static,
        complete: impl FnOnce(T) + 'static,
    ) -> Operation {
        let owner = Rc::new(Completion::default());
        #[cfg(target_arch = "wasm32")]
        let scheduler = Rc::downgrade(&self.0);
        let current = Rc::downgrade(&owner);
        let task = self.spawn_local(async move {
            let result = future.await;
            // Native futures are already polled at the start of flush.
            #[cfg(not(target_arch = "wasm32"))]
            if current.strong_count() != 0 {
                complete(result);
            }
            #[cfg(target_arch = "wasm32")]
            if let Some(owner) = current.upgrade()
                && let Some(scheduler) = scheduler.upgrade()
            {
                // Promise callbacks run between frames. Publish in the next
                // signal batch and wake even a task with no signal readers.
                // Only the owner retains the result while delivery is queued.
                owner.queued.set(Some(Box::new(move || complete(result))));
                scheduler.writes.borrow_mut().push(Box::new(move || {
                    if let Some(owner) = current.upgrade()
                        && let Some(apply) = owner.queued.take()
                    {
                        apply();
                    }
                }));
                scheduler.schedule();
            }
        });
        Operation {
            task,
            _owner: owner,
        }
    }
}

/// A single in-flight operation. Read pending() in any number of views.
/// Duplicate activations are ignored even before the next signal flush.
/// Drop the owner to cancel, or cancel explicitly to allow a replacement.
pub struct AsyncAction {
    task: RefCell<Option<Operation>>,
    pending: super::ReadSignal<bool>,
    set_pending: super::WriteSignal<bool>,
}

impl Runtime {
    /// Serialize commands that share one destination, such as clipboard writes.
    /// Repeating the last outstanding request is a no-op. A different request
    /// keeps its place in line. Drop the callback to cancel and discard the queue.
    pub fn queued_action<T: Clone + PartialEq + 'static>(
        &self,
        handler: impl AsyncFn(T) + 'static,
    ) -> impl Fn(T) + 'static {
        self.queued_action_by(|request: &T| Some(request.clone()), handler)
    }

    /// Move each event into the async handler. Only adjacent requests with
    /// matching Some keys coalesce. Return None for edits that must run once
    /// per gesture, or for events carrying unique, non-cloneable resources.
    pub fn queued_action_by<T: 'static, K: PartialEq + 'static>(
        &self,
        key: impl Fn(&T) -> Option<K> + 'static,
        handler: impl AsyncFn(T) + 'static,
    ) -> impl Fn(T) + 'static {
        let runtime = self.clone();
        let active = std::cell::Cell::new(None);
        let queue = Rc::new(RefCell::new(std::collections::VecDeque::new()));
        let handler = Rc::new(handler);
        move |request| {
            assert_write_phase();
            let key = key(&request);
            let mut requests = queue.borrow_mut();
            if key.is_some() && requests.back().is_some_and(|(last, _)| *last == key) {
                return;
            }
            requests.push_back((key, Some(request)));
            if requests.len() > 1 {
                return;
            }
            drop(requests);
            let pending = Rc::downgrade(&queue);
            let handler = handler.clone();
            active.set(Some(runtime.spawn_local(async move {
                // Retain just the key while running, including during reentrant
                // dispatch. Never hold a queue borrow across a user callback.
                while let Some(request) = pending
                    .upgrade()
                    .and_then(|q| q.borrow_mut().front_mut()?.1.take())
                {
                    handler(request).await;
                    let Some(queue) = pending.upgrade() else {
                        break;
                    };
                    queue.borrow_mut().pop_front();
                }
            })));
        }
    }

    pub fn action(&self) -> AsyncAction {
        let (pending, set_pending) = self.create_signal(false);
        AsyncAction {
            task: RefCell::default(),
            pending,
            set_pending,
        }
    }
}

impl AsyncAction {
    pub fn pending(&self) -> bool {
        self.pending.get()
    }

    pub fn run(&self, future: impl Future<Output = ()> + 'static) -> bool {
        if self
            .task
            .borrow()
            .as_ref()
            .is_some_and(|op| !op.task.is_finished())
        {
            return false;
        }
        self.set_pending.set(true);
        let done = self.set_pending.clone();
        let super::WriteSignal(_, runtime) = &self.set_pending;
        let operation = runtime.operation(future, move |()| done.set(false));
        self.task.replace(Some(operation));
        true
    }

    pub fn cancel(&self) {
        if self.task.take().is_some() {
            self.set_pending.set(false);
        }
    }
}
