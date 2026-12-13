use std::hash::Hash;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use hashbrown::HashMap;
use panko_core::Time;

const FOREGROUND_RECONFIGURE_DELAY: Duration = Duration::from_secs(1);

fn adjust(counter: &AtomicUsize, delta: isize, message: &'static str) {
    counter
        .try_update(Ordering::AcqRel, Ordering::Acquire, |n| {
            n.checked_add_signed(delta)
        })
        .expect(message);
}

#[derive(Clone)]
struct DecoderActivity {
    pending: Arc<AtomicUsize>,
}

impl DecoderActivity {
    fn new() -> Self {
        Self {
            pending: Arc::new(AtomicUsize::new(0)),
        }
    }

    fn begin(&self) -> DecoderActivityGuard {
        adjust(&self.pending, 1, "decoder activity count overflowed");
        DecoderActivityGuard {
            pending: self.pending.clone(),
        }
    }

    fn is_idle(&self) -> bool {
        self.pending.load(Ordering::Acquire) == 0
    }
}

pub struct DecoderActivityGuard {
    pending: Arc<AtomicUsize>,
}

impl Drop for DecoderActivityGuard {
    fn drop(&mut self) {
        adjust(
            &self.pending,
            -1,
            "decoder activity completed work that was not pending",
        );
    }
}

enum RetirementWork<D> {
    Decoder(D),
    Barrier(mpsc::SyncSender<()>),
}

struct Retirement<D> {
    sender: Option<mpsc::Sender<RetirementWork<D>>>,
    pending: Arc<AtomicUsize>,
    worker: Option<JoinHandle<()>>,
}

impl<D: Send + 'static> Retirement<D> {
    fn new() -> Self {
        let (sender, receiver) = mpsc::channel();
        let pending = Arc::new(AtomicUsize::new(0));
        let worker_pending = pending.clone();
        let worker = thread::Builder::new()
            .name("decoder-retirement".to_string())
            .spawn(move || {
                for work in receiver {
                    match work {
                        RetirementWork::Decoder(decoder) => {
                            drop(decoder);
                            adjust(&worker_pending, -1, "decoder retirement count underflowed");
                        }
                        RetirementWork::Barrier(reply) => {
                            let _ = reply.send(());
                        }
                    }
                }
            })
            .expect("could not spawn decoder retirement worker");
        Self {
            sender: Some(sender),
            pending,
            worker: Some(worker),
        }
    }
}

impl<D> Retirement<D> {
    fn send(&self, work: RetirementWork<D>) {
        self.sender
            .as_ref()
            .expect("decoder retirement worker is shutting down")
            .send(work)
            .unwrap_or_else(|_| panic!("decoder retirement worker stopped"));
    }

    fn retire(&self, decoder: D) {
        adjust(&self.pending, 1, "decoder retirement count overflowed");
        self.send(RetirementWork::Decoder(decoder));
    }

    fn barrier(&self) -> mpsc::Receiver<()> {
        let (reply, completion) = mpsc::sync_channel(1);
        self.send(RetirementWork::Barrier(reply));
        completion
    }
}

impl<D> Drop for Retirement<D> {
    fn drop(&mut self) {
        self.sender.take();
        self.worker
            .take()
            .expect("decoder retirement worker missing during shutdown")
            .join()
            .expect("decoder retirement worker panicked during shutdown");
    }
}

struct TimeEntry<S, D> {
    source: S,
    decoder: D,
    activity: DecoderActivity,
    last_access: Instant,
    last_foreground_use: Option<Instant>,
}

enum Victim<O> {
    Owned(O),
    Orphaned(usize),
}

fn retire_or_orphan<S, D>(
    entry: TimeEntry<S, D>,
    orphaned: &mut Vec<TimeEntry<S, D>>,
    retirement: &Retirement<D>,
) {
    if entry.activity.is_idle() {
        retirement.retire(entry.decoder);
    } else {
        orphaned.push(entry);
    }
}

pub trait TemporalDecoder<S>: Sized {
    type Error;
    type Context;
    type Metadata;
    type Current;
    type Request;
    type Response;

    fn create(source: &S, context: &Self::Context) -> Result<Self, Self::Error>;
    fn try_create(source: &S, context: &Self::Context) -> Result<Option<Self>, Self::Error> {
        Self::create(source, context).map(Some)
    }
    fn metadata(&self) -> Self::Metadata;
    fn current(&self) -> Option<Self::Current>;
    fn request(
        &mut self,
        position: Time,
        request: Self::Request,
        activity: DecoderActivityGuard,
    ) -> Result<Self::Response, Self::Error>;
}

pub struct TemporalDecoderPool<S, O, D>
where
    S: Send,
    O: Send,
    D: TemporalDecoder<S> + Send,
    D::Context: Send,
{
    state: Mutex<PoolState<S, O, D>>,
}

struct PoolState<S, O, D>
where
    D: TemporalDecoder<S>,
{
    decoders: HashMap<O, TimeEntry<S, D>>,
    orphaned: Vec<TimeEntry<S, D>>,
    preparing: usize,
    maximum: usize,
    context: D::Context,
    retirement: Retirement<D>,
}

impl<S, O, D> TemporalDecoderPool<S, O, D>
where
    S: Clone + Eq + Send,
    O: Clone + Eq + Hash + Send,
    D: TemporalDecoder<S> + Send + 'static,
    D::Context: Clone + Send,
{
    fn lock(&self) -> MutexGuard<'_, PoolState<S, O, D>> {
        self.state.lock().expect("decoder pool mutex poisoned")
    }

    pub fn new(maximum: usize, context: D::Context) -> Self {
        assert!(
            maximum > 0,
            "a decoder pool must allow at least one decoder"
        );
        Self {
            state: Mutex::new(PoolState {
                decoders: HashMap::new(),
                orphaned: Vec::new(),
                preparing: 0,
                maximum,
                context,
                retirement: Retirement::new(),
            }),
        }
    }

    pub fn set_maximum(&self, maximum: usize) {
        assert!(
            maximum > 0,
            "a decoder pool must allow at least one decoder"
        );
        let mut state = self.lock();
        state.maximum = maximum;
        state.trim_to_limit(maximum, Duration::ZERO);
    }

    fn submit(
        &self,
        source: S,
        owner: O,
        handoff_from: Option<O>,
        position: Time,
        foreground: bool,
        allow_overflow: bool,
        request: D::Request,
    ) -> Result<Option<D::Response>, D::Error> {
        let mut state = self.lock();
        if !state.ensure_decoder(
            &source,
            &owner,
            handoff_from.as_ref(),
            foreground,
            allow_overflow,
        )? {
            return Ok(None);
        }
        let entry = state
            .decoders
            .get_mut(&owner)
            .expect("decoder owner disappeared after allocation");
        let activity = entry.activity.begin();
        entry.decoder.request(position, request, activity).map(Some)
    }

    /// Submits required work, temporarily growing beyond the configured maximum when every
    /// decoder is busy. The maximum is a best-effort scheduling limit, not a correctness limit.
    pub fn request(
        &self,
        source: S,
        owner: O,
        handoff_from: Option<O>,
        position: Time,
        foreground: bool,
        request: D::Request,
    ) -> Result<D::Response, D::Error> {
        self.submit(
            source,
            owner,
            handoff_from,
            position,
            foreground,
            true,
            request,
        )
        .map(|response| response.expect("overflow request must produce a response"))
    }

    /// Submits work to the decoder owned by this item, transfers an explicitly supplied
    /// predecessor, or creates a decoder asynchronously. Foreground work may exceed the soft
    /// limit; speculative work must leave room for retiring and preparing decoders.
    pub fn try_request(
        &self,
        source: S,
        owner: O,
        handoff_from: Option<O>,
        position: Time,
        foreground: bool,
        request: D::Request,
    ) -> Result<Option<D::Response>, D::Error> {
        self.submit(
            source,
            owner,
            handoff_from,
            position,
            foreground,
            false,
            request,
        )
    }

    pub fn current_for_owner(&self, source: &S, owner: &O) -> Option<D::Current> {
        self.lock()
            .entry(source, owner)
            .and_then(|entry| entry.decoder.current())
    }

    pub fn metadata_for_owner(&self, source: &S, owner: &O) -> Option<D::Metadata> {
        self.lock()
            .entry(source, owner)
            .map(|entry| entry.decoder.metadata())
    }

    pub fn contains_owner(&self, source: &S, owner: &O) -> bool {
        self.lock().entry(source, owner).is_some()
    }

    pub fn touch_foreground(&self, source: &S, owner: &O) {
        let mut state = self.lock();
        let Some(entry) = state
            .decoders
            .get_mut(owner)
            .filter(|entry| &entry.source == source)
        else {
            return;
        };
        let now = Instant::now();
        entry.last_access = now;
        entry.last_foreground_use = Some(now);
    }

    pub fn prepare(&self, source: S, owner: O, reserved: usize) -> Result<bool, D::Error> {
        let context = {
            let mut state = self.lock();
            if let Some(ready) = state.prepare_slot(&source, &owner, reserved, true) {
                return Ok(ready);
            }
            state.preparing += 1;
            state.context.clone()
        };
        let created = D::try_create(&source, &context);
        let mut state = self.lock();
        state.preparing -= 1;
        let Some(decoder) = created? else {
            return Ok(false);
        };
        if let Some(ready) = state.prepare_slot(&source, &owner, reserved, false) {
            state.retirement.retire(decoder);
            return Ok(ready);
        }
        state.insert(source, owner, decoder, Instant::now(), false);
        Ok(true)
    }

    pub fn len(&self) -> usize {
        self.lock().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn has_activity_capacity(&self, reserved: usize) -> bool {
        let state = self.lock();
        let active = state
            .decoders
            .values()
            .chain(&state.orphaned)
            .filter(|entry| !entry.activity.is_idle())
            .count();
        state.maximum.saturating_sub(
            active + state.preparing + state.retirement.pending.load(Ordering::Acquire),
        ) > reserved
    }

    /// Queues idle decoder reclamation. Only blocking memory-pressure retries wait for the
    /// returned completion; real-time rendering drops it and continues submitting work.
    pub fn reclaim_idle(&self) -> mpsc::Receiver<()> {
        let mut state = self.lock();
        state.trim_to_limit(0, Duration::ZERO);
        state.retirement.barrier()
    }

    pub fn evict_idle_owners(&self, mut evict: impl FnMut(&O, &S) -> bool) {
        let mut state = self.lock();
        let PoolState {
            decoders,
            retirement,
            ..
        } = &mut *state;
        for (_, entry) in decoders
            .extract_if(|owner, entry| entry.activity.is_idle() && evict(owner, &entry.source))
        {
            retirement.retire(entry.decoder);
        }
    }

    pub fn retain_owners(&self, mut retain: impl FnMut(&O, &S) -> bool) {
        let mut state = self.lock();
        let PoolState {
            decoders,
            orphaned,
            retirement,
            ..
        } = &mut *state;
        for (_, entry) in decoders.extract_if(|owner, entry| !retain(owner, &entry.source)) {
            retire_or_orphan(entry, orphaned, retirement);
        }
        for entry in orphaned.extract_if(.., |entry| entry.activity.is_idle()) {
            retirement.retire(entry.decoder);
        }
    }
}

impl<S, O, D> PoolState<S, O, D>
where
    S: Clone + Eq,
    O: Clone + Eq + Hash,
    D: TemporalDecoder<S>,
{
    fn len(&self) -> usize {
        self.decoders.len() + self.orphaned.len() + self.retirement.pending.load(Ordering::Acquire)
    }

    fn entry(&self, source: &S, owner: &O) -> Option<&TimeEntry<S, D>> {
        self.decoders
            .get(owner)
            .filter(|entry| &entry.source == source)
    }

    fn insert(&mut self, source: S, owner: O, decoder: D, now: Instant, foreground: bool) {
        self.decoders.insert(
            owner,
            TimeEntry {
                source,
                decoder,
                activity: DecoderActivity::new(),
                last_access: now,
                last_foreground_use: foreground.then_some(now),
            },
        );
    }

    fn prepare_slot(
        &mut self,
        source: &S,
        owner: &O,
        reserved: usize,
        include_preparing: bool,
    ) -> Option<bool> {
        self.remove_incompatible_owner(source, owner);
        if self.entry(source, owner).is_some() {
            return Some(true);
        }
        let limit = self.maximum.saturating_sub(reserved);
        if limit == 0 {
            return Some(false);
        }
        self.trim_to_limit(limit.saturating_sub(1), FOREGROUND_RECONFIGURE_DELAY);
        let used = self.len() + usize::from(include_preparing) * self.preparing;
        (used >= limit).then_some(false)
    }

    fn trim_to_limit(&mut self, limit: usize, foreground_age: Duration) {
        let now = Instant::now();
        let eligible = |entry: &TimeEntry<S, D>| {
            entry.activity.is_idle()
                && entry
                    .last_foreground_use
                    .is_none_or(|last| now.saturating_duration_since(last) >= foreground_age)
        };
        // Retiring decoders still consume capacity, but selecting them again must not evict
        // additional owners while their destruction runs in the background.
        while self.decoders.len() + self.orphaned.len() > limit {
            let victim = self
                .decoders
                .iter()
                .filter(|(_, entry)| eligible(entry))
                .map(|(owner, entry)| (Victim::Owned(owner), entry.last_access))
                .chain(
                    self.orphaned
                        .iter()
                        .enumerate()
                        .filter(|(_, entry)| eligible(entry))
                        .map(|(index, entry)| (Victim::Orphaned(index), entry.last_access)),
                )
                .min_by_key(|(_, access)| *access)
                .map(|(victim, _)| match victim {
                    Victim::Owned(owner) => Victim::Owned(owner.clone()),
                    Victim::Orphaned(index) => Victim::Orphaned(index),
                });
            let Some(victim) = victim else {
                break;
            };
            let entry = match victim {
                Victim::Owned(owner) => self
                    .decoders
                    .remove(&owner)
                    .expect("idle decoder disappeared"),
                Victim::Orphaned(index) => self.orphaned.swap_remove(index),
            };
            self.retirement.retire(entry.decoder);
        }
    }

    fn remove_incompatible_owner(&mut self, source: &S, owner: &O) {
        if self
            .decoders
            .get(owner)
            .is_some_and(|entry| &entry.source != source)
        {
            let entry = self
                .decoders
                .remove(owner)
                .expect("incompatible decoder owner disappeared");
            retire_or_orphan(entry, &mut self.orphaned, &self.retirement);
        }
    }

    fn ensure_decoder(
        &mut self,
        source: &S,
        owner: &O,
        handoff_from: Option<&O>,
        foreground: bool,
        allow_overflow: bool,
    ) -> Result<bool, D::Error> {
        self.remove_incompatible_owner(source, owner);
        let now = Instant::now();

        if let Some(entry) = self.decoders.get_mut(owner) {
            entry.last_access = now;
            if foreground {
                entry.last_foreground_use = Some(now);
                self.trim_to_limit(self.maximum, FOREGROUND_RECONFIGURE_DELAY);
            }
            return Ok(true);
        }

        if let Some(previous) = handoff_from
            && self.entry(source, previous).is_some()
        {
            let mut entry = self
                .decoders
                .remove(previous)
                .expect("handoff decoder owner disappeared");
            entry.last_access = now;
            if foreground {
                entry.last_foreground_use = Some(now);
            }
            self.decoders.insert(owner.clone(), entry);
            if foreground {
                self.trim_to_limit(self.maximum, FOREGROUND_RECONFIGURE_DELAY);
            }
            return Ok(true);
        }

        if self.len() >= self.maximum.saturating_sub(self.preparing) {
            self.trim_to_limit(self.maximum.saturating_sub(1), FOREGROUND_RECONFIGURE_DELAY);
        }
        if !allow_overflow
            && !foreground
            && self.len() >= self.maximum.saturating_sub(self.preparing)
        {
            return Ok(false);
        }

        let decoder = if allow_overflow {
            D::create(source, &self.context)?
        } else {
            let Some(decoder) = D::try_create(source, &self.context)? else {
                return Ok(false);
            };
            decoder
        };
        self.insert(source.clone(), owner.clone(), decoder, now, foreground);
        Ok(true)
    }
}
