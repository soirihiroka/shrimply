//! Batched signals and effects for UI state owned by a native event loop.

use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};

type Work = Box<dyn FnOnce()>;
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
    schedule_flush: Box<dyn Fn()>,
    scheduled: Cell<bool>,
    flush_state: Cell<FlushState>,
    writes: RefCell<Vec<Work>>,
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
    pub fn new(schedule_flush: impl Fn() + 'static) -> Self {
        Self(Rc::new(Scheduler {
            schedule_flush: Box::new(schedule_flush),
            scheduled: Cell::new(false),
            flush_state: Cell::new(FlushState::Idle),
            writes: RefCell::default(),
            effects: RefCell::default(),
        }))
    }

    pub fn create_signal<T: 'static>(&self, value: T) -> (ReadSignal<T>, WriteSignal<T>) {
        let state = Rc::new(Signal {
            committed: RefCell::new(value),
            pending: RefCell::new(None),
            subscribers: Rc::default(),
        });
        (ReadSignal(state.clone()), WriteSignal(state, self.clone()))
    }

    /// Track reads in `compute` and apply its result after the batch settles.
    /// The first result and any unequal subsequent results are applied.
    /// Stage writes in the apply callback or in event handlers.
    pub fn create_effect<T: Clone + PartialEq + 'static>(
        &self,
        mut compute: impl FnMut() -> T + 'static,
        apply: impl Fn(&T) + 'static,
    ) -> Effect {
        let mut previous = None;
        let apply = Rc::new(apply);
        let node = self.node(move || {
            let next = compute();
            if previous.as_ref() == Some(&next) {
                return None;
            }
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
        Reaction(self.node(move || {
            let invalidate = invalidate.clone();
            Some(Box::new(move || invalidate()))
        }))
    }

    fn node(&self, compute: impl FnMut() -> Option<Work> + 'static) -> Rc<EffectNode> {
        Rc::new(EffectNode {
            runtime: Rc::downgrade(&self.0),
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
        scheduler.scheduled.set(false);
        let mut passes = 0;
        while !scheduler.writes.borrow().is_empty() || !scheduler.effects.borrow().is_empty() {
            passes += 1;
            assert!(
                passes <= MAX_FLUSH_PASSES,
                "Nori effects keep staging signal writes"
            );
            for write in scheduler.writes.take() {
                write();
            }
            let effects = scheduler.effects.take();
            let mut callbacks = Vec::with_capacity(effects.len());
            for node in effects.into_iter().filter_map(|node| node.upgrade()) {
                if !node.queued.replace(false) {
                    continue;
                }
                node.clear_sources();
                let _tracking = TrackingScope::new(Some(node.clone()));
                if let Some(apply) = (node.compute.borrow_mut())() {
                    callbacks.push((Rc::downgrade(&node), apply));
                }
            }
            let _untracked = TrackingScope::new(None);
            for (node, apply) in callbacks {
                if node.upgrade().is_some() {
                    apply();
                }
            }
        }
    }
}

impl Scheduler {
    fn schedule(&self) {
        if self.flush_state.get() == FlushState::Idle && !self.scheduled.replace(true) {
            (self.schedule_flush)();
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

struct EffectNode {
    runtime: Weak<Scheduler>,
    queued: Cell<bool>,
    sources: RefCell<Vec<Weak<Subscribers>>>,
    compute: RefCell<Compute>,
}

impl EffectNode {
    fn enqueue(self: &Rc<Self>) {
        if let Some(runtime) = self.runtime.upgrade()
            && !self.queued.replace(true)
        {
            runtime.effects.borrow_mut().push(Rc::downgrade(self));
            runtime.schedule();
        }
    }

    fn clear_sources(&self) {
        for source in self
            .sources
            .borrow_mut()
            .drain(..)
            .filter_map(|source| source.upgrade())
        {
            source
                .borrow_mut()
                .retain(|observer| !std::ptr::eq(observer.as_ptr(), self));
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

/// Reads the committed value and subscribes the active computation, if any.
pub struct ReadSignal<T>(Rc<Signal<T>>);

impl<T> Clone for ReadSignal<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> ReadSignal<T> {
    pub fn with<R>(&self, read: impl FnOnce(&T) -> R) -> R {
        TRACKING.with_borrow(|active| {
            if let Some(node) = active {
                let mut subscribers = self.0.subscribers.borrow_mut();
                let subscriber = Rc::downgrade(node);
                if !subscribers.iter().any(|other| other.ptr_eq(&subscriber)) {
                    subscribers.push(subscriber);
                    node.sources
                        .borrow_mut()
                        .push(Rc::downgrade(&self.0.subscribers));
                }
            }
        });
        read(&self.0.committed.borrow())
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
                if *state.committed.borrow() != next {
                    state.committed.replace(next);
                    let subscribers = state.subscribers.borrow().clone();
                    for node in subscribers.into_iter().filter_map(|node| node.upgrade()) {
                        node.enqueue();
                    }
                }
            }));
            self.1.0.schedule();
        }
    }

    /// Update from the last staged value, or the committed value before any write.
    #[track_caller]
    pub fn update(&self, update: impl FnOnce(&T) -> T) {
        assert_write_phase();
        let next = {
            let pending = self.0.pending.borrow();
            let committed = self.0.committed.borrow();
            update(pending.as_ref().unwrap_or(&committed))
        };
        self.stage(next);
    }
}

#[track_caller]
fn assert_write_phase() {
    assert!(
        TRACKING.with_borrow(Option::is_none),
        "Nori effect computations may only read signals. Move the write to the apply callback."
    );
}
