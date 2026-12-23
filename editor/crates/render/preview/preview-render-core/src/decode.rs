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
    sync::{Arc, atomic::AtomicU64},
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

const SCRUB_CACHE_BYTES_PER_DECODER: u64 = 32 * 1024 * 1024;
// Retained hardware surfaces also consume slots in the codec's native frame pool.
const SCRUB_CACHE_FRAME_LIMIT: usize = 4;
#[cfg(target_os = "android")]
const ANDROID_DECODER_POOL_IMAGES: u32 = SCRUB_CACHE_FRAME_LIMIT as u32 + 6;

struct CachedFrame {
    start: Time,
    end: Time,
    image: DecodedImage,
    bytes: u64,
    content_accurate: bool,
}

struct PlaybackTarget {
    time: Time,
    generation: u64,
    advancing: bool,
}

pub struct Decoder {
    session: VideoDecoderSession,
    scaler: Option<RgbFrameConverter>,
    current: Option<(DecodedVisual, DecodedImage)>,
    cancellation: DecodeControl,
    history: VecDeque<CachedFrame>,
    history_bytes: u64,
    playback_target: Option<PlaybackTarget>,
}

impl Decoder {
    pub fn new(
        snapshot: &AssetSnapshot,
        track: u32,
        cancellation: Arc<AtomicU64>,
        epoch: u64,
        reduced_raw: bool,
    ) -> Result<Self, String> {
        let cancellation = DecodeControl::new(epoch, cancellation);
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
            history: VecDeque::new(),
            history_bytes: 0,
            playback_target: None,
        })
    }

    pub(crate) fn discard_frames(&mut self) {
        self.current = None;
        self.history.clear();
        self.history_bytes = 0;
        self.playback_target = None;
    }

    pub(super) fn prefetch(&mut self, generation: u64) -> Result<(), String> {
        if self
            .playback_target
            .as_ref()
            .is_some_and(|p| p.generation == generation && p.advancing)
            && !self.cancellation.superseded()
        {
            self.session.prefetch_raw_packet()?;
        }
        Ok(())
    }

    pub fn image(
        &mut self,
        time: Time,
        accuracy: CompositeAccuracy,
        latest: &Arc<AtomicU64>,
        generation: u64,
    ) -> Result<Option<(Time, DecodedImage, bool)>, String> {
        let control = DecodeControl::new(generation, latest.clone());
        if self.cancellation.superseded() || control.superseded() {
            self.playback_target = None;
            return Err("preview request superseded".into());
        }
        let previous = self
            .playback_target
            .take()
            .filter(|prev| prev.generation == generation);
        let advancing = previous.as_ref().is_some_and(|prev| time > prev.time);
        if accuracy.continuous_playback() {
            self.playback_target = Some(PlaybackTarget {
                time,
                generation,
                advancing,
            });
        }
        if let Some(cached) = self.history.iter().find(|f| {
            f.start <= time && time < f.end && (f.content_accurate || !accuracy.content_accurate())
        }) {
            return Ok(Some((cached.start, cached.image.clone(), false)));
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
        let (frame, progress) = match self.session.frame(
            time,
            self.current.as_ref().map(|(frame, _)| frame.clone()),
            [Some(&self.cancellation), Some(&control)],
            mode,
        )? {
            DecodeOutcome::Frame(Some(frame)) => (frame, false),
            DecodeOutcome::Progress(frame) => (frame, true),
            DecodeOutcome::Frame(None) => return Ok(None),
            DecodeOutcome::Superseded(_) => {
                self.playback_target = None;
                return Err("preview request superseded".into());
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
        self.cache_frame(frame.0, &image, !mode.allow_reduced_resolution());
        let position = frame.0;
        self.current = Some((frame, image.clone()));
        Ok(Some((position, image, progress)))
    }

    fn cache_frame(&mut self, start: Time, image: &DecodedImage, content_accurate: bool) {
        let Some(end) = self.session.next_frame_time().filter(|end| *end > start) else {
            return;
        };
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
        self.history.push_back(CachedFrame {
            start,
            end,
            image: image.clone(),
            bytes,
            content_accurate,
        });
        self.history_bytes += bytes;
    }

    fn image_for_frame(&mut self, source: &Arc<VideoFrame>) -> Result<DecodedImage, String> {
        let frame = source.native();
        if matches!(
            frame.format(),
            Pixel::CUDA
                | Pixel::QSV
                | Pixel::AMF_SURFACE
                | Pixel::D3D11
                | Pixel::VAAPI
                | Pixel::VULKAN
                | Pixel::VIDEOTOOLBOX
                | Pixel::MEDIACODEC
        ) {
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
        if matches!(
            (frame.format(), frame.planes()),
            (Pixel::YUV420P, 3) | (Pixel::UYVY422, 1)
        ) && !frame.is_interlaced()
            && (0..frame.planes()).all(|i| i32::try_from(frame.stride(i)).is_ok())
        {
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
