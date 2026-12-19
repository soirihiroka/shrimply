use super::{Metadata, Mode};
use crate::{
    DecodeControl, DecodeMode, DecodeOutcome, DecodedVisual, DecoderBackend, RgbFrameConverter,
    VideoDecoderSession, session::hw_frames_context,
};
use panko_core::Time;
use shrimply_asset::AssetSnapshot;
use shrimply_dependency_queue as queue;
use std::{
    borrow::Borrow,
    collections::{HashMap, VecDeque},
    hash::{Hash, Hasher},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    },
    thread,
};

const WORKER_LANES: usize = 2;
// Budgets are per lane so total memory and warm sessions stay bounded across all lanes.
const MAX_WARM_SESSIONS: usize = 4;
const MAX_WARM_HW_SESSIONS: usize = 2;
const MAX_PIXELS: i64 = 4096 * 2160;
const SCRUB_HISTORY_FRAMES: usize = 24;
const SCRUB_HISTORY_BYTES: usize = 64 * 1024 * 1024;

pub type Wake = Arc<dyn Fn() + Send + Sync>;

#[derive(Clone, Debug)]
pub struct Source {
    asset: AssetSnapshot,
    key: Arc<str>,
    metadata: Metadata,
}

impl Source {
    pub fn open_snapshot(asset: AssetSnapshot) -> Result<Self, String> {
        let key = Arc::from(asset.cache_key());
        let session = open(&asset, DecoderBackend::Software, None)?;
        let (width, height) = session.dimensions();
        if width == 0 || height == 0 || i64::from(width) * i64::from(height) > pixel_limit(&asset) {
            return Err("video dimensions exceed Ika's decode budget".into());
        }
        let metadata = Metadata {
            coded_size: [width, height],
            rotation: session.rotation_degrees(),
            duration: session
                .duration()
                .filter(|duration| *duration > Time::ZERO)
                .ok_or("video must have a finite positive duration")?,
        };
        Ok(Self {
            asset,
            key,
            metadata,
        })
    }

    pub fn revision(&self) -> &str {
        &self.key
    }

    pub fn metadata(&self) -> Metadata {
        self.metadata
    }
}

impl PartialEq for Source {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}

#[derive(Clone)]
pub struct Sample {
    pub position: Time,
    pub frame: Arc<shrimply_visual_frame::VideoFrame>,
    pub rgba: Option<Arc<[u8]>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Target {
    time: Time,
    mode: Mode,
}

struct Request {
    source: Source,
    target: Target,
    control: DecodeControl,
    refine: bool,
    prefetch: bool,
}

#[derive(Default)]
struct Cursor {
    generation: Arc<AtomicU64>,
    requested: Option<Target>,
    pending: Option<Request>,
    range_ready: Option<Arc<AtomicBool>>,
    result: Option<Result<Sample, String>>,
    lookahead: Option<(Time, Option<Time>, Sample)>,
    approximate: bool,
    running: bool,
    running_prefetch: bool,
    seen: u64,
}

impl Cursor {
    fn runnable(&self) -> Option<&Request> {
        self.pending.as_ref().filter(|_| {
            self.range_ready
                .as_ref()
                .is_none_or(|ready| ready.load(Ordering::Acquire))
        })
    }
}

struct CachedFrame {
    source: Arc<str>,
    queried: Time,
    start: Time,
    end: Option<Time>,
    sample: Sample,
    bytes: usize,
}

#[derive(Default)]
struct ScrubHistory {
    entries: VecDeque<CachedFrame>,
    bytes: usize,
}

impl ScrubHistory {
    fn get(&mut self, source: &str, target: Time) -> Option<Sample> {
        let index = self.entries.iter().rposition(|e| {
            e.source.as_ref() == source
                && (e.queried == target
                    || e.start == target
                    || (e.start <= target && e.end.is_some_and(|end| target < end)))
        })?;
        let entry = self.entries.remove(index)?;
        let sample = entry.sample.clone();
        self.entries.push_back(entry);
        Some(sample)
    }

    fn insert(
        &mut self,
        source: Arc<str>,
        queried: Time,
        start: Time,
        end: Option<Time>,
        sample: Sample,
    ) {
        // Never pin hardware decoder surfaces in scrub history; hardware pools are small.
        let Some(rgba) = sample.rgba.as_ref() else {
            return;
        };
        let bytes = rgba.len();
        if bytes > SCRUB_HISTORY_BYTES {
            return;
        }
        if let Some(index) = self
            .entries
            .iter()
            .position(|e| e.source == source && e.start == start)
            && let Some(old) = self.entries.remove(index)
        {
            self.bytes -= old.bytes;
        }
        self.bytes += bytes;
        self.entries.push_back(CachedFrame {
            source,
            queried,
            start,
            end,
            sample,
            bytes,
        });
        while self.bytes > SCRUB_HISTORY_BYTES || self.entries.len() > SCRUB_HISTORY_FRAMES {
            if let Some(old) = self.entries.pop_front() {
                self.bytes -= old.bytes;
            }
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct CursorKey(Arc<str>, Arc<str>);

#[derive(PartialEq, Eq)]
struct CursorLookup<'a>(&'a str, &'a str);

trait CursorKeyRef {
    fn parts(&self) -> (&str, &str);
}

impl CursorKeyRef for CursorKey {
    fn parts(&self) -> (&str, &str) {
        (&self.0, &self.1)
    }
}

impl CursorKeyRef for CursorLookup<'_> {
    fn parts(&self) -> (&str, &str) {
        (self.0, self.1)
    }
}

impl<'a> Borrow<dyn CursorKeyRef + 'a> for CursorKey {
    fn borrow(&self) -> &(dyn CursorKeyRef + 'a) {
        self
    }
}

impl PartialEq for dyn CursorKeyRef + '_ {
    fn eq(&self, other: &Self) -> bool {
        self.parts() == other.parts()
    }
}

impl Eq for dyn CursorKeyRef + '_ {}

impl Hash for dyn CursorKeyRef + '_ {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.parts().hash(state);
    }
}

fn within_forward_window(previous: Time, current: Time) -> bool {
    current >= previous
        && current.abs_diff(previous) <= Time::from_seconds(super::LOCAL_FORWARD_DECODE_SECONDS)
}

#[derive(Default)]
struct Work {
    cursors: HashMap<CursorKey, Cursor>,
    order: VecDeque<CursorKey>,
    history: ScrubHistory,
    wake: Option<Wake>,
    stopped: bool,
    epoch: u64,
}

type Shared = (Mutex<Work>, Condvar);

#[derive(Default)]
struct Router {
    lanes: HashMap<CursorKey, (usize, u64)>,
    pixels: u64,
    epoch: u64,
}

/// Parallel worker lanes with bounded warm source cursors for a render host.
pub struct Decoder {
    lanes: [Arc<Shared>; WORKER_LANES],
    router: Mutex<Router>,
    next_lane: AtomicUsize,
}

impl Decoder {
    pub fn new(backend: DecoderBackend) -> Result<Self, String> {
        let mut lanes: Vec<Arc<Shared>> = Vec::with_capacity(WORKER_LANES);
        for index in 0..WORKER_LANES {
            let shared = Arc::new(Shared::default());
            let worker = shared.clone();
            let backend = backend.clone();
            if let Err(error) = thread::Builder::new()
                .name(format!("ika-video-{index}"))
                .spawn(move || decode(worker, backend))
            {
                for started in &lanes {
                    let (lock, changed) = &**started;
                    lock.lock().expect("Ika video work").stopped = true;
                    changed.notify_all();
                }
                return Err(format!("start Ika video worker: {error}"));
            }
            lanes.push(shared);
        }
        Ok(Self {
            lanes: lanes.try_into().ok().expect("worker lane array"),
            router: Mutex::default(),
            next_lane: AtomicUsize::new(0),
        })
    }

    pub fn set_waker(&self, wake: Option<Wake>) {
        for lane in &self.lanes {
            lane.0.lock().expect("Ika video work").wake = wake.clone();
        }
    }

    pub fn pending(&self) -> bool {
        self.lanes.iter().any(|lane| {
            lane.0
                .lock()
                .expect("Ika video work")
                .cursors
                .values()
                .any(|slot| {
                    (slot.running && !slot.running_prefetch)
                        || slot.pending.as_ref().is_some_and(|req| !req.prefetch)
                })
        })
    }

    /// Bracket visible cursor requests with this method and `end_frame`.
    pub fn begin_frame(&self) {
        let epoch = {
            let mut router = self.router.lock().expect("Ika video router");
            router.pixels = 0;
            router.epoch = router
                .epoch
                .checked_add(1)
                .expect("Ika video epoch exhausted");
            router.epoch
        };
        for lane in &self.lanes {
            lane.0.lock().expect("Ika video work").epoch = epoch;
        }
    }

    pub fn end_frame(&self) {
        let mut expired_keys = Vec::new();
        for lane in &self.lanes {
            let (lock, changed) = &**lane;
            let mut work = lock.lock().expect("Ika video work");
            let epoch = work.epoch;
            if epoch == 0 {
                continue;
            }
            let before = expired_keys.len();
            let Work { cursors, order, .. } = &mut *work;
            cursors.retain(|key, cursor| {
                if cursor.seen != epoch {
                    cursor.generation.fetch_add(1, Ordering::Release);
                    expired_keys.push(key.clone());
                    false
                } else {
                    true
                }
            });
            if expired_keys.len() > before {
                order.retain(|key| cursors.contains_key(key));
                changed.notify_all();
            }
        }
        if !expired_keys.is_empty() {
            let mut router = self.router.lock().expect("Ika video router");
            for key in expired_keys {
                router.lanes.remove(&key);
            }
        }
    }

    fn lookup_or_reserve_lane(
        &self,
        source: &Source,
        cursor: &str,
    ) -> Result<(usize, Option<CursorKey>), String> {
        let lookup = CursorLookup(&source.key, cursor);
        let mut router = self.router.lock().expect("Ika video router");
        let epoch = router.epoch;
        if let Some(&(lane, seen)) = router.lanes.get(&lookup as &dyn CursorKeyRef) {
            if seen != epoch {
                super::reserve_frame(&mut router.pixels, source.metadata)?;
                if let Some(entry) = router.lanes.get_mut(&lookup as &dyn CursorKeyRef) {
                    entry.1 = epoch;
                }
            }
            return Ok((lane, None));
        }
        super::reserve_frame(&mut router.pixels, source.metadata)?;
        let lane = self.next_lane.fetch_add(1, Ordering::Relaxed) % WORKER_LANES;
        let key = CursorKey(source.key.clone(), Arc::from(cursor));
        router.lanes.insert(key.clone(), (lane, epoch));
        Ok((lane, Some(key)))
    }

    /// Preview returns the latest available sample, if any. Export waits for the
    /// specific target and reports errors instead of presenting a stale sample.
    pub fn sample(
        &self,
        source: &Source,
        cursor: &str,
        time: Time,
        mode: Mode,
    ) -> Result<Option<Sample>, String> {
        let (lane_index, new_key) = self.lookup_or_reserve_lane(source, cursor)?;
        let (lock, changed) = &*self.lanes[lane_index];
        let mut work = lock.lock().expect("Ika video work");
        let lookup = CursorLookup(&source.key, cursor);
        let target = Target { time, mode };
        let epoch = work.epoch;
        let w = &mut *work;
        let slot = if let Some(slot) = w.cursors.get_mut(&lookup as &dyn CursorKeyRef) {
            slot.seen = epoch;
            slot
        } else {
            let key = new_key.unwrap_or_else(|| CursorKey(source.key.clone(), Arc::from(cursor)));
            w.order.push_back(key.clone());
            let slot = w.cursors.entry(key).or_default();
            slot.seen = epoch;
            slot
        };
        if slot.requested != Some(target) {
            slot.range_ready = None;
            if mode == Mode::Playback
                && let Some((start, end, sample)) = slot.lookahead.take()
            {
                if start == time || (start <= time && end.is_some_and(|next| time < next)) {
                    slot.requested = Some(target);
                    slot.approximate = false;
                    slot.result = Some(Ok(sample.clone()));
                    // Prefetch the following frame in the background while this frame renders.
                    if let Some(next_time) = end
                        && !slot.running
                        && slot.pending.is_none()
                    {
                        let generation = slot.generation.load(Ordering::Acquire);
                        slot.pending = Some(Request {
                            source: source.clone(),
                            target: Target {
                                time: next_time,
                                mode: Mode::Playback,
                            },
                            control: DecodeControl::new(generation, slot.generation.clone()),
                            refine: false,
                            prefetch: true,
                        });
                        changed.notify_all();
                    }
                    return Ok(Some(sample));
                }
            } else {
                slot.lookahead = None;
            }
            if mode == Mode::Scrub
                && let Some(cached) = w.history.get(&source.key, time)
            {
                slot.generation.fetch_add(1, Ordering::AcqRel);
                slot.requested = Some(target);
                slot.pending = None;
                slot.approximate = false;
                slot.result = Some(Ok(cached.clone()));
                return Ok(Some(cached));
            }
            let same_scrub_refining = mode == Mode::Export
                && slot.requested
                    == Some(Target {
                        time,
                        mode: Mode::Scrub,
                    })
                && slot.pending.as_ref().is_some_and(|pending| pending.refine);
            if same_scrub_refining {
                slot.requested = Some(target);
                if let Some(pending) = &mut slot.pending {
                    pending.target = target;
                    pending.refine = true;
                }
            } else {
                let generation = if mode != Mode::Playback
                    || slot.requested.is_none_or(|previous| {
                        previous.mode != mode || !within_forward_window(previous.time, time)
                    }) {
                    slot.result = slot.result.take().filter(Result::is_ok);
                    slot.generation.fetch_add(1, Ordering::AcqRel) + 1
                } else {
                    slot.generation.load(Ordering::Acquire)
                };
                slot.requested = Some(target);
                slot.approximate = false;
                slot.pending = Some(Request {
                    source: source.clone(),
                    target,
                    control: DecodeControl::new(generation, slot.generation.clone()),
                    refine: mode == Mode::Export,
                    prefetch: false,
                });
                changed.notify_all();
            }
        }
        if mode != Mode::Export {
            return slot.result.clone().transpose();
        }
        loop {
            let slot = work
                .cursors
                .get(&lookup as &dyn CursorKeyRef)
                .filter(|slot| slot.requested == Some(target))
                .ok_or("video request was superseded")?;
            if !slot.running && slot.pending.is_none() && !slot.approximate {
                return slot.result.clone().transpose();
            }
            work = changed.wait(work).expect("Ika video completion");
        }
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        for lane in &self.lanes {
            let (lock, changed) = &**lane;
            let mut work = lock.lock().expect("Ika video work");
            work.stopped = true;
            for slot in work.cursors.values() {
                slot.generation.fetch_add(1, Ordering::Release);
            }
            changed.notify_all();
        }
    }
}

fn decode(shared: Arc<Shared>, backend: DecoderBackend) {
    let (lock, changed) = &*shared;
    let mut sessions: Vec<(CursorKey, Session)> = Vec::new();
    let dependencies = queue::Inputs::default();
    loop {
        let (key, request) = {
            let mut work = lock.lock().expect("Ika video work");
            loop {
                if work.stopped {
                    return;
                }
                // Keep warm sessions alive up to MAX_WARM_SESSIONS across brief cursor
                // absences so scrubbing back across a clip edge does not reopen the file.
                let index = work
                    .order
                    .iter()
                    .position(|key| {
                        work.cursors
                            .get(key)
                            .and_then(Cursor::runnable)
                            .is_some_and(|r| !r.prefetch)
                    })
                    .or_else(|| {
                        work.order.iter().position(|key| {
                            work.cursors.get(key).and_then(Cursor::runnable).is_some()
                        })
                    });
                if let Some(index) = index {
                    let key = work.order.remove(index).expect("queued video cursor");
                    work.order.push_back(key.clone());
                    let slot = work.cursors.get_mut(&key).expect("queued video cursor");
                    let request = slot.pending.take().expect("queued video sample");
                    slot.range_ready = None;
                    slot.running = true;
                    slot.running_prefetch = request.prefetch;
                    break (key, request);
                }
                work = changed.wait(work).expect("Ika video request");
            }
        };
        let mut decode = || sample(&mut sessions, key.clone(), &request, &backend);
        let ((result, approximate, next_time), range_ready) =
            if request.source.asset.asset().remote() {
                // A range can arrive before the decoder returns. Retain that wake
                // for this attempt only, even if its cursor is since superseded.
                let ready = Arc::new(AtomicBool::new(false));
                let wake: Wake = Arc::new({
                    let lane = Arc::downgrade(&shared);
                    let ready = ready.clone();
                    move || {
                        if let Some(lane) = lane.upgrade() {
                            let _work = lane.0.lock().expect("Ika video work");
                            ready.store(true, Ordering::Release);
                            lane.1.notify_all();
                        }
                    }
                });
                let (outcome, pending) = dependencies.with_wake(wake, decode);
                (outcome, pending.then_some(ready))
            } else {
                (decode(), None)
            };
        let wake = {
            let mut work = lock.lock().expect("Ika video work");
            if request.control.superseded() || range_ready.is_some() {
                if let Some(slot) = work.cursors.get_mut(&key) {
                    slot.running = false;
                    slot.running_prefetch = false;
                    if !request.control.superseded() && slot.pending.is_none() {
                        slot.pending = Some(request);
                        slot.range_ready = range_ready;
                    }
                }
                changed.notify_all();
                continue;
            }
            if !approximate
                && let Ok(sample) = &result
                && request.target.mode == Mode::Scrub
            {
                work.history.insert(
                    request.source.key.clone(),
                    request.target.time,
                    sample.position,
                    next_time,
                    sample.clone(),
                );
            }
            let Some(slot) = work.cursors.get_mut(&key) else {
                continue;
            };
            slot.running = false;
            slot.running_prefetch = false;
            if request.prefetch {
                let mut wake_for_hit = None;
                if let Ok(sample) = result {
                    let satisfied = slot.pending.as_ref().is_some_and(|pending| {
                        !pending.prefetch
                            && pending.target.mode == Mode::Playback
                            && (sample.position == pending.target.time
                                || (sample.position <= pending.target.time
                                    && next_time.is_some_and(|end| pending.target.time < end)))
                    });
                    if satisfied {
                        slot.pending = None;
                        slot.approximate = false;
                        slot.result = Some(Ok(sample));
                        wake_for_hit = work.wake.clone();
                    } else if slot.pending.is_none() {
                        slot.lookahead = Some((sample.position, next_time, sample));
                    }
                }
                changed.notify_all();
                drop(work);
                if let Some(wake) = wake_for_hit {
                    wake();
                }
                continue;
            }
            slot.approximate = approximate && result.is_ok();
            let playback_next =
                (!slot.approximate && request.target.mode == Mode::Playback && result.is_ok())
                    .then_some(next_time)
                    .flatten();
            slot.result = Some(result);
            if slot.approximate && slot.pending.is_none() {
                // Immediately refine the best-effort keyframe to the time-accurate frame
                // without re-seeking; superseded automatically if the scrub target moves.
                let refine_target = slot.requested.unwrap_or(request.target);
                slot.pending = Some(Request {
                    source: request.source,
                    target: refine_target,
                    control: request.control,
                    refine: true,
                    prefetch: false,
                });
            } else if let Some(next_time) = playback_next
                && slot.pending.is_none()
                && slot.lookahead.is_none()
            {
                // Overlap decoding the next sequential playback frame with GPU rendering.
                slot.pending = Some(Request {
                    source: request.source,
                    target: Target {
                        time: next_time,
                        mode: Mode::Playback,
                    },
                    control: request.control,
                    refine: false,
                    prefetch: true,
                });
            }
            changed.notify_all();
            work.wake.clone()
        };
        if let Some(wake) = wake {
            wake();
        }
    }
}

struct Session {
    decoder: VideoDecoderSession,
    cached: Option<Sample>,
    converter: Option<RgbFrameConverter>,
    software: bool,
}

impl Session {
    fn open(request: &Request, backend: DecoderBackend) -> Result<Self, String> {
        let software = matches!(backend, DecoderBackend::Software);
        Ok(Self {
            decoder: open(
                &request.source.asset,
                backend,
                Some(request.control.clone()),
            )?,
            cached: None,
            converter: None,
            software,
        })
    }
}

fn open(
    asset: &AssetSnapshot,
    backend: DecoderBackend,
    control: Option<DecodeControl>,
) -> Result<VideoDecoderSession, String> {
    VideoDecoderSession::open_with_pixel_limit(
        asset,
        0,
        |_| Ok(backend),
        control,
        Some(pixel_limit(asset)),
    )
}

fn pixel_limit(asset: &AssetSnapshot) -> i64 {
    if asset.path().extension().is_some_and(|extension| {
        extension.eq_ignore_ascii_case("braw")
            || (cfg!(any(target_os = "linux", target_os = "macos", windows))
                && extension.eq_ignore_ascii_case("r3d"))
    }) {
        return super::FRAME_PIXEL_BUDGET as i64;
    }
    MAX_PIXELS
}

fn sample(
    sessions: &mut Vec<(CursorKey, Session)>,
    key: CursorKey,
    request: &Request,
    backend: &DecoderBackend,
) -> (Result<Sample, String>, bool, Option<Time>) {
    let mut session = if let Some(pos) = sessions.iter().position(|(cached, _)| *cached == key) {
        sessions.remove(pos).1
    } else {
        if sessions.len() >= MAX_WARM_SESSIONS {
            sessions.pop();
        }
        match Session::open(request, backend.clone()).or_else(|error| {
            if matches!(backend, DecoderBackend::Software)
                || request.control.superseded()
                || queue::pending()
            {
                return Err(error);
            }
            Session::open(request, DecoderBackend::Software)
        }) {
            Ok(session) => session,
            Err(error) => return (Err(error), false, None),
        }
    };
    let (result, approximate) = match decode_sample(&mut session, request) {
        Err(_) if !session.software && !request.control.superseded() && !queue::pending() => {
            match Session::open(request, DecoderBackend::Software) {
                Ok(fallback) => {
                    session = fallback;
                    match decode_sample(&mut session, request) {
                        Ok((sample, approx)) => (Ok(sample), approx),
                        Err(e) => (Err(e), false),
                    }
                }
                Err(e) => (Err(e), false),
            }
        }
        Ok((sample, approx)) => (Ok(sample), approx),
        Err(e) => (Err(e), false),
    };
    let next_time = session.decoder.next_frame_time();
    if !queue::pending() && (result.is_ok() || request.control.superseded()) {
        sessions.insert(0, (key, session));
        let mut hw_count = 0usize;
        sessions.retain(|(_, s)| {
            if s.software {
                true
            } else {
                hw_count += 1;
                hw_count <= MAX_WARM_HW_SESSIONS
            }
        });
    }
    (result, approximate, next_time)
}

fn decode_sample(session: &mut Session, request: &Request) -> Result<(Sample, bool), String> {
    session.decoder.update_io_control(request.control.clone());
    let forward = session
        .cached
        .as_ref()
        .is_some_and(|cached| within_forward_window(cached.position, request.target.time));
    let mode = match request.target.mode {
        Mode::Export => {
            if forward {
                DecodeMode::ContinuousAccurate
            } else {
                DecodeMode::Accurate
            }
        }
        Mode::Playback => {
            if forward {
                DecodeMode::ContinuousProgress
            } else {
                DecodeMode::Accurate
            }
        }
        Mode::Scrub => {
            if request.refine {
                DecodeMode::Accurate
            } else if forward {
                DecodeMode::LocalScrub
            } else {
                DecodeMode::BestEffort
            }
        }
    };
    let cached: Option<DecodedVisual> = session
        .cached
        .as_ref()
        .map(|sample| (sample.position, sample.frame.clone()));
    let outcome = session.decoder.frame(
        request.target.time,
        cached,
        [Some(&request.control), None],
        mode,
    )?;
    let (frame, progress) = match outcome {
        DecodeOutcome::Frame(Some(frame)) => (frame, false),
        DecodeOutcome::Progress(frame) => (frame, true),
        _ => return Err("video decode was superseded or produced no frame".into()),
    };
    let approximate = progress || (mode == DecodeMode::BestEffort && frame.0 < request.target.time);
    if [frame.1.native().width(), frame.1.native().height()] != request.source.metadata.coded_size {
        return Err("video changed coded dimensions during playback".into());
    }
    #[cfg(target_os = "android")]
    if frame.1.native().format() == ffmpeg_next::format::Pixel::MEDIACODEC {
        frame.1.prepare_android(|| request.control.superseded())?;
    }
    if let Some(cached) = session
        .cached
        .as_ref()
        .filter(|cached| cached.frame.id() == frame.1.id())
    {
        return Ok((cached.clone(), approximate));
    }
    let native = frame.1.native();
    let software_frame = native
        .format()
        .descriptor()
        .is_some_and(|descriptor| unsafe {
            (*descriptor.as_ptr()).flags & ffmpeg_next::sys::AV_PIX_FMT_FLAG_HWACCEL as u64 == 0
        });
    let rgba = if session.software || software_frame {
        if session.converter.is_none() {
            session.converter = Some(RgbFrameConverter::new(ffmpeg_next::format::Pixel::RGBA)?);
        }
        let converter = session.converter.as_mut().expect("open video converter");
        Some(converter.rgba_arc(frame.1.native(), request.source.metadata.rotation)?)
    } else {
        use ffmpeg_next::format::Pixel;
        if matches!(
            native.format(),
            Pixel::VIDEOTOOLBOX
                | Pixel::CUDA
                | Pixel::QSV
                | Pixel::AMF_SURFACE
                | Pixel::D3D11
                | Pixel::VAAPI
        ) && let Some(frames) = hw_frames_context(native)
        {
            let format = frames.sw_format;
            if !matches!(Pixel::from(format), Pixel::NV12 | Pixel::P010LE)
                && !(cfg!(target_os = "linux")
                    && format == ffmpeg_next::sys::AVPixelFormat::AV_PIX_FMT_RGBA64LE)
            {
                return Err("unsupported hardware video surface format".into());
            }
        }
        None
    };
    let sample = Sample {
        position: frame.0,
        frame: frame.1,
        rgba,
    };
    session.cached = Some(sample.clone());
    Ok((sample, approximate))
}
