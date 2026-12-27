use crate::decode;
use ika::image::Raster;
use ika::media::{MAX_SOURCE_BYTES, animation::Animation};
use panko_core::Time;
use shrimply_dependency_queue::{self as queue, AsyncScheduler};
use shrimply_preview_provider_nori::accuracy::CompositeAccuracy;
use shrimply_profiling::ClipCacheState;
use shrimply_project_document::project::{
    Asset, AssetSnapshot, CanvasSize, ItemAddress, VideoItem, VideoItemContent,
};
use shrimply_resource_pipeline::process::ProcessTask;
use std::{
    collections::{HashMap, HashSet},
    sync::{
        Arc, Condvar, Mutex, MutexGuard, OnceLock,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread::{self, JoinHandle},
    time::Instant,
};

#[derive(Clone, PartialEq)]
struct Source {
    file: Asset,
    track: u32,
    kind: Kind,
    width: u32,
    height: u32,
    svg_color_overrides: Vec<shrimply_project_document::project::SvgColorOverride>,
    vectorize: Option<shrimply_visual_modifiers::vectorize::VectorizeModifier>,
    native_pixels: bool,
}

impl Source {
    fn matches(&self, other: &Self) -> bool {
        self == other && self.file.bound_reader_identity() == other.file.bound_reader_identity()
    }
    fn is_still(&self) -> bool {
        !matches!(self.kind, Kind::Video | Kind::Animation)
    }
    fn is_raw_video(&self) -> bool {
        self.kind == Kind::Video
            && self
                .file
                .path()
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("r3d") || e.eq_ignore_ascii_case("braw"))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Video,
    Animation,
    Image,
    Svg,
    Asciinema,
    Pdf(u32),
    LayeredImage,
}

#[derive(Clone, PartialEq)]
pub struct Request {
    id: Key,
    source: Source,
    time: Time,
    clip_span: (Time, Time),
    accuracy: CompositeAccuracy,
}

fn decode_equivalent(a: CompositeAccuracy, b: CompositeAccuracy) -> bool {
    a == b
        || (a.time_accurate()
            && b.time_accurate()
            && a.content_accurate() == b.content_accurate()
            && !a.continuous_playback()
            && !b.continuous_playback())
}

fn satisfies_accuracy(have: CompositeAccuracy, want: CompositeAccuracy, source: &Source) -> bool {
    decode_equivalent(have, want)
        || (!source.is_raw_video() && have.time_accurate() && want.time_accurate())
}

impl Request {
    // Distinct upstream stacks can consume the same decoded frame.
    pub fn shared_content_lane(&self, requests: &[Self]) -> Option<usize> {
        requests.iter().find_map(|r| {
            let Plane::Content(lane) = r.id.plane else {
                return None;
            };
            (r.id.address == self.id.address
                && self.matches_sample(r)
                && self.source.matches(&r.source))
            .then_some(lane)
        })
    }

    pub(super) fn can_warm(&self) -> bool {
        self.source.kind != Kind::Animation && !self.source.is_raw_video()
    }

    pub(super) fn item_id(&self) -> u128 {
        self.id.address.item_id().as_u128()
    }

    pub(super) fn address(&self) -> &ItemAddress {
        &self.id.address
    }

    pub(super) fn plane(&self) -> Plane {
        self.id.plane
    }

    fn matches_source(&self, other: &Self) -> bool {
        self.id == other.id && self.source.matches(&other.source)
    }
    fn matches_sample(&self, other: &Self) -> bool {
        self.source.is_still()
            || (self.time == other.time && decode_equivalent(self.accuracy, other.accuracy))
    }
    fn matches_decode(&self, other: &Self) -> bool {
        self.matches_source(other) && self.matches_sample(other)
    }
    fn satisfies_sample(&self, req: &Self) -> bool {
        self.source.is_still()
            || (self.time == req.time
                && satisfies_accuracy(self.accuracy, req.accuracy, &req.source))
    }
    fn satisfies_decode(&self, req: &Self) -> bool {
        self.matches_source(req) && self.satisfies_sample(req)
    }

    pub fn new(
        item: &VideoItem,
        address: ItemAddress,
        time: Time,
        clip_span: (Time, Time),
        accuracy: CompositeAccuracy,
        plane: Plane,
    ) -> Option<Self> {
        if matches!(plane, Plane::Content(_)) && item.inochi().is_some() {
            return None;
        }
        let kind = match item.content {
            VideoItemContent::Media => Kind::Video,
            VideoItemContent::Live(_) if item.has_recorded_live_media() => Kind::Video,
            VideoItemContent::Gif | VideoItemContent::AnimatedImage => Kind::Animation,
            VideoItemContent::Image => Kind::Image,
            VideoItemContent::Svg => Kind::Svg,
            VideoItemContent::Asciinema(_) => Kind::Asciinema,
            VideoItemContent::Pdf(ref pdf) => Kind::Pdf(pdf.page),
            VideoItemContent::LayeredImage(_) => Kind::LayeredImage,
            _ => return None,
        };
        Some(Self {
            id: Key { address, plane },
            source: Source {
                file: item.file.clone(),
                track: item.track_id,
                kind,
                width: item.source_width,
                height: item.source_height,
                svg_color_overrides: item.svg_color_overrides.clone(),
                vectorize: matches!(plane, Plane::Content(_))
                    .then(|| shrimply_visual_core::vectorize::Plan::modifier_for_item(item).cloned())
                    .flatten(),
                native_pixels: item.stabilize_video || item.modifiers.iter().any(|m| {
                    use shrimply_visual_modifiers::{ModifierEffect, RasterModifierEffect, crop::CropModifier};
                    m.enabled && matches!(&m.effect, ModifierEffect::Raster(e) if matches!(&**e,
                        RasterModifierEffect::Crop(CropModifier::Pixels(_)) | RasterModifierEffect::TextureBounds(_)))
                }),
            },
            time,
            clip_span,
            accuracy,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Plane {
    Content(usize),
    Alpha(usize),
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    address: ItemAddress,
    plane: Plane,
}

pub enum Input {
    Retry(Arc<OnceLock<()>>),
    Still(ProcessTask<Frame>),
}

impl Input {
    fn ready(&self) -> bool {
        match self {
            Self::Retry(signal) => signal.get().is_some(),
            Self::Still(task) => task.has_result(),
        }
    }
}

#[derive(Clone)]
pub enum Frame {
    Loading(Arc<Input>),
    Offline(String),
    Image(ImageFrame),
    Svg(SvgFrame),
    Asciinema(Arc<ika::asciinema::Recording>),
    LayeredImage(LayeredImageFrame),
}

impl Frame {
    fn is_decode_progress(&self) -> bool {
        matches!(
            self,
            Self::Image(ImageFrame {
                decode_progress: true,
                ..
            })
        )
    }
    fn static_raster(image: Raster, presentation_time: Option<Time>) -> Self {
        Self::Image(ImageFrame {
            image: decode::DecodedImage::Raster(image),
            presentation_time,
            display_scale: panko::Vec2::ONE,
            decode_progress: false,
        })
    }
    fn estimated_bytes(&self) -> usize {
        match self {
            Self::Image(ImageFrame {
                image: decode::DecodedImage::Raster(raster),
                ..
            }) => raster.byte_size(),
            Self::Image(frame) => {
                let [w, h] = frame.image.size();
                (w as usize).saturating_mul(h as usize).saturating_mul(4)
            }
            Self::LayeredImage(frame) => frame
                .archive_bytes
                .saturating_add(frame.document.layers.len().saturating_mul(64 * 1024)),
            Self::Svg(frame) => frame.prepared.retained_bytes(),
            Self::Asciinema(rec) => rec.retained_bytes(),
            Self::Offline(error) => error.len(),
            Self::Loading(_) => 0,
        }
    }
}

#[derive(Clone)]
pub struct LayeredImageFrame {
    archive_bytes: usize,
    pub document: Arc<shrimply_layered_image_loader::LayeredImage>,
    pub source_key: Arc<str>,
}

#[derive(Clone)]
pub struct ImageFrame {
    pub image: decode::DecodedImage,
    pub presentation_time: Option<Time>,
    pub display_scale: panko::Vec2,
    decode_progress: bool,
}

#[derive(Clone)]
pub struct SvgFrame {
    pub prepared: Arc<shrimply_visual_core::svg::PreparedSvg>,
    pub size: CanvasSize,
}

struct Batch {
    upcoming: Arc<[Request]>,
    decode: DecodeTarget,
    requests: Vec<Request>,
    playhead: Time,
    forward: bool,
    delivered_sync: bool,
}

#[derive(Clone, Copy)]
struct DecodeTarget {
    speculative: bool,
    expect_reply: bool,
    publish_partial: bool,
    epoch: u64,
    generation: u64,
    request_seq: u64,
    reduced_raw: bool,
}

impl DecodeTarget {
    // During startup a slow sibling (e.g. a remote mask) must not make every
    // other source appear unavailable. Warm playback still swaps whole batches.
    fn publish(self, shared: &Shared, req: &Request, frame: &Frame) {
        if !self.publish_partial {
            return;
        }
        let mut slots = shared.lock();
        if self.is_current(shared) && slots.request_seq == self.request_seq {
            slots
                .partial
                .insert(req.id.clone(), (req.clone(), frame.clone()));
        }
    }

    fn interrupted(self, shared: &Shared) -> impl Fn() -> bool + 'static {
        let epoch = shared.epoch.clone();
        let generation = shared.generation.clone();
        move || {
            epoch.load(Ordering::Relaxed) != self.epoch
                || generation.load(Ordering::Relaxed) != self.generation
        }
    }

    fn is_current(self, shared: &Shared) -> bool {
        shared.epoch.load(Ordering::Relaxed) == self.epoch
            && shared.generation.load(Ordering::Relaxed) == self.generation
    }
}

type Frames = HashMap<Key, (Request, Frame)>;
struct Completed {
    epoch: u64,
    generation: u64,
    request_seq: u64,
    frames: Result<Frames, String>,
}

struct PublishedVideoFrame {
    start: Time,
    end: Time,
    frame: Frame,
    content_accurate: bool,
}

struct PublishedVideo {
    source: Source,
    epoch: u64,
    owner: u64,
    frames: Vec<PublishedVideoFrame>,
}

#[derive(Default)]
struct Slots {
    uploads: Vec<(Key, Frame)>,
    upcoming: Arc<[Request]>,
    partial: Frames,
    request_seq: u64,
    pending: Option<Batch>,
    decoder_limit: Option<usize>,
    completed: Option<Completed>,
    stop: bool,
    working: bool,
    warm_ready: bool,
    source_waker: Option<shrimply_visual_core::generated::SourceWake>,
    observer: Option<crate::worker::PlaybackRenderObserver>,
}

fn still_cache_max_bytes() -> usize {
    ika_video_render::device::host_cache_budget().still_cache_bytes
}

const MAX_PERSISTENT_LANES: usize = 12;
const RETAIN_IDLE_VIDEO_LANES: usize = 4;
const STILL_CACHE_MAX_ENTRIES: usize = 1024;

#[derive(Clone, PartialEq)]
struct StillKey {
    source_key: String,
    kind: Kind,
    width: u32,
    height: u32,
    svg_color_overrides: Vec<shrimply_project_document::project::SvgColorOverride>,
    vectorize: Option<shrimply_visual_modifiers::vectorize::VectorizeModifier>,
}

impl StillKey {
    fn new(source: &Source, snapshot: &AssetSnapshot) -> Self {
        Self {
            source_key: snapshot_source_key(snapshot),
            kind: source.kind,
            width: source.width,
            height: source.height,
            svg_color_overrides: source.svg_color_overrides.clone(),
            vectorize: source.vectorize.clone(),
        }
    }
}

struct StillEntry {
    key: StillKey,
    frame: Frame,
    bytes: usize,
    stamp: u64,
}

#[derive(Default)]
struct StillCache {
    entries: Vec<StillEntry>,
    by_request: HashMap<Key, (Request, StillKey)>,
    protected: HashSet<Key>,
    playhead: Time,
    forward: bool,
    bytes: usize,
    clock: u64,
}

impl StillCache {
    fn clear(&mut self) -> Vec<StillEntry> {
        self.by_request.clear();
        self.protected.clear();
        self.bytes = 0;
        std::mem::take(&mut self.entries)
    }

    fn set_context(
        &mut self,
        playhead: Time,
        forward: bool,
        requests: &[Request],
        upcoming: &[Request],
        evicted: &mut Vec<StillEntry>,
    ) -> bool {
        self.playhead = playhead;
        self.forward = forward;
        self.protected.clear();
        self.protected.extend(requests.iter().map(|r| r.id.clone()));
        self.protected.extend(upcoming.iter().map(|r| r.id.clone()));
        self.trim_to_budget(evicted)
    }

    fn evict_one(
        &mut self,
        min_rank: Option<(bool, (u8, Time, u64))>,
        changed: &mut bool,
        evicted: &mut Vec<StillEntry>,
    ) -> bool {
        let Some((idx, victim_rank)) = self
            .entries
            .iter()
            .enumerate()
            .map(|(i, e)| (i, self.entry_rank(e)))
            .max_by_key(|(_, rank)| *rank)
        else {
            return false;
        };
        if let Some(min_rank) = min_rank
            && victim_rank <= min_rank
        {
            return false;
        }
        let removed = self.entries.swap_remove(idx);
        self.bytes = self.bytes.saturating_sub(removed.bytes);
        let before = self.by_request.len();
        self.by_request.retain(|_, (_, sk)| sk != &removed.key);
        *changed |= self.by_request.len() != before;
        evicted.push(removed);
        true
    }

    fn trim_to_budget(&mut self, evicted: &mut Vec<StillEntry>) -> bool {
        let max_bytes = still_cache_max_bytes();
        let mut changed = false;
        while (self.bytes > max_bytes || self.entries.len() > STILL_CACHE_MAX_ENTRIES)
            && self.evict_one(None, &mut changed, evicted)
        {}
        changed
    }

    fn entry_rank(&self, entry: &StillEntry) -> (bool, (u8, Time, u64)) {
        let mut best: Option<(bool, (u8, Time, u64))> = None;
        for (req_key, (req, sk)) in &self.by_request {
            if sk != &entry.key {
                continue;
            }
            let unprotected = !self.protected.contains(req_key);
            let rank = crate::eviction_rank(
                Some(req.clip_span),
                self.playhead,
                self.forward,
                entry.stamp,
            );
            let candidate = (unprotected, rank);
            if best.is_none_or(|cur| candidate < cur) {
                best = Some(candidate);
            }
        }
        best.unwrap_or((
            true,
            crate::eviction_rank(None, self.playhead, self.forward, entry.stamp),
        ))
    }

    fn get(&mut self, key: &StillKey) -> Option<Frame> {
        self.clock = self.clock.wrapping_add(1);
        let stamp = self.clock;
        let entry = self.entries.iter_mut().find(|e| &e.key == key)?;
        entry.stamp = stamp;
        Some(entry.frame.clone())
    }

    fn get_ready(&mut self, req: &Request) -> Option<Frame> {
        let still_key = {
            let (done, sk) = self.by_request.get_mut(&req.id)?;
            if !done.matches_source(req) {
                return None;
            }
            done.clip_span = req.clip_span;
            sk.clone()
        };
        self.get(&still_key)
    }

    fn insert(
        &mut self,
        key: StillKey,
        req: Option<&Request>,
        frame: Frame,
        speculative: bool,
        evicted: &mut Vec<StillEntry>,
    ) -> bool {
        if self.entries.iter().any(|e| e.key == key) {
            return req.is_some_and(|req| {
                self.by_request
                    .insert(req.id.clone(), (req.clone(), key))
                    .is_none()
            });
        }
        let max_bytes = still_cache_max_bytes();
        let bytes = frame.estimated_bytes().max(1);
        if bytes > max_bytes {
            return false;
        }
        // Use stamp=0 (age=u64::MAX) so speculative warming only evicts strictly
        // worse (protected, tier, distance) entries and never thrashes same-cut clips.
        let incoming_rank = (
            req.is_none_or(|r| !self.protected.contains(&r.id)),
            crate::eviction_rank(req.map(|r| r.clip_span), self.playhead, self.forward, 0),
        );
        if speculative
            && (self.bytes + bytes > max_bytes || self.entries.len() >= STILL_CACHE_MAX_ENTRIES)
        {
            let mut evictable_count = 0usize;
            let mut evictable_bytes = 0usize;
            for entry in &self.entries {
                if self.entry_rank(entry) > incoming_rank {
                    evictable_count += 1;
                    evictable_bytes = evictable_bytes.saturating_add(entry.bytes);
                }
            }
            if self.entries.len().saturating_sub(evictable_count) >= STILL_CACHE_MAX_ENTRIES
                || self
                    .bytes
                    .saturating_sub(evictable_bytes)
                    .saturating_add(bytes)
                    > max_bytes
            {
                return false;
            }
        }
        let mut changed = false;
        let min_rank = speculative.then_some(incoming_rank);
        while (self.bytes + bytes > max_bytes || self.entries.len() >= STILL_CACHE_MAX_ENTRIES)
            && !self.entries.is_empty()
        {
            if !self.evict_one(min_rank, &mut changed, evicted) {
                return changed;
            }
        }
        self.clock = self.clock.wrapping_add(1);
        self.bytes += bytes;
        if let Some(req) = req {
            changed |= self
                .by_request
                .insert(req.id.clone(), (req.clone(), key.clone()))
                .is_none();
        }
        self.entries.push(StillEntry {
            key,
            frame,
            bytes,
            stamp: self.clock,
        });
        changed
    }

    fn prune_requests(&mut self, project: &shrimply_project_document::project::Project) -> bool {
        let before = self.by_request.len();
        self.by_request.retain(|key, (req, _)| {
            let Some(span) = project.projected_item_times(&key.address) else {
                return false;
            };
            req.clip_span = span;
            true
        });
        self.by_request.len() != before
    }
}

#[derive(Default)]
struct ReadyVideos {
    map: HashMap<Key, PublishedVideo>,
    waiting: Vec<Key>,
}

#[derive(Default)]
struct CacheStateTracker {
    scene_states: Vec<(u128, ClipCacheState)>,
    gpu_cached_items: Vec<u128>,
    warming_videos: HashSet<Key>,
    last_emitted: Vec<(u128, ClipCacheState)>,
    scratch: Vec<(u128, ClipCacheState)>,
}

fn publish_clip_cache_states(shared: &Shared) {
    if !shared.has_observer.load(Ordering::Relaxed) {
        return;
    }
    let mut tracker = shared
        .cache_states
        .lock()
        .expect("preview clip cache states poisoned");
    let CacheStateTracker {
        scene_states,
        gpu_cached_items,
        warming_videos,
        last_emitted,
        scratch,
    } = &mut *tracker;
    scratch.clear();
    scratch.extend_from_slice(scene_states);
    scratch.extend(
        gpu_cached_items
            .iter()
            .map(|&id| (id, ClipCacheState::Cached)),
    );
    scratch.extend(
        warming_videos
            .iter()
            .map(|k| (k.address.item_id().as_u128(), ClipCacheState::Warming)),
    );
    let observer = {
        let slots = shared.lock();
        let Some(observer) = slots.observer.clone() else {
            return;
        };
        scratch.extend(
            slots
                .upcoming
                .iter()
                .map(|r| (r.item_id(), ClipCacheState::Warming)),
        );
        observer
    };
    {
        let videos = shared
            .ready_videos
            .lock()
            .expect("preview ready videos poisoned");
        scratch.extend(
            videos
                .map
                .keys()
                .map(|k| (k.address.item_id().as_u128(), ClipCacheState::Cached)),
        );
    }
    {
        let stills = shared.stills.lock().expect("preview still cache poisoned");
        scratch.extend(stills.by_request.iter().map(|(k, (req, _))| {
            // Image and LayeredImage still require GPU upload/flatten before they are
            // truly ready for zero-stall playback; report CPU-only readiness as Warming
            // so the timeline reflects real GPU cache residency and eviction.
            let state = match req.source.kind {
                Kind::Image if req.source.vectorize.is_none() => ClipCacheState::Warming,
                Kind::Pdf(_) | Kind::LayeredImage => ClipCacheState::Warming,
                _ => ClipCacheState::Cached,
            };
            (k.address.item_id().as_u128(), state)
        }));
    }
    shrimply_profiling::normalize_clip_cache(scratch);
    if *scratch == *last_emitted {
        return;
    }
    last_emitted.clear();
    last_emitted.extend_from_slice(scratch);
    let states = Arc::<[(u128, ClipCacheState)]>::from(last_emitted.as_slice());
    observer(crate::worker::PlaybackRenderEvent::ClipCacheUpdated { states });
}

struct WarmGuard {
    shared: Arc<Shared>,
    key: Key,
}

impl WarmGuard {
    fn acquire(shared: &Arc<Shared>, key: Key) -> Self {
        shared.warm_in_flight.fetch_add(1, Ordering::AcqRel);
        let inserted = shared
            .cache_states
            .lock()
            .expect("preview clip cache states poisoned")
            .warming_videos
            .insert(key.clone());
        if inserted {
            publish_clip_cache_states(shared);
        }
        Self {
            shared: shared.clone(),
            key,
        }
    }
}

impl Drop for WarmGuard {
    fn drop(&mut self) {
        let removed = self
            .shared
            .cache_states
            .lock()
            .expect("preview clip cache states poisoned")
            .warming_videos
            .remove(&self.key);
        let finished = self.shared.warm_in_flight.fetch_sub(1, Ordering::AcqRel) == 1;
        if removed {
            publish_clip_cache_states(&self.shared);
        }
        if finished {
            self.shared.lock().warm_ready = true;
            self.shared.wake.notify_one();
        }
    }
}

#[derive(Default)]
struct Shared {
    slots: Mutex<Slots>,
    stills: Mutex<StillCache>,
    ready_videos: Mutex<ReadyVideos>,
    cache_states: Mutex<CacheStateTracker>,
    has_observer: AtomicBool,
    warm_in_flight: AtomicUsize,
    wake: Condvar,
    epoch: Arc<AtomicU64>,
    generation: Arc<AtomicU64>,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Slots> {
        self.slots.lock().expect("preview media slots poisoned")
    }
}

/// One decoder worker, one replaceable request, and one replaceable completion.
pub struct Media {
    pub(super) reduced_raw: bool,
    shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
    frames: Frames,
    requested: Vec<Request>,
    playback_time: Option<Time>,
    revision: u64,
    request_seq: u64,
    error: Option<String>,
    decoder_limit: Option<usize>,
}

impl Default for Media {
    fn default() -> Self {
        let shared = Arc::new(Shared::default());
        let state = shared.clone();
        let worker = thread::Builder::new()
            .name("preview-media".into())
            .spawn(move || worker(state))
            .expect("start preview media worker");
        Self {
            reduced_raw: false,
            shared,
            worker: Some(worker),
            frames: HashMap::new(),
            requested: Vec::new(),
            playback_time: None,
            revision: 0,
            request_seq: 0,
            error: None,
            decoder_limit: None,
        }
    }
}

impl Media {
    pub(super) fn set_playback_observer(
        &self,
        observer: Option<crate::worker::PlaybackRenderObserver>,
    ) {
        let has_observer = observer.is_some();
        self.shared.lock().observer = observer;
        self.shared
            .has_observer
            .store(has_observer, Ordering::Release);
        self.shared
            .cache_states
            .lock()
            .expect("preview clip cache states poisoned")
            .last_emitted
            .clear();
        if has_observer {
            publish_clip_cache_states(&self.shared);
        }
    }

    pub(super) fn has_playback_observer(&self) -> bool {
        self.shared.has_observer.load(Ordering::Relaxed)
    }

    pub(super) fn requested(&self) -> &[Request] {
        &self.requested
    }

    pub(super) fn clear_scene_cache_states(&self) {
        let mut tracker = self
            .shared
            .cache_states
            .lock()
            .expect("preview clip cache states poisoned");
        tracker.scene_states.clear();
        tracker.gpu_cached_items.clear();
    }

    pub(super) fn update_scene_cache_states(&self, states: &[(u128, ClipCacheState)]) {
        {
            let mut tracker = self
                .shared
                .cache_states
                .lock()
                .expect("preview clip cache states poisoned");
            tracker.scene_states.clear();
            tracker.scene_states.extend_from_slice(states);
        }
        publish_clip_cache_states(&self.shared);
    }

    pub(super) fn prune_stills(&self, project: &shrimply_project_document::project::Project) {
        let changed = self
            .shared
            .stills
            .lock()
            .expect("preview still cache poisoned")
            .prune_requests(project);
        if changed {
            publish_clip_cache_states(&self.shared);
        }
    }

    pub(super) fn update_gpu_cache_states(&self, cached_items: &[u128]) {
        let changed = {
            let mut tracker = self
                .shared
                .cache_states
                .lock()
                .expect("preview clip cache states poisoned");
            if tracker.gpu_cached_items.as_slice() == cached_items {
                false
            } else {
                tracker.gpu_cached_items.clear();
                tracker.gpu_cached_items.extend_from_slice(cached_items);
                true
            }
        };
        if changed {
            publish_clip_cache_states(&self.shared);
        }
    }

    pub fn set_source_waker(&mut self, wake: Option<shrimply_visual_core::generated::SourceWake>) {
        self.shared.lock().source_waker = wake;
    }

    pub fn set_decoder_limit(&mut self, maximum: usize) {
        assert!(maximum > 0, "video decoder limit must be positive");
        if self.decoder_limit != Some(maximum) {
            if self.decoder_limit.replace(maximum).is_some() {
                self.invalidate();
            }
            self.shared.lock().decoder_limit = Some(maximum);
            self.shared.wake.notify_one();
        }
    }

    pub fn needs_update(&self) -> bool {
        let s = self.shared.lock();
        s.working || s.pending.is_some() || s.completed.is_some() || self.inputs_arrived()
    }

    fn inputs_arrived(&self) -> bool {
        self.frames
            .values()
            .any(|(_, frame)| matches!(frame, Frame::Loading(ready) if ready.ready()))
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn invalidate(&mut self) {
        self.shared.epoch.fetch_add(1, Ordering::Relaxed);
        let dropped_frames = std::mem::take(&mut self.frames);
        self.requested.clear();
        self.playback_time = None;
        self.error = None;
        self.revision += 1;
        self.request_seq = self.request_seq.wrapping_add(1);
        let dropped_stills = self
            .shared
            .stills
            .lock()
            .expect("preview still cache poisoned")
            .clear();
        clear_published_videos(&self.shared, true);
        let (dropped_uploads, dropped_completed, dropped_partial) = {
            let mut s = self.shared.lock();
            s.request_seq = self.request_seq;
            s.pending = None;
            s.upcoming = Arc::default();
            (
                std::mem::take(&mut s.uploads),
                s.completed.take(),
                std::mem::take(&mut s.partial),
            )
        };
        self.shared
            .cache_states
            .lock()
            .expect("preview clip cache states poisoned")
            .warming_videos
            .clear();
        self.shared.wake.notify_one();
        publish_clip_cache_states(&self.shared);
        ika_video_render::device::defer_slow_drop((
            dropped_frames,
            dropped_stills,
            dropped_uploads,
            dropped_completed,
            dropped_partial,
        ));
    }

    pub fn request(
        &mut self,
        requests: Vec<Request>,
        playhead: Time,
        forward_playback: bool,
        upcoming: Vec<Request>,
    ) -> Result<bool, String> {
        if self.worker.as_ref().is_some_and(JoinHandle::is_finished) {
            return Err("Preview media worker stopped unexpectedly".into());
        }
        let playback_time = forward_playback.then_some(playhead);
        let rewound = self
            .playback_time
            .zip(playback_time)
            .is_some_and(|(p, n)| n < p && p.saturating_sub(n) > Time::from_seconds(2));
        self.playback_time = playback_time;
        let sources_changed = requests.len() != self.requested.len()
            || requests
                .iter()
                .zip(&self.requested)
                .any(|(n, p)| !n.matches_source(p));
        let changed = rewound
            || sources_changed
            || requests
                .iter()
                .zip(&self.requested)
                .any(|(n, p)| !n.matches_sample(p));
        let continuous = requests.iter().all(|r| r.accuracy.continuous_playback());
        let was_continuous = self
            .requested
            .iter()
            .all(|r| r.accuracy.continuous_playback());
        let interactive_scrub = !requests.is_empty()
            && !self.requested.is_empty()
            && requests
                .iter()
                .all(|r| crate::is_interactive_scrub(r.accuracy))
            && self
                .requested
                .iter()
                .all(|r| crate::is_interactive_scrub(r.accuracy));
        let previous_revision = self.revision;
        let mut deferred_frames: Vec<Frame> = Vec::new();
        let mut deferred_stills: Vec<StillEntry> = Vec::new();
        let epoch = self.shared.epoch.load(Ordering::Relaxed);
        let mut slots = self.shared.lock();
        if rewound {
            deferred_frames.extend(self.frames.drain().map(|(_, (_, f))| f));
            self.revision += 1;
        }
        let generation = self.shared.generation.load(Ordering::Relaxed);
        if let Some(done) = slots.completed.take() {
            if !rewound
                && !sources_changed
                && done.epoch == epoch
                && done.generation == generation
                && done.request_seq == self.request_seq
            {
                match done.frames {
                    Ok(frames) => {
                        let mut updated = self.frames.len() != frames.len()
                            || self.frames.keys().any(|k| !frames.contains_key(k));
                        deferred_frames.extend(
                            self.frames
                                .extract_if(|k, _| !frames.contains_key(k))
                                .map(|(_, (_, f))| f),
                        );
                        for (id, (done_req, frame)) in frames {
                            let dominated =
                                self.frames.get(&id).is_some_and(|(cur_req, cur_frame)| {
                                    !matches!(cur_frame, Frame::Loading(_))
                                        && !cur_frame.is_decode_progress()
                                        && (cur_req.satisfies_decode(&done_req)
                                            || requests
                                                .iter()
                                                .any(|r| r.id == id && cur_req.satisfies_decode(r)))
                                });
                            if !dominated {
                                if let Some((_, old)) = self.frames.insert(id, (done_req, frame)) {
                                    deferred_frames.push(old);
                                }
                                updated = true;
                            } else {
                                deferred_frames.push(frame);
                            }
                        }
                        if updated {
                            self.revision += 1;
                        }
                        self.error = None;
                    }
                    Err(error) => self.error = Some(error),
                }
            } else if let Ok(frames) = done.frames {
                deferred_frames.extend(frames.into_values().map(|(_, f)| f));
            }
        }
        if !rewound && !sources_changed && !slots.partial.is_empty() {
            for (id, entry) in slots.partial.drain() {
                if let Some((_, old)) = self.frames.insert(id, entry) {
                    deferred_frames.push(old);
                }
            }
            self.revision += 1;
        }
        if changed {
            if sources_changed {
                self.request_seq = self.request_seq.wrapping_add(1);
                slots.request_seq = self.request_seq;
                deferred_frames.extend(slots.partial.drain().map(|(_, (_, f))| f));
            }
            let keep_in_flight = !rewound
                && (!sources_changed || self.error.is_none())
                && ((continuous && was_continuous) || (!sources_changed && interactive_scrub));
            if !keep_in_flight {
                deferred_frames.extend(slots.partial.drain().map(|(_, (_, f))| f));
                self.shared.generation.fetch_add(1, Ordering::Relaxed);
                self.error = None;
            }
            self.requested.clone_from(&requests);
        }
        let generation = self.shared.generation.load(Ordering::Relaxed);
        if sources_changed {
            deferred_frames.extend(
                self.frames
                    .extract_if(|_, (done, _)| !requests.iter().any(|r| r.matches_source(done)))
                    .map(|(_, (_, f))| f),
            );
        }
        let has_exact_frame = |frames: &Frames, req: &Request| {
            frames.get(&req.id).is_some_and(|(done, frame)| {
                !matches!(frame, Frame::Loading(_))
                    && !frame.is_decode_progress()
                    && done.satisfies_decode(req)
            })
        };
        // Zero-wait fast path: satisfy requests directly from prefetched video
        // rings and warmed stills without blocking on the media worker thread.
        let mut stills_trimmed = false;
        if self.error.is_none() {
            let needs_video = requests
                .iter()
                .any(|req| req.source.kind == Kind::Video && !has_exact_frame(&self.frames, req));
            if needs_video {
                let mut videos = self
                    .shared
                    .ready_videos
                    .lock()
                    .expect("preview ready videos poisoned");
                videos.waiting.clear();
                for req in requests.iter().filter(|r| r.source.kind == Kind::Video) {
                    if has_exact_frame(&self.frames, req) {
                        continue;
                    }
                    if let Some(published) = videos
                        .map
                        .get(&req.id)
                        .filter(|p| p.epoch == epoch && p.source.matches(&req.source))
                        && let Some(hit) = published.frames.iter().find(|f| {
                            f.start <= req.time
                                && req.time < f.end
                                && (f.content_accurate || !req.accuracy.content_accurate())
                        })
                    {
                        if let Some((_, old)) = self
                            .frames
                            .insert(req.id.clone(), (req.clone(), hit.frame.clone()))
                        {
                            deferred_frames.push(old);
                        }
                        self.revision += 1;
                        shrimply_profiling::increment("Video decode / Prefetched frames used");
                    } else if !videos.waiting.contains(&req.id) {
                        videos.waiting.push(req.id.clone());
                    }
                }
            }
            {
                let mut stills = self
                    .shared
                    .stills
                    .lock()
                    .expect("preview still cache poisoned");
                stills_trimmed = stills.set_context(
                    playhead,
                    forward_playback,
                    &requests,
                    &upcoming,
                    &mut deferred_stills,
                );
                for req in requests.iter().filter(|r| r.source.is_still()) {
                    if has_exact_frame(&self.frames, req) {
                        continue;
                    }
                    if let Some(frame) = stills.get_ready(req) {
                        if let Some((_, old)) =
                            self.frames.insert(req.id.clone(), (req.clone(), frame))
                        {
                            deferred_frames.push(old);
                        }
                        self.revision += 1;
                    }
                }
            }
        }
        // A slow decoder can remain one or more clock ticks behind. Present a
        // newly completed batch once, then drop ticks until the next one arrives.
        let advanced = self.revision != previous_revision;
        let exact_ready = requests
            .iter()
            .all(|req| has_exact_frame(&self.frames, req));
        let ready = exact_ready
            || requests.iter().all(|req| {
                self.frames.get(&req.id).is_some_and(|(done, frame)| {
                    if matches!(frame, Frame::Loading(_)) {
                        return false;
                    }
                    (req.accuracy.realtime_playback() && advanced)
                        || crate::is_interactive_scrub(req.accuracy)
                        || done.satisfies_decode(req)
                })
            });
        let retry_progress = !changed
            && continuous
            && self.error.is_none()
            && slots.pending.is_none()
            && !slots.working
            && self.frames.values().any(|(_, f)| f.is_decode_progress());
        let window_changed = *slots.upcoming != upcoming;
        if window_changed {
            deferred_frames.extend(
                slots
                    .uploads
                    .extract_if(.., |(key, _)| !upcoming.iter().any(|r| r.id == *key))
                    .map(|(_, f)| f),
            );
            slots.upcoming = upcoming.into();
        }
        let delivered_sync = exact_ready && self.error.is_none();
        if changed
            || window_changed
            || retry_progress
            || (!delivered_sync
                && !slots.working
                && slots.pending.is_none()
                && self.inputs_arrived())
        {
            if continuous && !requests.is_empty() && !delivered_sync {
                shrimply_profiling::increment("Video media / Playback batches requested");
                if slots.pending.is_some() {
                    shrimply_profiling::increment(
                        "Video media / Pending playback batches replaced",
                    );
                }
            }
            slots.pending = Some(Batch {
                upcoming: slots.upcoming.clone(),
                decode: DecodeTarget {
                    speculative: false,
                    expect_reply: !delivered_sync,
                    publish_partial: !delivered_sync
                        && requests.len() > 1
                        && requests.iter().any(|r| !self.frames.contains_key(&r.id)),
                    epoch,
                    generation,
                    request_seq: self.request_seq,
                    reduced_raw: self.reduced_raw,
                },
                requests,
                playhead,
                forward: forward_playback,
                delivered_sync,
            });
            self.shared.wake.notify_one();
        }
        drop(slots);
        if !deferred_frames.is_empty() || !deferred_stills.is_empty() {
            ika_video_render::device::defer_slow_drop((deferred_frames, deferred_stills));
        }
        if window_changed || stills_trimmed {
            publish_clip_cache_states(&self.shared);
        }
        if let Some(error) = &self.error {
            return Err(error.clone());
        }
        Ok(ready)
    }

    /// Consume at most one completed image per idle gap between preview frames.
    pub(super) fn next_upload(&self, raster_only: bool) -> Option<(ItemAddress, Frame)> {
        let mut slots = self.shared.lock();
        let index = slots.uploads.iter().position(|(id, f)| {
            (!raster_only
                || slots
                    .upcoming
                    .iter()
                    .any(|r| r.id == *id && r.source.kind != Kind::LayeredImage))
                && !matches!(f, Frame::Loading(input) if !input.ready())
        })?;
        let (id, frame) = slots.uploads.remove(index);
        let frame = match frame {
            Frame::Loading(input) => {
                let Input::Still(task) = input.as_ref() else {
                    return None;
                };
                task.result()?.ok()?
            }
            frame => frame,
        };
        Some((id.address, frame))
    }

    pub(super) fn upcoming(&self, id: u128) -> bool {
        self.shared
            .lock()
            .upcoming
            .iter()
            .any(|r| r.id.address.item_id().as_u128() == id)
    }

    /// Real-time playback may show progress or a previous batch while decoding.
    /// These pictures do not satisfy the current frame's deadline.
    pub(super) fn samples_current(&self) -> bool {
        self.requested.iter().all(|req| {
            self.frames.get(&req.id).is_some_and(|(done, frame)| {
                !matches!(frame, Frame::Loading(_) | Frame::Offline(_))
                    && !frame.is_decode_progress()
                    && done.satisfies_decode(req)
            })
        })
    }

    /// Called only when the requested samples aren't ready. A remote loading
    /// or offline screen can still be drawn. Otherwise skip layer preparation
    /// for a repeated stale playback batch and keep the previous picture.
    pub(super) fn awaiting_sample(&self, realtime: bool) -> bool {
        let mut screen = false;
        for req in &self.requested {
            match self.frames.get(&req.id) {
                None => return true,
                Some((_, Frame::Loading(input))) => {
                    if !req.source.file.remote() || input.ready() {
                        return true;
                    }
                    screen = true;
                }
                Some((_, Frame::Offline(_))) => screen = true,
                _ => {}
            }
        }
        realtime && !screen
    }

    pub fn screen(
        &self,
        address: &ItemAddress,
        lane: usize,
        strict: bool,
    ) -> Result<Option<crate::MediaScreen>, String> {
        let mut loading = false;
        for req in self.requested.iter().filter(|r| {
            &r.id.address == address
                && matches!(r.id.plane, Plane::Content(n) | Plane::Alpha(n) if n == lane)
        }) {
            match self.frames.get(&req.id) {
                Some((_, Frame::Offline(error))) => {
                    return if strict {
                        Err(error.clone())
                    } else {
                        Ok(Some(crate::MediaScreen::Offline))
                    };
                }
                Some((_, Frame::Loading(_))) => loading = true,
                _ => {}
            }
        }
        Ok(loading.then_some(crate::MediaScreen::Loading))
    }

    pub fn frame(&self, address: &ItemAddress, plane: Plane) -> Option<&Frame> {
        self.frames
            .iter()
            .find(|(k, _)| k.plane == plane && &k.address == address)
            .map(|(_, (_, frame))| frame)
    }
}

impl Drop for Media {
    fn drop(&mut self) {
        self.shared.epoch.fetch_add(1, Ordering::Relaxed);
        self.shared.lock().stop = true;
        self.shared.wake.notify_one();
        // Release decoder pools before process shutdown tears down the GPU driver.
        if let Some(worker) = self.worker.take() {
            worker.join().expect("preview media worker failed");
        }
    }
}

struct Cached {
    inputs: queue::Inputs,
    source: Source,
    snapshot: AssetSnapshot,
    decoder: Option<decode::Decoder>,
    animation: Option<Animation>,
    last_used: Instant,
    prepared: bool,
    frame: Option<(Time, CompositeAccuracy, Result<Frame, String>)>,
}

fn snapshot_source_key(snapshot: &AssetSnapshot) -> String {
    let key = snapshot.cache_key();
    match snapshot.bound_reader_identity() {
        Some(reader) => format!("{key}:{reader:x}"),
        None => key,
    }
}

impl Cached {
    fn matches(&self, source: &Source, snapshot: &AssetSnapshot) -> bool {
        self.snapshot == *snapshot && self.source.matches(source)
    }
    #[cfg(test)]
    fn source_key(&self) -> String {
        snapshot_source_key(&self.snapshot)
    }
}

fn worker(shared: Arc<Shared>) {
    let mut cache = HashMap::<Key, Cached>::new();
    let mut lanes = Vec::<DecodeLane>::new();
    let mut retiring_lanes = Vec::<JoinHandle<()>>::new();
    let mut lane_use_seq = 0u64;
    let mut next_lane_id = 1u64;
    let (mut epoch, mut decoder_limit) = (0, usize::MAX);
    #[derive(Clone)]
    struct UpcomingContext {
        active_keys: Vec<Key>,
        upcoming: Arc<[Request]>,
        decode: DecodeTarget,
        playhead: Time,
        forward: bool,
    }
    let mut last_upcoming: Option<UpcomingContext> = None;
    loop {
        let mut pinned_active: Vec<Key> = Vec::new();
        let mut batch = {
            let mut slots = shared.lock();
            while slots.pending.is_none()
                && !slots.warm_ready
                && slots.decoder_limit.is_none()
                && !slots.stop
                && shared.epoch.load(Ordering::Relaxed) == epoch
            {
                slots = shared
                    .wake
                    .wait(slots)
                    .expect("preview media slots poisoned");
            }
            if slots.stop {
                break;
            }
            let maximum = slots.decoder_limit.take();
            let wake_warm = std::mem::take(&mut slots.warm_ready);
            let current_epoch = shared.epoch.load(Ordering::Relaxed);
            let mut batch = slots
                .pending
                .take()
                .filter(|b| b.decode.epoch == current_epoch);
            if let Some(ref b) = batch {
                last_upcoming = (!b.upcoming.is_empty()).then(|| UpcomingContext {
                    active_keys: b.requests.iter().map(|r| r.id.clone()).collect(),
                    upcoming: b.upcoming.clone(),
                    decode: b.decode,
                    playhead: b.playhead,
                    forward: b.forward,
                });
            } else if wake_warm
                && current_epoch == epoch
                && shared.warm_in_flight.load(Ordering::Acquire) == 0
                && let Some(ctx) = last_upcoming.clone()
                && ctx.decode.epoch == current_epoch
                && ctx.decode.is_current(&shared)
            {
                pinned_active = ctx.active_keys;
                batch = Some(Batch {
                    requests: Vec::new(),
                    upcoming: ctx.upcoming,
                    decode: ctx.decode,
                    playhead: ctx.playhead,
                    forward: ctx.forward,
                    delivered_sync: true,
                });
            }
            slots.working = batch.is_some();
            drop(slots);
            if current_epoch != epoch || maximum.is_some() {
                for lane in lanes.drain(..) {
                    remove_published_video(&shared, &lane.source.id, lane.id);
                    retiring_lanes.push(lane.retire());
                }
                reap_retiring(&mut retiring_lanes, true);
                debug_assert_eq!(shared.warm_in_flight.load(Ordering::Acquire), 0);
            }
            if current_epoch != epoch {
                let old_cache = std::mem::take(&mut cache);
                if !old_cache.is_empty() {
                    ika_video_render::device::defer_slow_drop(old_cache);
                }
                clear_published_videos(&shared, true);
                last_upcoming = None;
                epoch = current_epoch;
            }
            if let Some(maximum) = maximum {
                decoder_limit = maximum;
                trim_decoders(&mut cache, &shared, decoder_limit);
            }
            let Some(batch) = batch else { continue };
            batch
        };
        let continuous = batch
            .requests
            .iter()
            .any(|r| r.accuracy.continuous_playback());
        // Keep decoders on their owning threads. Every ordinary video clip
        // runs on a persistent lane so foreground playback and cut warm-up
        // never block the coordinator or evict each other within the pool limit.
        let lane_limit = if cfg!(target_os = "android") {
            0
        } else {
            decoder_limit.min(MAX_PERSISTENT_LANES)
        };
        let _ = ika_video_render::device::poll_vram_pressure();
        let budget = decoder_limit;
        // Keep the active lanes first, followed by upcoming cuts, then idle
        // decoders in recency order. Never evict an active clip to stage a cut.
        let mut active = 0;
        if !pinned_active.is_empty() {
            for key in &pinned_active {
                if active == lane_limit {
                    break;
                }
                if let Some(rel) = lanes[active..]
                    .iter()
                    .position(|lane| lane.source.id == *key)
                {
                    lanes[active..=active + rel].rotate_right(1);
                    active += 1;
                }
            }
        }
        while active < lane_limit {
            let Some(index) = lanes[active..]
                .iter()
                .find_map(|lane| video_request(&batch.requests, lane_limit, Some(&lane.source.id)))
                .or_else(|| video_request(&batch.requests, lane_limit, None))
            else {
                break;
            };
            let req = batch.requests.remove(index);
            lane_use_seq = lane_use_seq.wrapping_add(1);
            let lane = assign_lane(
                &mut lanes,
                &mut retiring_lanes,
                LaneSlot {
                    slot: active,
                    limit: lane_limit,
                    budget,
                    use_seq: lane_use_seq,
                    playhead: batch.playhead,
                    forward: batch.forward,
                },
                &req,
                &shared,
                &mut cache,
                &mut next_lane_id,
            );
            lane.send(batch.decode, req, None);
            active += 1;
        }
        let mut reserved = active;
        let upcoming_limit = upcoming_video_limit();
        for next in batch
            .upcoming
            .iter()
            .filter(|r| r.source.kind == Kind::Video)
        {
            if reserved == lane_limit
                || reserved.saturating_sub(active) >= upcoming_limit
                || !batch.decode.is_current(&shared)
            {
                break;
            }
            if lanes[..reserved].iter().any(|l| l.source.id == next.id)
                || batch.requests.iter().any(|r| r.id == next.id)
            {
                continue;
            }
            let existing = lanes[reserved..]
                .iter()
                .position(|lane| lane.source.matches_source(next))
                .map(|i| i + reserved);
            lane_use_seq = lane_use_seq.wrapping_add(1);
            let lane = if let Some(index) = existing {
                lanes[reserved..=index].rotate_right(1);
                lanes[reserved].last_used_seq = lane_use_seq;
                &mut lanes[reserved]
            } else if shared.warm_in_flight.load(Ordering::Acquire) == 0 {
                assign_lane(
                    &mut lanes,
                    &mut retiring_lanes,
                    LaneSlot {
                        slot: reserved,
                        limit: lane_limit,
                        budget,
                        use_seq: lane_use_seq,
                        playhead: batch.playhead,
                        forward: batch.forward,
                    },
                    next,
                    &shared,
                    &mut cache,
                    &mut next_lane_id,
                )
            } else {
                continue;
            };
            if (lane.preparing != Some(batch.decode.generation)
                || !lane.source.matches_decode(next))
                && shared.warm_in_flight.load(Ordering::Acquire) == 0
            {
                let warm = DecodeTarget {
                    publish_partial: false,
                    expect_reply: false,
                    speculative: true,
                    ..batch.decode
                };
                lane.send(
                    warm,
                    next.clone(),
                    Some(WarmGuard::acquire(&shared, next.id.clone())),
                );
            }
            reserved += 1;
        }
        if active > 1 || (active > 0 && !batch.requests.is_empty()) {
            shrimply_profiling::increment("Video media / Concurrent decode batches");
        }
        let coord_budget = budget.saturating_sub(lanes.len()).max(1);
        if batch.delivered_sync {
            if batch.requests.iter().any(|r| r.source.kind == Kind::Video) {
                let _ = decode_batch(&batch, &mut cache, &shared, coord_budget);
                if continuous {
                    prefetch_playback(&mut cache, &shared, batch.decode, 0, None, || true);
                }
            } else {
                warm_upcoming_stills(&batch, &pinned_active, &mut cache, &shared, coord_budget);
            }
            evict_idle_lanes(
                &mut lanes,
                &mut retiring_lanes,
                reserved,
                lane_limit,
                batch.playhead,
                batch.forward,
                &shared,
            );
            let mut slots = shared.lock();
            slots.working = false;
            continue;
        }
        let mut result = decode_batch(&batch, &mut cache, &shared, coord_budget);
        for lane in &lanes[..active] {
            let other = lane.results.recv().expect("preview decoder stopped");
            result = result.and_then(|mut frames| {
                let (req, frame) = other?;
                frames.insert(req.id.clone(), (req, frame));
                Ok(frames)
            });
        }
        let mut slots = shared.lock();
        slots.working = false;
        let (wake, dropped_partial, dropped_completed) = if batch.decode.is_current(&shared) {
            if continuous && slots.completed.is_some() {
                shrimply_profiling::increment("Video media / Completed playback batches replaced");
            }
            let old_partial = std::mem::take(&mut slots.partial);
            let old_completed = slots.completed.replace(Completed {
                epoch,
                generation: batch.decode.generation,
                request_seq: batch.decode.request_seq,
                frames: result,
            });
            (slots.source_waker.clone(), old_partial, old_completed)
        } else {
            (None, HashMap::new(), None)
        };
        drop(slots);
        if !dropped_partial.is_empty() || dropped_completed.is_some() {
            ika_video_render::device::defer_slow_drop((dropped_partial, dropped_completed));
        }
        if let Some(wake) = wake {
            wake();
        }
        evict_idle_lanes(
            &mut lanes,
            &mut retiring_lanes,
            reserved,
            lane_limit,
            batch.playhead,
            batch.forward,
            &shared,
        );
        if continuous {
            prefetch_playback(&mut cache, &shared, batch.decode, 0, None, || true);
        }
    }
    for lane in lanes {
        retiring_lanes.push(lane.retire());
    }
    reap_retiring(&mut retiring_lanes, true);
    clear_published_videos(&shared, false);
}

fn eviction_victim_lane_index(
    lanes: &[DecodeLane],
    start: usize,
    playhead: Time,
    forward: bool,
) -> Option<usize> {
    lanes[start..]
        .iter()
        .enumerate()
        .max_by_key(|(_, lane)| {
            crate::eviction_rank(
                Some(lane.source.clip_span),
                playhead,
                forward,
                lane.last_used_seq,
            )
        })
        .map(|(i, _)| i + start)
}

const VRAM_CRITICAL_HEADROOM_BYTES: u64 = 1024 * 1024 * 1024;
const VRAM_EMERGENCY_JOIN_BYTES: u64 = 512 * 1024 * 1024;
const VRAM_TIGHT_HEADROOM_BYTES: u64 = 2048 * 1024 * 1024;
const VRAM_COMFORTABLE_HEADROOM_BYTES: u64 = 3072 * 1024 * 1024;

fn vram_headroom_tight() -> bool {
    ika_video_render::device::vram_pressure() >= ika_video_render::device::MemoryPressure::Moderate
        || ika_video_render::device::vram_headroom_bytes()
            .is_some_and(|headroom| headroom < VRAM_TIGHT_HEADROOM_BYTES)
}

fn vram_headroom_emergency() -> bool {
    ika_video_render::device::vram_pressure() == ika_video_render::device::MemoryPressure::Critical
        || ika_video_render::device::vram_headroom_bytes()
            .is_some_and(|headroom| headroom < VRAM_EMERGENCY_JOIN_BYTES)
}

fn idle_lane_limit() -> usize {
    if ika_video_render::device::vram_pressure()
        == ika_video_render::device::MemoryPressure::Critical
        || ika_video_render::device::vram_headroom_bytes()
            .is_some_and(|h| h < VRAM_CRITICAL_HEADROOM_BYTES)
    {
        return 0;
    }
    if vram_headroom_tight() {
        return 1;
    }
    match ika_video_render::device::vram_headroom_bytes() {
        Some(h) if h < VRAM_COMFORTABLE_HEADROOM_BYTES => 2,
        _ => RETAIN_IDLE_VIDEO_LANES,
    }
}

fn upcoming_video_limit() -> usize {
    if vram_headroom_tight() {
        return 1;
    }
    match ika_video_render::device::vram_headroom_bytes() {
        Some(h) if h < VRAM_COMFORTABLE_HEADROOM_BYTES => 2,
        _ => 3,
    }
}

fn is_oom_error(error: &str) -> bool {
    let lower = error.to_ascii_lowercase();
    lower.contains("out of memory") || lower.contains("cannot allocate memory")
}

fn evict_idle_lanes(
    lanes: &mut Vec<DecodeLane>,
    retiring: &mut Vec<JoinHandle<()>>,
    reserved: usize,
    lane_limit: usize,
    playhead: Time,
    forward: bool,
    shared: &Shared,
) {
    let idle_limit = idle_lane_limit().min(lane_limit.saturating_sub(reserved));
    let max_lanes = reserved + idle_limit;
    while lanes.len() > max_lanes {
        let Some(victim) = eviction_victim_lane_index(lanes, reserved, playhead, forward) else {
            break;
        };
        let evicted = lanes.remove(victim);
        let owner = evicted.id;
        let key = evicted.source.id.clone();
        retiring.push(evicted.retire());
        remove_published_video(shared, &key, owner);
    }
    reap_retiring(retiring, false);
}

fn reap_retiring(retiring: &mut Vec<JoinHandle<()>>, join_all: bool) {
    let mut i = 0;
    while i < retiring.len() {
        if join_all || retiring[i].is_finished() {
            let _ = retiring.swap_remove(i).join();
        } else {
            i += 1;
        }
    }
}

fn remove_published_video(shared: &Shared, key: &Key, owner: u64) {
    let removed = {
        let mut videos = shared
            .ready_videos
            .lock()
            .expect("preview ready videos poisoned");
        if videos.map.get(key).is_some_and(|p| p.owner == owner) {
            videos.map.remove(key)
        } else {
            None
        }
    };
    if let Some(removed) = removed {
        ika_video_render::device::defer_slow_drop(removed);
        publish_clip_cache_states(shared);
    }
}

fn clear_published_videos(shared: &Shared, defer: bool) {
    let removed = {
        let mut videos = shared
            .ready_videos
            .lock()
            .expect("preview ready videos poisoned");
        videos.waiting.clear();
        std::mem::take(&mut videos.map)
    };
    if !removed.is_empty() {
        if defer {
            ika_video_render::device::defer_slow_drop(removed);
        } else {
            drop(removed);
        }
        publish_clip_cache_states(shared);
    }
}

#[derive(Clone, Copy)]
struct VideoOwner<'a> {
    id: u64,
    retired: Option<&'a AtomicBool>,
}

fn publish_video_frames(
    shared: &Shared,
    key: &Key,
    source: &Source,
    epoch: u64,
    owner: VideoOwner<'_>,
    display_scale: panko::Vec2,
    decoder: &decode::Decoder,
) {
    if owner
        .retired
        .is_some_and(|flag| flag.load(Ordering::Acquire))
    {
        return;
    }
    let frames: Vec<PublishedVideoFrame> = decoder
        .cached_frames()
        .map(
            |(start, end, image, content_accurate)| PublishedVideoFrame {
                start,
                end,
                frame: Frame::Image(ImageFrame {
                    image: image.clone(),
                    presentation_time: Some(start),
                    display_scale,
                    decode_progress: false,
                }),
                content_accurate,
            },
        )
        .collect();
    if frames.is_empty() {
        return;
    }
    let mut videos = shared
        .ready_videos
        .lock()
        .expect("preview ready videos poisoned");
    if owner
        .retired
        .is_some_and(|flag| flag.load(Ordering::Acquire))
    {
        drop(videos);
        ika_video_render::device::defer_slow_drop(frames);
        return;
    }
    let replaced = videos.map.insert(
        key.clone(),
        PublishedVideo {
            source: source.clone(),
            epoch,
            owner: owner.id,
            frames,
        },
    );
    let inserted = replaced.is_none();
    let should_wake = if let Some(pos) = videos.waiting.iter().position(|k| k == key) {
        videos.waiting.swap_remove(pos);
        true
    } else {
        false
    };
    drop(videos);
    if let Some(replaced) = replaced {
        ika_video_render::device::defer_slow_drop(replaced);
    }
    if should_wake {
        let wake = shared.lock().source_waker.clone();
        if let Some(wake) = wake {
            wake();
        }
    }
    if inserted {
        publish_clip_cache_states(shared);
    }
}

fn prefetch_playback(
    cache: &mut HashMap<Key, Cached>,
    shared: &Shared,
    decode: DecodeTarget,
    owner: u64,
    retired: Option<&AtomicBool>,
    idle: impl Fn() -> bool,
) {
    for (key, entry) in cache.iter_mut() {
        let Some(decoder) = &mut entry.decoder else {
            continue;
        };
        let Some((_, accuracy, Ok(Frame::Image(frame)))) = &entry.frame else {
            continue;
        };
        if frame.decode_progress || !accuracy.continuous_playback() {
            continue;
        }
        let allow_frames = !entry.source.is_raw_video() && !cfg!(target_os = "android");
        let display_scale = frame.display_scale;
        let source = &entry.source;
        let mut advance = || {
            decoder.prefetch(
                &shared.generation,
                decode.generation,
                decode.speculative,
                allow_frames,
                || idle() && decode.is_current(shared),
                |dec| {
                    publish_video_frames(
                        shared,
                        key,
                        source,
                        decode.epoch,
                        VideoOwner { id: owner, retired },
                        display_scale,
                        dec,
                    );
                },
            )
        };
        let result = if entry.source.file.remote() {
            entry.inputs.with_wait(decode.interrupted(shared), advance)
        } else {
            advance()
        };
        if let Err(error) = result {
            if is_oom_error(&error) {
                ika_video_render::device::report_vram_pressure_critical();
            }
            tracing::debug!(%error, "Reopen decoder after read-ahead failed");
            if let Some(decoder) = entry.decoder.take() {
                ika_video_render::device::defer_slow_drop(decoder);
            }
            remove_published_video(shared, key, owner);
        }
    }
}

fn video_request(requests: &[Request], limit: usize, previous: Option<&Key>) -> Option<usize> {
    if limit == 0 {
        return None;
    }
    let mut videos = requests
        .iter()
        .enumerate()
        .filter(|(_, r)| r.source.kind == Kind::Video && !r.source.is_raw_video());
    match previous {
        Some(id) => videos.find(|(_, r)| &r.id == id),
        None => videos.next(),
    }
    .map(|(index, _)| index)
}

#[derive(Clone, Copy)]
struct LaneSlot {
    slot: usize,
    limit: usize,
    budget: usize,
    use_seq: u64,
    playhead: Time,
    forward: bool,
}

fn assign_lane<'a>(
    lanes: &'a mut Vec<DecodeLane>,
    retiring: &mut Vec<JoinHandle<()>>,
    target: LaneSlot,
    req: &Request,
    shared: &Arc<Shared>,
    cache: &mut HashMap<Key, Cached>,
    next_lane_id: &mut u64,
) -> &'a mut DecodeLane {
    let index = lanes[target.slot..]
        .iter()
        .position(|lane| lane.source.matches_source(req))
        .map(|i| i + target.slot)
        .unwrap_or_else(|| {
            if let Some(old) = cache.remove(&req.id) {
                ika_video_render::device::defer_slow_drop(old);
                remove_published_video(shared, &req.id, 0);
            }
            let _ = ika_video_render::device::poll_vram_pressure();
            reap_retiring(retiring, false);
            let max_live = target
                .limit
                .min(target.slot.saturating_add(1 + idle_lane_limit()));
            let can_spawn =
                lanes.len() < max_live && lanes.len().saturating_add(retiring.len()) < target.limit;
            if can_spawn || lanes.len() <= target.slot {
                // Only block on dying NVDEC threads under genuinely critical VRAM headroom.
                if !retiring.is_empty() && vram_headroom_emergency() {
                    reap_retiring(retiring, true);
                }
                let id = *next_lane_id;
                *next_lane_id = next_lane_id.wrapping_add(1).max(1);
                trim_decoders(
                    cache,
                    shared,
                    target
                        .budget
                        .saturating_sub(lanes.len() + retiring.len() + 1),
                );
                lanes.push(DecodeLane::new(shared.clone(), req, id, target.use_seq));
                lanes.len() - 1
            } else {
                let victim =
                    eviction_victim_lane_index(lanes, target.slot, target.playhead, target.forward)
                        .unwrap_or(lanes.len() - 1);
                remove_published_video(shared, &lanes[victim].source.id, lanes[victim].id);
                victim
            }
        });
    lanes[target.slot..=index].rotate_right(1);
    lanes[target.slot].last_used_seq = target.use_seq;
    &mut lanes[target.slot]
}

type LaneResult = Result<(Request, Frame), String>;

type LaneJob = (DecodeTarget, Request, bool, Option<WarmGuard>);

struct DecodeLane {
    id: u64,
    source: Request,
    preparing: Option<u64>,
    last_used_seq: u64,
    urgent: Arc<AtomicUsize>,
    retired: Arc<AtomicBool>,
    jobs: Sender<LaneJob>,
    worker: JoinHandle<()>,
    results: Receiver<LaneResult>,
}

impl DecodeLane {
    fn new(shared: Arc<Shared>, source: &Request, id: u64, last_used_seq: u64) -> Self {
        let (jobs, receive) = mpsc::channel::<LaneJob>();
        let (send, results) = mpsc::channel();
        let urgent = Arc::new(AtomicUsize::new(0));
        let urgent_waiting = urgent.clone();
        let retired = Arc::new(AtomicBool::new(false));
        let retired_flag = retired.clone();
        let worker = thread::Builder::new()
            .name("preview-media-second".into())
            .spawn(move || {
                let mut cache = HashMap::new();
                let idle = || {
                    urgent_waiting.load(Ordering::Acquire) == 0
                        && !retired_flag.load(Ordering::Acquire)
                };
                while let Ok((mut decode, mut req, preempt, mut _warm_guard)) = receive.recv() {
                    if preempt {
                        urgent_waiting.fetch_sub(1, Ordering::AcqRel);
                    }
                    // Coalesce fire-and-forget advance/speculative notifications to the latest job.
                    while !decode.expect_reply {
                        match receive.try_recv() {
                            Ok((next_decode, next_req, next_preempt, next_guard)) => {
                                if next_preempt {
                                    urgent_waiting.fetch_sub(1, Ordering::AcqRel);
                                }
                                decode = next_decode;
                                req = next_req;
                                _warm_guard = next_guard;
                            }
                            Err(_) => break,
                        }
                    }
                    if retired_flag.load(Ordering::Acquire) {
                        break;
                    }
                    if !decode.expect_reply && !decode.is_current(&shared) {
                        continue;
                    }
                    reuse_split_decoder(&mut cache, &shared, id, &req, |_| false);
                    evict_cache(&mut cache, &shared, id, |k, _| *k == req.id);
                    let frame = decode_request(
                        &req,
                        &mut cache,
                        &shared,
                        decode,
                        1,
                        id,
                        Some(&retired_flag),
                    );
                    if retired_flag.load(Ordering::Acquire) {
                        break;
                    }
                    if decode.speculative {
                        let ok = matches!(&frame, Ok(Frame::Image(image)) if !image.decode_progress)
                            && decode.is_current(&shared);
                        if ok {
                            shrimply_profiling::increment("Video media / Clip warm-ups completed");
                            let observer = shared.lock().observer.clone();
                            if let Some(observer) = observer {
                                observer(crate::worker::PlaybackRenderEvent::MediaPrepared {
                                    item_id: req.id.address.item_id().as_u128(),
                                });
                            }
                            prefetch_playback(
                                &mut cache,
                                &shared,
                                decode,
                                id,
                                Some(&retired_flag),
                                idle,
                            );
                        } else if decode.is_current(&shared) {
                            for k in cache.keys() {
                                remove_published_video(&shared, k, id);
                            }
                            let old_cache = std::mem::take(&mut cache);
                            if !old_cache.is_empty() {
                                ika_video_render::device::defer_slow_drop(old_cache);
                            }
                        }
                        continue;
                    }
                    if decode.expect_reply {
                        let result = frame.map(|f| (req, f));
                        if send.send(result).is_err() {
                            break;
                        }
                    }
                    prefetch_playback(&mut cache, &shared, decode, id, Some(&retired_flag), idle);
                }
                for k in cache.keys() {
                    remove_published_video(&shared, k, id);
                }
            })
            .expect("start second preview decoder");
        Self {
            id,
            source: source.clone(),
            preparing: None,
            last_used_seq,
            urgent,
            retired,
            jobs,
            worker,
            results,
        }
    }

    fn send(&mut self, target: DecodeTarget, req: Request, warm_guard: Option<WarmGuard>) {
        let preempt = target.expect_reply || !self.source.matches_source(&req);
        self.source = req.clone();
        self.preparing = target.speculative.then_some(target.generation);
        if preempt {
            self.urgent.fetch_add(1, Ordering::Release);
        }
        self.jobs
            .send((target, req, preempt, warm_guard))
            .expect("preview decoder stopped");
    }

    fn retire(self) -> JoinHandle<()> {
        self.retired.store(true, Ordering::Release);
        self.urgent.fetch_add(1, Ordering::Release);
        drop(self.jobs);
        self.worker
    }
}

fn evict_cache(
    cache: &mut HashMap<Key, Cached>,
    shared: &Shared,
    owner: u64,
    mut keep: impl FnMut(&Key, &Cached) -> bool,
) {
    let evicted: Vec<(Key, Cached)> = cache.extract_if(|k, v| !keep(k, v)).collect();
    if !evicted.is_empty() {
        for (k, _) in &evicted {
            remove_published_video(shared, k, owner);
        }
        ika_video_render::device::defer_slow_drop(evicted);
    }
}

fn prepare_still(
    source: &Source,
    snapshot: &AssetSnapshot,
    shared: &Shared,
    speculative: bool,
) -> Result<Frame, String> {
    let key = StillKey::new(source, snapshot);
    if let Some(frame) = shared
        .stills
        .lock()
        .expect("preview still cache poisoned")
        .get(&key)
    {
        return Ok(frame);
    }
    let limit = if source.kind == Kind::Image {
        MAX_SOURCE_BYTES
    } else {
        usize::MAX
    };
    let snapshot = snapshot.clone();
    let task = if source.kind == Kind::LayeredImage && !source.file.remote() {
        // Keep the seekable archive open. Only remote sources need a full download.
        queue::enqueue_cpu("Prepare layered image", move |_| {
            let _decode = shrimply_profiling::measure("Video media / Open layered image");
            // PSD retains its compressed channel data. KRA keeps a seekable ZIP reader.
            let retained = if snapshot
                .path()
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("psd"))
            {
                snapshot.len() as usize
            } else {
                0
            };
            layered_frame(&snapshot, &key.source_key, retained)
        })
    } else {
        if !speculative && source.file.has_bound_reader() && !source.file.remote() {
            return decode_still(source, &key, snapshot.read_bounded(limit)?);
        }
        let source = source.clone();
        let mut graph = AsyncScheduler::default();
        let bytes = graph.schedule("Read media", [], async move {
            let _read = shrimply_profiling::measure("Video media / Read image");
            snapshot.read_bounded_async(limit).await
        });
        let frame = graph.then_cpu("Prepare image", bytes, move |bytes| {
            let _decode = shrimply_profiling::measure("Video media / Decode image");
            decode_still(&source, &key, bytes)
        });
        graph.submit(frame)
    };
    let wake = shared.lock().source_waker.clone();
    match task.poll_with_wake(wake.as_ref()) {
        std::task::Poll::Ready(frame) => frame,
        std::task::Poll::Pending => Ok(Frame::Loading(Arc::new(Input::Still(task)))),
    }
}

fn layered_frame(
    snapshot: &AssetSnapshot,
    key: &str,
    archive_bytes: usize,
) -> Result<Frame, String> {
    Ok(Frame::LayeredImage(LayeredImageFrame {
        document: Arc::new(shrimply_layered_image_loader::load(snapshot)?),
        source_key: key.into(),
        archive_bytes,
    }))
}

fn decode_still(source: &Source, key: &StillKey, bytes: Vec<u8>) -> Result<Frame, String> {
    let frame = match source.kind {
        Kind::Image => {
            let prepared = ika::media::prepare(&bytes)?;
            let image = prepared
                .raster()
                .ok_or("image source is SVG; use the SVG media path")?
                .clone();
            if let Some(modifier) = &source.vectorize {
                let [w, h] = image.size();
                let plan =
                    shrimply_visual_core::vectorize::Plan::new(modifier.clone(), &key.source_key)?;
                let out = plan.vectorize_rgba(image.rgba8()?.to_vec(), w, h)?;
                Frame::Svg(SvgFrame {
                    prepared: Arc::new(shrimply_visual_core::svg::PreparedSvg::new(out.svg)?),
                    size: CanvasSize {
                        width: out.width,
                        height: out.height,
                    },
                })
            } else {
                // Materialize lazy color conversion and opacity on the decode worker.
                image.rgba8()?;
                image.is_opaque();
                Frame::static_raster(image, None)
            }
        }
        Kind::Pdf(page) => {
            let r = shrimply_pdf::render_page(bytes, page)?;
            Frame::static_raster(
                Raster::from_rgba8([r.size.width, r.size.height], r.rgba)?,
                None,
            )
        }
        Kind::Asciinema => Frame::Asciinema(Arc::new(ika::asciinema::Recording::parse(&bytes)?)),
        Kind::Svg => {
            let svg = shrimply_project_document::svg_color::apply_overrides(
                std::str::from_utf8(&bytes).map_err(|e| e.to_string())?,
                &source.svg_color_overrides,
            );
            Frame::Svg(SvgFrame {
                prepared: Arc::new(shrimply_visual_core::svg::PreparedSvg::new(svg)?),
                size: CanvasSize {
                    width: source.width.max(1),
                    height: source.height.max(1),
                },
            })
        }
        Kind::LayeredImage => {
            let len = bytes.len();
            return layered_frame(
                &Asset::from_bytes(source.file.path(), bytes).snapshot()?,
                &key.source_key,
                len,
            );
        }
        Kind::Video | Kind::Animation => unreachable!("temporal media decoded via stateful cache"),
    };
    Ok(frame)
}

fn format_render_error(source: &Source, error: String) -> String {
    format!("Could not render {}: {error}", source.file.path().display())
}

// Splitting a clip changes its item key. Keep the decoder and lookahead
// when the next clip continues the same stream, even if playback skipped a frame.
fn reuse_split_decoder(
    cache: &mut HashMap<Key, Cached>,
    shared: &Shared,
    owner: u64,
    req: &Request,
    active: impl Fn(&Key) -> bool,
) {
    if req.source.kind != Kind::Video
        || cache
            .get(&req.id)
            .is_some_and(|entry| entry.frame.is_some())
        || req.source.is_raw_video()
    {
        return;
    }
    let previous = cache.iter().find_map(|(key, entry)| {
        let (time, _, Ok(Frame::Image(_))) = entry.frame.as_ref()? else {
            return None;
        };
        (entry.decoder.is_some()
            && !active(key)
            && key.plane == req.id.plane
            && *time <= req.time
            && req.time.saturating_sub(*time)
                <= Time::from_seconds(shrimply_video_decoder::LOCAL_FORWARD_DECODE_SECONDS)
            && entry.source.matches(&req.source))
        .then(|| key.clone())
    });
    if let Some(key) = previous {
        remove_published_video(shared, &key, owner);
        let entry = cache.remove(&key).expect("matching decoder");
        cache.insert(req.id.clone(), entry);
        shrimply_profiling::increment("Video media / Reused split decoder");
    }
}

fn decode_batch(
    batch: &Batch,
    cache: &mut HashMap<Key, Cached>,
    shared: &Shared,
    decoder_limit: usize,
) -> Result<Frames, String> {
    let active: HashSet<_> = batch.requests.iter().map(|r| &r.id).collect();
    for req in &batch.requests {
        reuse_split_decoder(cache, shared, 0, req, |id| active.contains(id));
    }
    let warm_raw = cache
        .iter()
        .filter(|(id, e)| !active.contains(*id) && e.decoder.is_some() && e.source.is_raw_video())
        .max_by_key(|(_, e)| e.last_used)
        .map(|(id, _)| id.clone());
    evict_cache(cache, shared, 0, |id, entry| {
        active.contains(id)
            || entry.source.is_still()
            || (entry.decoder.is_some()
                && (!entry.source.is_raw_video() || Some(id) == warm_raw.as_ref()))
    });
    trim_decoders(cache, shared, decoder_limit);

    let result = batch
        .requests
        .iter()
        .map(|req| {
            let frame = decode_request(req, cache, shared, batch.decode, decoder_limit, 0, None)?;
            Ok((req.id.clone(), (req.clone(), frame)))
        })
        .collect();
    warm_upcoming_stills(batch, &[], cache, shared, decoder_limit);
    result
}

fn warm_upcoming_stills(
    batch: &Batch,
    pinned_active: &[Key],
    cache: &mut HashMap<Key, Cached>,
    shared: &Shared,
    decoder_limit: usize,
) {
    if ika_video_render::device::host_ram_pressure()
        == ika_video_render::device::MemoryPressure::Critical
    {
        return;
    }
    // Still preparation already runs on the async queue. Keep its task until
    // the first real request so the cut can consume the completed result.
    for req in batch.upcoming.iter().filter(|req| req.source.is_still()) {
        if !batch.decode.is_current(shared) {
            break;
        }
        if let Some(entry) = cache.get(&req.id) {
            // If an earlier async still task just finished, publish it now so
            // the upcoming cut hits ready_stills with zero wait.
            let task_ready = matches!(
                entry.frame,
                Some((_, _, Ok(Frame::Loading(ref input)))) if input.ready()
            );
            if !task_ready {
                continue;
            }
        }
        let warm = DecodeTarget {
            speculative: true,
            expect_reply: false,
            publish_partial: false,
            ..batch.decode
        };
        match load(req, cache, shared, warm, decoder_limit, 0, None) {
            Ok(LoadOutcome::Frame(frame))
                if matches!(
                    req.source.kind,
                    Kind::Image | Kind::Pdf(_) | Kind::LayeredImage
                ) =>
            {
                let wake = {
                    let mut slots = shared.lock();
                    if warm.is_current(shared)
                        && slots.upcoming.iter().any(|r| r.matches_source(req))
                        && !slots.uploads.iter().any(|(k, _)| k == &req.id)
                    {
                        let ready = !matches!(frame, Frame::Loading(_));
                        slots.uploads.push((req.id.clone(), frame));
                        ready.then(|| slots.source_waker.clone()).flatten()
                    } else {
                        None
                    }
                };
                if let Some(wake) = wake {
                    wake();
                }
            }
            Ok(_) => {}
            Err(error) => {
                tracing::debug!(%error, "Could not warm upcoming still");
                if let Some(old) = cache.remove(&req.id) {
                    ika_video_render::device::defer_slow_drop(old);
                }
            }
        }
    }
    evict_cache(cache, shared, 0, |id, entry| {
        !entry.source.is_still()
            || batch.requests.iter().any(|r| r.id == *id)
            || pinned_active.contains(id)
            || batch.upcoming.iter().any(|r| r.id == *id)
    });
}

enum LoadOutcome {
    Frame(Frame),
    Superseded,
}

fn decode_request(
    request: &Request,
    cache: &mut HashMap<Key, Cached>,
    shared: &Shared,
    decode: DecodeTarget,
    decoder_limit: usize,
    owner: u64,
    retired: Option<&Arc<AtomicBool>>,
) -> Result<Frame, String> {
    if !decode.is_current(shared) {
        return Err("preview request cancelled".into());
    }
    let hw_fallback_before = shrimply_video_decoder::hw_fallback_generation();
    let frame = match load(
        request,
        cache,
        shared,
        decode,
        decoder_limit,
        owner,
        retired,
    ) {
        Ok(LoadOutcome::Frame(frame)) => frame,
        Ok(LoadOutcome::Superseded) => return Err("preview request superseded".into()),
        Err(error) => {
            if is_oom_error(&error) {
                ika_video_render::device::report_vram_pressure_critical();
            }
            Frame::Offline(format_render_error(&request.source, error))
        }
    };
    if shrimply_video_decoder::hw_fallback_generation() != hw_fallback_before
        && vram_headroom_tight()
    {
        ika_video_render::device::report_vram_pressure_critical();
    }
    decode.publish(shared, request, &frame);
    Ok(frame)
}

fn trim_decoders(cache: &mut HashMap<Key, Cached>, shared: &Shared, maximum: usize) {
    let mut pooled: Vec<_> = cache
        .iter_mut()
        .filter(|(_, e)| e.decoder.is_some() && !e.source.is_raw_video())
        .collect();
    let excess = pooled.len().saturating_sub(maximum);
    if excess > 0 {
        pooled.sort_unstable_by_key(|(_, e)| e.last_used);
        let mut dropped = Vec::with_capacity(excess);
        for (key, entry) in pooled.into_iter().take(excess) {
            if let Some(decoder) = entry.decoder.take() {
                dropped.push(decoder);
            }
            remove_published_video(shared, key, 0);
        }
        if !dropped.is_empty() {
            ika_video_render::device::defer_slow_drop(dropped);
        }
    }
}

fn cache_still(
    shared: &Shared,
    source: &Source,
    snapshot: &AssetSnapshot,
    request: &Request,
    frame: &Frame,
    decode: DecodeTarget,
) {
    if !decode.is_current(shared) || matches!(frame, Frame::Loading(_)) {
        return;
    }
    let mut evicted = Vec::new();
    let changed = {
        let mut stills = shared.stills.lock().expect("preview still cache poisoned");
        decode.is_current(shared)
            && stills.insert(
                StillKey::new(source, snapshot),
                Some(request),
                frame.clone(),
                decode.speculative,
                &mut evicted,
            )
    };
    if !evicted.is_empty() {
        ika_video_render::device::defer_slow_drop(evicted);
    }
    if changed {
        publish_clip_cache_states(shared);
    }
}

fn load(
    request: &Request,
    cache: &mut HashMap<Key, Cached>,
    shared: &Shared,
    decode: DecodeTarget,
    decoder_limit: usize,
    owner: u64,
    retired: Option<&Arc<AtomicBool>>,
) -> Result<LoadOutcome, String> {
    let source = &request.source;
    let snapshot = source.file.snapshot()?;
    if cache
        .get(&request.id)
        .is_some_and(|e| !e.matches(source, &snapshot))
        && let Some(old) = cache.remove(&request.id)
    {
        ika_video_render::device::defer_slow_drop(old);
    }
    if !cache.contains_key(&request.id) {
        source.file.retry_failed_inputs();
        let frame = source
            .is_still()
            .then(|| {
                cache
                    .values()
                    .find(|c| {
                        c.matches(source, &snapshot) && matches!(c.frame, Some((_, _, Ok(_))))
                    })
                    .and_then(|c| c.frame.clone())
            })
            .flatten();
        cache.insert(
            request.id.clone(),
            Cached {
                inputs: Default::default(),
                source: source.clone(),
                snapshot,
                decoder: None,
                animation: None,
                last_used: Instant::now(),
                prepared: false,
                frame,
            },
        );
    }
    let entry = cache.get_mut(&request.id).expect("preview cache inserted");
    if let Some((time, accuracy, frame)) = &entry.frame {
        let same_target = *time == request.time
            && accuracy.continuous_playback() == request.accuracy.continuous_playback()
            && satisfies_accuracy(*accuracy, request.accuracy, source);
        match frame {
            Ok(Frame::Loading(input)) if !input.ready() => {
                return frame.clone().map(LoadOutcome::Frame);
            }
            Ok(Frame::Loading(_)) => (),
            _ if source.is_still() || same_target => {
                if source.kind == Kind::Video
                    && let Some(decoder) = &mut entry.decoder
                {
                    decoder.sync_playback_target(request.time, request.accuracy, decode.generation);
                }
                if !decode.speculative && std::mem::take(&mut entry.prepared) {
                    shrimply_profiling::increment("Video media / Prepared clip handoffs");
                }
                if source.is_still()
                    && let Ok(cached_frame) = frame
                {
                    cache_still(
                        shared,
                        source,
                        &entry.snapshot,
                        request,
                        cached_frame,
                        decode,
                    );
                }
                return frame.clone().map(LoadOutcome::Frame);
            }
            _ => (),
        }
    }
    if source.kind == Kind::Video && !source.is_raw_video() && entry.decoder.is_none() {
        trim_decoders(cache, shared, decoder_limit - 1);
    }
    let entry = cache.get_mut(&request.id).expect("preview cache inserted");
    entry.last_used = Instant::now();
    let mut decode_frame = || match source.kind {
        Kind::Video => (|| {
            let reduced_raw = decode.reduced_raw
                && source.is_raw_video()
                && !source.native_pixels
                && matches!(request.id.plane, Plane::Content(_));
            if entry.decoder.is_none() {
                entry.decoder = Some(decode::Decoder::new(
                    &entry.snapshot,
                    source.track,
                    shared.epoch.clone(),
                    decode.epoch,
                    reduced_raw,
                    retired.cloned(),
                )?);
            }
            let (presentation_time, image, decode_progress) =
                match entry.decoder.as_mut().expect("decoder").image(
                    request.time,
                    request.accuracy,
                    &shared.generation,
                    decode.generation,
                    || {
                        // Drop stale published history refs immediately so hardware
                        // surfaces return to the codec pool before seeking.
                        remove_published_video(shared, &request.id, owner);
                    },
                )? {
                    decode::ImageOutcome::Frame(pts, img, progress) => (Some(pts), img, progress),
                    decode::ImageOutcome::None if matches!(request.id.plane, Plane::Alpha(_)) => (
                        None,
                        decode::DecodedImage::Raster(Raster::from_rgba8([1, 1], [0; 4])?),
                        false,
                    ),
                    decode::ImageOutcome::None => {
                        return Err("video contains no decodable frame".into());
                    }
                    decode::ImageOutcome::Superseded => return Ok(LoadOutcome::Superseded),
                };
            let [w, h] = image.size();
            let display_scale = if reduced_raw
                && source.width > 0
                && source.height > 0
                && (w != source.width || h != source.height)
            {
                panko::vec2(
                    source.width as f32 / w as f32,
                    source.height as f32 / h as f32,
                )
            } else {
                panko::Vec2::ONE
            };
            entry.snapshot.ensure_current()?;
            Ok(LoadOutcome::Frame(Frame::Image(ImageFrame {
                image,
                presentation_time,
                display_scale,
                decode_progress,
            })))
        })(),
        Kind::Animation => (|| {
            if entry.animation.is_none() {
                let snapshot = entry.snapshot.clone();
                let bytes = queue::defer(snapshot.cache_key(), async move {
                    snapshot
                        .read_bounded_async(MAX_SOURCE_BYTES)
                        .await
                        .map(Arc::new)
                })?;
                entry.animation = Some(Animation::open(&bytes)?);
            }
            let (pos, img) = entry
                .animation
                .as_mut()
                .expect("animation")
                .frame_at(request.time)?;
            entry.snapshot.ensure_current()?;
            Ok(LoadOutcome::Frame(Frame::static_raster(img, Some(pos))))
        })(),
        _ => match &entry.frame {
            Some((_, _, Ok(Frame::Loading(input)))) => {
                let Input::Still(task) = input.as_ref() else {
                    unreachable!("still image input")
                };
                task.result()
                    .expect("completed image setup")
                    .map(LoadOutcome::Frame)
            }
            _ => prepare_still(source, &entry.snapshot, shared, decode.speculative)
                .map(LoadOutcome::Frame),
        },
    };
    let result = if source.kind == Kind::Video && source.file.remote() {
        // WouldBlock mid-packet can make FFmpeg send a truncated sample. Only
        // this dedicated decoder waits, and a seek or shutdown interrupts it.
        entry
            .inputs
            .with_wait(decode.interrupted(shared), decode_frame)
    } else if source.kind == Kind::Animation {
        let ready = Arc::new(OnceLock::new());
        let signal = ready.clone();
        let wake = shared.lock().source_waker.clone();
        let (result, pending) = entry.inputs.with_wake(
            Arc::new(move || {
                let _ = signal.set(());
                if let Some(wake) = &wake {
                    wake();
                }
            }),
            decode_frame,
        );
        if pending {
            let frame = Frame::Loading(Arc::new(Input::Retry(ready)));
            entry.frame = Some((request.time, request.accuracy, Ok(frame.clone())));
            return Ok(LoadOutcome::Frame(frame));
        }
        entry.inputs = Default::default();
        entry.frame = None;
        result
    } else {
        decode_frame()
    };
    if result.is_err() && (source.file.remote() || decode.is_current(shared)) {
        if let Some(decoder) = entry.decoder.take() {
            ika_video_render::device::defer_slow_drop(decoder);
        }
        remove_published_video(shared, &request.id, owner);
    }
    if decode.is_current(shared) {
        if source.is_still()
            && let Ok(LoadOutcome::Frame(frame)) = &result
        {
            cache_still(shared, source, &entry.snapshot, request, frame, decode);
        } else if source.kind == Kind::Video
            && let Ok(LoadOutcome::Frame(Frame::Image(img))) = &result
            && !img.decode_progress
            && let Some(decoder) = &entry.decoder
        {
            publish_video_frames(
                shared,
                &request.id,
                source,
                decode.epoch,
                VideoOwner {
                    id: owner,
                    retired: retired.map(Arc::as_ref),
                },
                img.display_scale,
                decoder,
            );
        }
        match &result {
            Ok(LoadOutcome::Frame(frame)) if !frame.is_decode_progress() => {
                entry.prepared = decode.speculative
                    && source.kind == Kind::Video
                    && matches!(frame, Frame::Image(_));
                entry.frame = Some((request.time, request.accuracy, Ok(frame.clone())));
            }
            Err(error) => {
                entry.prepared = false;
                entry.frame = Some((request.time, request.accuracy, Err(error.clone())));
            }
            _ => {}
        }
    }
    result
}

#[cfg(test)]
mod playback_tests {
    use super::*;

    fn request(path: &str) -> Request {
        Request {
            id: Key {
                address: ItemAddress::Video {
                    sequence_path: Vec::new(),
                    track_id: uuid::Uuid::nil(),
                    item_id: uuid::Uuid::from_u128(1),
                },
                plane: Plane::Content(0),
            },
            source: Source {
                file: Asset::new(path),
                track: 0,
                kind: Kind::Video,
                width: 1920,
                height: 1080,
                svg_color_overrides: Vec::new(),
                vectorize: None,
                native_pixels: false,
            },
            time: Time::ZERO,
            clip_span: (Time::ZERO, Time::from_seconds(10)),
            accuracy: CompositeAccuracy::CONTINUOUS_TIME_ACCURATE,
        }
    }

    #[test]
    fn playback_keeps_independent_ordinary_videos_on_stable_decode_lanes() {
        let mut first = request("first.mp4");
        let mut second = request("second.mp4");
        let ItemAddress::Video { item_id, .. } = &mut second.id.address else {
            unreachable!()
        };
        *item_id = uuid::Uuid::from_u128(2);
        assert_eq!(
            video_request(&[first.clone(), second.clone()], 2, None),
            Some(0)
        );
        assert_eq!(
            video_request(&[second.clone(), first.clone()], 2, Some(&second.id)),
            Some(0)
        );
        assert_eq!(
            video_request(&[first.clone(), second.clone()], 0, Some(&second.id)),
            None
        );
        first.source.file = Asset::new("first.braw");
        assert_eq!(video_request(&[first, second], 2, None), Some(1));
    }

    fn media_without_worker(shared: Arc<Shared>) -> Media {
        Media {
            reduced_raw: false,
            shared,
            worker: None,
            frames: HashMap::new(),
            requested: Vec::new(),
            playback_time: None,
            revision: 0,
            request_seq: 0,
            error: None,
            decoder_limit: None,
        }
    }

    #[test]
    fn a_cut_reuses_the_same_artwork_but_never_another_reader_at_the_same_path() {
        let shared = Arc::new(Shared::default());
        let mut media = media_without_worker(shared.clone());
        let mut cache = HashMap::new();
        let mut clip = request("still.svg");
        let artwork = |color: &str| {
            let svg = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8" fill="{color}"/></svg>"#
            );
            Asset::from_bytes("still.svg", svg.into_bytes())
        };
        clip.source.file = artwork("red");
        clip.source.kind = Kind::Svg;
        let mut render = |clip: &Request| {
            assert!(
                !media
                    .request(vec![clip.clone()], Time::ZERO, false, Vec::new())
                    .unwrap()
            );
            let batch = shared.slots.lock().unwrap().pending.take().unwrap();
            let frames = decode_batch(&batch, &mut cache, &shared, 1);
            shared.slots.lock().unwrap().completed = Some(Completed {
                epoch: batch.decode.epoch,
                generation: batch.decode.generation,
                request_seq: batch.decode.request_seq,
                frames,
            });
            assert!(
                media
                    .request(vec![clip.clone()], Time::ZERO, false, Vec::new())
                    .unwrap()
            );
            assert_eq!(cache.len(), 1);
            let Frame::Svg(svg) = &media.frames[&clip.id].1 else {
                panic!("expected SVG")
            };
            (svg.prepared.clone(), cache[&clip.id].source_key())
        };
        let first = render(&clip);
        let ItemAddress::Video { item_id, .. } = &mut clip.id.address else {
            unreachable!()
        };
        *item_id = uuid::Uuid::from_u128(2);
        clip.accuracy = CompositeAccuracy::FULLY_ACCURATE;
        assert!(Arc::ptr_eq(&first.0, &render(&clip).0));
        clip.source.file = artwork("tan");
        let replacement = render(&clip);
        assert!(!Arc::ptr_eq(&first.0, &replacement.0));
        assert_ne!(first.1, replacement.1);
    }

    #[test]
    fn playback_resumes_a_partial_decode_when_the_source_holds() {
        let shared = Arc::new(Shared::default());
        let mut media = media_without_worker(shared.clone());
        let mut request = request("first.mp4");
        request.time = Time::from_seconds(1);
        assert!(
            !media
                .request(vec![request.clone()], request.time, true, Vec::new())
                .unwrap()
        );
        let first = shared.slots.lock().unwrap().pending.take().unwrap();
        let mut frame = ImageFrame {
            image: decode::DecodedImage::Raster(Raster::from_rgba8([1, 1], [0; 4]).unwrap()),
            presentation_time: Some(Time::ZERO),
            display_scale: panko::Vec2::ONE,
            decode_progress: true,
        };
        for progress in [true, false] {
            frame.decode_progress = progress;
            shared.slots.lock().unwrap().completed = Some(Completed {
                epoch: first.decode.epoch,
                generation: first.decode.generation,
                request_seq: first.decode.request_seq,
                frames: Ok(HashMap::from([(
                    request.id.clone(),
                    (request.clone(), Frame::Image(frame.clone())),
                )])),
            });
            assert!(
                media
                    .request(vec![request.clone()], request.time, true, Vec::new())
                    .unwrap()
            );
            assert_eq!(
                shared.slots.lock().unwrap().pending.take().is_some(),
                progress
            );
        }
    }

    #[test]
    fn playback_discards_media_completed_before_a_timeline_rewind() {
        let shared = Arc::new(Shared::default());
        let mut media = media_without_worker(shared.clone());
        let mut request = request("first.mp4");
        let later = Time::from_seconds(5);
        request.time = later;
        assert!(
            !media
                .request(vec![request.clone()], later, true, Vec::new())
                .unwrap()
        );
        let old_generation = shared.generation.load(Ordering::Relaxed);
        let frame = Frame::static_raster(Raster::from_rgba8([1, 1], [0; 4]).unwrap(), Some(later));
        shared.slots.lock().unwrap().completed = Some(Completed {
            epoch: 0,
            generation: old_generation,
            request_seq: 0,
            frames: Ok(HashMap::from([(
                request.id.clone(),
                (request.clone(), frame),
            )])),
        });
        request.time = Time::ZERO;
        assert!(
            !media
                .request(vec![request.clone()], Time::ZERO, true, Vec::new())
                .unwrap()
        );
        assert!(media.frame(&request.id.address, request.id.plane).is_none());
        assert_ne!(shared.generation.load(Ordering::Relaxed), old_generation);
    }

    #[test]
    fn playback_keeps_the_decode_generation_for_a_reversed_clip() {
        let shared = Arc::new(Shared::default());
        let mut media = media_without_worker(shared.clone());
        let mut request = request("first.mp4");
        request.time = Time::from_seconds(1);
        assert!(
            !media
                .request(vec![request.clone()], Time::ZERO, true, Vec::new())
                .unwrap()
        );
        let generation = shared.generation.load(Ordering::Relaxed);
        request.time = request.time.saturating_sub(Time::from_fraction(1, 60));
        assert!(
            !media
                .request(vec![request], Time::from_fraction(1, 60), true, Vec::new())
                .unwrap()
        );
        assert_eq!(shared.generation.load(Ordering::Relaxed), generation);
    }

    #[test]
    fn playback_reports_decode_failure_and_clears_it_at_a_clip_cut() {
        let shared = Arc::new(Shared::default());
        let request = request("first.mp4");
        let mut media = media_without_worker(shared.clone());
        assert!(
            !media
                .request(vec![request.clone()], Time::ZERO, true, Vec::new())
                .unwrap()
        );
        let old_generation = shared.generation.load(Ordering::Relaxed);
        let old_seq = media.request_seq;
        shared.slots.lock().unwrap().completed = Some(Completed {
            epoch: 0,
            generation: old_generation,
            request_seq: old_seq,
            frames: Err("decoder failed".into()),
        });
        let mut next = request;
        next.time = Time::from_fraction(1, 60);
        assert_eq!(
            media.request(vec![next.clone()], next.time, true, Vec::new()),
            Err("decoder failed".into())
        );
        let ItemAddress::Video { item_id, .. } = &mut next.id.address else {
            unreachable!()
        };
        *item_id = uuid::Uuid::from_u128(2);
        next.source.file = Asset::new("second.mp4");
        next.time = Time::ZERO;
        assert!(
            !media
                .request(
                    vec![next.clone()],
                    Time::from_fraction(2, 60),
                    true,
                    Vec::new()
                )
                .unwrap()
        );
        let mut slots = shared.slots.lock().unwrap();
        let pending = slots.pending.as_ref().unwrap();
        assert!(pending.requests.as_slice() == std::slice::from_ref(&next));
        assert_ne!(pending.decode.generation, old_generation);
        slots.completed = Some(Completed {
            epoch: 0,
            generation: old_generation,
            request_seq: old_seq,
            frames: Err("late error from the outgoing clip".into()),
        });
        drop(slots);
        assert!(
            !media
                .request(vec![next], Time::from_fraction(3, 60), true, Vec::new())
                .unwrap()
        );
    }

    #[test]
    fn interactive_scrub_keeps_in_flight_decode_until_cut_or_settle() {
        let shared = Arc::new(Shared::default());
        let mut media = media_without_worker(shared.clone());
        let mut req = request("first.mp4");
        req.accuracy = CompositeAccuracy::LOCAL_TIME_ACCURATE;
        req.time = Time::from_fraction(10, 60);
        assert!(
            !media
                .request(vec![req.clone()], Time::ZERO, false, Vec::new())
                .unwrap()
        );
        let scrub_gen = shared.generation.load(Ordering::Relaxed);

        // Moving within the same clip keeps the in-flight decode alive while coalescing pending.
        req.time = Time::from_fraction(15, 60);
        assert!(
            !media
                .request(vec![req.clone()], Time::ZERO, false, Vec::new())
                .unwrap()
        );
        assert_eq!(shared.generation.load(Ordering::Relaxed), scrub_gen);

        // Completing the earlier frame delivers a displayable scrub frame immediately.
        let frame = Frame::static_raster(
            Raster::from_rgba8([1, 1], [0; 4]).unwrap(),
            Some(Time::from_fraction(10, 60)),
        );
        shared.slots.lock().unwrap().completed = Some(Completed {
            epoch: 0,
            generation: scrub_gen,
            request_seq: media.request_seq,
            frames: Ok(HashMap::from([(
                req.id.clone(),
                (
                    Request {
                        time: Time::from_fraction(10, 60),
                        ..req.clone()
                    },
                    frame,
                ),
            )])),
        });
        assert!(
            media
                .request(vec![req.clone()], Time::ZERO, false, Vec::new())
                .unwrap()
        );

        // Settling to content-accurate bumps generation for exact decoding.
        req.accuracy = CompositeAccuracy::LOCAL_FULLY_ACCURATE;
        assert!(
            !media
                .request(vec![req,], Time::ZERO, false, Vec::new())
                .unwrap()
        );
        assert_ne!(shared.generation.load(Ordering::Relaxed), scrub_gen);
    }
}
