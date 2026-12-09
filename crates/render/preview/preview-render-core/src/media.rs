use crate::decode;
use ika::image::Raster;
use ika::media::{MAX_SOURCE_BYTES, animation::Animation};
use panko_core::Time;
use shrimply_preview_provider_nori::accuracy::CompositeAccuracy;
use shrimply_project_document::project::{
    Asset, AssetSnapshot, ItemAddress, VideoItem, VideoItemContent,
};
use std::{
    collections::{HashMap, HashSet},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicU64, Ordering},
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
    fn is_red(&self) -> bool {
        self.file
            .path()
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("r3d"))
    }

    fn is_raw_video(&self) -> bool {
        self.kind == Kind::Video
            && (self.is_red()
                || self
                    .file
                    .path()
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("braw")))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Video,
    Animation,
    Image,
    Svg,
    Pdf(u32),
    LayeredImage,
}

#[derive(Clone, PartialEq)]
pub struct Request {
    id: Key,
    source: Source,
    time: Time,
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

impl Request {
    fn matches_source(&self, other: &Self) -> bool {
        self.id == other.id && self.source == other.source
    }

    fn matches_decode(&self, other: &Self) -> bool {
        self.matches_source(other)
            && self.time == other.time
            && decode_equivalent(self.accuracy, other.accuracy)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Plane {
    Content,
    Alpha,
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    address: ItemAddress,
    plane: Plane,
}

impl Request {
    pub fn new(
        item: &VideoItem,
        address: ItemAddress,
        time: Time,
        accuracy: CompositeAccuracy,
        plane: Plane,
    ) -> Option<Self> {
        let kind = match item.content {
            VideoItemContent::Media => Kind::Video,
            VideoItemContent::Live(_) if item.has_recorded_live_media() => Kind::Video,
            VideoItemContent::Gif | VideoItemContent::AnimatedImage => Kind::Animation,
            VideoItemContent::Image => Kind::Image,
            VideoItemContent::Svg => Kind::Svg,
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
                vectorize: (plane == Plane::Content)
                    .then(|| {
                        shrimply_visual_core::vectorize::Plan::modifier_for_item(item).cloned()
                    })
                    .flatten(),
                native_pixels: item.stabilize_video || item.modifiers.iter().any(|modifier| {
                    use shrimply_visual_modifiers::{ModifierEffect, RasterModifierEffect, crop::CropModifier};
                    modifier.enabled && matches!(&modifier.effect, ModifierEffect::Raster(effect) if matches!(&**effect,
                        RasterModifierEffect::Crop(CropModifier::Pixels(_)) | RasterModifierEffect::TextureBounds(_)))
                }),
            },
            time,
            accuracy,
        })
    }
}

#[derive(Clone)]
pub enum Frame {
    Image(ImageFrame),
    Svg(SvgFrame),
    LayeredImage(LayeredImageFrame),
}

#[derive(Clone)]
pub struct LayeredImageFrame {
    pub document: Arc<shrimply_layered_image_loader::LayeredImage>,
    pub source_key: String,
}

#[derive(Clone)]
pub struct ImageFrame {
    pub image: decode::DecodedImage,
    pub presentation_time: Option<Time>,
    pub display_scale: panko::Vec2,
}

#[derive(Clone)]
pub struct SvgFrame {
    pub prepared: Arc<shrimply_visual_core::svg::PreparedSvg>,
    pub size: shrimply_project_document::project::CanvasSize,
}

struct Batch {
    epoch: u64,
    generation: u64,
    requests: Vec<Request>,
    reduced_raw: bool,
}
type Frames = HashMap<Key, (Request, Frame)>;

struct Completed {
    epoch: u64,
    generation: u64,
    frames: Result<Frames, String>,
}
#[derive(Default)]
struct Slots {
    pending: Option<Batch>,
    decoder_limit: Option<usize>,
    completed: Option<Completed>,
    stop: bool,
    working: bool,
    source_waker: Option<shrimply_visual_core::generated::SourceWake>,
}
#[derive(Default)]
struct Shared {
    slots: Mutex<Slots>,
    wake: Condvar,
    epoch: Arc<AtomicU64>,
    generation: Arc<AtomicU64>,
}

/// One decoder worker, one replaceable request, and one replaceable completion.
/// Scrubbing never queues an unbounded history of frames or blocks the UI on I/O.
pub struct Media {
    pub(super) reduced_raw: bool,
    shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
    frames: Frames,
    requested: Vec<Request>,
    revision: u64,
    error: Option<String>,
    decoder_limit: Option<usize>,
}

impl Default for Media {
    fn default() -> Self {
        let shared = Arc::new(Shared::default());
        let worker_state = shared.clone();
        let worker = thread::Builder::new()
            .name("preview-media".into())
            .spawn(move || worker(worker_state))
            .expect("start preview media worker");
        Self {
            reduced_raw: false,
            shared,
            worker: Some(worker),
            frames: HashMap::new(),
            requested: Vec::new(),
            revision: 0,
            error: None,
            decoder_limit: None,
        }
    }
}

impl Media {
    pub fn set_source_waker(&mut self, wake: Option<shrimply_visual_core::generated::SourceWake>) {
        self.shared
            .slots
            .lock()
            .expect("preview media slots poisoned")
            .source_waker = wake;
    }

    pub fn set_decoder_limit(&mut self, maximum: usize) {
        assert!(maximum > 0, "video decoder limit must be positive");
        if self.decoder_limit == Some(maximum) {
            return;
        }
        self.decoder_limit = Some(maximum);
        self.shared
            .slots
            .lock()
            .expect("preview media slots poisoned")
            .decoder_limit = Some(maximum);
        self.shared.wake.notify_one();
    }

    pub fn needs_update(&self) -> bool {
        let slots = self
            .shared
            .slots
            .lock()
            .expect("preview media slots poisoned");
        slots.working || slots.pending.is_some() || slots.completed.is_some()
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn invalidate(&mut self) {
        self.shared.epoch.fetch_add(1, Ordering::Relaxed);
        self.frames.clear();
        self.requested.clear();
        self.error = None;
        self.revision += 1;
        let mut slots = self
            .shared
            .slots
            .lock()
            .expect("preview media slots poisoned");
        slots.pending = None;
        slots.completed = None;
        self.shared.wake.notify_one();
    }

    pub fn request(&mut self, requests: Vec<Request>) -> Result<bool, String> {
        if self.worker.as_ref().is_some_and(JoinHandle::is_finished) {
            return Err("Preview media worker stopped unexpectedly".into());
        }
        let epoch = self.shared.epoch.load(Ordering::Relaxed);
        let generation = self.shared.generation.load(Ordering::Relaxed);
        let mut slots = self
            .shared
            .slots
            .lock()
            .expect("preview media slots poisoned");
        // Accept the last completed target before advancing to the latest mouse
        // position. A new seek must not discard a frame that finished between paints.
        if let Some(completed) = slots
            .completed
            .take()
            .filter(|result| result.epoch == epoch && result.generation == generation)
        {
            match completed.frames {
                Ok(frames) => {
                    self.frames = frames;
                    self.revision += 1;
                    self.error = None;
                }
                Err(error) => self.error = Some(error),
            }
        }
        let changed = requests.len() != self.requested.len()
            || requests
                .iter()
                .zip(&self.requested)
                .any(|(left, right)| !left.matches_decode(right));
        let continuous = requests
            .iter()
            .all(|request| request.accuracy.continuous_playback());
        if changed {
            // Continuous playback may finish its active frame. Interactive
            // seeks and quality changes supersede stale decode work immediately,
            // without dropping decoder contexts or immutable source caches.
            let was_continuous = self
                .requested
                .iter()
                .all(|request| request.accuracy.continuous_playback());
            if !continuous || !was_continuous {
                self.shared.generation.fetch_add(1, Ordering::Relaxed);
            }
            // A playback clock step may be the first poll after decoding fails.
            if !continuous
                || !was_continuous
                || requests.len() != self.requested.len()
                || requests
                    .iter()
                    .zip(&self.requested)
                    .any(|(next, previous)| !next.matches_source(previous))
            {
                self.error = None;
            }
            self.requested.clone_from(&requests);
        }
        let generation = self.shared.generation.load(Ordering::Relaxed);
        self.frames.retain(|id, (completed, _)| {
            requests
                .iter()
                .any(|r| r.id == *id && r.source == completed.source)
        });
        let ready = requests.iter().all(|request| {
            self.frames.get(&request.id).is_some_and(|(completed, _)| {
                // Playback can show the last completed frame. A precise seek,
                // capture, or export must wait for this exact request.
                !request.accuracy.time_accurate()
                    || (request.accuracy.continuous_playback()
                        && !request.accuracy.content_accurate())
                    || completed.matches_decode(request)
            })
        });
        if changed {
            if continuous && !requests.is_empty() {
                shrimply_profiling::increment("Video media / Playback batches requested");
                if slots.pending.is_some() {
                    shrimply_profiling::increment(
                        "Video media / Pending playback batches replaced",
                    );
                }
            }
            slots.pending = Some(Batch {
                epoch,
                generation,
                requests,
                reduced_raw: self.reduced_raw,
            });
            self.shared.wake.notify_one();
        }
        if let Some(error) = &self.error {
            return Err(error.clone());
        }
        Ok(ready)
    }

    pub fn frame(&self, address: &ItemAddress, plane: Plane) -> Option<&Frame> {
        self.frames
            .get(&Key {
                address: address.clone(),
                plane,
            })
            .map(|(_, frame)| frame)
    }
}

impl Drop for Media {
    fn drop(&mut self) {
        self.shared.epoch.fetch_add(1, Ordering::Relaxed);
        self.shared
            .slots
            .lock()
            .expect("preview media slots poisoned")
            .stop = true;
        self.shared.wake.notify_one();
        // A local filesystem read cannot be interrupted safely. Do not join it on
        // the main thread; the worker owns its resources until it observes stop.
        drop(self.worker.take());
    }
}

#[cfg(test)]
mod playback_tests {
    use super::*;

    #[test]
    fn playback_reports_decode_failure_and_clears_it_at_a_clip_cut() {
        let shared = Arc::new(Shared::default());
        let request = Request {
            id: Key {
                address: ItemAddress::Video {
                    sequence_path: Vec::new(),
                    track_id: uuid::Uuid::nil(),
                    item_id: uuid::Uuid::from_u128(1),
                },
                plane: Plane::Content,
            },
            source: Source {
                file: Asset::new("first.mp4"),
                track: 0,
                kind: Kind::Video,
                width: 1920,
                height: 1080,
                svg_color_overrides: Vec::new(),
                vectorize: None,
                native_pixels: false,
            },
            time: Time::ZERO,
            accuracy: CompositeAccuracy::CONTINUOUS_TIME_ACCURATE,
        };
        let mut media = Media {
            reduced_raw: false,
            shared: shared.clone(),
            worker: None,
            frames: HashMap::new(),
            requested: Vec::new(),
            revision: 0,
            error: None,
            decoder_limit: None,
        };
        assert!(!media.request(vec![request.clone()]).unwrap());
        shared.slots.lock().unwrap().completed = Some(Completed {
            epoch: 0,
            generation: shared.generation.load(Ordering::Relaxed),
            frames: Err("decoder failed".into()),
        });

        let mut next = request;
        next.time = Time::from_fraction(1, 60);
        assert_eq!(
            media.request(vec![next.clone()]),
            Err("decoder failed".into())
        );

        let ItemAddress::Video { item_id, .. } = &mut next.id.address else {
            unreachable!();
        };
        *item_id = uuid::Uuid::from_u128(2);
        next.source.file = Asset::new("second.mp4");
        next.time = Time::ZERO;
        assert!(!media.request(vec![next.clone()]).unwrap());
        let slots = shared.slots.lock().unwrap();
        assert!(
            slots
                .pending
                .as_ref()
                .is_some_and(|batch| batch.requests == [next])
        );
    }
}

struct Cached {
    source: Source,
    snapshot: AssetSnapshot,
    decoder: Option<decode::Decoder>,
    animation: Option<Animation>,
    last_used: Instant,
    frame: Option<(Time, CompositeAccuracy, Result<Frame, String>)>,
}

fn worker(shared: Arc<Shared>) {
    let mut cache = HashMap::<Key, Cached>::new();
    let mut secondary: Option<DecodeLane> = None;
    let mut epoch = 0;
    let mut decoder_limit = usize::MAX;
    loop {
        let batch = {
            let mut slots = shared.slots.lock().expect("preview media slots poisoned");
            while slots.pending.is_none()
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
                return;
            }
            let maximum = slots.decoder_limit.take();
            let current_epoch = shared.epoch.load(Ordering::Relaxed);
            let batch = slots
                .pending
                .take()
                .filter(|batch| batch.epoch == current_epoch);
            slots.working = batch.is_some();
            drop(slots);
            if (current_epoch != epoch || maximum.is_some())
                && let Some(lane) = &mut secondary
            {
                lane.clear();
            }
            if current_epoch != epoch {
                cache.clear();
                epoch = current_epoch;
            }
            if let Some(maximum) = maximum {
                decoder_limit = maximum;
                trim_decoders(&mut cache, decoder_limit);
            }
            let Some(batch) = batch else {
                continue;
            };
            batch
        };
        let continuous = batch
            .requests
            .iter()
            .any(|request| request.accuracy.continuous_playback());
        let mut batch = batch;
        let parallel = if decoder_limit > 1 {
            let previous = secondary.as_ref().and_then(|lane| lane.source.as_ref());
            let mut videos = batch.requests.iter().enumerate().filter(|(_, request)| {
                request.source.kind == Kind::Video && !request.source.is_raw_video()
            });
            let first = videos.next();
            let second = videos.next();
            first
                .into_iter()
                .chain(second)
                .chain(videos)
                .find(|(_, request)| Some(&request.id) == previous)
                .or(second)
                .map(|(index, _)| index)
        } else {
            None
        };
        if let Some(index) = parallel {
            shrimply_profiling::increment("Video media / Concurrent decode batches");
            let request = batch.requests.remove(index);
            cache.remove(&request.id);
            trim_decoders(&mut cache, decoder_limit - 1);
            let lane = secondary.get_or_insert_with(|| DecodeLane::new(shared.clone()));
            lane.source = Some(request.id.clone());
            lane.send(Some(Batch {
                requests: vec![request],
                ..batch
            }));
        } else if let Some(lane) = &mut secondary {
            lane.clear();
        }
        let primary_limit = decoder_limit - usize::from(parallel.is_some());
        let mut result = decode_batch(&batch, &mut cache, &shared, primary_limit);
        if parallel.is_some() {
            let other = secondary.as_ref().expect("active second decoder").receive();
            result = result.and_then(|mut frames| {
                frames.extend(other?);
                Ok(frames)
            });
        }
        let mut slots = shared.slots.lock().expect("preview media slots poisoned");
        slots.working = false;
        let wake = if shared.epoch.load(Ordering::Relaxed) == epoch
            && shared.generation.load(Ordering::Relaxed) == batch.generation
        {
            if continuous && slots.completed.is_some() {
                shrimply_profiling::increment("Video media / Completed playback batches replaced");
            }
            slots.completed = Some(Completed {
                epoch,
                generation: batch.generation,
                frames: result,
            });
            slots.source_waker.clone()
        } else {
            None
        };
        drop(slots);
        if let Some(wake) = wake {
            wake();
        }
    }
}

// Decode a second independent surface concurrently without moving any codec
// context between threads. Each batch still publishes one coherent set of frames.
struct DecodeLane {
    source: Option<Key>,
    jobs: Sender<Option<Batch>>,
    results: Receiver<Result<Frames, String>>,
}

impl DecodeLane {
    fn new(shared: Arc<Shared>) -> Self {
        let (jobs, receive) = mpsc::channel();
        let (send, results) = mpsc::channel();
        thread::Builder::new()
            .name("preview-media-second".into())
            .spawn(move || {
                let mut cache = HashMap::new();
                while let Ok(batch) = receive.recv() {
                    let result = if let Some(batch) = batch {
                        decode_batch(&batch, &mut cache, &shared, 1)
                    } else {
                        cache.clear();
                        Ok(Frames::new())
                    };
                    if send.send(result).is_err() {
                        return;
                    }
                }
            })
            .expect("start second preview decoder");
        Self {
            source: None,
            jobs,
            results,
        }
    }

    fn send(&self, batch: Option<Batch>) {
        self.jobs
            .send(batch)
            .expect("second preview decoder stopped");
    }

    fn receive(&self) -> Result<Frames, String> {
        self.results.recv().expect("second preview decoder stopped")
    }

    fn clear(&mut self) {
        if self.source.take().is_some() {
            self.send(None);
            self.receive().expect("clear second preview decoder");
        }
    }
}

fn decode_batch(
    batch: &Batch,
    cache: &mut HashMap<Key, Cached>,
    shared: &Shared,
    decoder_limit: usize,
) -> Result<Frames, String> {
    let active: HashSet<_> = batch.requests.iter().map(|request| &request.id).collect();
    // Retain one inactive RAW worker across timeline gaps.
    let warm_raw = cache
        .iter()
        .filter(|(id, entry)| {
            !active.contains(*id) && entry.decoder.is_some() && entry.source.is_raw_video()
        })
        .max_by_key(|(_, entry)| entry.last_used)
        .map(|(id, _)| id.clone());
    cache.retain(|id, entry| {
        if active.contains(id) {
            return true;
        }
        if Some(id) == warm_raw.as_ref() {
            entry.frame = None;
            entry
                .decoder
                .as_mut()
                .expect("warm RAW decoder")
                .discard_frames();
            return true;
        }
        false
    });
    let mut frames = HashMap::new();
    let result = batch.requests.iter().try_for_each(|request| {
        if shared.epoch.load(Ordering::Relaxed) != batch.epoch
            || shared.generation.load(Ordering::Relaxed) != batch.generation
        {
            return Err("preview request cancelled".into());
        }
        let frame = load(request, cache, shared, batch, decoder_limit).map_err(|error| {
            format!(
                "Could not render {}: {error}",
                request.source.file.path().display()
            )
        })?;
        frames.insert(request.id.clone(), (request.clone(), frame));
        Ok(())
    });
    result.map(|()| frames)
}

// RAW workers do not allocate from the temporal hardware decoder pool.
fn trim_decoders(cache: &mut HashMap<Key, Cached>, maximum: usize) {
    let mut pooled = cache
        .values_mut()
        .filter(|entry| entry.decoder.is_some() && !entry.source.is_raw_video())
        .collect::<Vec<_>>();
    let excess = pooled.len().saturating_sub(maximum);
    if excess > 0 {
        pooled.sort_unstable_by_key(|entry| entry.last_used);
        for entry in pooled.into_iter().take(excess) {
            entry.decoder = None;
        }
    }
}

fn load(
    request: &Request,
    cache: &mut HashMap<Key, Cached>,
    shared: &Shared,
    batch: &Batch,
    decoder_limit: usize,
) -> Result<Frame, String> {
    let source = &request.source;
    let snapshot = source.file.snapshot()?;
    if cache
        .get(&request.id)
        .is_some_and(|entry| entry.source != *source || entry.snapshot != snapshot)
    {
        cache.remove(&request.id);
    }
    if let std::collections::hash_map::Entry::Vacant(entry) = cache.entry(request.id.clone()) {
        entry.insert(Cached {
            source: source.clone(),
            snapshot,
            decoder: None,
            animation: None,
            last_used: Instant::now(),
            frame: None,
        });
    }
    let entry = cache.get(&request.id).expect("preview cache inserted");
    if let Some((time, accuracy, frame)) = &entry.frame
        && (!matches!(source.kind, Kind::Video | Kind::Animation)
            || (*time == request.time && decode_equivalent(*accuracy, request.accuracy)))
    {
        return frame.clone();
    }
    if source.kind == Kind::Video && !source.is_raw_video() && entry.decoder.is_none() {
        trim_decoders(cache, decoder_limit - 1);
    }
    let entry = cache.get_mut(&request.id).expect("preview cache inserted");
    entry.last_used = Instant::now();
    let result = (|| {
        let frame = match source.kind {
            Kind::Video => {
                let reduced_raw = batch.reduced_raw
                    && source.is_raw_video()
                    && !source.native_pixels
                    && request.id.plane == Plane::Content;
                if entry.decoder.is_none() {
                    entry.decoder = Some(decode::Decoder::new(
                        &source.file,
                        source.track,
                        shared.epoch.clone(),
                        batch.epoch,
                        reduced_raw,
                    )?);
                }
                let image = entry
                    .decoder
                    .as_mut()
                    .expect("preview decoder inserted")
                    .image(
                        request.time,
                        request.accuracy,
                        &shared.generation,
                        batch.generation,
                    )?;
                let (presentation_time, image) = match image {
                    Some((presentation_time, image)) => (Some(presentation_time), image),
                    None if request.id.plane == Plane::Alpha => (
                        None,
                        decode::DecodedImage::Raster(Raster::from_rgba8([1, 1], [0; 4])?),
                    ),
                    None => return Err("video contains no decodable frame".into()),
                };
                let display_scale = if reduced_raw
                    && source.width > 0
                    && source.height > 0
                    && (image.width() as u32 != source.width
                        || image.height() as u32 != source.height)
                {
                    panko::vec2(
                        source.width as f32 / image.width() as f32,
                        source.height as f32 / image.height() as f32,
                    )
                } else {
                    panko::Vec2::ONE
                };
                Frame::Image(ImageFrame {
                    image,
                    presentation_time,
                    display_scale,
                })
            }
            Kind::Animation => {
                if entry.animation.is_none() {
                    entry.animation = Some(Animation::open(
                        &entry.snapshot.read_bounded(MAX_SOURCE_BYTES)?,
                    )?);
                }
                let (position, image) = entry
                    .animation
                    .as_mut()
                    .expect("animated image decoder inserted")
                    .frame_at(request.time)?;
                Frame::Image(ImageFrame {
                    image: decode::DecodedImage::Raster(image),
                    presentation_time: Some(position),
                    display_scale: panko::Vec2::ONE,
                })
            }
            Kind::Image => {
                let bytes = entry.snapshot.read_bounded(MAX_SOURCE_BYTES)?;
                let prepared = ika::media::prepare(&bytes)?;
                let image = prepared
                    .raster()
                    .ok_or("image source is SVG; use the SVG media path")?
                    .clone();
                if let Some(modifier) = &source.vectorize {
                    let [width, height] = image.size();
                    let pixels = image.rgba8()?.to_vec();
                    let plan = shrimply_visual_core::vectorize::Plan::new(
                        modifier.clone(),
                        &entry.snapshot.cache_key(),
                    )?;
                    let output = plan.vectorize_rgba(pixels, width, height)?;
                    Frame::Svg(SvgFrame {
                        prepared: Arc::new(shrimply_visual_core::svg::PreparedSvg::new(
                            output.svg,
                        )?),
                        size: shrimply_project_document::project::CanvasSize {
                            width: output.width,
                            height: output.height,
                        },
                    })
                } else {
                    Frame::Image(ImageFrame {
                        image: decode::DecodedImage::Raster(image),
                        presentation_time: None,
                        display_scale: panko::Vec2::ONE,
                    })
                }
            }
            Kind::Pdf(page) => {
                // Use the same document renderer as CUDA. Parsing and Poppler's
                // page work stay on this media worker; the completed page uses
                // the existing snapshot-aware source cache.
                let rendered = shrimply_pdf::render_page(entry.snapshot.read()?, page)?;
                Frame::Image(ImageFrame {
                    image: decode::DecodedImage::Raster(Raster::from_rgba8(
                        [rendered.size.width, rendered.size.height],
                        rendered.rgba,
                    )?),
                    presentation_time: None,
                    display_scale: panko::Vec2::ONE,
                })
            }
            Kind::Svg => {
                let source_text = entry.snapshot.read_to_string()?;
                let svg = shrimply_project_document::svg_color::apply_overrides(
                    &source_text,
                    &source.svg_color_overrides,
                );
                Frame::Svg(SvgFrame {
                    prepared: Arc::new(shrimply_visual_core::svg::PreparedSvg::new(svg)?),
                    size: shrimply_project_document::project::CanvasSize {
                        width: source.width.max(1),
                        height: source.height.max(1),
                    },
                })
            }
            Kind::LayeredImage => Frame::LayeredImage(LayeredImageFrame {
                document: shrimply_layered_image_loader::load(source.file.clone())?,
                source_key: entry.snapshot.cache_key(),
            }),
        };
        entry.snapshot.ensure_current()?;
        Ok(frame)
    })();
    // A stable bad source must report its error, not reopen FFmpeg on every
    // paint. A new request or asset snapshot can retry; cancellation is not cached.
    if shared.epoch.load(Ordering::Relaxed) == batch.epoch
        && shared.generation.load(Ordering::Relaxed) == batch.generation
    {
        entry.frame = Some((request.time, request.accuracy, result.clone()));
    }
    result
}
