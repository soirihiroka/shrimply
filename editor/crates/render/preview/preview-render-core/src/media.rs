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
    fn matches(&self, other: &Self) -> bool {
        // Asset equality identifies the path. A project can replace the
        // in-memory reader at that path without changing the byte length.
        self == other && self.file.bound_reader_identity() == other.file.bound_reader_identity()
    }

    fn is_still(&self) -> bool {
        !matches!(self.kind, Kind::Video | Kind::Animation)
    }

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
        self.id == other.id && self.source.matches(&other.source)
    }

    fn matches_decode(&self, other: &Self) -> bool {
        self.matches_source(other) && self.matches_sample(other)
    }

    fn matches_sample(&self, other: &Self) -> bool {
        self.source.is_still()
            || (self.time == other.time && decode_equivalent(self.accuracy, other.accuracy))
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
    decode_progress: bool,
}

#[derive(Clone)]
pub struct SvgFrame {
    pub prepared: Arc<shrimply_visual_core::svg::PreparedSvg>,
    pub size: shrimply_project_document::project::CanvasSize,
}

struct Batch {
    decode: DecodeTarget,
    requests: Vec<Request>,
}

#[derive(Clone, Copy)]
struct DecodeTarget {
    epoch: u64,
    generation: u64,
    reduced_raw: bool,
}

impl DecodeTarget {
    fn is_current(self, shared: &Shared) -> bool {
        shared.epoch.load(Ordering::Relaxed) == self.epoch
            && shared.generation.load(Ordering::Relaxed) == self.generation
    }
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
    playback_time: Option<Time>,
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
            playback_time: None,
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
        self.playback_time = None;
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

    pub fn request(
        &mut self,
        requests: Vec<Request>,
        playback_time: Option<Time>,
    ) -> Result<bool, String> {
        if self.worker.as_ref().is_some_and(JoinHandle::is_finished) {
            return Err("Preview media worker stopped unexpectedly".into());
        }
        let rewound = self
            .playback_time
            .zip(playback_time)
            .is_some_and(|(previous, next)| next < previous);
        self.playback_time = playback_time;
        let sources_changed = requests.len() != self.requested.len()
            || requests
                .iter()
                .zip(&self.requested)
                .any(|(next, previous)| !next.matches_source(previous));
        let changed = rewound
            || sources_changed
            || requests
                .iter()
                .zip(&self.requested)
                .any(|(next, previous)| !next.matches_sample(previous));
        let continuous = requests
            .iter()
            .all(|request| request.accuracy.continuous_playback());
        let was_continuous = self
            .requested
            .iter()
            .all(|request| request.accuracy.continuous_playback());
        let epoch = self.shared.epoch.load(Ordering::Relaxed);
        let mut slots = self
            .shared
            .slots
            .lock()
            .expect("preview media slots poisoned");
        if rewound {
            // Source timestamps also go backwards during normal reverse playback.
            self.frames.clear();
            self.revision += 1;
        }
        let generation = self.shared.generation.load(Ordering::Relaxed);
        // A frame from the same source can finish between interactive seeks.
        // Across cuts or rewinds, discard both frames and failures from the old set.
        if let Some(completed) = slots.completed.take().filter(|result| {
            !rewound && !sources_changed && result.epoch == epoch && result.generation == generation
        }) {
            match completed.frames {
                Ok(frames) => {
                    self.frames = frames;
                    self.revision += 1;
                    self.error = None;
                }
                Err(error) => self.error = Some(error),
            }
        }
        if changed {
            if rewound || sources_changed || !continuous || !was_continuous {
                self.shared.generation.fetch_add(1, Ordering::Relaxed);
                self.error = None;
            }
            self.requested.clone_from(&requests);
        }
        let generation = self.shared.generation.load(Ordering::Relaxed);
        if sources_changed {
            self.frames
                .retain(|_, (completed, _)| requests.iter().any(|r| r.matches_source(completed)));
        }
        let ready = requests.iter().all(|request| {
            self.frames.get(&request.id).is_some_and(|(completed, _)| {
                // Playback can show the last completed frame. A precise seek,
                // capture, or export must wait for this exact request.
                !request.accuracy.time_accurate()
                    || request.accuracy.realtime_playback()
                    || completed.matches_decode(request)
            })
        });
        let retry_progress = !changed
            && continuous
            && self.error.is_none()
            && slots.pending.is_none()
            && !slots.working
            && self
                .frames
                .values()
                .any(|(_, frame)| frame.is_decode_progress());
        if changed || retry_progress {
            if continuous && !requests.is_empty() {
                shrimply_profiling::increment("Video media / Playback batches requested");
                if slots.pending.is_some() {
                    shrimply_profiling::increment(
                        "Video media / Pending playback batches replaced",
                    );
                }
            }
            slots.pending = Some(Batch {
                decode: DecodeTarget {
                    epoch,
                    generation,
                    reduced_raw: self.reduced_raw,
                },
                requests,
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

    fn request(path: &str) -> Request {
        Request {
            id: Key {
                address: ItemAddress::Video {
                    sequence_path: Vec::new(),
                    track_id: uuid::Uuid::nil(),
                    item_id: uuid::Uuid::from_u128(1),
                },
                plane: Plane::Content,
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
            accuracy: CompositeAccuracy::CONTINUOUS_TIME_ACCURATE,
        }
    }

    #[test]
    fn playback_keeps_independent_ordinary_videos_on_stable_decode_lanes() {
        let mut first = request("first.mp4");
        let mut second = request("second.mp4");
        let ItemAddress::Video { item_id, .. } = &mut second.id.address else {
            unreachable!();
        };
        *item_id = uuid::Uuid::from_u128(2);
        assert_eq!(
            secondary_request(&[first.clone(), second.clone()], 2, None),
            Some(1)
        );
        assert_eq!(
            secondary_request(&[second.clone(), first.clone()], 2, Some(&second.id)),
            Some(0)
        );
        assert_eq!(
            secondary_request(&[first.clone(), second.clone()], 1, Some(&second.id)),
            None
        );
        first.source.file = Asset::new("first.braw");
        assert_eq!(secondary_request(&[first, second], 2, None), None);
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
            assert!(!media.request(vec![clip.clone()], None).unwrap());
            let batch = shared.slots.lock().unwrap().pending.take().unwrap();
            let frames = decode_batch(&batch, &mut cache, &shared, 1);
            shared.slots.lock().unwrap().completed = Some(Completed {
                epoch: batch.decode.epoch,
                generation: batch.decode.generation,
                frames,
            });
            assert!(media.request(vec![clip.clone()], None).unwrap());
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
                .request(vec![request.clone()], Some(request.time))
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
                frames: Ok(HashMap::from([(
                    request.id.clone(),
                    (request.clone(), Frame::Image(frame.clone())),
                )])),
            });
            assert!(
                media
                    .request(vec![request.clone()], Some(request.time))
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
        let later = Time::from_fraction(30, 60);
        request.time = later;
        assert!(!media.request(vec![request.clone()], Some(later)).unwrap());
        let old_generation = shared.generation.load(Ordering::Relaxed);
        let frame = Frame::Image(ImageFrame {
            image: decode::DecodedImage::Raster(Raster::from_rgba8([1, 1], [0; 4]).unwrap()),
            presentation_time: Some(later),
            display_scale: panko::Vec2::ONE,
            decode_progress: false,
        });
        shared.slots.lock().unwrap().completed = Some(Completed {
            epoch: 0,
            generation: old_generation,
            frames: Ok(HashMap::from([(
                request.id.clone(),
                (request.clone(), frame),
            )])),
        });
        request.time = Time::ZERO;
        assert!(
            !media
                .request(vec![request.clone()], Some(Time::ZERO))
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
                .request(vec![request.clone()], Some(Time::ZERO))
                .unwrap()
        );
        let generation = shared.generation.load(Ordering::Relaxed);
        request.time = request.time.saturating_sub(Time::from_fraction(1, 60));
        assert!(
            !media
                .request(vec![request], Some(Time::from_fraction(1, 60)))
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
                .request(vec![request.clone()], Some(Time::ZERO))
                .unwrap()
        );
        let old_generation = shared.generation.load(Ordering::Relaxed);
        shared.slots.lock().unwrap().completed = Some(Completed {
            epoch: 0,
            generation: old_generation,
            frames: Err("decoder failed".into()),
        });

        let mut next = request;
        next.time = Time::from_fraction(1, 60);
        assert_eq!(
            media.request(vec![next.clone()], Some(next.time)),
            Err("decoder failed".into())
        );

        let ItemAddress::Video { item_id, .. } = &mut next.id.address else {
            unreachable!();
        };
        *item_id = uuid::Uuid::from_u128(2);
        next.source.file = Asset::new("second.mp4");
        next.time = Time::ZERO;
        assert!(
            !media
                .request(vec![next.clone()], Some(Time::from_fraction(2, 60)))
                .unwrap()
        );
        let mut slots = shared.slots.lock().unwrap();
        let pending = slots.pending.as_ref().unwrap();
        assert!(pending.requests.as_slice() == std::slice::from_ref(&next));
        assert_ne!(pending.decode.generation, old_generation);
        slots.completed = Some(Completed {
            epoch: 0,
            generation: old_generation,
            frames: Err("late error from the outgoing clip".into()),
        });
        drop(slots);
        assert!(
            !media
                .request(vec![next], Some(Time::from_fraction(3, 60)))
                .unwrap()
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

impl Cached {
    fn matches(&self, source: &Source, snapshot: &AssetSnapshot) -> bool {
        self.snapshot == *snapshot && self.source.matches(source)
    }

    fn source_key(&self) -> String {
        let key = self.snapshot.cache_key();
        match self.snapshot.bound_reader_identity() {
            Some(reader) => format!("{key}:{reader:x}"),
            None => key,
        }
    }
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
                .filter(|batch| batch.decode.epoch == current_epoch);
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
        let previous = secondary.as_ref().and_then(|lane| lane.source.as_ref());
        // Concurrent MediaCodec sessions are still used on Android. Delivering
        // both from this worker keeps their shared image-import queue fed steadily.
        let lane_limit = if cfg!(target_os = "android") {
            1
        } else {
            decoder_limit
        };
        let parallel = secondary_request(&batch.requests, lane_limit, previous);
        let primary_limit = decoder_limit - usize::from(parallel.is_some());
        if let Some(index) = parallel {
            let request = batch.requests.remove(index);
            if !batch.requests.is_empty() {
                shrimply_profiling::increment("Video media / Concurrent decode batches");
            }
            cache.remove(&request.id);
            let lane = secondary.get_or_insert_with(|| DecodeLane::new(shared.clone()));
            if lane.source.is_none() {
                trim_decoders(&mut cache, primary_limit);
            }
            lane.source = Some(request.id.clone());
            lane.jobs
                .send(Some((batch.decode, request)))
                .expect("second preview decoder stopped");
        } else if let Some(lane) = &mut secondary {
            lane.clear();
        }
        let mut result = decode_batch(&batch, &mut cache, &shared, primary_limit);
        if parallel.is_some() {
            let lane = secondary.as_ref().expect("active second decoder");
            let other = lane.results.recv().expect("second preview decoder stopped");
            result = result.and_then(|mut frames| {
                let (request, frame) = other?.expect("second preview decode frame");
                frames.insert(request.id.clone(), (request, frame));
                Ok(frames)
            });
        }
        let mut slots = shared.slots.lock().expect("preview media slots poisoned");
        slots.working = false;
        let wake = if batch.decode.is_current(&shared) {
            if continuous && slots.completed.is_some() {
                shrimply_profiling::increment("Video media / Completed playback batches replaced");
            }
            slots.completed = Some(Completed {
                epoch,
                generation: batch.decode.generation,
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

fn secondary_request(requests: &[Request], limit: usize, previous: Option<&Key>) -> Option<usize> {
    if limit < 2 {
        return None;
    }
    let videos = || {
        requests.iter().enumerate().filter(|(_, request)| {
            request.source.kind == Kind::Video && !request.source.is_raw_video()
        })
    };
    previous
        .and_then(|id| videos().find(|(_, request)| &request.id == id))
        .or_else(|| videos().nth(1))
        .map(|(index, _)| index)
}

// Decode a second independent surface concurrently without moving any codec
// context between threads. Each batch still publishes one coherent set of frames.
type LaneResult = Result<Option<(Request, Frame)>, String>;

struct DecodeLane {
    source: Option<Key>,
    jobs: Sender<Option<(DecodeTarget, Request)>>,
    results: Receiver<LaneResult>,
}

impl DecodeLane {
    fn new(shared: Arc<Shared>) -> Self {
        let (jobs, receive) = mpsc::channel::<Option<(DecodeTarget, Request)>>();
        let (send, results) = mpsc::channel();
        thread::Builder::new()
            .name("preview-media-second".into())
            .spawn(move || {
                let mut cache = HashMap::new();
                while let Ok(batch) = receive.recv() {
                    let result = if let Some((decode, request)) = batch {
                        cache.retain(|key, _| key == &request.id);
                        decode_request(&request, &mut cache, &shared, decode, 1)
                            .map(|frame| Some((request, frame)))
                    } else {
                        cache.clear();
                        Ok(None)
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

    fn clear(&mut self) {
        if self.source.take().is_some() {
            self.jobs
                .send(None)
                .expect("second preview decoder stopped");
            self.results
                .recv()
                .expect("second preview decoder stopped")
                .expect("clear second preview decoder");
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
        // A cut can replace a clip with another instance of the same
        // document. Keep the previous stills until the new batch is bound.
        if active.contains(id) || entry.source.is_still() {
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
    let frames = batch
        .requests
        .iter()
        .map(|request| {
            let frame = decode_request(request, cache, shared, batch.decode, decoder_limit)?;
            Ok((request.id.clone(), (request.clone(), frame)))
        })
        .collect();
    cache.retain(|id, entry| !entry.source.is_still() || active.contains(id));
    frames
}

fn decode_request(
    request: &Request,
    cache: &mut HashMap<Key, Cached>,
    shared: &Shared,
    decode: DecodeTarget,
    decoder_limit: usize,
) -> Result<Frame, String> {
    if !decode.is_current(shared) {
        return Err("preview request cancelled".into());
    }
    load(request, cache, shared, decode, decoder_limit).map_err(|error| {
        format!(
            "Could not render {}: {error}",
            request.source.file.path().display()
        )
    })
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
    decode: DecodeTarget,
    decoder_limit: usize,
) -> Result<Frame, String> {
    let source = &request.source;
    let snapshot = source.file.snapshot()?;
    if cache
        .get(&request.id)
        .is_some_and(|entry| !entry.matches(source, &snapshot))
    {
        cache.remove(&request.id);
    }
    if !cache.contains_key(&request.id) {
        // Raster pixels, parsed SVGs and layered documents are shared via
        // Arc. Never share temporal decoder state between clip addresses.
        let mut frame = None;
        if source.is_still() {
            frame = cache
                .values()
                .find(|cached| {
                    cached.matches(source, &snapshot) && matches!(cached.frame, Some((_, _, Ok(_))))
                })
                .and_then(|cached| cached.frame.clone());
        }
        cache.insert(
            request.id.clone(),
            Cached {
                source: source.clone(),
                snapshot,
                decoder: None,
                animation: None,
                last_used: Instant::now(),
                frame,
            },
        );
    }
    let entry = cache.get(&request.id).expect("preview cache inserted");
    if let Some((time, accuracy, frame)) = &entry.frame
        && (source.is_still()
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
                let reduced_raw = decode.reduced_raw
                    && source.is_raw_video()
                    && !source.native_pixels
                    && request.id.plane == Plane::Content;
                if entry.decoder.is_none() {
                    entry.decoder = Some(decode::Decoder::new(
                        &entry.snapshot,
                        source.track,
                        shared.epoch.clone(),
                        decode.epoch,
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
                        decode.generation,
                    )?;
                let (presentation_time, image, decode_progress) = match image {
                    Some((presentation_time, image, decode_progress)) => {
                        (Some(presentation_time), image, decode_progress)
                    }
                    None if request.id.plane == Plane::Alpha => (
                        None,
                        decode::DecodedImage::Raster(Raster::from_rgba8([1, 1], [0; 4])?),
                        false,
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
                    decode_progress,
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
                    decode_progress: false,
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
                        &entry.source_key(),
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
                        decode_progress: false,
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
                    decode_progress: false,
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
                source_key: entry.source_key(),
            }),
        };
        entry.snapshot.ensure_current()?;
        Ok(frame)
    })();
    // A stable bad source must report its error, not reopen FFmpeg on every
    // paint. A new request or asset snapshot can retry; cancellation is not cached.
    // A superseded seek cannot publish its batch, but a successfully
    // decoded still remains valid for this exact asset snapshot.
    if decode.is_current(shared) || (source.is_still() && result.is_ok()) {
        if result.is_err() {
            entry.decoder = None;
        }
        if !result.as_ref().is_ok_and(Frame::is_decode_progress) {
            entry.frame = Some((request.time, request.accuracy, result.clone()));
        }
    }
    result
}
