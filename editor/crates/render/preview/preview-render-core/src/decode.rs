use ffmpeg_next::{self as ffmpeg, util::format::pixel::Pixel};
use ika::image::Raster;
use panko_core::Time;
use shrimply_preview_provider_nori::accuracy::CompositeAccuracy;
use shrimply_project_document::project::AssetSnapshot;
use shrimply_video_decoder::RgbFrameConverter;
use shrimply_video_decoder::{
    DecodeControl, DecodeMode, DecodeOutcome, DecodedVisual, DecoderBackend, VideoDecoderSession,
};
use shrimply_visual_frame::VideoFrame;
use std::{
    collections::VecDeque,
    sync::{Arc, atomic::AtomicU64},
};

#[derive(Clone)]
pub enum DecodedImage {
    Raster(Raster),
    #[cfg(any(
        target_os = "linux",
        windows,
        target_os = "macos",
        target_os = "android"
    ))]
    Video(Arc<VideoFrame>),
}

impl DecodedImage {
    pub fn width(&self) -> i32 {
        match self {
            Self::Raster(image) => image.size()[0] as i32,
            #[cfg(any(
                target_os = "linux",
                windows,
                target_os = "macos",
                target_os = "android"
            ))]
            Self::Video(video) => video.native().width() as i32,
        }
    }
    pub fn height(&self) -> i32 {
        match self {
            Self::Raster(image) => image.size()[1] as i32,
            #[cfg(any(
                target_os = "linux",
                windows,
                target_os = "macos",
                target_os = "android"
            ))]
            Self::Video(video) => video.native().height() as i32,
        }
    }
    pub fn source(&self) -> crate::Source {
        match self {
            Self::Raster(image) => crate::Source::Image(image.clone()),
            #[cfg(any(
                target_os = "linux",
                windows,
                target_os = "macos",
                target_os = "android"
            ))]
            Self::Video(video) => crate::Source::Video(video.clone()),
        }
    }
}

const RGBA_CHANNELS: usize = 4;
const SCRUB_CACHE_BYTES_PER_DECODER: u64 = 32 * 1024 * 1024;
// Retained hardware surfaces also consume slots in the codec's native frame pool.
const SCRUB_CACHE_FRAME_LIMIT: usize = 4;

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
        let session = if reduced_raw {
            VideoDecoderSession::open_preview(
                snapshot,
                track,
                select_backend,
                Some(cancellation.clone()),
            )
        } else {
            VideoDecoderSession::open_preferred(
                snapshot,
                track,
                select_backend,
                Some(cancellation.clone()),
            )
        }?;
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
        let previous_target = self
            .playback_target
            .take()
            .filter(|previous| previous.generation == generation);
        let advancing = previous_target
            .as_ref()
            .is_some_and(|previous| time > previous.time);
        if accuracy.continuous_playback() && !accuracy.content_accurate() {
            self.playback_target = Some(PlaybackTarget {
                time,
                generation,
                advancing,
            });
        }
        if let Some(cached) = self.history.iter().find(|frame| {
            frame.start <= time
                && time < frame.end
                && (frame.content_accurate || !accuracy.content_accurate())
        }) {
            return Ok(Some((cached.start, cached.image.clone(), false)));
        }
        let mode = if accuracy.continuous_playback() {
            if accuracy.content_accurate() {
                DecodeMode::ContinuousAccurate
            } else if advancing && previous_target.is_some_and(|previous| previous.advancing) {
                // Two advances distinguish forward playback from an isolated
                // upward wrap in a reversed clip.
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
        let outcome = self.session.frame(
            time,
            self.current.as_ref().map(|(frame, _)| frame.clone()),
            [Some(&self.cancellation), Some(&control)],
            mode,
        )?;
        let (frame, progress) = match outcome {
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
        let image = if let Some(((_, previous), image)) = &self.current
            && Arc::ptr_eq(previous, &frame.1)
        {
            image.clone()
        } else {
            self.image_for_frame(&frame.1)?
        };
        if let Some(end) = self.session.next_frame_time().filter(|end| *end > frame.0) {
            let content_accurate = !mode.allow_reduced_resolution();
            let should_insert = match self
                .history
                .iter()
                .position(|cached| cached.start == frame.0)
            {
                Some(existing) if content_accurate && !self.history[existing].content_accurate => {
                    let old = self
                        .history
                        .remove(existing)
                        .expect("existing scrub cache entry");
                    self.history_bytes -= old.bytes;
                    true
                }
                Some(_) => false,
                None => true,
            };
            if should_insert {
                let bytes = u64::try_from(image.width()).expect("positive image width")
                    * u64::try_from(image.height()).expect("positive image height")
                    * RGBA_CHANNELS as u64;
                #[cfg(target_os = "android")]
                let bytes = match &image {
                    DecodedImage::Video(frame) => frame.bytes(),
                    DecodedImage::Raster(_) => bytes,
                };
                if bytes <= SCRUB_CACHE_BYTES_PER_DECODER {
                    while self.history_bytes + bytes > SCRUB_CACHE_BYTES_PER_DECODER
                        || self.history.len() >= SCRUB_CACHE_FRAME_LIMIT
                    {
                        let old = self
                            .history
                            .pop_front()
                            .expect("scrub cache accounts for retained frames");
                        self.history_bytes -= old.bytes;
                    }
                    self.history.push_back(CachedFrame {
                        start: frame.0,
                        end,
                        image: image.clone(),
                        bytes,
                        content_accurate,
                    });
                    self.history_bytes += bytes;
                }
            }
        }
        let position = frame.0;
        self.current = Some((frame, image.clone()));
        Ok(Some((position, image, progress)))
    }

    fn image_for_frame(&mut self, source: &Arc<VideoFrame>) -> Result<DecodedImage, String> {
        if matches!(
            source.native().format(),
            Pixel::CUDA | Pixel::VAAPI | Pixel::VULKAN | Pixel::VIDEOTOOLBOX | Pixel::MEDIACODEC
        ) {
            shrimply_profiling::increment("Video decode / Hardware frames for preview");
            return Ok(DecodedImage::Video(source.clone()));
        }
        shrimply_profiling::increment("Video decode / Software frames for preview");
        let frame = source.native();
        let scaler = match &mut self.scaler {
            Some(scaler) => scaler,
            empty @ None => empty.insert(RgbFrameConverter::new(Pixel::RGBA)?),
        };
        let pixels = scaler.rgba(frame, 0)?;
        Raster::from_rgba8([frame.width(), frame.height()], pixels).map(DecodedImage::Raster)
    }
}

fn select_backend(_parameters: &ffmpeg::codec::Parameters) -> Result<DecoderBackend, String> {
    #[cfg(target_os = "android")]
    {
        android_decoder_backend()
    }
    #[cfg(any(target_os = "linux", windows))]
    {
        ika_video_render::decoder_backend(Some(_parameters))
    }
    #[cfg(target_os = "macos")]
    {
        DecoderBackend::videotoolbox()
    }
}

#[cfg(target_os = "android")]
pub(crate) fn android_decoder_backend() -> Result<DecoderBackend, String> {
    // Keep space for the session's current, lookahead and in-flight frames.
    const DECODER_WORKING_FRAMES: usize = 4;
    ika_video_render::decoder_backend((SCRUB_CACHE_FRAME_LIMIT + DECODER_WORKING_FRAMES) as u32)
}
