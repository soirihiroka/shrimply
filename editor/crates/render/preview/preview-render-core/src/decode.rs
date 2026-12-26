use ffmpeg_next::format::Pixel;
use ika::image::Raster;
use panko_core::Time;
use shrimply_preview_provider_nori::accuracy::CompositeAccuracy;
use shrimply_project_document::project::AssetSnapshot;
#[cfg(not(target_os = "android"))]
use shrimply_video_decoder::DecoderBackend;
use shrimply_video_decoder::{
    DecodeControl, DecodeMode, DecodeOutcome, DecodedVisual, RgbFrameConverter, VideoDecoderSession,
};
use shrimply_visual_frame::VideoFrame;
use std::{
    collections::VecDeque,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64},
    },
};

#[derive(Clone)]
pub enum DecodedImage {
    Raster(Raster),
    Video(Arc<VideoFrame>),
}

impl DecodedImage {
    pub fn size(&self) -> [u32; 2] {
        match self {
            Self::Raster(image) => image.size(),
            Self::Video(video) => [video.native().width(), video.native().height()],
        }
    }

    pub fn width(&self) -> i32 {
        self.size()[0] as i32
    }

    pub fn height(&self) -> i32 {
        self.size()[1] as i32
    }

    pub fn source(&self, still: bool) -> crate::Source {
        match self {
            Self::Raster(image) if still => crate::Source::Image(image.clone()),
            Self::Raster(image) => crate::Source::RasterFrame(image.clone()),
            Self::Video(video) => crate::Source::Video(video.clone()),
        }
    }
}

#[cfg(target_os = "android")]
const SCRUB_CACHE_BYTES_PER_DECODER: u64 = 32 * 1024 * 1024;
#[cfg(not(target_os = "android"))]
const SCRUB_CACHE_BYTES_PER_DECODER: u64 = 128 * 1024 * 1024;
// Retained hardware surfaces also consume slots in the codec's native frame pool.
#[cfg(target_os = "android")]
const SCRUB_CACHE_FRAME_LIMIT: usize = 4;
#[cfg(not(target_os = "android"))]
const SCRUB_CACHE_FRAME_LIMIT: usize = 8;
#[cfg(target_os = "android")]
const PREFETCH_AHEAD_FRAMES: usize = 2;
#[cfg(not(target_os = "android"))]
const PREFETCH_AHEAD_FRAMES: usize = 7;
#[cfg(target_os = "android")]
const ENTRY_CACHE_FRAMES: usize = 1;
#[cfg(not(target_os = "android"))]
const ENTRY_CACHE_FRAMES: usize = 3;
#[cfg(target_os = "android")]
const ANDROID_DECODER_POOL_IMAGES: u32 = SCRUB_CACHE_FRAME_LIMIT as u32 + 6;

pub(super) enum ImageOutcome {
    Frame(Time, DecodedImage, bool),
    None,
    Superseded,
}

struct CachedFrame {
    start: Time,
    end: Time,
    image: DecodedImage,
    bytes: u64,
    content_accurate: bool,
    prefetched: bool,
}

#[derive(Clone, Copy)]
struct PlaybackTarget {
    time: Time,
    accuracy: CompositeAccuracy,
    generation: u64,
    advancing: bool,
}

pub struct Decoder {
    session: VideoDecoderSession,
    scaler: Option<RgbFrameConverter>,
    current: Option<(DecodedVisual, DecodedImage)>,
    cancellation: DecodeControl,
    entry_frames: Vec<CachedFrame>,
    history: VecDeque<CachedFrame>,
    history_bytes: u64,
    playback_target: Option<PlaybackTarget>,
    reduced_raw: bool,
}

impl Decoder {
    pub fn new(
        snapshot: &AssetSnapshot,
        track: u32,
        cancellation: Arc<AtomicU64>,
        epoch: u64,
        reduced_raw: bool,
        retired: Option<Arc<AtomicBool>>,
    ) -> Result<Self, String> {
        let mut cancellation = DecodeControl::new(epoch, cancellation);
        if let Some(retired) = retired {
            cancellation = cancellation.with_retired(retired);
        }
        let open = if reduced_raw {
            VideoDecoderSession::open_preview
        } else {
            VideoDecoderSession::open_preferred
        };
        let session = open(
            snapshot,
            track,
            |_parameters: &ffmpeg_next::codec::Parameters| {
                #[cfg(target_os = "android")]
                {
                    ika_video_render::android_image::decoder_backend(ANDROID_DECODER_POOL_IMAGES)
                }
                #[cfg(not(target_os = "android"))]
                {
                    DecoderBackend::hardware_for_readback(_parameters)
                }
            },
            Some(cancellation.clone()),
        )?;
        Ok(Self {
            session,
            scaler: None,
            current: None,
            cancellation,
            entry_frames: Vec::new(),
            history: VecDeque::new(),
            history_bytes: 0,
            playback_target: None,
            reduced_raw,
        })
    }

    pub(super) fn cached_frames(&self) -> impl Iterator<Item = (Time, Time, &DecodedImage, bool)> {
        self.entry_frames
            .iter()
            .chain(self.history.iter())
            .map(|f| (f.start, f.end, &f.image, f.content_accurate))
    }

    pub(super) fn sync_playback_target(
        &mut self,
        time: Time,
        accuracy: CompositeAccuracy,
        generation: u64,
    ) {
        if !accuracy.continuous_playback() {
            return;
        }
        let advancing = self
            .playback_target
            .filter(|prev| prev.generation == generation)
            .is_some_and(|prev| time > prev.time || (time == prev.time && prev.advancing));
        self.playback_target = Some(PlaybackTarget {
            time,
            accuracy,
            generation,
            advancing,
        });
    }

    // Use the decoder's verified PTS intervals, including variable-rate video.
    // Keep the displayed frame in the existing bounded history. Speculation must
    // never evict it and force a backwards seek on the next clock tick.
    pub(super) fn prefetch(
        &mut self,
        latest: &Arc<AtomicU64>,
        generation: u64,
        at_cut: bool,
        allow_frames: bool,
        idle: impl Fn() -> bool,
        mut on_frame: impl FnMut(&Self),
    ) -> Result<(), String> {
        let Some(target) = self.playback_target.filter(|p| p.generation == generation) else {
            return Ok(());
        };
        let needs_entry_tail = self
            .entry_frames
            .iter()
            .any(|e| e.start <= target.time && target.time < e.end)
            && self
                .entry_frames
                .last()
                .is_some_and(|last| !self.history.iter().any(|f| f.start == last.end));
        if (!at_cut && !target.advancing && !needs_entry_tail)
            || self.cancellation.superseded()
            || !idle()
        {
            return Ok(());
        }
        self.session.prefetch_raw_packet()?;
        if !allow_frames {
            return Ok(());
        }
        // If we just hit the retained entry frame after a loop/cut, seek the
        // decoder to `entry_frame.end` so subsequent frames are already decoded.
        for _ in 0..PREFETCH_AHEAD_FRAMES {
            if !idle() || self.cancellation.superseded() {
                break;
            }
            let current_pos = self
                .history
                .iter()
                .rposition(|f| f.start <= target.time && target.time < f.end);
            let next = if let Some(current) = current_pos {
                let protected = self.history.range(current..);
                let ahead = protected.len().saturating_sub(1);
                let Some(next) = self.session.next_frame_time() else {
                    break;
                };
                if ahead >= PREFETCH_AHEAD_FRAMES
                    || self.history.back().is_none_or(|f| {
                        f.end != next
                            || f.bytes + protected.map(|f| f.bytes).sum::<u64>()
                                > SCRUB_CACHE_BYTES_PER_DECODER
                    })
                {
                    break;
                }
                next
            } else if self
                .entry_frames
                .iter()
                .any(|e| e.start <= target.time && target.time < e.end)
                && let Some(last_entry) = self.entry_frames.last()
            {
                if let Some(tail_start) =
                    self.history.iter().rposition(|f| f.start == last_entry.end)
                {
                    let protected = self.history.range(tail_start..);
                    let ahead = protected.len();
                    let Some(next) = self.session.next_frame_time() else {
                        break;
                    };
                    if ahead >= PREFETCH_AHEAD_FRAMES
                        || self.history.back().is_none_or(|f| {
                            f.end != next
                                || f.bytes + protected.map(|f| f.bytes).sum::<u64>()
                                    > SCRUB_CACHE_BYTES_PER_DECODER
                        })
                    {
                        break;
                    }
                    next
                } else {
                    if self
                        .history
                        .front()
                        .is_some_and(|f| f.start > last_entry.end)
                    {
                        self.history.clear();
                        self.history_bytes = 0;
                        on_frame(self);
                    }
                    last_entry.end
                }
            } else {
                break;
            };
            match self.image(next, target.accuracy, latest, generation, || {})? {
                ImageOutcome::Frame(_, _, false) => {
                    self.playback_target = Some(target);
                }
                ImageOutcome::Frame(_, _, true) | ImageOutcome::None => {
                    self.playback_target = Some(target);
                    break;
                }
                ImageOutcome::Superseded => break,
            }
            if let Some(f) = self.history.back_mut().filter(|f| f.start == next) {
                f.prefetched = true;
            } else {
                break;
            }
            shrimply_profiling::increment("Video decode / Frames decoded ahead");
            on_frame(self);
        }
        Ok(())
    }

    pub(super) fn image(
        &mut self,
        time: Time,
        accuracy: CompositeAccuracy,
        latest: &Arc<AtomicU64>,
        generation: u64,
        on_history_cleared: impl FnOnce(),
    ) -> Result<ImageOutcome, String> {
        let control = DecodeControl::new(generation, latest.clone());
        if self.cancellation.superseded() || control.superseded() {
            self.playback_target = None;
            return Ok(ImageOutcome::Superseded);
        }
        let previous = self
            .playback_target
            .take()
            .filter(|prev| prev.generation == generation);
        let advancing = previous.as_ref().is_some_and(|prev| time > prev.time);
        if accuracy.continuous_playback() {
            self.playback_target = Some(PlaybackTarget {
                time,
                accuracy,
                generation,
                advancing,
            });
        }
        if let Some(cached) = self.history.iter_mut().find(|f| {
            f.start <= time && time < f.end && (f.content_accurate || !accuracy.content_accurate())
        }) {
            if std::mem::take(&mut cached.prefetched) {
                shrimply_profiling::increment("Video decode / Prefetched frames used");
            }
            return Ok(ImageOutcome::Frame(
                cached.start,
                cached.image.clone(),
                false,
            ));
        }
        if let Some(entry) = self.entry_frames.iter().find(|f| {
            f.start <= time && time < f.end && (f.content_accurate || !accuracy.content_accurate())
        }) {
            shrimply_profiling::increment("Video decode / Prefetched frames used");
            return Ok(ImageOutcome::Frame(entry.start, entry.image.clone(), false));
        }
        let mode = if accuracy.continuous_playback() {
            if accuracy.content_accurate() {
                DecodeMode::ContinuousAccurate
            } else if advancing && previous.is_some_and(|prev| prev.advancing) {
                DecodeMode::ContinuousProgress
            } else {
                DecodeMode::Continuous
            }
        } else if accuracy.local_scrub() && !accuracy.content_accurate() {
            DecodeMode::LocalScrub
        } else if accuracy.time_accurate() {
            DecodeMode::Accurate
        } else {
            DecodeMode::BestEffort
        };
        let trail_limit =
            if !cfg!(target_os = "android") && mode.time_accurate() && !mode.continuous() {
                // Release stale history surfaces (including shared ready_videos refs)
                // before a distant/backward seek so retained GOP trail frames stay
                // strictly within the codec's native hardware surface pool.
                let outside_history = self.history.front().is_some_and(|first| time < first.start)
                    || self
                        .history
                        .back()
                        .is_some_and(|last| time > last.end.saturating_add(Time::from_seconds(1)));
                if outside_history {
                    self.history.clear();
                    self.history_bytes = 0;
                    on_history_cleared();
                }
                let retained = self.history.len() + self.entry_frames.len();
                SCRUB_CACHE_FRAME_LIMIT
                    .saturating_sub(1)
                    .saturating_sub(retained)
            } else {
                0
            };
        self.session.set_exact_trail_limit(trail_limit);
        let (frame, progress) = match self.session.frame(
            time,
            self.current.as_ref().map(|(frame, _)| frame.clone()),
            [Some(&self.cancellation), Some(&control)],
            mode,
        )? {
            DecodeOutcome::Frame(Some(frame)) => (frame, false),
            DecodeOutcome::Progress(frame) => (frame, true),
            DecodeOutcome::Frame(None) => return Ok(ImageOutcome::None),
            DecodeOutcome::Superseded(_) => {
                self.playback_target = None;
                return Ok(ImageOutcome::Superseded);
            }
        };
        #[cfg(target_os = "android")]
        if frame.1.native().format() == Pixel::MEDIACODEC {
            let _measurement = shrimply_profiling::measure("Video decode / Prepare hardware image");
            frame
                .1
                .prepare_android(|| self.cancellation.superseded() || control.superseded())?;
        }
        let image = if let Some(((_, prev), image)) = &self.current
            && Arc::ptr_eq(prev, &frame.1)
        {
            image.clone()
        } else {
            self.image_for_frame(&frame.1)?
        };
        // Non-RAW decoders always output full native resolution regardless of mode.
        let content_accurate = !self.reduced_raw || !mode.allow_reduced_resolution();
        for (start, end, trail_video) in self.session.take_exact_trail() {
            // Avoid synchronous CPU swscale work on speculative trail frames.
            let native = trail_video.native();
            if is_hardware_format(native.format()) || is_direct_software_frame(native) {
                let trail_image = DecodedImage::Video(trail_video);
                self.cache_interval(start, end, &trail_image, content_accurate);
            }
        }
        self.cache_frame(frame.0, &image, content_accurate);
        let position = frame.0;
        self.current = Some((frame, image.clone()));
        Ok(ImageOutcome::Frame(position, image, progress))
    }

    fn cache_frame(&mut self, start: Time, image: &DecodedImage, content_accurate: bool) {
        let Some(end) = self.session.next_frame_time().filter(|end| *end > start) else {
            return;
        };
        self.cache_interval(start, end, image, content_accurate);
    }

    fn cache_interval(
        &mut self,
        start: Time,
        end: Time,
        image: &DecodedImage,
        content_accurate: bool,
    ) {
        if let Some(existing) = self.history.iter().position(|c| c.start == start) {
            if !content_accurate || self.history[existing].content_accurate {
                return;
            }
            self.history_bytes -= self.history.remove(existing).expect("cached entry").bytes;
        }
        let bytes = match image {
            DecodedImage::Video(frame) => frame.bytes(),
            DecodedImage::Raster(raster) => raster.byte_size() as u64,
        };
        if bytes > SCRUB_CACHE_BYTES_PER_DECODER {
            return;
        }
        while self.history_bytes + bytes > SCRUB_CACHE_BYTES_PER_DECODER
            || self.history.len() >= SCRUB_CACHE_FRAME_LIMIT
        {
            self.history_bytes -= self.history.pop_front().expect("scrub cache frame").bytes;
        }
        let entry = CachedFrame {
            start,
            end,
            image: image.clone(),
            bytes,
            content_accurate,
            prefetched: false,
        };
        if self
            .entry_frames
            .first()
            .is_some_and(|first| start < first.start)
        {
            self.entry_frames.clear();
        }
        if let Some(existing) = self.entry_frames.iter_mut().find(|e| e.start == start) {
            if content_accurate && !existing.content_accurate {
                existing.image = entry.image.clone();
                existing.content_accurate = true;
            }
        } else if self.entry_frames.len() < ENTRY_CACHE_FRAMES
            && self
                .entry_frames
                .last()
                .is_none_or(|last| last.end == start)
        {
            self.entry_frames.push(CachedFrame {
                start: entry.start,
                end: entry.end,
                image: entry.image.clone(),
                bytes: entry.bytes,
                content_accurate: entry.content_accurate,
                prefetched: false,
            });
        }
        self.history.push_back(entry);
        self.history_bytes += bytes;
    }

    fn image_for_frame(&mut self, source: &Arc<VideoFrame>) -> Result<DecodedImage, String> {
        let frame = source.native();
        if is_hardware_format(frame.format()) {
            shrimply_profiling::increment("Video decode / Hardware frames for preview");
            return Ok(DecodedImage::Video(source.clone()));
        }
        #[cfg(target_os = "android")]
        if self.session.uses_mediacodec() {
            shrimply_profiling::increment("Video decode / MediaCodec buffer frames for preview");
            if frame.format() == Pixel::NV12 {
                return Ok(DecodedImage::Video(source.clone()));
            }
            return self.raster(source);
        }
        shrimply_profiling::increment("Video decode / Software frames for preview");
        // Upload supported software planes directly. Negative strides need
        // swscale's bottom-up handling before exposing byte slices.
        if is_direct_software_frame(frame) {
            return Ok(DecodedImage::Video(source.clone()));
        }
        self.raster(source)
    }

    fn raster(&mut self, source: &VideoFrame) -> Result<DecodedImage, String> {
        let frame = source.native();
        let scaler = match &mut self.scaler {
            Some(scaler) => scaler,
            empty @ None => empty.insert(RgbFrameConverter::new(Pixel::RGBA)?),
        };
        let pixels = scaler.rgba_arc(frame, 0)?;
        Raster::from_rgba8([frame.width(), frame.height()], pixels).map(DecodedImage::Raster)
    }
}

fn is_hardware_format(format: Pixel) -> bool {
    matches!(
        format,
        Pixel::CUDA
            | Pixel::QSV
            | Pixel::AMF_SURFACE
            | Pixel::D3D11
            | Pixel::VAAPI
            | Pixel::VULKAN
            | Pixel::VIDEOTOOLBOX
            | Pixel::MEDIACODEC
    )
}

fn is_direct_software_frame(frame: &ffmpeg_next::frame::Video) -> bool {
    matches!(
        (frame.format(), frame.planes()),
        (Pixel::YUV420P, 3) | (Pixel::UYVY422, 1)
    ) && !frame.is_interlaced()
        && (0..frame.planes()).all(|i| i32::try_from(frame.stride(i)).is_ok())
}
