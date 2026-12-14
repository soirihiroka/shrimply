use crate::{
    DecodeControl, DecodeControls, DecodeMode, DecodedVisual, NextFrame,
    session::{IndexedCursor, is_superseded, validate_frame_geometry, wrap_packed_frame},
};
use ffmpeg_next as ffmpeg;
use panko_core::{Fraction, Time, fraction_new};
use shrimply_asset::{AssetSnapshot, ReadSeek};
use shrimply_braw::{ClipIndex, DecodeScale, DevelopOptions};
use std::sync::{Arc, Mutex, OnceLock};

const FRAME_PADDING: usize = 64;
const RGBA8_BYTES_PER_PIXEL: u32 = 4;
const MAX_POOLED_BUFFERS: usize = 4;

type BufferPool = Arc<Mutex<Vec<Vec<u8>>>>;

struct PooledFrame {
    bytes: Vec<u8>,
    pool: BufferPool,
}

impl Drop for PooledFrame {
    fn drop(&mut self) {
        if !self.bytes.is_empty() {
            recycle_buffer(&self.pool, std::mem::take(&mut self.bytes));
        }
    }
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
    cursor: IndexedCursor,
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
        validate_frame_geometry(index.width, index.height, pixel_limit, "BRAW")?;
        if index.frames.is_empty() {
            return Err("BRAW reported invalid video dimensions or timing".into());
        }
        let options = DevelopOptions::from_clip_metadata(&index.metadata);
        let (num, den) = index.frame_rate();
        let cursor = IndexedCursor::new(
            index.frames.len() as u64,
            fraction_new(i64::from(num), i64::from(den)),
        );
        Ok(Some(Self {
            source: source.clone(),
            reader,
            index,
            options,
            preview,
            decoder: None,
            packet_buf: Vec::new(),
            frame_pool: Arc::new(Mutex::new(Vec::new())),
            cursor,
        }))
    }

    pub(crate) fn dimensions(&self) -> (u32, u32) {
        let (_, [width, height]) = self
            .options
            .resolve_viewport(self.index.width, self.index.height);
        (width, height)
    }

    pub(crate) fn frame_rate(&self) -> Fraction {
        self.cursor.frame_rate()
    }

    pub(crate) fn duration(&self) -> Option<Time> {
        self.cursor.duration()
    }

    pub(crate) fn next_frame_time(&self) -> Option<Time> {
        self.cursor.next_frame_time()
    }

    pub(crate) fn seek(&mut self, time: Time) -> Result<(), String> {
        self.cursor.seek(time);
        Ok(())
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
        if is_superseded(controls) {
            return Ok(NextFrame::Superseded);
        }
        let Some(time) = self.next_frame_time() else {
            return Ok(NextFrame::EndOfStream);
        };
        let frame_idx =
            usize::try_from(self.cursor.next).map_err(|_| "BRAW frame index overflow")?;
        self.index
            .read_frame(&mut self.reader, frame_idx, &mut self.packet_buf)
            .map_err(|error| error.to_string())?;
        if is_superseded(controls) {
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
        let mut pooled = PooledFrame {
            bytes: self
                .frame_pool
                .lock()
                .ok()
                .and_then(|mut pool| pool.pop())
                .unwrap_or_default(),
            pool: self.frame_pool.clone(),
        };
        let decode_result = decoder.decode_rgba8_into(
            &self.packet_buf,
            &self.options,
            FRAME_PADDING,
            &mut pooled.bytes,
        );
        self.options.scale = DecodeScale::Full;
        let (width, height) = decode_result.map_err(|error| error.to_string())?;

        if is_superseded(controls) {
            return Ok(NextFrame::Superseded);
        }
        self.source.verify_current()?;
        let frame = wrap_packed_frame(
            [width, height],
            RGBA8_BYTES_PER_PIXEL,
            FRAME_PADDING,
            ffmpeg::format::Pixel::RGBA,
            pooled,
            |pooled| (pooled.bytes.as_mut_ptr(), pooled.bytes.len()),
            "BRAW RGBA8 frame",
        )?;
        self.cursor.next += 1;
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
        let expected = ((full_w / factor).max(1), (full_h / factor).max(1));
        if let Some(hit) =
            self.cursor
                .cached_hit(index, cached, controls, &self.source, |frame| {
                    (frame.1.native().width(), frame.1.native().height()) == expected
                })?
        {
            return Ok(NextFrame::Frame(hit));
        }
        self.cursor.next = index;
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
