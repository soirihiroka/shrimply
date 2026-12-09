use crate::{DecodeControl, DecodeControls, DecodeMode, DecodedVisual, NextFrame, VideoFrame};
use ffmpeg_next::{self as ffmpeg, sys};
use panko_core::{Fraction, Time, fraction_new, time_from_frame};
use shrimply_asset::{AssetSnapshot, ReadSeek};
use shrimply_braw::{ClipIndex, DecodeScale, DevelopOptions};
use std::{
    ffi::c_void,
    sync::{Arc, Mutex, OnceLock},
};

const FRAME_PADDING: usize = 64;
const RGBA8_BYTES_PER_PIXEL: u32 = 4;
const MAX_POOLED_BUFFERS: usize = 4;

type BufferPool = Arc<Mutex<Vec<Vec<u8>>>>;

struct PooledFrame {
    bytes: Vec<u8>,
    pool: BufferPool,
}

static HEADLESS_GPU: OnceLock<Option<(wgpu::Device, wgpu::Queue)>> = OnceLock::new();

fn headless_gpu() -> Option<(wgpu::Device, wgpu::Queue)> {
    HEADLESS_GPU
        .get_or_init(|| {
            let descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
            #[cfg(target_os = "android")]
            let descriptor = wgpu::InstanceDescriptor {
                flags: descriptor.flags
                    | wgpu::InstanceFlags::ALLOW_UNDERLYING_NONCOMPLIANT_ADAPTER,
                ..descriptor
            };
            let instance = wgpu::Instance::new(descriptor);
            let adapter =
                pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::HighPerformance,
                    ..Default::default()
                }))
                .or_else(|_| {
                    pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                        power_preference: wgpu::PowerPreference::LowPower,
                        force_fallback_adapter: true,
                        ..Default::default()
                    }))
                })
                .ok()?;
            let limits = adapter.limits();
            let (device, queue) =
                pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                    label: Some("Ika BRAW WebGPU"),
                    required_limits: limits,
                    memory_hints: wgpu::MemoryHints::Performance,
                    ..Default::default()
                }))
                .ok()?;
            Some((device, queue))
        })
        .clone()
}

pub(crate) struct BrawSession {
    source: AssetSnapshot,
    reader: Box<dyn ReadSeek>,
    index: ClipIndex,
    options: DevelopOptions,
    preview: bool,
    decoder: Option<shrimply_braw::Decoder>,
    packet_buf: Vec<u8>,
    frame_pool: BufferPool,
    next: u64,
}

impl BrawSession {
    pub(crate) fn open(
        source: &AssetSnapshot,
        track: u32,
        pixel_limit: Option<i64>,
        cancellation: Option<&DecodeControl>,
        preview: bool,
    ) -> Result<Option<Self>, String> {
        if track != 0 {
            return Ok(None);
        }
        let Some(extension) = source.path().extension().and_then(|ext| ext.to_str()) else {
            return Ok(None);
        };
        if !extension.eq_ignore_ascii_case("braw") {
            return Ok(None);
        }
        if cancellation.is_some_and(DecodeControl::superseded) {
            return Err("BRAW open superseded".into());
        }
        source.verify_current()?;
        let mut reader = source
            .open_reader()
            .map_err(|error| format!("Open BRAW file {}: {error}", source.path().display()))?;
        let index = ClipIndex::parse(&mut reader).map_err(|error| error.to_string())?;
        let pixels = u64::from(index.width) * u64::from(index.height);
        if pixels == 0
            || index.width > i32::MAX as u32
            || index.height > i32::MAX as u32
            || pixel_limit.is_some_and(|limit| pixels > limit.max(0) as u64)
            || index.frames.is_empty()
        {
            return Err("BRAW reported invalid video dimensions or timing".into());
        }
        let options = DevelopOptions::from_clip_metadata(&index.metadata);
        Ok(Some(Self {
            source: source.clone(),
            reader,
            index,
            options,
            preview,
            decoder: None,
            packet_buf: Vec::new(),
            frame_pool: Arc::new(Mutex::new(Vec::new())),
            next: 0,
        }))
    }

    pub(crate) fn dimensions(&self) -> (u32, u32) {
        let (_, [width, height]) = self
            .options
            .resolve_viewport(self.index.width, self.index.height);
        (width, height)
    }

    pub(crate) fn frame_rate(&self) -> Fraction {
        let (num, den) = self.index.frame_rate();
        fraction_new(i64::from(num), i64::from(den))
    }

    pub(crate) fn duration(&self) -> Option<Time> {
        time_from_frame(self.index.frames.len() as u64, self.frame_rate())
    }

    pub(crate) fn next_frame_time(&self) -> Option<Time> {
        (self.next < self.index.frames.len() as u64)
            .then(|| time_from_frame(self.next, self.frame_rate()))
            .flatten()
    }

    pub(crate) fn seek(&mut self, time: Time) {
        self.next = time.as_frame(self.frame_rate());
    }

    fn scale_for_mode(&self, mode: DecodeMode) -> DecodeScale {
        if !self.preview || !mode.allow_reduced_resolution() {
            return DecodeScale::Full;
        }
        let (width, height) = self.dimensions();
        let long_edge = width.max(height);
        if long_edge >= 7680 {
            DecodeScale::Quarter
        } else if long_edge >= 3840 {
            DecodeScale::Half
        } else {
            DecodeScale::Full
        }
    }

    pub(crate) fn next_frame(&mut self, controls: DecodeControls<'_>) -> Result<NextFrame, String> {
        self.decode_next_frame(controls, DecodeScale::Full)
    }

    fn decode_next_frame(
        &mut self,
        controls: DecodeControls<'_>,
        scale: DecodeScale,
    ) -> Result<NextFrame, String> {
        let superseded = || {
            controls
                .iter()
                .flatten()
                .any(|control| control.superseded())
        };
        if superseded() {
            return Ok(NextFrame::Superseded);
        }
        let Some(time) = self.next_frame_time() else {
            return Ok(NextFrame::EndOfStream);
        };
        self.source.verify_current()?;
        let frame_idx = usize::try_from(self.next).map_err(|_| "BRAW frame index overflow")?;
        self.index
            .read_frame(&mut self.reader, frame_idx, &mut self.packet_buf)
            .map_err(|error| error.to_string())?;
        if superseded() {
            return Ok(NextFrame::Superseded);
        }

        let decoder = match &mut self.decoder {
            Some(decoder) => decoder,
            None => {
                let (device, queue) =
                    headless_gpu().ok_or("No WebGPU adapter available for BRAW decoding")?;
                self.decoder
                    .insert(shrimply_braw::Decoder::new(device, queue))
            }
        };
        self.options.scale = scale;
        let mut rgba_bytes = self
            .frame_pool
            .lock()
            .ok()
            .and_then(|mut pool| pool.pop())
            .unwrap_or_default();
        let decode_result = decoder.decode_rgba8_into(
            &self.packet_buf,
            &self.options,
            FRAME_PADDING,
            &mut rgba_bytes,
        );
        self.options.scale = DecodeScale::Full;
        let (width, height) = decode_result.map_err(|error| error.to_string())?;

        if superseded() {
            recycle_buffer(&self.frame_pool, rgba_bytes);
            return Ok(NextFrame::Superseded);
        }
        self.source.verify_current()?;
        let frame = frame_from_rgba8(width, height, rgba_bytes, self.frame_pool.clone())?;
        self.next += 1;
        Ok(NextFrame::Frame((time, Arc::new(frame))))
    }

    pub(crate) fn frame_at(
        &mut self,
        index: u64,
        cached: Option<DecodedVisual>,
        controls: DecodeControls<'_>,
        mode: DecodeMode,
    ) -> Result<NextFrame, String> {
        let scale = self.scale_for_mode(mode);
        let (full_w, full_h) = self.dimensions();
        let factor = scale.factor();
        let expected_w = (full_w / factor).max(1);
        let expected_h = (full_h / factor).max(1);
        if let Some(frame) = cached
            && !controls
                .iter()
                .flatten()
                .any(|control| control.superseded())
            && time_from_frame(index, self.frame_rate()) == Some(frame.0)
            && frame.1.native().width() == expected_w
            && frame.1.native().height() == expected_h
        {
            self.source.verify_current()?;
            self.next = index.saturating_add(1);
            return Ok(NextFrame::Frame(frame));
        }
        self.next = index;
        self.decode_next_frame(controls, scale)
    }
}

fn recycle_buffer(pool: &BufferPool, bytes: Vec<u8>) {
    if let Ok(mut guard) = pool.lock()
        && guard.len() < MAX_POOLED_BUFFERS
    {
        guard.push(bytes);
    }
}

fn frame_from_rgba8(
    width: u32,
    height: u32,
    bytes: Vec<u8>,
    pool: BufferPool,
) -> Result<VideoFrame, String> {
    let stride = width
        .checked_mul(RGBA8_BYTES_PER_PIXEL)
        .filter(|value| *value <= i32::MAX as u32)
        .ok_or("Invalid BRAW RGBA8 stride")?;
    if u64::from(stride) * u64::from(height) + FRAME_PADDING as u64 != bytes.len() as u64 {
        recycle_buffer(&pool, bytes);
        return Err("Invalid BRAW RGBA8 frame layout".into());
    }
    let length = bytes.len();
    let owner = Box::into_raw(Box::new(PooledFrame { bytes, pool }));
    let data = unsafe { (*owner).bytes.as_mut_ptr() };
    let buffer = unsafe {
        sys::av_buffer_create(
            data,
            length,
            Some(release_rgba8),
            owner.cast::<c_void>(),
            sys::AV_BUFFER_FLAG_READONLY,
        )
    };
    if buffer.is_null() {
        unsafe { release_rgba8(owner.cast::<c_void>(), data) };
        return Err("Could not retain BRAW video frame".into());
    }
    let mut frame = ffmpeg::frame::Video::empty();
    frame.set_format(ffmpeg::format::Pixel::RGBA);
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

unsafe extern "C" fn release_rgba8(owner: *mut c_void, _: *mut u8) {
    let pooled = unsafe { Box::from_raw(owner.cast::<PooledFrame>()) };
    recycle_buffer(&pooled.pool, pooled.bytes);
}
