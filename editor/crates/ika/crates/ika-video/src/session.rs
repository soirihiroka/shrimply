use std::collections::VecDeque;
use std::ptr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use crate::backend::DecoderBackend;
use crate::math::{
    frame_time, rational_to_fraction, source_time_to_stream_timestamp, ticks_to_time,
    ticks_to_time_saturating,
};
use ffmpeg::sys;
use ffmpeg_next as ffmpeg;
use panko_core::Time;
use shrimply_asset::AssetSnapshot;
use shrimply_visual_frame::VideoFrame;

use crate::{LOCAL_FORWARD_DECODE_SECONDS, MAX_NONADVANCING_FRAMES};

const PLAYBACK_DECODE_BUDGET: Duration = Duration::from_millis(8);
const PLAYBACK_RESTART_INTERVAL: Duration = Duration::from_secs(1);

#[derive(Clone)]
pub struct DecodeControl {
    generation: u64,
    latest_generation: Arc<AtomicU64>,
    retired: Option<Arc<std::sync::atomic::AtomicBool>>,
}

impl DecodeControl {
    pub fn new(generation: u64, latest_generation: Arc<AtomicU64>) -> Self {
        Self {
            generation,
            latest_generation,
            retired: None,
        }
    }

    pub fn with_retired(mut self, retired: Arc<std::sync::atomic::AtomicBool>) -> Self {
        self.retired = Some(retired);
        self
    }

    pub fn superseded(&self) -> bool {
        self.latest_generation.load(Ordering::Acquire) != self.generation
            || self
                .retired
                .as_ref()
                .is_some_and(|retired| retired.load(Ordering::Acquire))
    }
}

pub type DecodedVisual = (Time, Arc<VideoFrame>);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DecodeMode {
    BestEffort,
    Accurate,
    Continuous,
    ContinuousAccurate,
    /// The interactive preview can show progress and schedule the unfinished request again.
    ContinuousProgress,
    LocalScrub,
}

impl DecodeMode {
    pub const fn time_accurate(self) -> bool {
        !matches!(self, Self::BestEffort)
    }

    pub const fn continuous(self) -> bool {
        matches!(
            self,
            Self::Continuous | Self::ContinuousAccurate | Self::ContinuousProgress
        )
    }

    pub const fn allow_reduced_resolution(self) -> bool {
        matches!(
            self,
            Self::BestEffort | Self::Continuous | Self::ContinuousProgress | Self::LocalScrub
        )
    }
}

pub type DecodeControls<'a> = [Option<&'a DecodeControl>; 2];

pub enum DecodeOutcome {
    Frame(Option<DecodedVisual>),
    Progress(DecodedVisual),
    Superseded(Option<DecodedVisual>),
}

struct DecodeRequestState {
    target: Time,
    best_before: Option<DecodedVisual>,
}

pub struct VideoDecoderSession(Session);

enum OpenMode {
    Strict,
    Preferred,
    Preview,
}

enum Session {
    Ffmpeg(Box<FfmpegSession>),
    Braw(Box<crate::braw::BrawSession>),
    #[cfg(any(target_os = "linux", target_os = "macos", windows))]
    Vendor(Box<crate::vendor::VendorSession>),
}

static HW_FALLBACK_GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Monotonic counter incremented whenever FFmpeg had a hardware decode context
/// attached (e.g. CUDA/NVDEC) but fell back to a software frame (typically VRAM OOM).
pub fn hw_fallback_generation() -> u64 {
    HW_FALLBACK_GENERATION.load(std::sync::atomic::Ordering::Acquire)
}

pub fn braw_uses_sdk_sidecar(source: &AssetSnapshot) -> bool {
    #[cfg(any(target_os = "linux", target_os = "macos", windows))]
    {
        !source.asset().has_bound_reader()
            && source.path().with_extension("sidecar").is_file()
            && crate::vendor::worker_provider("braw").is_some()
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    {
        let _ = source;
        false
    }
}

pub(crate) fn is_superseded(controls: DecodeControls<'_>) -> bool {
    controls.iter().flatten().any(|c| c.superseded())
}

pub(crate) struct IndexedCursor {
    pub next: u64,
    frames: u64,
    rate: panko_core::Fraction,
}

impl IndexedCursor {
    pub(crate) fn new(frames: u64, rate: panko_core::Fraction) -> Self {
        Self {
            next: 0,
            frames,
            rate,
        }
    }

    pub(crate) fn frame_rate(&self) -> panko_core::Fraction {
        self.rate
    }

    pub(crate) fn duration(&self) -> Option<Time> {
        panko_core::time_from_frame(self.frames, self.rate)
    }

    pub(crate) fn next_frame_time(&self) -> Option<Time> {
        (self.next < self.frames)
            .then(|| panko_core::time_from_frame(self.next, self.rate))
            .flatten()
    }

    pub(crate) fn seek(&mut self, time: Time) {
        self.next = time.as_frame(self.rate);
    }

    pub(crate) fn cached_hit(
        &mut self,
        index: u64,
        cached: Option<DecodedVisual>,
        controls: DecodeControls<'_>,
        source: &AssetSnapshot,
        accept: impl FnOnce(&DecodedVisual) -> bool,
    ) -> Result<Option<DecodedVisual>, String> {
        if let Some(frame) = cached
            && !is_superseded(controls)
            && panko_core::time_from_frame(index, self.rate) == Some(frame.0)
            && accept(&frame)
        {
            source.verify_current()?;
            self.next = index.saturating_add(1);
            return Ok(Some(frame));
        }
        Ok(None)
    }
}

pub(crate) fn hw_frames_context(frame: &ffmpeg::frame::Video) -> Option<&sys::AVHWFramesContext> {
    unsafe {
        (*frame.as_ptr())
            .hw_frames_ctx
            .as_ref()
            .and_then(|reference| reference.data.cast::<sys::AVHWFramesContext>().as_ref())
    }
}

pub(crate) fn validate_frame_geometry(
    width: u32,
    height: u32,
    pixel_limit: Option<i64>,
    label: &str,
) -> Result<(), String> {
    let pixels = u64::from(width) * u64::from(height);
    if pixels == 0
        || width > i32::MAX as u32
        || height > i32::MAX as u32
        || pixel_limit.is_some_and(|limit| pixels > limit.max(0) as u64)
    {
        return Err(format!(
            "{label} reported invalid video dimensions or timing"
        ));
    }
    Ok(())
}

pub(crate) fn wrap_packed_frame<T>(
    [width, height]: [u32; 2],
    bpp: u32,
    padding: usize,
    format: ffmpeg::format::Pixel,
    owner: T,
    slice: fn(&mut T) -> (*mut u8, usize),
    label: &str,
) -> Result<VideoFrame, String> {
    use std::ffi::c_void;
    unsafe extern "C" fn release<T>(owner: *mut c_void, _: *mut u8) {
        drop(unsafe { Box::from_raw(owner.cast::<T>()) });
    }
    let stride = width
        .checked_mul(bpp)
        .filter(|&v| v <= i32::MAX as u32)
        .ok_or_else(|| format!("Invalid {label} stride"))?;
    let mut boxed = Box::new(owner);
    let (data, length) = slice(&mut boxed);
    if u64::from(stride) * u64::from(height) + padding as u64 != length as u64 {
        return Err(format!("Invalid {label} layout"));
    }
    let owner_ptr = Box::into_raw(boxed).cast::<c_void>();
    let buffer = unsafe {
        sys::av_buffer_create(
            data,
            length,
            Some(release::<T>),
            owner_ptr,
            sys::AV_BUFFER_FLAG_READONLY,
        )
    };
    if buffer.is_null() {
        unsafe { release::<T>(owner_ptr, data) };
        return Err(format!("Could not retain {label}"));
    }
    let mut frame = ffmpeg::frame::Video::empty();
    frame.set_format(format);
    frame.set_width(width);
    frame.set_height(height);
    frame.set_color_range(ffmpeg::color::Range::JPEG);
    unsafe {
        let raw = &mut *frame.as_mut_ptr();
        raw.buf[0] = buffer;
        raw.data[0] = data;
        raw.linesize[0] = stride as i32;
    }
    VideoFrame::new(frame)
}

macro_rules! dispatch_session {
    ($self:expr, $d:ident => $body:expr) => {
        match $self {
            Session::Ffmpeg($d) => $body,
            Session::Braw($d) => $body,
            #[cfg(any(target_os = "linux", target_os = "macos", windows))]
            Session::Vendor($d) => $body,
        }
    };
}

type BackendFactory<'a> =
    dyn FnMut(&ffmpeg::codec::Parameters) -> Result<DecoderBackend, String> + 'a;

impl VideoDecoderSession {
    pub fn open_vendor(
        source: &AssetSnapshot,
        track: u32,
        max_pixels: Option<i64>,
        cancellation: Option<&DecodeControl>,
    ) -> Result<Option<Self>, String> {
        Self::open_custom(source, track, max_pixels, cancellation, false, None)
    }

    fn open_custom(
        source: &AssetSnapshot,
        track: u32,
        max_pixels: Option<i64>,
        cancellation: Option<&DecodeControl>,
        preview: bool,
        _cuda_backend: Option<&mut BackendFactory<'_>>,
    ) -> Result<Option<Self>, String> {
        #[cfg(any(target_os = "linux", target_os = "macos", windows))]
        if let Some(decoder) =
            crate::vendor::VendorSession::open(source, track, max_pixels, cancellation, preview)?
        {
            #[cfg(target_os = "linux")]
            let decoder = if let Some(backend) = _cuda_backend {
                decoder.prefer_cuda(backend, max_pixels, cancellation)
            } else {
                decoder
            };
            return Ok(Some(Self(Session::Vendor(Box::new(decoder)))));
        }
        crate::braw::BrawSession::open(source, track, max_pixels, cancellation, preview)
            .map(|d| d.map(|d| Self(Session::Braw(Box::new(d)))))
    }

    pub fn open(
        source: &AssetSnapshot,
        track: u32,
        backend: impl FnOnce(&ffmpeg::codec::Parameters) -> Result<DecoderBackend, String>,
        cancellation: Option<DecodeControl>,
    ) -> Result<Self, String> {
        Self::open_inner(source, track, backend, cancellation, None, OpenMode::Strict)
    }

    pub fn open_preferred(
        source: &AssetSnapshot,
        track: u32,
        backend: impl FnOnce(&ffmpeg::codec::Parameters) -> Result<DecoderBackend, String>,
        cancellation: Option<DecodeControl>,
    ) -> Result<Self, String> {
        Self::open_inner(
            source,
            track,
            backend,
            cancellation,
            None,
            OpenMode::Preferred,
        )
    }

    pub fn open_preview(
        source: &AssetSnapshot,
        track: u32,
        backend: impl FnOnce(&ffmpeg::codec::Parameters) -> Result<DecoderBackend, String>,
        cancellation: Option<DecodeControl>,
    ) -> Result<Self, String> {
        Self::open_inner(
            source,
            track,
            backend,
            cancellation,
            None,
            OpenMode::Preview,
        )
    }

    pub(crate) fn open_with_pixel_limit(
        source: &AssetSnapshot,
        track: u32,
        backend: impl FnOnce(&ffmpeg::codec::Parameters) -> Result<DecoderBackend, String>,
        cancellation: Option<DecodeControl>,
        max_pixels: Option<i64>,
    ) -> Result<Self, String> {
        Self::open_inner(
            source,
            track,
            backend,
            cancellation,
            max_pixels,
            OpenMode::Strict,
        )
    }

    fn open_inner(
        source: &AssetSnapshot,
        track: u32,
        backend: impl FnOnce(&ffmpeg::codec::Parameters) -> Result<DecoderBackend, String>,
        cancellation: Option<DecodeControl>,
        max_pixels: Option<i64>,
        mode: OpenMode,
    ) -> Result<Self, String> {
        let mut backend = Some(backend);
        let mut call_backend = |params: &ffmpeg::codec::Parameters| {
            (backend.take().expect("backend called once"))(params)
        };
        if let Some(session) = Self::open_custom(
            source,
            track,
            max_pixels,
            cancellation.as_ref(),
            matches!(mode, OpenMode::Preview),
            Some(&mut call_backend),
        )? {
            return Ok(session);
        }
        FfmpegSession::open_inner(
            source,
            track,
            backend.expect("ffmpeg backend"),
            cancellation,
            max_pixels,
            !matches!(mode, OpenMode::Strict),
        )
        .map(|d| Self(Session::Ffmpeg(Box::new(d))))
    }

    pub fn dimensions(&self) -> (u32, u32) {
        dispatch_session!(&self.0, d => d.dimensions())
    }

    #[cfg(target_os = "android")]
    pub fn uses_mediacodec(&self) -> bool {
        matches!(&self.0, Session::Ffmpeg(d) if d.decoder_name.ends_with("_mediacodec"))
    }

    pub fn rotation_degrees(&self) -> i32 {
        match &self.0 {
            Session::Ffmpeg(d) => d.rotation_degrees(),
            _ => 0,
        }
    }

    pub fn frame_rate(&self) -> panko_core::Fraction {
        dispatch_session!(&self.0, d => d.frame_rate())
    }

    pub fn next_frame_time(&self) -> Option<Time> {
        dispatch_session!(&self.0, d => d.next_frame_time())
    }

    pub fn set_exact_trail_limit(&mut self, limit: usize) {
        if let Session::Ffmpeg(d) = &mut self.0 {
            d.exact_trail_limit = limit;
            if limit == 0 {
                d.exact_trail.clear();
            }
        }
    }

    pub fn take_exact_trail(&mut self) -> Vec<(Time, Time, Arc<VideoFrame>)> {
        match &mut self.0 {
            Session::Ffmpeg(d) => d.exact_trail.drain(..).collect(),
            _ => Vec::new(),
        }
    }

    /// Fill the demuxer's existing pending packet slot without advancing
    /// the decoder. A subsequent seek discards it with the rest of the cursor.
    pub fn prefetch_raw_packet(&mut self) -> Result<(), String> {
        if let Session::Ffmpeg(d) = &mut self.0
            && d.lookahead.is_some()
            && !d.pending_packet
            && !d.input_eof
            && d.decoder.info().id() == ffmpeg::codec::Id::RAWVIDEO
            && !d.source.asset().has_bound_reader()
        {
            let _measurement = shrimply_profiling::measure("Video decode / Prefetch raw packet");
            d.read_packet()?;
        }
        Ok(())
    }

    pub fn duration(&self) -> Option<Time> {
        dispatch_session!(&self.0, d => d.duration())
    }

    pub(crate) fn update_io_control(&mut self, control: DecodeControl) {
        if let Session::Ffmpeg(d) = &mut self.0 {
            d.update_io_control(control);
        }
    }

    pub fn frame_by_index(
        &mut self,
        index: u64,
        controls: DecodeControls<'_>,
    ) -> Result<DecodeOutcome, String> {
        match &mut self.0 {
            Session::Ffmpeg(d) => d.frame_by_index(index, controls),
            Session::Braw(d) => d
                .frame_at(index, None, controls, DecodeMode::Accurate)
                .map(frame_outcome),
            #[cfg(any(target_os = "linux", target_os = "macos", windows))]
            Session::Vendor(d) => d.frame_at(index, None, controls).map(frame_outcome),
        }
    }

    pub fn frame(
        &mut self,
        position: Time,
        cached: Option<DecodedVisual>,
        controls: DecodeControls<'_>,
        mode: DecodeMode,
    ) -> Result<DecodeOutcome, String> {
        match &mut self.0 {
            Session::Ffmpeg(d) => d.frame(position, cached, controls, mode),
            Session::Braw(d) => d
                .frame_at(position.as_frame(d.frame_rate()), cached, controls, mode)
                .map(frame_outcome),
            #[cfg(any(target_os = "linux", target_os = "macos", windows))]
            Session::Vendor(d) => d
                .frame_at(position.as_frame(d.frame_rate()), cached, controls)
                .map(frame_outcome),
        }
    }

    pub fn seek(&mut self, position: Time) -> Result<(), String> {
        dispatch_session!(&mut self.0, d => d.seek(position))
    }

    pub fn next_frame(&mut self, controls: DecodeControls<'_>) -> Result<NextFrame, String> {
        dispatch_session!(&mut self.0, d => d.next_frame(controls))
    }
}

fn frame_outcome(frame: NextFrame) -> DecodeOutcome {
    match frame {
        NextFrame::Frame(frame) => DecodeOutcome::Frame(Some(frame)),
        NextFrame::EndOfStream => DecodeOutcome::Frame(None),
        NextFrame::Superseded => DecodeOutcome::Superseded(None),
    }
}

struct FfmpegSession {
    source: AssetSnapshot,
    media_track_id: u32,
    input: ffmpeg::format::context::Input,
    io_control: Option<Arc<Mutex<DecodeControl>>>,
    stream_index: usize,
    stream_time_base: ffmpeg::Rational,
    stream_start_time: i64,
    frame_duration: Time,
    decoder: shrimply_video_codec::VideoDecoder,
    retry_in_software: bool,
    #[cfg(target_os = "android")]
    android_pool: Option<Arc<shrimply_visual_frame::android::AndroidFramePool>>,
    decoder_name: String,
    frame_index: usize,
    frame_number_clock: Option<crate::math::FrameNumberClock>,
    last_decoded_position: Option<Time>,
    previous_decoded_frame: Weak<VideoFrame>,
    last_decoded_frame: Weak<VideoFrame>,
    lookahead: Option<DecodedVisual>,
    pending_packet: bool,
    scratch_packet: ffmpeg::Packet,
    preroll_cutoff_ts: Option<i64>,
    drain_after_ts: Option<i64>,
    drain_sync: bool,
    skipping_nonref: bool,
    input_eof: bool,
    eof_sent: bool,
    decoder_eof: bool,
    initialized: bool,
    opened_at: Option<Instant>,
    seek_started_at: Option<Instant>,
    seek_target: Option<Time>,
    seek_first_frame_received: bool,
    indexed_catch_up: bool,
    last_catch_up: Option<Instant>,
    active_request: Option<DecodeRequestState>,
    nonadvancing_frames: usize,
    exact_trail: VecDeque<(Time, Time, Arc<VideoFrame>)>,
    exact_trail_limit: usize,
}

impl FfmpegSession {
    fn stream(&self) -> ffmpeg::Stream<'_> {
        self.input
            .stream(self.stream_index)
            .expect("selected video stream")
    }

    fn clear_active(&mut self) {
        self.active_request = None;
        self.seek_target = None;
        self.seek_started_at = None;
    }

    pub fn dimensions(&self) -> (u32, u32) {
        (self.decoder.info().width(), self.decoder.info().height())
    }

    /// Clockwise display-matrix rotation; decoded pixels remain in coded orientation.
    pub fn rotation_degrees(&self) -> i32 {
        self.stream()
            .side_data()
            .find(|data| data.kind() == ffmpeg::codec::packet::side_data::Type::DisplayMatrix)
            .and_then(|data| crate::math::display_rotation(data.data()))
            .unwrap_or(0)
    }

    /// Source metadata rate, following VideoCapture's rational fallback order.
    pub fn frame_rate(&self) -> panko_core::Fraction {
        let stream = self.stream();
        let mut rate = stream.avg_frame_rate();
        if !crate::math::usable_metadata_frame_rate(rate) {
            // FFmpeg guesses codec cadence for field-coded streams rather than
            // assuming that r_frame_rate describes complete decoded frames.
            rate = unsafe {
                ffmpeg::Rational::from(sys::av_guess_frame_rate(
                    self.input.as_ptr().cast_mut(),
                    stream.as_ptr().cast_mut(),
                    ptr::null_mut(),
                ))
            };
        }
        if crate::math::usable_metadata_frame_rate(rate) {
            rational_to_fraction(rate)
        } else {
            panko_core::fraction_new(
                i64::from(self.stream_time_base.denominator()),
                i64::from(self.stream_time_base.numerator()),
            )
        }
    }

    pub fn next_frame_time(&self) -> Option<Time> {
        self.lookahead.as_ref().map(|frame| frame.0)
    }

    pub fn duration(&self) -> Option<Time> {
        let stream = self.input.stream(self.stream_index)?;
        let duration = stream.duration();
        if duration > 0 {
            return ticks_to_time(duration, self.stream_time_base);
        }
        let duration = self.input.duration();
        (duration > 0).then(|| Time::from_fraction(duration, i64::from(sys::AV_TIME_BASE)))
    }

    pub fn update_io_control(&mut self, control: DecodeControl) {
        if let Some(current) = &self.io_control {
            *current.lock().expect("video I/O cancellation") = control;
            self.input.clear_interrupt();
        }
    }

    fn open_inner(
        source: &AssetSnapshot,
        media_track_id: u32,
        backend: impl FnOnce(&ffmpeg::codec::Parameters) -> Result<DecoderBackend, String>,
        cancellation: Option<DecodeControl>,
        max_pixels: Option<i64>,
        allow_software: bool,
    ) -> Result<Self, String> {
        source.verify_current()?;
        ffmpeg::init().map_err(|error| error.to_string())?;
        let io_control = cancellation.map(|control| Arc::new(Mutex::new(control)));
        let current = io_control.clone();
        let cancelled = move || {
            current
                .as_ref()
                .is_some_and(|control| control.lock().expect("video I/O cancellation").superseded())
        };
        let (mut input, stream_index) = shrimply_media_info::demux::open_video_with_interrupt(
            source,
            media_track_id,
            max_pixels.is_some(),
            cancelled,
        )?;
        let (stream_time_base, stream_start_time, frame_rate, parameters) = {
            let stream = input
                .stream(stream_index)
                .ok_or("selected video stream disappeared")?;
            let mut frame_rate = stream.avg_frame_rate();
            if frame_rate.numerator() <= 0 || frame_rate.denominator() <= 0 {
                frame_rate = stream.rate();
            }
            (
                stream.time_base(),
                stream.start_time(),
                frame_rate,
                stream.parameters(),
            )
        };
        // Skip demuxing/seeking non-selected streams (e.g. interleaved audio tracks).
        unsafe {
            let fmt = input.as_mut_ptr();
            for idx in 0..(*fmt).nb_streams as usize {
                if idx != stream_index {
                    (*(*(*fmt).streams.add(idx))).discard = sys::AVDiscard::AVDISCARD_ALL;
                }
            }
        }
        let frame_duration = if frame_rate.numerator() > 0 && frame_rate.denominator() > 0 {
            Time::from_fraction(
                i64::from(frame_rate.denominator()),
                i64::from(frame_rate.numerator()),
            )
        } else {
            Time::from_fraction(
                i64::from(stream_time_base.numerator()),
                i64::from(stream_time_base.denominator()),
            )
        };

        let decoder_open_started = Instant::now();
        let selected = backend(&parameters).and_then(|backend| {
            let decoder =
                backend.open(&parameters, stream_time_base, max_pixels, allow_software)?;
            Ok((backend, decoder))
        });
        let selected = match selected {
            Err(error) if allow_software && !startup_pressure(&error) => {
                tracing::debug!(codec = ?parameters.id(), %error, "Using software video decoding");
                let backend = DecoderBackend::Software;
                let decoder =
                    backend.open(&parameters, stream_time_base, max_pixels, allow_software)?;
                (backend, decoder)
            }
            result => result?,
        };
        let (backend, opened) = selected;
        #[cfg(target_os = "android")]
        let android_pool = opened.android_pool;
        let decoder = opened.decoder;
        let decoder_name = decoder
            .info()
            .codec()
            .ok_or("opened video decoder has no codec")?
            .name()
            .to_owned();
        let indexed_catch_up = unsafe { (*input.as_ptr()).pb.as_ref() }
            .is_some_and(|io| i64::from(io.seekable) & i64::from(sys::AVIO_SEEKABLE_NORMAL) != 0);
        Ok(Self {
            source: source.clone(),
            media_track_id,
            input,
            io_control,
            stream_index,
            stream_time_base,
            stream_start_time,
            frame_duration,
            decoder,
            retry_in_software: allow_software && !matches!(backend, DecoderBackend::Software),
            #[cfg(target_os = "android")]
            android_pool,
            decoder_name,
            frame_index: 0,
            frame_number_clock: None,
            last_decoded_position: None,
            previous_decoded_frame: Weak::new(),
            last_decoded_frame: Weak::new(),
            lookahead: None,
            pending_packet: false,
            scratch_packet: ffmpeg::Packet::empty(),
            preroll_cutoff_ts: None,
            drain_after_ts: None,
            drain_sync: false,
            skipping_nonref: false,
            input_eof: false,
            eof_sent: false,
            decoder_eof: false,
            initialized: false,
            opened_at: Some(decoder_open_started),
            seek_started_at: None,
            seek_target: None,
            seek_first_frame_received: false,
            indexed_catch_up,
            last_catch_up: None,
            active_request: None,
            nonadvancing_frames: 0,
            exact_trail: VecDeque::new(),
            exact_trail_limit: 0,
        })
    }

    /// Frame-number access with VideoCapture's preroll and EOF conventions.
    /// Timestamp-free elementary streams support forward frame-number reads.
    pub fn frame_by_index(
        &mut self,
        index: u64,
        controls: DecodeControls<'_>,
    ) -> Result<DecodeOutcome, String> {
        if self.cancel_if_superseded(controls) {
            return Ok(DecodeOutcome::Superseded(None));
        }
        if unsafe { (*self.input.format().as_ptr()).flags } & sys::AVFMT_NOTIMESTAMPS != 0 {
            // Raw elementary streams have frame ordinals but no seekable PTS.
            // Reuse the normal decoder and retain its cancellation/lookahead policy.
            loop {
                let next_index = self
                    .frame_index
                    .saturating_sub(usize::from(self.lookahead.is_some()));
                let next_index =
                    u64::try_from(next_index).expect("decoded frame index exceeds u64");
                if index < next_index {
                    return Err("cannot seek backward in a video stream without timestamps".into());
                }
                match self.next_frame(controls)? {
                    NextFrame::Frame(frame) if next_index == index => {
                        return Ok(DecodeOutcome::Frame(Some(frame)));
                    }
                    NextFrame::Frame(_) => {}
                    NextFrame::EndOfStream => return Ok(DecodeOutcome::Frame(None)),
                    NextFrame::Superseded => return Ok(DecodeOutcome::Superseded(None)),
                }
            }
        }
        let frame_rate = self.frame_rate();
        let stream = self.stream();
        let total_frames = if stream.frames() != 0 {
            stream.frames()
        } else {
            crate::math::estimated_frame_count(
                self.input.duration(),
                stream.duration(),
                self.stream_time_base,
                frame_rate,
            )
            .ok_or("video decoder source frame count is out of range")?
        };
        let index = index.min(total_frames.max(0) as u64);
        if total_frames <= 1 {
            // VideoCapture deliberately skips native seeking for single-frame
            // and unknown-length inputs; consume forward through the decoder.
            let mut skip = index;
            loop {
                match self.next_frame(controls)? {
                    NextFrame::Frame(frame) if skip == 0 => {
                        return Ok(DecodeOutcome::Frame(Some(frame)));
                    }
                    NextFrame::Frame(_) => skip -= 1,
                    NextFrame::EndOfStream => return Ok(DecodeOutcome::Frame(None)),
                    NextFrame::Superseded => return Ok(DecodeOutcome::Superseded(None)),
                }
            }
        }
        let position = panko_core::time_from_frame(index, frame_rate)
            .ok_or("video decoder frame index is out of range")?;
        if self.frame_number_clock.is_none() {
            if self.frame_index != 0 || self.seek_target.is_some() {
                self.seek(Time::ZERO)?;
            }
            let first = match self.next_frame_with_sync(controls, true)? {
                NextFrame::Frame(frame) => frame,
                NextFrame::EndOfStream => return Ok(DecodeOutcome::Frame(None)),
                NextFrame::Superseded => return Ok(DecodeOutcome::Superseded(None)),
            };
            self.frame_number_clock = Some(
                crate::math::FrameNumberClock::new(
                    first.1.native(),
                    frame_rate,
                    self.stream_time_base,
                    self.stream_start_time,
                    unsafe { (*self.input.as_ptr()).start_time },
                )
                .ok_or("video decoder frame-number origin is out of range")?,
            );
            if index == 0 {
                self.finish_exact(position);
                return Ok(DecodeOutcome::Frame(Some(first)));
            }
        }
        let clock = self
            .frame_number_clock
            .expect("frame-number origin initialized");
        let target =
            i64::try_from(index).expect("frame index validated by rational time conversion");
        // OpenCV seeks 16 frames early, seeds the ordinal from the first decoded
        // PTS, then counts decoded frames. This preserves variable frame rates.
        const INITIAL_PREROLL_FRAMES: u64 = 16;
        let mut preroll = INITIAL_PREROLL_FRAMES;
        'seek: loop {
            let timestamp = clock
                .seek_timestamp(index, preroll)
                .ok_or("video decoder frame seek timestamp is out of range")?;
            self.seek_timestamp(position, timestamp, true)?;
            let outcome = 'read: {
                let mut frame = match self.next_frame_with_sync(controls, index == 0)? {
                    NextFrame::Frame(frame) => frame,
                    NextFrame::EndOfStream if index > preroll => {
                        preroll = preroll.saturating_add(preroll / 2);
                        continue 'seek;
                    }
                    NextFrame::EndOfStream => break 'read DecodeOutcome::Frame(None),
                    NextFrame::Superseded => break 'read DecodeOutcome::Superseded(None),
                };
                if index == 0 {
                    break 'read DecodeOutcome::Frame(Some(frame));
                }
                let mut ordinal = if index == 1 {
                    0
                } else {
                    clock
                        .ordinal(frame.1.native())
                        .ok_or("video decoder frame ordinal is out of range")?
                };
                if ordinal < 0 || ordinal > target - 1 {
                    if index > preroll {
                        preroll = preroll.saturating_add(preroll / 2);
                        continue 'seek;
                    }
                    // VideoCapture stops retrying at stream start; its following
                    // read consumes the frame after the already grabbed one.
                    ordinal = target - 1;
                }
                while ordinal < target {
                    frame = match self.next_frame_with_sync(controls, ordinal + 1 >= target)? {
                        NextFrame::Frame(frame) => frame,
                        NextFrame::EndOfStream => break 'read DecodeOutcome::Frame(None),
                        NextFrame::Superseded => break 'read DecodeOutcome::Superseded(None),
                    };
                    ordinal += 1;
                }
                DecodeOutcome::Frame(Some(frame))
            };
            self.finish_exact(position);
            return Ok(outcome);
        }
    }

    pub fn frame(
        &mut self,
        position: Time,
        cached: Option<DecodedVisual>,
        controls: DecodeControls<'_>,
        mode: DecodeMode,
    ) -> Result<DecodeOutcome, String> {
        match self.frame_inner(position, cached, controls, mode) {
            Err(error)
                if self.retry_in_software
                    && !self.initialized
                    && !startup_pressure(&error)
                    && !is_superseded(controls) =>
            {
                tracing::debug!(codec = self.decoder_name, %error, "Retry video in software");
                let cancellation = self
                    .io_control
                    .as_ref()
                    .map(|control| control.lock().expect("video I/O cancellation").clone());
                *self = Self::open_inner(
                    &self.source,
                    self.media_track_id,
                    |_| Ok(DecoderBackend::Software),
                    cancellation,
                    None,
                    false,
                )?;
                self.frame_inner(position, None, controls, mode)
            }
            result => result,
        }
    }

    fn frame_inner(
        &mut self,
        position: Time,
        cached: Option<DecodedVisual>,
        controls: DecodeControls<'_>,
        mode: DecodeMode,
    ) -> Result<DecodeOutcome, String> {
        if mode.time_accurate() {
            self.frame_at_exact(position, cached, controls, mode)
        } else {
            self.frame_at(position, cached, controls)
        }
    }

    fn reset_stream_state(&mut self) {
        self.frame_index = 0;
        self.last_decoded_position = None;
        self.previous_decoded_frame = Weak::new();
        self.last_decoded_frame = Weak::new();
        self.lookahead = None;
        self.pending_packet = false;
        self.unref_scratch_packet();
        self.clear_preroll();
        self.input_eof = false;
        self.eof_sent = false;
        self.decoder_eof = false;
        self.nonadvancing_frames = 0;
        self.active_request = None;
        self.exact_trail.clear();
    }

    fn frame_at(
        &mut self,
        position: Time,
        cached: Option<DecodedVisual>,
        controls: DecodeControls<'_>,
    ) -> Result<DecodeOutcome, String> {
        let _measurement = shrimply_profiling::measure("Video decode / Interactive total");
        self.exact_trail.clear();
        if self.cancel_if_superseded(controls) {
            return Ok(DecodeOutcome::Superseded(cached));
        }
        if let Some(frame) = cached_frame(cached.as_ref(), position, self.frame_duration) {
            shrimply_profiling::increment("Video decoder retained state / Hit");
            return Ok(DecodeOutcome::Frame(Some(frame)));
        }
        let mut progress = cached.filter(|frame| frame.0 <= position);
        if self.decoder_eof
            && self
                .last_decoded_position
                .is_none_or(|last| position >= last)
        {
            return self.eof_frame(
                position,
                progress,
                "interactive request started at end-of-stream",
                false,
            );
        }

        // Random interactive seeks deliberately return the first decoded frame. A later settled
        // request takes the exact path and decodes from that keyframe to the requested timestamp.
        let decode_to_target = self.can_decode_forward(
            position,
            Time::ZERO,
            Some(Time::from_seconds(LOCAL_FORWARD_DECODE_SECONDS)),
        );
        let continuing_active_seek = self.last_decoded_position.is_none()
            && self
                .active_request
                .as_ref()
                .is_some_and(|request| request.target == position);
        if !decode_to_target && !continuing_active_seek {
            self.seek(position)?;
        } else {
            self.active_request = Some(DecodeRequestState {
                target: position,
                best_before: progress.clone(),
            });
        }

        let target = decode_to_target.then_some(position);
        let _packet_loop = shrimply_profiling::measure("Video decode / Interactive packet loop");
        loop {
            let frame = match self.next_frame_with_sync(controls, !decode_to_target)? {
                NextFrame::Frame(frame) => frame,
                NextFrame::EndOfStream => {
                    return self.eof_frame(
                        position,
                        progress,
                        "interactive request reached end-of-stream",
                        false,
                    );
                }
                NextFrame::Superseded => return Ok(DecodeOutcome::Superseded(progress)),
            };
            if frame.0 <= position {
                progress = Some(frame.clone());
                if let Some(request) = self.active_request.as_mut() {
                    request.best_before = Some(frame.clone());
                }
            }
            if target.is_some_and(|target| frame.0.saturating_add(self.frame_duration) < target) {
                shrimply_profiling::increment(
                    "Video decode / Frames skipped before requested timestamp",
                );
            } else {
                return Ok(DecodeOutcome::Frame(Some(frame)));
            }
        }
    }

    fn frame_at_exact(
        &mut self,
        position: Time,
        cached: Option<DecodedVisual>,
        controls: DecodeControls<'_>,
        mode: DecodeMode,
    ) -> Result<DecodeOutcome, String> {
        let _measurement = shrimply_profiling::measure("Video decode / Exact total");
        self.exact_trail.clear();
        if self.cancel_if_superseded(controls) {
            return Ok(DecodeOutcome::Superseded(cached));
        }
        let playback_started = (mode == DecodeMode::ContinuousProgress).then(Instant::now);
        if let Some(frame) = cached.as_ref().filter(|frame| frame.0 == position).cloned() {
            shrimply_profiling::increment("Video decoder retained state / Exact hit");
            self.finish_exact(position);
            return Ok(DecodeOutcome::Frame(Some(frame)));
        }
        let active = self
            .active_request
            .as_ref()
            .filter(|req| req.target == position);
        let mut candidate = cached.filter(|frame| frame.0 <= position);
        let last_visible_time = candidate.as_ref().map(|frame| frame.0);
        if let Some(best_before) = active.and_then(|req| req.best_before.clone()) {
            candidate = Some(best_before);
        }
        if self.decoder_eof
            && self
                .last_decoded_position
                .is_none_or(|last| position >= last)
        {
            return self.eof_frame(
                position,
                candidate,
                "exact request started at end-of-stream",
                true,
            );
        }

        // A settled cursor's consecutive decoded frames prove this interval
        // even when it differs from the nominal duration.
        if self.active_request.is_none()
            && self.seek_target.is_none()
            && let Some(frame) = candidate.as_ref().filter(|frame| {
                candidate_precedes_retained_lookahead(
                    frame,
                    &self.previous_decoded_frame,
                    position,
                    self.lookahead.as_ref(),
                    &self.last_decoded_frame,
                )
            })
        {
            self.finish_exact(position);
            return Ok(DecodeOutcome::Frame(Some(frame.clone())));
        }

        let maximum_forward_gap =
            (!mode.continuous()).then_some(Time::from_seconds(LOCAL_FORWARD_DECODE_SECONDS));
        // Cancellation can discard the candidate preceding a retained lookahead frame. Without
        // that candidate, decoding forward from beyond the target would return lookahead forever.
        let backward_tolerance =
            if cached_frame(candidate.as_ref(), position, self.frame_duration).is_some() {
                self.frame_duration
            } else {
                Time::ZERO
            };
        if active.is_none() || (candidate.is_none() && self.last_decoded_position.is_some()) {
            let must_seek =
                !self.can_decode_forward(position, backward_tolerance, maximum_forward_gap);
            let seeked = if must_seek {
                self.seek(position)?;
                true
            } else if matches!(
                mode,
                DecodeMode::Continuous | DecodeMode::ContinuousProgress
            ) && self.indexed_catch_up
                && let Some(restart) = self.catch_up_restart_timestamp(position)
            {
                match self.seek(position) {
                    Ok(()) => {
                        self.last_catch_up = Some(Instant::now());
                        shrimply_profiling::increment("Video decode / Playback catch-up seeks");
                        true
                    }
                    Err(error) => {
                        tracing::debug!(%error, "Restore decoder after a failed catch-up seek");
                        self.indexed_catch_up = false;
                        if let Err(error) = self.seek_timestamp(position, restart, false) {
                            self.decoder.flush();
                            self.reset_stream_state();
                            return Err(error);
                        }
                        true
                    }
                }
            } else {
                false
            };
            if !seeked {
                self.active_request = Some(DecodeRequestState {
                    target: position,
                    best_before: candidate.clone(),
                });
            }
        }

        // Skip non-reference B-frames far ahead of `position` during long-GOP preroll on CFR
        // streams; reference pictures remain bit-identical and normal decode resumes before the
        // reorder window. Skip for VFR streams where a held non-ref frame could span across cutoff.
        let stream = self.stream();
        let avg_rate = stream.avg_frame_rate();
        let real_rate = stream.rate();
        let is_cfr = crate::math::usable_metadata_frame_rate(avg_rate)
            && crate::math::usable_metadata_frame_rate(real_rate)
            && i64::from(avg_rate.numerator()) * i64::from(real_rate.denominator())
                == i64::from(real_rate.numerator()) * i64::from(avg_rate.denominator());
        let margin = self
            .frame_duration
            .scaled(panko_core::fraction_from_integer(16))
            .max(Time::from_fraction(1, 2));
        let trail_cutoff = if is_cfr && position > margin {
            let cutoff = position.saturating_sub(margin);
            self.preroll_cutoff_ts = Some(source_time_to_stream_timestamp(
                cutoff,
                self.stream_time_base,
                self.stream_start_time,
            ));
            Some(cutoff)
        } else {
            None
        };
        if !mode.continuous() {
            // Pipeline GOP preroll across frame threads, then drain synchronously once input
            // passes the target so random scrubs do not decode extra frames past lookahead.
            self.drain_after_ts = Some(source_time_to_stream_timestamp(
                position,
                self.stream_time_base,
                self.stream_start_time,
            ));
        }
        let collect_trail = self.exact_trail_limit > 0 && !mode.continuous();
        let _fill = shrimply_profiling::measure("Video decode / Exact fill");
        let outcome = (|| -> Result<DecodeOutcome, String> {
            let mut trail_prev: Option<DecodedVisual> = None;
            let mut raw_candidate: Option<(Time, ffmpeg::frame::Video)> = None;
            let mut scratch = ffmpeg::frame::Video::empty();
            loop {
                let (frame_pos, ready_frame) =
                    match self.next_raw_frame(controls, &mut scratch, false)? {
                        RawNextFrame::Lookahead(frame) => (frame.0, Some(frame)),
                        RawNextFrame::Raw(frame_pos) => (frame_pos, None),
                        RawNextFrame::EndOfStream => {
                            if let Some((cand_pos, cand_raw)) = raw_candidate.take() {
                                candidate = Some((cand_pos, self.wrap_decoded_frame(cand_raw)?));
                            }
                            return self.eof_frame(
                                position,
                                candidate,
                                "exact request reached end-of-stream",
                                true,
                            );
                        }
                        RawNextFrame::Superseded => {
                            if let Some((cand_pos, cand_raw)) = raw_candidate.take() {
                                let wrapped = self.wrap_video_frame(cand_raw)?;
                                if self.lookahead.is_some() {
                                    self.previous_decoded_frame = Arc::downgrade(&wrapped);
                                } else {
                                    self.previous_decoded_frame = std::mem::replace(
                                        &mut self.last_decoded_frame,
                                        Arc::downgrade(&wrapped),
                                    );
                                }
                                candidate = Some((cand_pos, wrapped));
                            }
                            return Ok(DecodeOutcome::Superseded(candidate));
                        }
                    };
                if frame_pos <= position {
                    let publish_progress = playback_started
                        .is_some_and(|started| started.elapsed() >= PLAYBACK_DECODE_BUDGET)
                        && frame_pos.saturating_add(Time::from_fraction(1, 10)) < position
                        && last_visible_time.is_none_or(|visible| frame_pos > visible);
                    let need_trail = collect_trail
                        && !self.skipping_nonref
                        && trail_cutoff.is_none_or(|c| frame_pos >= c);
                    if ready_frame.is_none() && !publish_progress && !need_trail {
                        trail_prev = None;
                        candidate = None;
                        if let Some((old_pos, old_frame)) = raw_candidate.as_mut() {
                            *old_pos = frame_pos;
                            std::mem::swap(old_frame, &mut scratch);
                            // Return the displaced surface to the decoder pool immediately.
                            unsafe { sys::av_frame_unref(scratch.as_mut_ptr()) };
                        } else {
                            raw_candidate = Some((
                                frame_pos,
                                std::mem::replace(&mut scratch, ffmpeg::frame::Video::empty()),
                            ));
                        }
                        continue;
                    }
                    raw_candidate = None;
                    if publish_progress {
                        // Publish forward progress while the decoder chases the clock.
                        // A restarted GOP can initially yield frames we already showed.
                        let frame = match ready_frame {
                            Some(frame) => frame,
                            None => (frame_pos, self.wrap_decoded_frame(scratch)?),
                        };
                        self.clear_active();
                        shrimply_profiling::increment(
                            "Video decode / Playback partial fills published",
                        );
                        return Ok(DecodeOutcome::Progress(frame));
                    }
                    let frame = match ready_frame {
                        Some(frame) => frame,
                        None => {
                            let raw =
                                std::mem::replace(&mut scratch, ffmpeg::frame::Video::empty());
                            (frame_pos, self.wrap_decoded_frame(raw)?)
                        }
                    };
                    if collect_trail {
                        if self.skipping_nonref {
                            trail_prev = None;
                        } else {
                            if let Some(prev) = trail_prev.as_ref()
                                && trail_cutoff.is_none_or(|c| prev.0 >= c)
                                && frame.0 > prev.0
                            {
                                if self.exact_trail.len() >= self.exact_trail_limit {
                                    self.exact_trail.pop_front();
                                }
                                self.exact_trail
                                    .push_back((prev.0, frame.0, prev.1.clone()));
                            }
                            trail_prev = Some(frame.clone());
                        }
                    }
                    candidate = Some(frame.clone());
                    if let Some(request) = self.active_request.as_mut() {
                        request.best_before = Some(frame);
                    }
                    continue;
                }

                if let Some((cand_pos, cand_raw)) = raw_candidate.take() {
                    candidate = Some((cand_pos, self.wrap_decoded_frame(cand_raw)?));
                }
                let frame = match ready_frame {
                    Some(frame) => frame,
                    None => (frame_pos, self.wrap_decoded_frame(scratch)?),
                };
                if candidate.is_none() {
                    candidate = Some(frame.clone());
                }
                self.lookahead = Some(frame);
                self.finish_exact(position);
                return Ok(DecodeOutcome::Frame(candidate));
            }
        })();
        if outcome.is_err() {
            self.clear_active();
        }
        self.clear_preroll();
        if !matches!(outcome, Ok(DecodeOutcome::Frame(Some(_)))) {
            self.exact_trail.clear();
        }
        outcome
    }

    fn catch_up_restart_timestamp(&self, position: Time) -> Option<i64> {
        if self
            .last_catch_up
            .is_some_and(|restart| restart.elapsed() < PLAYBACK_RESTART_INTERVAL)
        {
            return None;
        }
        let last = self.last_decoded_position?;
        // Pay for restarting the decoder only when it avoids a meaningful
        // stretch of work. An index entry in the same GOP cannot help.
        let earliest = last.saturating_add(Time::from_fraction(1, 4));
        if position < earliest {
            return None;
        }
        let timestamp = |time| {
            source_time_to_stream_timestamp(time, self.stream_time_base, self.stream_start_time)
        };
        let stream = self.stream();
        indexed_keyframe_in_range(&stream, timestamp(earliest), timestamp(position))
            .then(|| timestamp(last))
    }

    pub fn seek(&mut self, position: Time) -> Result<(), String> {
        let target_timestamp = source_time_to_stream_timestamp(
            position,
            self.stream_time_base,
            self.stream_start_time,
        );
        self.seek_timestamp(position, target_timestamp, false)
    }

    fn seek_timestamp(
        &mut self,
        position: Time,
        target_timestamp: i64,
        frame_number: bool,
    ) -> Result<(), String> {
        shrimply_profiling::increment("Video decode / Seek");
        let _measurement = shrimply_profiling::measure("Video decode / Seek time");
        let result = unsafe {
            if frame_number {
                sys::av_seek_frame(
                    self.input.as_mut_ptr(),
                    self.stream_index as i32,
                    target_timestamp,
                    sys::AVSEEK_FLAG_BACKWARD,
                )
            } else {
                sys::avformat_seek_file(
                    self.input.as_mut_ptr(),
                    self.stream_index as i32,
                    i64::MIN,
                    target_timestamp,
                    target_timestamp,
                    sys::AVSEEK_FLAG_BACKWARD,
                )
            }
        };
        if result < 0 {
            return Err(format!(
                "seek video demuxer: {}",
                ffmpeg::Error::from(result)
            ));
        }
        self.decoder.flush();
        shrimply_profiling::increment("Video decode / Decoder flush");
        self.reset_stream_state();
        self.seek_started_at = Some(Instant::now());
        self.seek_target = Some(position);
        self.seek_first_frame_received = false;
        self.active_request = Some(DecodeRequestState {
            target: position,
            best_before: None,
        });
        Ok(())
    }

    fn unref_scratch_packet(&mut self) {
        unsafe {
            sys::av_packet_unref(ffmpeg::packet::Mut::as_mut_ptr(&mut self.scratch_packet));
        }
    }

    fn clear_preroll(&mut self) {
        self.preroll_cutoff_ts = None;
        self.drain_after_ts = None;
        self.drain_sync = false;
        if self.skipping_nonref {
            self.decoder
                .set_skip_frame(sys::AVDiscard::AVDISCARD_DEFAULT);
            self.skipping_nonref = false;
        }
    }

    fn can_decode_forward(
        &self,
        position: Time,
        backward_tolerance: Time,
        maximum_forward_gap: Option<Time>,
    ) -> bool {
        let Some(last_decoded_position) = self.last_decoded_position else {
            return false;
        };
        // Cancellation can consume the requested frame before it reaches the caller.
        // With no retained lookahead, reading forward would skip that frame.
        if position.saturating_add(backward_tolerance) < last_decoded_position
            || (position == last_decoded_position && self.lookahead.is_none())
        {
            return false;
        }
        let gap = position.saturating_sub(last_decoded_position);
        let long_gap = maximum_forward_gap.is_some_and(|max| gap > max);
        // Indexed raw frames are independent, and each skipped 4K frame
        // would otherwise mean reading another 16 MB or more.
        let raw_jump = self.indexed_catch_up
            && self.decoder.info().id() == ffmpeg::codec::Id::RAWVIDEO
            && gap > self.frame_duration;
        if long_gap || raw_jump {
            // If the demuxer index shows no closer keyframe ahead of our current position,
            // seeking would jump backward and re-decode the same GOP.
            let target_ts = source_time_to_stream_timestamp(
                position,
                self.stream_time_base,
                self.stream_start_time,
            );
            let last_ts = source_time_to_stream_timestamp(
                last_decoded_position,
                self.stream_time_base,
                self.stream_start_time,
            );
            let stream = self.stream();
            if index_covers_timestamp(&stream, target_ts)
                && let Some(keyframe_ts) = indexed_keyframe_timestamp(&stream, target_ts)
            {
                return keyframe_ts <= last_ts;
            }
            return !long_gap;
        }
        true
    }

    pub fn next_frame(&mut self, controls: DecodeControls<'_>) -> Result<NextFrame, String> {
        self.next_frame_with_sync(controls, false)
    }

    fn next_frame_with_sync(
        &mut self,
        controls: DecodeControls<'_>,
        synchronous: bool,
    ) -> Result<NextFrame, String> {
        let mut frame = ffmpeg::frame::Video::empty();
        let result = match self.next_raw_frame(controls, &mut frame, synchronous) {
            Ok(RawNextFrame::Lookahead(visual)) => Ok(NextFrame::Frame(visual)),
            Ok(RawNextFrame::Raw(position)) => self
                .wrap_decoded_frame(frame)
                .map(|wrapped| NextFrame::Frame((position, wrapped))),
            Ok(RawNextFrame::EndOfStream) => Ok(NextFrame::EndOfStream),
            Ok(RawNextFrame::Superseded) => Ok(NextFrame::Superseded),
            Err(error) => Err(error),
        };
        if result.is_err() {
            self.clear_active();
        }
        result
    }

    fn wrap_video_frame(&self, decoded: ffmpeg::frame::Video) -> Result<Arc<VideoFrame>, String> {
        #[cfg(target_os = "android")]
        let frame = if let Some(pool) = &self.android_pool
            && decoded.format() == ffmpeg::format::Pixel::MEDIACODEC
        {
            VideoFrame::from_android(decoded, pool.clone())?
        } else {
            VideoFrame::new(decoded)?
        };
        #[cfg(not(target_os = "android"))]
        let frame = VideoFrame::new(decoded)?;
        Ok(Arc::new(frame))
    }

    fn wrap_decoded_frame(
        &mut self,
        decoded: ffmpeg::frame::Video,
    ) -> Result<Arc<VideoFrame>, String> {
        let frame = self.wrap_video_frame(decoded)?;
        self.previous_decoded_frame =
            std::mem::replace(&mut self.last_decoded_frame, Arc::downgrade(&frame));
        Ok(frame)
    }

    fn next_raw_frame(
        &mut self,
        controls: DecodeControls<'_>,
        out: &mut ffmpeg::frame::Video,
        synchronous: bool,
    ) -> Result<RawNextFrame, String> {
        if self.cancel_if_superseded(controls) {
            return Ok(RawNextFrame::Superseded);
        }
        if let Some(frame) = self.lookahead.take() {
            return Ok(RawNextFrame::Lookahead(frame));
        }
        let mut send_was_blocked = false;
        loop {
            match self.receive_raw_frame(out, synchronous || self.drain_sync)? {
                RawReceiveState::Frame(position) => {
                    if self.cancel_if_superseded(controls) {
                        let wrapped = self.wrap_decoded_frame(std::mem::replace(
                            out,
                            ffmpeg::frame::Video::empty(),
                        ))?;
                        self.lookahead = Some((position, wrapped));
                        return Ok(RawNextFrame::Superseded);
                    }
                    return Ok(RawNextFrame::Raw(position));
                }
                RawReceiveState::EndOfStream => return Ok(RawNextFrame::EndOfStream),
                RawReceiveState::NeedInput if send_was_blocked => {
                    shrimply_profiling::increment("Video decode / Fatal send errors");
                    return Err(
                        "video decoder made no progress: send and receive both returned EAGAIN"
                            .to_string(),
                    );
                }
                RawReceiveState::NeedInput => {}
            }

            while !self.pending_packet && !self.input_eof {
                if self.cancel_if_superseded(controls) {
                    return Ok(RawNextFrame::Superseded);
                }
                self.read_packet()?;
            }
            if self.pending_packet {
                if self.scratch_packet.duration() > 0 {
                    self.frame_duration = ticks_to_time_saturating(
                        self.scratch_packet.duration(),
                        self.stream_time_base,
                    );
                }
                if let Some(cutoff_ts) = self.preroll_cutoff_ts {
                    let want_skip = self
                        .scratch_packet
                        .pts()
                        .or_else(|| self.scratch_packet.dts())
                        .is_some_and(|ts| ts < cutoff_ts);
                    if want_skip != self.skipping_nonref {
                        self.decoder.set_skip_frame(if want_skip {
                            sys::AVDiscard::AVDISCARD_NONREF
                        } else {
                            sys::AVDiscard::AVDISCARD_DEFAULT
                        });
                        self.skipping_nonref = want_skip;
                    }
                }
                let packet_passed_target = self.drain_after_ts.is_some_and(|target_ts| {
                    self.scratch_packet
                        .dts()
                        .or_else(|| self.scratch_packet.pts())
                        .is_some_and(|ts| ts > target_ts)
                });
                shrimply_profiling::increment("Video decode / Video packets offered");
                let submit_res = {
                    let _m = shrimply_profiling::measure("Video decode / Submit packet");
                    self.decoder.submit(Some(&self.scratch_packet))
                };
                match submit_res {
                    Ok(()) => {
                        self.pending_packet = false;
                        self.unref_scratch_packet();
                        if packet_passed_target {
                            self.drain_sync = true;
                        }
                        shrimply_profiling::increment("Video decode / Video packets accepted");
                        if self.cancel_if_superseded(controls) {
                            return Ok(RawNextFrame::Superseded);
                        }
                    }
                    Err(ffmpeg::Error::Other { errno }) if errno == libc::EAGAIN => {
                        shrimply_profiling::increment("Video decode / Send packet EAGAIN");
                        send_was_blocked = true;
                    }
                    Err(error) => {
                        shrimply_profiling::increment("Video decode / Fatal send errors");
                        return Err(format!("{} send packet: {error}", self.decoder_name));
                    }
                }
                continue;
            }

            if self.eof_sent {
                shrimply_profiling::increment("Video decode / Fatal receive errors");
                return Err(
                    "video decoder requested input after end-of-stream was sent".to_string()
                );
            }
            match self.decoder.submit(None) {
                Ok(()) => self.eof_sent = true,
                Err(ffmpeg::Error::Other { errno }) if errno == libc::EAGAIN => {
                    shrimply_profiling::increment("Video decode / Send EOF EAGAIN");
                    send_was_blocked = true;
                }
                Err(ffmpeg::Error::Eof) => {
                    self.eof_sent = true;
                    self.decoder_eof = true;
                    shrimply_profiling::increment("Video decode / Decoder EOF");
                    return Ok(RawNextFrame::EndOfStream);
                }
                Err(error) => {
                    shrimply_profiling::increment("Video decode / Fatal send errors");
                    return Err(format!("video decoder send EOF: {error}"));
                }
            }
        }
    }

    fn receive_raw_frame(
        &mut self,
        out: &mut ffmpeg::frame::Video,
        synchronous: bool,
    ) -> Result<RawReceiveState, String> {
        if self.decoder_eof {
            return Ok(RawReceiveState::EndOfStream);
        }

        let _measurement = shrimply_profiling::measure("Video decode / Receive frame");
        match self.decoder.receive_into(out, synchronous) {
            Ok(()) => {
                shrimply_profiling::increment("Video decode / Decoded frames received");
                let position = frame_time(
                    out,
                    self.stream_time_base,
                    self.stream_start_time,
                    self.frame_index,
                    self.last_decoded_position,
                    self.frame_duration,
                    self.seek_target.is_some(),
                )?;
                if self
                    .last_decoded_position
                    .is_some_and(|previous| position <= previous)
                {
                    self.nonadvancing_frames = self.nonadvancing_frames.saturating_add(1);
                    if self.nonadvancing_frames >= MAX_NONADVANCING_FRAMES {
                        return Err(format!(
                            "video decoder produced {MAX_NONADVANCING_FRAMES} non-advancing timestamps at {}",
                            position.as_label(),
                        ));
                    }
                } else {
                    self.nonadvancing_frames = 0;
                }
                self.last_decoded_position = Some(position);
                self.frame_index += 1;
                self.record_first_frame(out);
                Ok(RawReceiveState::Frame(position))
            }
            Err(ffmpeg::Error::Other { errno }) if errno == libc::EAGAIN => {
                shrimply_profiling::increment("Video decode / Receive frame EAGAIN");
                Ok(RawReceiveState::NeedInput)
            }
            Err(ffmpeg::Error::Eof) => {
                self.decoder_eof = true;
                shrimply_profiling::increment("Video decode / Decoder EOF");
                Ok(RawReceiveState::EndOfStream)
            }
            Err(error) => {
                shrimply_profiling::increment("Video decode / Fatal receive errors");
                Err(format!("video decoder receive frame: {error}"))
            }
        }
    }

    // Read at most one packet during prefetch, even on interleaved audio tails.
    fn read_packet(&mut self) -> Result<(), String> {
        self.unref_scratch_packet();
        let _m = shrimply_profiling::measure("Video decode / Read packet");
        match self.scratch_packet.read(&mut self.input) {
            Ok(()) => {
                shrimply_profiling::increment("Video decode / Demux packets read");
                self.pending_packet = self.scratch_packet.stream() == self.stream_index;
            }
            Err(ffmpeg::Error::Eof) => self.input_eof = true,
            Err(error) => return Err(format!("read video packet: {error}")),
        }
        Ok(())
    }

    fn eof_frame(
        &mut self,
        position: Time,
        candidate: Option<DecodedVisual>,
        stage: &str,
        exact: bool,
    ) -> Result<DecodeOutcome, String> {
        if exact {
            self.finish_exact(position);
        } else {
            self.active_request = None;
        }
        let frame = candidate.ok_or_else(|| self.missing_frame_error(position, stage))?;
        Ok(DecodeOutcome::Frame(Some(frame)))
    }

    fn missing_frame_error(&self, position: Time, stage: &str) -> String {
        format!(
            "{stage} without a usable frame: file={}, media_track_id={}, requested={}, last_decoded={}, seek_target={}, decoder_eof={}",
            self.source.path().display(),
            self.media_track_id,
            position.as_label(),
            self.last_decoded_position
                .map_or_else(|| "none".to_string(), |time| time.as_label()),
            self.seek_target
                .map_or_else(|| "none".to_string(), |time| time.as_label()),
            self.decoder_eof,
        )
    }

    fn record_first_frame(&mut self, frame: &ffmpeg::frame::Video) {
        if let Some(opened_at) = self.opened_at.take() {
            shrimply_profiling::record(
                "Video decode / Decoder open to first frame",
                opened_at.elapsed(),
            );
        }
        if !self.seek_first_frame_received {
            if let Some(seek_started_at) = self.seek_started_at {
                shrimply_profiling::record(
                    "Video decode / Seek to first decoded frame",
                    seek_started_at.elapsed(),
                );
            }
            self.seek_first_frame_received = true;
        }
        if self.initialized {
            return;
        }
        self.initialized = true;

        let hw_ctx = hw_frames_context(frame);
        let (software_format, initial_pool_size) = hw_ctx
            .map_or((sys::AVPixelFormat::AV_PIX_FMT_NONE, 0), |ctx| {
                (ctx.sw_format, ctx.initial_pool_size)
            });
        unsafe {
            let context = self.decoder.info().as_ptr();
            let raw_frame = frame.as_ptr();
            if !(*context).hw_device_ctx.is_null()
                && hw_ctx.is_none()
                && matches!(
                    frame.format(),
                    ffmpeg::format::Pixel::YUV420P
                        | ffmpeg::format::Pixel::YUVJ420P
                        | ffmpeg::format::Pixel::NV12
                )
            {
                HW_FALLBACK_GENERATION.fetch_add(1, std::sync::atomic::Ordering::Release);
            }
            tracing::info!(
                codec = self.decoder_name,
                codec_id = ?self.decoder.info().id(),
                flags = (*context).flags,
                low_delay = ((*context).flags & sys::AV_CODEC_FLAG_LOW_DELAY as i32) != 0,
                frame_format = ?frame.format(),
                // MediaCodec carries its surface buffer in data[3] without an AVHWFramesContext.
                hardware_surface = hw_ctx.is_some()
                    || (frame.format() == ffmpeg::format::Pixel::MEDIACODEC
                        && !(*raw_frame).data[3].is_null()),
                software_format = ?software_format,
                coded_width = (*context).coded_width,
                coded_height = (*context).coded_height,
                display_width = (*context).width,
                display_height = (*context).height,
                initial_pool_size,
                color_space = ?(*raw_frame).colorspace,
                color_range = ?(*raw_frame).color_range,
                color_primaries = ?(*raw_frame).color_primaries,
                color_transfer = ?(*raw_frame).color_trc,
                "received first decoded video frame",
            );
        }
    }

    fn finish_exact(&mut self, position: Time) {
        if self.seek_target == Some(position) {
            if let Some(seek_started_at) = self.seek_started_at.take() {
                shrimply_profiling::record(
                    "Video decode / Seek to requested exact frame",
                    seek_started_at.elapsed(),
                );
            }
            self.seek_target = None;
        }
        if self
            .active_request
            .as_ref()
            .is_some_and(|request| request.target == position)
        {
            self.active_request = None;
        }
    }

    fn cancel_if_superseded(&mut self, controls: DecodeControls<'_>) -> bool {
        let superseded = is_superseded(controls);
        if superseded {
            shrimply_profiling::increment("Video decode / Superseded requests");
            self.active_request = None;
        }
        superseded
    }
}

pub enum NextFrame {
    Frame(DecodedVisual),
    EndOfStream,
    Superseded,
}

enum RawNextFrame {
    Lookahead(DecodedVisual),
    Raw(Time),
    EndOfStream,
    Superseded,
}

enum RawReceiveState {
    Frame(Time),
    NeedInput,
    EndOfStream,
}

fn startup_pressure(error: &str) -> bool {
    let lower = error.to_ascii_lowercase();
    lower.contains("out of memory") || lower.contains("cannot allocate memory")
}

fn index_covers_timestamp(stream: &ffmpeg::Stream<'_>, target: i64) -> bool {
    unsafe {
        let count = sys::avformat_index_get_entries_count(stream.as_ptr());
        if count <= 0 {
            return false;
        }
        sys::avformat_index_get_entry(stream.as_ptr().cast_mut(), count - 1)
            .as_ref()
            .is_some_and(|entry| entry.timestamp >= target)
    }
}

fn indexed_keyframe_timestamp(stream: &ffmpeg::Stream<'_>, target: i64) -> Option<i64> {
    // Copy the timestamp while the selected stream and its index are borrowed.
    unsafe {
        sys::avformat_index_get_entry_from_timestamp(
            stream.as_ptr().cast_mut(),
            target,
            sys::AVSEEK_FLAG_BACKWARD,
        )
        .as_ref()
        .map(|entry| entry.timestamp)
    }
}

fn indexed_keyframe_in_range(stream: &ffmpeg::Stream<'_>, earliest: i64, target: i64) -> bool {
    indexed_keyframe_timestamp(stream, target)
        .is_some_and(|timestamp| timestamp >= earliest && timestamp <= target)
}

fn cached_frame(
    cached: Option<&DecodedVisual>,
    position: Time,
    frame_duration: Time,
) -> Option<DecodedVisual> {
    cached
        .filter(|frame| frame.0 <= position && position.saturating_sub(frame.0) < frame_duration)
        .cloned()
}

fn candidate_precedes_retained_lookahead<T>(
    candidate: &(Time, Arc<T>),
    previous_decoded: &Weak<T>,
    requested: Time,
    lookahead: Option<&(Time, Arc<T>)>,
    last_decoded: &Weak<T>,
) -> bool {
    candidate.0 <= requested
        && ptr::eq(Arc::as_ptr(&candidate.1), previous_decoded.as_ptr())
        && lookahead.is_some_and(|lookahead| {
            requested < lookahead.0 && ptr::eq(Arc::as_ptr(&lookahead.1), last_decoded.as_ptr())
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playback_catchup_only_skips_to_an_indexed_keyframe_before_the_target() {
        let context = unsafe { sys::avformat_alloc_context() };
        assert!(!context.is_null());
        let input = unsafe { ffmpeg::format::context::Input::wrap(context) };
        let stream = unsafe { sys::avformat_new_stream(context, ptr::null()) };
        assert!(!stream.is_null());
        for (position, timestamp, flags) in [
            (0, 0, sys::AVINDEX_KEYFRAME),
            (100, 15, 0),
            (200, 30, sys::AVINDEX_KEYFRAME),
            (300, 60, sys::AVINDEX_KEYFRAME),
        ] {
            assert!(
                unsafe {
                    sys::av_add_index_entry(
                        stream,
                        position,
                        timestamp,
                        1,
                        0,
                        i64::from(flags) as i32,
                    )
                } >= 0
            );
        }
        let stream = input.stream(0).unwrap();
        assert!(!indexed_keyframe_in_range(&stream, 10, 20));
        assert!(indexed_keyframe_in_range(&stream, 10, 45));
        assert!(!indexed_keyframe_in_range(&stream, 31, 59));
        assert!(indexed_keyframe_in_range(&stream, 31, 60));
    }

    #[test]
    fn quantized_candidate_precedes_retained_lookahead() {
        let candidate = (Time::from_fraction(33, 1_000), Arc::new(1));
        let requested = Time::from_fraction(1, 15);
        let lookahead = (Time::from_fraction(67, 1_000), Arc::new(2));
        let frame_duration = Time::from_fraction(33, 1_000);

        assert!(requested.saturating_sub(candidate.0) >= frame_duration);
        assert!(candidate_precedes_retained_lookahead(
            &candidate,
            &Arc::downgrade(&candidate.1),
            requested,
            Some(&lookahead),
            &Arc::downgrade(&lookahead.1),
        ));
    }

    #[test]
    fn stale_candidate_does_not_precede_retained_lookahead() {
        let previous = (Time::from_fraction(33, 1_000), Arc::new(1));
        let candidate = (previous.0, Arc::new(0));
        let requested = Time::from_fraction(1, 15);
        let lookahead = (Time::from_fraction(67, 1_000), Arc::new(2));

        assert!(!candidate_precedes_retained_lookahead(
            &candidate,
            &Arc::downgrade(&previous.1),
            requested,
            Some(&lookahead),
            &Arc::downgrade(&lookahead.1),
        ));
    }

    #[test]
    fn incomplete_or_mismatched_predecessor_state_is_rejected() {
        let candidate = (Time::from_fraction(33, 1_000), Arc::new(1));
        let requested = Time::from_fraction(1, 15);
        let lookahead = (Time::from_fraction(67, 1_000), Arc::new(2));
        let previous = Arc::downgrade(&candidate.1);
        let last = Arc::downgrade(&lookahead.1);

        assert!(!candidate_precedes_retained_lookahead(
            &candidate,
            &Weak::new(),
            requested,
            Some(&lookahead),
            &last,
        ));
        assert!(!candidate_precedes_retained_lookahead(
            &candidate, &previous, requested, None, &last,
        ));
        assert!(!candidate_precedes_retained_lookahead(
            &candidate,
            &previous,
            requested,
            Some(&lookahead),
            &Weak::new(),
        ));
        assert!(!candidate_precedes_retained_lookahead(
            &candidate,
            &previous,
            lookahead.0,
            Some(&lookahead),
            &last,
        ));
    }
}
