//! Batched signals and effects for UI state owned by the host event loop.

use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    rc::{Rc, Weak},
};

mod future;
mod resource;
#[cfg(not(target_arch = "wasm32"))]
mod shared;
pub use future::{AsyncAction, LocalTask};
pub use resource::AsyncState;
#[cfg(not(target_arch = "wasm32"))]
pub use shared::{ArcReadSignal, ArcSignal, ArcWriteSignal};

#[cfg(target_arch = "wasm32")]
use std::rc::Rc as Shared;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::Arc as Shared;
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(not(target_arch = "wasm32"))]
type Callback = Box<dyn Fn() + Send + Sync>;
#[cfg(target_arch = "wasm32")]
type Callback = Box<dyn Fn()>;

// Signal writes and worker notifications share a single event-loop request.
struct Wakeup {
    scheduled: AtomicBool,
    callback: Callback,
}

impl Wakeup {
    fn request(&self) {
        if !self.scheduled.swap(true, Ordering::AcqRel) {
            (self.callback)();
        }
    }
}

type Work = Box<dyn FnOnce()>;
type Publication = Cell<Option<Work>>;
type Compute = Box<dyn FnMut() -> Option<Work>>;
type Subscribers = RefCell<Vec<Weak<EffectNode>>>;
const MAX_FLUSH_PASSES: usize = 100_000;

thread_local! {
    static TRACKING: RefCell<Option<Rc<EffectNode>>> = const { RefCell::new(None) };
}

/// A UI thread's reactive scheduler. The host schedules a flush on its event loop.
#[derive(Clone)]
pub struct Runtime(Rc<Scheduler>);

struct Scheduler {
    wakeup: Shared<Wakeup>,
    flush_state: Cell<FlushState>,
    writes: RefCell<Vec<Work>>,
    #[cfg(not(target_arch = "wasm32"))]
    futures: future::native::Queue,
    derived: RefCell<Vec<Weak<EffectNode>>>,
    resources: RefCell<VecDeque<Weak<EffectNode>>>,
    publications: RefCell<VecDeque<Weak<Publication>>>,
    effects: RefCell<Vec<Weak<EffectNode>>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FlushState {
    Idle,
    Running,
    Failed,
}

impl Runtime {
    /// The callback must arrange a later call to `flush` on the same UI thread.
    /// Native futures may wake from any thread. The reactive graph and
    /// futures themselves always stay on the UI thread.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new(schedule_flush: impl Fn() + Send + Sync + 'static) -> Self {
        Self::with_schedule(Box::new(schedule_flush))
    }

    #[cfg(target_arch = "wasm32")]
    pub fn new(schedule_flush: impl Fn() + 'static) -> Self {
        Self::with_schedule(Box::new(schedule_flush))
    }

    fn with_schedule(callback: Callback) -> Self {
        Self(Rc::new(Scheduler {
            wakeup: Shared::new(Wakeup {
                callback,
                scheduled: AtomicBool::new(false),
            }),
            flush_state: Cell::new(FlushState::Idle),
            writes: RefCell::default(),
            #[cfg(not(target_arch = "wasm32"))]
            futures: Default::default(),
            derived: RefCell::default(),
            resources: RefCell::default(),
            publications: RefCell::default(),
            effects: RefCell::default(),
        }))
    }

    /// Rc-backed, UI-local signals. Values need neither Send nor Sync.
    /// Native callers sharing a value with workers can opt into create_arc_signal.
    pub fn create_signal<T: 'static>(&self, value: T) -> (ReadSignal<T>, WriteSignal<T>) {
        let state = Rc::new(Signal {
            committed: RefCell::new(value),
            pending: RefCell::new(None),
            subscribers: Rc::default(),
        });
        (ReadSignal(state.clone()), WriteSignal(state, self.clone()))
    }

    /// Subscribe to a projection. Unrelated changes to the source do not wake consumers.
    pub fn derive<T: 'static, U: PartialEq + 'static>(
        &self,
        source: &ReadSignal<T>,
        select: impl Fn(&T) -> U + 'static,
    ) -> Memo<U> {
        self.create_memo(source.select(select))
    }

    /// Derive a read-only value. Dependencies are collected afresh on each run.
    /// Settle all memo changes before notifying views or running user effects.
    pub fn create_memo<T: PartialEq + 'static>(
        &self,
        mut compute: impl FnMut() -> T + 'static,
    ) -> Memo<T> {
        let (read, write) = self.create_signal(None);
        let node = self.node(Phase::Memo, move || {
            write.0.commit(Some(compute()));
            None
        });
        node.run();
        Memo { read, _owner: node }
    }

    /// A lifetime boundary for the effects and resources owned by one component.
    pub fn scope(&self) -> Scope {
        Scope {
            runtime: self.clone(),
            effects: Vec::new(),
            cleanup: Vec::new(),
        }
    }

    /// Track reads in `compute` and apply its result after the batch settles.
    /// The first result and any unequal subsequent results are applied.
    /// Stage writes in the apply callback or in event handlers.
    pub fn create_effect<T: PartialEq + 'static>(
        &self,
        mut compute: impl FnMut() -> T + 'static,
        apply: impl Fn(&T) + 'static,
    ) -> Effect {
        let mut previous = None;
        let apply = Rc::new(apply);
        let node = self.node(Phase::Effect, move || {
            let next = compute();
            if previous.as_deref() == Some(&next) {
                return None;
            }
            let next = Rc::new(next);
            previous = Some(next.clone());
            let apply = apply.clone();
            Some(Box::new(move || apply(&next)))
        });
        node.enqueue();
        Effect { _node: node }
    }

    /// Create a one-shot invalidation for a host that controls when to render.
    pub fn create_reaction(&self, invalidate: impl Fn() + 'static) -> Reaction {
        let invalidate = Rc::new(invalidate);
        Reaction(self.node(Phase::Effect, move || {
            let invalidate = invalidate.clone();
            Some(Box::new(move || invalidate()))
        }))
    }

    fn node(
        &self,
        phase: Phase,
        compute: impl FnMut() -> Option<Work> + 'static,
    ) -> Rc<EffectNode> {
        Rc::new(EffectNode {
            runtime: Rc::downgrade(&self.0),
            phase,
            queued: Cell::new(false),
            sources: RefCell::default(),
            compute: RefCell::new(Box::new(compute)),
        })
    }

    /// Commit staged writes and run all affected effects in compute/apply phases.
    #[track_caller]
    pub fn flush(&self) {
        assert!(
            TRACKING.with_borrow(Option::is_none),
            "Nori effects cannot flush a runtime during computation"
        );
        let scheduler = &self.0;
        match scheduler.flush_state.get() {
            FlushState::Idle => scheduler.flush_state.set(FlushState::Running),
            FlushState::Running => panic!("Nori signals cannot flush recursively"),
            FlushState::Failed => panic!("A previous Nori signal flush failed"),
        }
        struct FlushGuard<'a>(&'a Cell<FlushState>);
        impl Drop for FlushGuard<'_> {
            fn drop(&mut self) {
                self.0.set(if std::thread::panicking() {
                    FlushState::Failed
                } else {
                    FlushState::Idle
                });
            }
        }
        let _flushing = FlushGuard(&scheduler.flush_state);
        scheduler.wakeup.scheduled.store(false, Ordering::Release);
        #[cfg(not(target_arch = "wasm32"))]
        scheduler.futures.poll_ready();
        let mut passes = 0;
        let mut writes = Vec::new();
        let mut derived = Vec::new();
        let mut effects = Vec::new();
        let mut callbacks = Vec::new();
        while !scheduler.writes.borrow().is_empty()
            || !scheduler.effects.borrow().is_empty()
            || !scheduler.derived.borrow().is_empty()
            || !scheduler.resources.borrow().is_empty()
            || !scheduler.publications.borrow().is_empty()
        {
            passes += 1;
            assert!(
                passes <= MAX_FLUSH_PASSES,
                "Nori effects keep staging signal writes"
            );
            std::mem::swap(&mut writes, &mut *scheduler.writes.borrow_mut());
            for write in writes.drain(..) {
                write();
            }
            std::mem::swap(&mut derived, &mut *scheduler.derived.borrow_mut());
            for node in derived.drain(..).filter_map(|n| n.upgrade()) {
                if node.queued.get() {
                    node.run();
                }
            }
            if !scheduler.derived.borrow().is_empty() || !scheduler.writes.borrow().is_empty() {
                continue;
            }
            // A key may read a signal and a memo of that same signal. Wait for
            // both to settle before replacing an in-flight request.
            let resource = scheduler.resources.borrow_mut().pop_front();
            if let Some(queued) = resource {
                if let Some(node) = queued.upgrade() {
                    node.run();
                }
                continue;
            }
            // Settle keys before publishing a result, then derive any dependents
            // (including other resource keys) before the next result or effect.
            let publication = scheduler.publications.borrow_mut().pop_front();
            if let Some(queued) = publication {
                if let Some(apply) = queued.upgrade().and_then(|slot| slot.take()) {
                    apply();
                }
                continue;
            }
            std::mem::swap(&mut effects, &mut *scheduler.effects.borrow_mut());
            for node in effects.drain(..).filter_map(|node| node.upgrade()) {
                if node.queued.get()
                    && let Some(apply) = node.run()
                {
                    callbacks.push((Rc::downgrade(&node), apply));
                }
            }
            let _untracked = TrackingScope::new(None);
            for (node, apply) in callbacks.drain(..) {
                if node.upgrade().is_some() {
                    apply();
                }
            }
        }
        // Preserve allocated capacities across flushes when queues are idle.
        if scheduler.writes.borrow().is_empty() && writes.capacity() > 0 {
            std::mem::swap(&mut writes, &mut *scheduler.writes.borrow_mut());
        }
        if scheduler.derived.borrow().is_empty() && derived.capacity() > 0 {
            std::mem::swap(&mut derived, &mut *scheduler.derived.borrow_mut());
        }
        if scheduler.effects.borrow().is_empty() && effects.capacity() > 0 {
            std::mem::swap(&mut effects, &mut *scheduler.effects.borrow_mut());
        }
    }
}

impl Scheduler {
    fn schedule(&self) {
        if self.flush_state.get() == FlushState::Idle {
            self.wakeup.request();
        }
    }
}

/// Owns an effect's subscriptions. Dropping the handle stops the effect.
#[must_use = "keep the effect handle for as long as the effect should run"]
pub struct Effect {
    _node: Rc<EffectNode>,
}

/// Invalidated once when a signal read by the latest `track` changes.
#[derive(Clone)]
#[must_use = "track a render with this reaction to subscribe to its signals"]
pub struct Reaction(Rc<EffectNode>);

impl Reaction {
    pub fn track<R>(&self, render: impl FnOnce() -> R) -> R {
        self.0.queued.set(false);
        self.0.clear_sources();
        let _tracking = TrackingScope::new(Some(self.0.clone()));
        render()
    }
}

enum Phase {
    Memo,
    Resource,
    Effect,
}

struct EffectNode {
    runtime: Weak<Scheduler>,
    phase: Phase,
    queued: Cell<bool>,
    sources: RefCell<Vec<Weak<Subscribers>>>,
    compute: RefCell<Compute>,
}

impl EffectNode {
    fn enqueue(self: &Rc<Self>) {
        if let Some(runtime) = self.runtime.upgrade()
            && !self.queued.replace(true)
        {
            let node = Rc::downgrade(self);
            match self.phase {
                Phase::Memo => runtime.derived.borrow_mut().push(node),
                Phase::Resource => runtime.resources.borrow_mut().push_back(node),
                Phase::Effect => runtime.effects.borrow_mut().push(node),
            }
            runtime.schedule();
        }
    }

    fn run(self: &Rc<Self>) -> Option<Work> {
        self.queued.set(false);
        self.clear_sources();
        let _tracking = TrackingScope::new(Some(self.clone()));
        (self.compute.borrow_mut())()
    }

    fn clear_sources(&self) {
        for source in self
            .sources
            .borrow_mut()
            .drain(..)
            .filter_map(|source| source.upgrade())
        {
            let mut observers = source.borrow_mut();
            if let Some(pos) = observers
                .iter()
                .position(|observer| std::ptr::eq(observer.as_ptr(), self))
            {
                observers.swap_remove(pos);
            }
        }
    }
}

impl Drop for EffectNode {
    fn drop(&mut self) {
        self.clear_sources();
    }
}

struct TrackingScope(Option<Rc<EffectNode>>);

impl TrackingScope {
    fn new(next: Option<Rc<EffectNode>>) -> Self {
        Self(TRACKING.with(|tracking| tracking.replace(next)))
    }
}

impl Drop for TrackingScope {
    fn drop(&mut self) {
        TRACKING.with(|tracking| tracking.replace(self.0.take()));
    }
}

struct Signal<T> {
    committed: RefCell<T>,
    pending: RefCell<Option<T>>,
    subscribers: Rc<Subscribers>,
}

impl<T> Signal<T> {
    fn publish(&self, next: T) {
        self.committed.replace(next);
        for node in self.subscribers.borrow().iter().filter_map(Weak::upgrade) {
            node.enqueue();
        }
    }

    fn commit(&self, next: T)
    where
        T: PartialEq,
    {
        if *self.committed.borrow() != next {
            self.publish(next);
        }
    }
}

pub struct Memo<T> {
    read: ReadSignal<Option<T>>,
    _owner: Rc<EffectNode>,
}

impl<T> Clone for Memo<T> {
    fn clone(&self) -> Self {
        Self {
            read: self.read.clone(),
            _owner: self._owner.clone(),
        }
    }
}

impl<T> Memo<T> {
    pub fn with<R>(&self, read: impl FnOnce(&T) -> R) -> R {
        self.read
            .with(|value| read(value.as_ref().expect("initialized memo")))
    }
    pub fn get(&self) -> T
    where
        T: Clone,
    {
        self.with(Clone::clone)
    }
}

/// Drop a scope to unsubscribe all its effects, then release resources in
/// reverse registration order. Queued work holds only weak subscriptions.
pub struct Scope {
    runtime: Runtime,
    effects: Vec<Effect>,
    cleanup: Vec<Work>,
}
impl Scope {
    pub fn runtime(&self) -> &Runtime {
        &self.runtime
    }
    pub fn effect<T: PartialEq + 'static>(
        &mut self,
        compute: impl FnMut() -> T + 'static,
        apply: impl Fn(&T) + 'static,
    ) {
        self.effects
            .push(self.runtime.create_effect(compute, apply));
    }
    pub fn on_cleanup(&mut self, cleanup: impl FnOnce() + 'static) {
        self.cleanup.push(Box::new(cleanup));
    }
}
impl Drop for Scope {
    fn drop(&mut self) {
        self.effects.clear();
        untrack(|| {
            while let Some(cleanup) = self.cleanup.pop() {
                cleanup();
            }
        });
    }
}

/// Reads the committed value and subscribes the active computation, if any.
pub struct ReadSignal<T>(Rc<Signal<T>>);

impl<T> Clone for ReadSignal<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> ReadSignal<T> {
    /// Capture just the Rc accessor for a memo, effect or async source.
    pub fn select<U, F: Fn(&T) -> U>(&self, select: F) -> impl Fn() -> U + use<T, U, F> {
        let source = self.clone();
        move || source.with(&select)
    }

    pub fn with<R>(&self, read: impl FnOnce(&T) -> R) -> R {
        read(&self.read())
    }

    /// Borrow a tracked value without cloning it. Release before flushing.
    pub fn read(&self) -> std::cell::Ref<'_, T> {
        TRACKING.with_borrow(|active| {
            if let Some(node) = active {
                let mut subscribers = self.0.subscribers.borrow_mut();
                let ptr = Rc::as_ptr(node);
                if !subscribers
                    .iter()
                    .any(|other| std::ptr::eq(other.as_ptr(), ptr))
                {
                    subscribers.push(Rc::downgrade(node));
                    node.sources
                        .borrow_mut()
                        .push(Rc::downgrade(&self.0.subscribers));
                }
            }
        });
        self.0.committed.borrow()
    }

    pub fn get(&self) -> T
    where
        T: Clone,
    {
        self.with(Clone::clone)
    }
}

/// Stages writes without giving the caller read access to the committed value.
pub struct WriteSignal<T>(Rc<Signal<T>>, Runtime);

impl<T> Clone for WriteSignal<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone(), self.1.clone())
    }
}

impl<T: PartialEq + 'static> WriteSignal<T> {
    #[track_caller]
    pub fn set(&self, value: T) {
        assert_write_phase();
        self.stage(value);
    }

    fn stage(&self, value: T) {
        let mut pending = self.0.pending.borrow_mut();
        let committed = self.0.committed.borrow();
        if pending.as_ref().unwrap_or(&committed) == &value {
            return;
        }
        let already_queued = pending.replace(value).is_some();
        drop(committed);
        drop(pending);
        if !already_queued {
            let state = Rc::downgrade(&self.0);
            self.1.0.writes.borrow_mut().push(Box::new(move || {
                let Some(state) = state.upgrade() else { return };
                let next = state.pending.take().expect("queued Nori signal value");
                state.commit(next);
            }));
            self.1.0.schedule();
        }
    }

    /// Update from the last staged value, or the committed value before any write.
    #[track_caller]
    pub fn update(&self, update: impl FnOnce(&T) -> T) {
        self.transform(|value| (update(value), ()));
    }

    /// Edit a private copy of the latest staged value and return the edit result.
    #[track_caller]
    pub fn edit<R>(&self, edit: impl FnOnce(&mut T) -> R) -> R
    where
        T: Clone,
    {
        self.transform(|value| {
            let mut next = value.clone();
            let result = edit(&mut next);
            (next, result)
        })
    }

    #[track_caller]
    fn transform<R>(&self, update: impl FnOnce(&T) -> (T, R)) -> R {
        assert_write_phase();
        let (next, result) = {
            let pending = self.0.pending.borrow();
            let committed = self.0.committed.borrow();
            update(pending.as_ref().unwrap_or(&committed))
        };
        self.stage(next);
        result
    }
}

#[track_caller]
fn assert_write_phase() {
    assert!(
        TRACKING.with_borrow(Option::is_none),
        "Nori effect computations may only read signals. Move the write to the apply callback."
    );
}

/// Run imperative work (for example, dispatch to an embedded canvas) outside
/// the active dependency collector, restoring it even if the handler unwinds.
pub fn untrack<R>(run: impl FnOnce() -> R) -> R {
    let _scope = TrackingScope::new(None);
    run()
}

/// An asynchronous value. A first read returns None until the request
/// finishes. Reloads preserve the last settled value. Replacing or dropping
/// the owner cancels delivery, even if a reader survives. Return a Result
/// from the future to expose recoverable errors.
pub struct Resource<T> {
    read: ReadSignal<Option<T>>,
    runtime: Runtime,
    #[cfg(not(target_arch = "wasm32"))]
    wake: Option<std::sync::Arc<dyn Fn() + Send + Sync>>,
    operation: Option<future::Operation>,
}

impl Scope {
    /// Keep the request alive until the component unmounts.
    pub fn resource_async<T: PartialEq + 'static>(
        &mut self,
        future: impl Future<Output = T> + 'static,
    ) -> ReadSignal<Option<T>> {
        let request = self.runtime.resource_async(future);
        let value = request.read();
        self.on_cleanup(move || drop(request));
        value
    }

    /// Bind a worker's lifetime to the mounted component.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn resource<T: Send + PartialEq + 'static>(
        &mut self,
        wake: impl Fn() + Send + Sync + 'static,
        compute: impl FnOnce() -> T + Send + 'static,
    ) -> ReadSignal<Option<T>> {
        assert_write_phase();
        self.resource_async(worker(compute, wake))
    }
}

/// A single-consumer operation for a result that must be moved out once.
pub struct Task<T> {
    _operation: future::Operation,
    result: Rc<Cell<Option<T>>>,
}

impl<T> Task<T> {
    pub fn try_take(&self) -> Option<T> {
        assert_write_phase();
        self.result.take()
    }
}

impl Runtime {
    /// Drive a local future and take its result once, without requiring
    /// Clone, PartialEq or Send on the output.
    pub fn task_async<T: 'static>(&self, future: impl Future<Output = T> + 'static) -> Task<T> {
        let result = Rc::new(Cell::new(None));
        let target = result.clone();
        Task {
            _operation: self.operation(future, move |value| target.set(Some(value))),
            result,
        }
    }

    /// Publish a local future's output to reactive readers on native and web.
    pub fn resource_async<T: PartialEq + 'static>(
        &self,
        future: impl Future<Output = T> + 'static,
    ) -> Resource<T> {
        let mut resource = Resource::new(self);
        resource.reload_async(future);
        resource
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Runtime {
    pub fn task<T: Send + 'static>(
        &self,
        wake: impl Fn() + Send + Sync + 'static,
        compute: impl FnOnce() -> T + Send + 'static,
    ) -> Task<T> {
        assert_write_phase();
        self.task_async(worker(compute, wake))
    }

    pub fn resource<T: Send + PartialEq + 'static>(
        &self,
        wake: impl Fn() + Send + Sync + 'static,
        compute: impl FnOnce() -> T + Send + 'static,
    ) -> Resource<T> {
        self.resource_with(wake, compute, std::convert::identity)
    }

    /// Compute transferable data on a worker, then settle the result on the
    /// UI thread before memo evaluation, only if this request is still current.
    pub fn resource_with<U: Send + 'static, T: PartialEq + 'static>(
        &self,
        wake: impl Fn() + Send + Sync + 'static,
        compute: impl FnOnce() -> U + Send + 'static,
        settle: impl FnOnce(U) -> T + 'static,
    ) -> Resource<T> {
        let mut resource = Resource::new(self);
        resource.wake = Some(std::sync::Arc::new(wake));
        resource.reload_with(compute, settle);
        resource
    }
}

impl<T: PartialEq + 'static> Resource<T> {
    fn new(runtime: &Runtime) -> Self {
        Self {
            read: runtime.create_signal(None).0,
            runtime: runtime.clone(),
            #[cfg(not(target_arch = "wasm32"))]
            wake: None,
            operation: None,
        }
    }

    /// Keep the previous value visible while replacing a pending request.
    pub fn reload_async(&mut self, future: impl Future<Output = T> + 'static) {
        let signal = self.read.0.clone();
        self.operation = Some(
            self.runtime
                .operation(future, move |next| signal.commit(Some(next))),
        );
    }

    pub fn is_ready(&self) -> bool {
        self.read.with(Option::is_some)
    }

    pub fn read(&self) -> ReadSignal<Option<T>> {
        self.read.clone()
    }
}
#[cfg(not(target_arch = "wasm32"))]
impl<T: PartialEq + 'static> Resource<T> {
    pub fn reload(&mut self, compute: impl FnOnce() -> T + Send + 'static)
    where
        T: Send,
    {
        self.reload_with(compute, std::convert::identity)
    }

    pub fn reload_with<U: Send + 'static>(
        &mut self,
        compute: impl FnOnce() -> U + Send + 'static,
        settle: impl FnOnce(U) -> T + 'static,
    ) {
        assert_write_phase();
        let wake = self.wake.clone();
        let result = worker(compute, move || {
            if let Some(wake) = wake {
                wake();
            }
        });
        self.reload_async(async move { settle(result.await) });
    }
}

/// Await blocking work from a UI future without moving UI state off-thread.
/// Dropping the future discards late results. Work already running may finish.
#[cfg(not(target_arch = "wasm32"))]
pub async fn run_blocking<T: Send + 'static>(compute: impl FnOnce() -> T + Send + 'static) -> T {
    worker(compute, || {}).await
}

// Resources start loading at creation, even before the first UI flush.
#[cfg(not(target_arch = "wasm32"))]
fn worker<T: Send + 'static>(
    compute: impl FnOnce() -> T + Send + 'static,
    wake: impl FnOnce() + Send + 'static,
) -> impl Future<Output = T> {
    use std::panic::{self, AssertUnwindSafe};
    let (sender, receiver) = async_channel::bounded(1);
    shrimply_rpc::spawn_blocking(move || {
        if sender.is_closed() {
            return;
        }
        let result = panic::catch_unwind(AssertUnwindSafe(compute));
        if sender.try_send(result).is_ok() {
            wake();
        }
    });
    async move {
        match receiver
            .recv()
            .await
            .expect("Nori worker stopped before sending its result")
        {
            Ok(value) => value,
            Err(error) => panic::resume_unwind(error),
        }
    }
}
