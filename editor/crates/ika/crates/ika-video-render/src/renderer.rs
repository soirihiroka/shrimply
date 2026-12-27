#[path = "arguments.rs"]
mod arguments;
#[path = "buffer.rs"]
mod buffer;
#[path = "denoise.rs"]
mod denoise;
#[path = "effects.rs"]
mod effects;
#[path = "gaussian.rs"]
mod gaussian;
#[path = "imported_frame.rs"]
mod imported_frame;
#[path = "obj.rs"]
mod obj;
#[path = "optical_flow.rs"]
mod optical_flow;
#[path = "video_surface.rs"]
pub(crate) mod video_surface;

pub use arguments::Arguments;
pub use buffer::Buffer;
pub use imported_frame::ImportedFrame;
pub use optical_flow::OpticalFlow;

use crate::device::{Device, checked_rgba_bytes, pod_bytes, write_buffer_padded};
use ika_compositing::{
    Region, VideoSampleMethod,
    native::{LayerKind, Nv12LayerParams, TextureAddressMode},
    wgpu_util::{self, Stage},
};
use std::{
    collections::HashMap,
    num::NonZeroU64,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

include!(concat!(env!("OUT_DIR"), "/kernels.rs"));

const INITIAL_UNIFORM_ARENA_BYTES: u64 = 64 * 1024;
pub(crate) const MAX_CACHED_BIND_BUFFERS: usize = 8;
const BIND_GROUP_CACHE_LIMIT: usize = 256;
pub const UNPACK_POOL_SLOTS: usize = 3;
const UNPACK_POOL_MAX_KEYS: usize = 6;
const UNPACK_BG_CACHE_LIMIT: usize = 32;

pub(crate) struct SubmissionState {
    done: AtomicBool,
    index: Mutex<Option<wgpu::SubmissionIndex>>,
}

impl SubmissionState {
    pub(crate) fn pending() -> Arc<Self> {
        Arc::new(Self {
            done: AtomicBool::new(false),
            index: Mutex::new(None),
        })
    }

    pub(crate) fn mark_done(&self) {
        self.done.store(true, Ordering::Release);
    }

    #[cfg(any(target_os = "linux", windows))]
    pub(crate) fn set_index(&self, index: Option<wgpu::SubmissionIndex>) {
        *self.index.lock().expect("submission index lock poisoned") = index;
    }

    pub(crate) fn attach_submit<K: Send + 'static>(
        self: &Arc<Self>,
        device: &Device,
        command_buffers: impl IntoIterator<Item = wgpu::CommandBuffer>,
        keepalive: K,
    ) -> bool {
        let index = device.queue.submit(command_buffers);
        *self.index.lock().expect("submission index lock poisoned") = index.clone();
        if index.is_some() {
            let state = self.clone();
            device.queue.on_submitted_work_done(move || {
                state.mark_done();
                wgpu_util::defer_drop(keepalive);
            });
            true
        } else {
            self.mark_done();
            wgpu_util::defer_drop(keepalive);
            false
        }
    }
}

#[derive(Clone)]
pub struct Submission {
    device: Arc<Device>,
    state: Option<Arc<SubmissionState>>,
}

impl Submission {
    pub(crate) fn empty(device: Arc<Device>) -> Self {
        Self {
            device,
            state: None,
        }
    }

    pub(crate) fn submit(device: Arc<Device>, command_buffer: wgpu::CommandBuffer) -> Self {
        let state = SubmissionState::pending();
        state.attach_submit(&device, Some(command_buffer), ());
        Self {
            device,
            state: Some(state),
        }
    }

    pub(crate) fn from_state(device: Arc<Device>, state: Arc<SubmissionState>) -> Self {
        Self {
            device,
            state: Some(state),
        }
    }

    pub fn completed(&self) -> Result<bool, String> {
        let Some(state) = &self.state else {
            return Ok(true);
        };
        if state.done.load(Ordering::Acquire) {
            return Ok(true);
        }
        self.device
            .device
            .poll(wgpu::PollType::Poll)
            .map_err(|error| format!("wgpu poll failed: {error}"))?;
        Ok(state.done.load(Ordering::Acquire))
    }

    pub fn wait(&self) -> Result<(), String> {
        let Some(state) = &self.state else {
            return Ok(());
        };
        if state.done.load(Ordering::Acquire) {
            return Ok(());
        }
        let index = state
            .index
            .lock()
            .expect("submission index lock poisoned")
            .clone();
        let Some(index) = index else {
            if state.done.load(Ordering::Acquire) {
                return Ok(());
            }
            return Err(
                "Cannot wait on an unsubmitted frame batch; finish or flush the batch first".into(),
            );
        };
        self.device
            .device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(index),
                timeout: None,
            })
            .map(|_| ())
            .map_err(|error| format!("wgpu wait failed: {error}"))?;
        state.mark_done();
        Ok(())
    }

    pub fn wait_timeout(&self, timeout: std::time::Duration) -> Result<bool, String> {
        let Some(state) = &self.state else {
            return Ok(true);
        };
        if state.done.load(Ordering::Acquire) {
            return Ok(true);
        }
        let index = state
            .index
            .lock()
            .expect("submission index lock poisoned")
            .clone();
        let Some(index) = index else {
            return Ok(state.done.load(Ordering::Acquire));
        };
        match self.device.device.poll(wgpu::PollType::Wait {
            submission_index: Some(index),
            timeout: Some(timeout),
        }) {
            Ok(_) => {
                state.mark_done();
                Ok(true)
            }
            Err(wgpu::PollError::Timeout) => Ok(state.done.load(Ordering::Acquire)),
            Err(error) => Err(format!("wgpu wait failed: {error}")),
        }
    }
}

pub struct Frame {
    buffer: Buffer,
    submission: Submission,
}

impl Frame {
    pub fn into_parts(self) -> (Buffer, Submission) {
        (self.buffer, self.submission)
    }

    pub fn completed(&self) -> Result<bool, String> {
        self.submission.completed()
    }
}

const UNIFORM_ARENA_SLOTS: usize = 8;

struct UniformSlot {
    buffer: wgpu::Buffer,
    buf_id: u64,
    capacity: u64,
}

impl UniformSlot {
    fn new(device: &wgpu::Device, capacity: u64) -> Self {
        Self {
            buffer: wgpu_util::buffer(
                device,
                "Ika batch uniforms",
                capacity,
                wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            ),
            buf_id: Device::next_raw_buffer_id(),
            capacity,
        }
    }
}

struct UniformArena {
    slots: [UniformSlot; UNIFORM_ARENA_SLOTS],
    active: usize,
    cursor: u64,
    scratch: Vec<u8>,
}

impl UniformArena {
    fn new(device: &wgpu::Device) -> Self {
        Self {
            slots: std::array::from_fn(|_| UniformSlot::new(device, INITIAL_UNIFORM_ARENA_BYTES)),
            active: 0,
            cursor: 0,
            scratch: Vec::with_capacity(4096),
        }
    }

    fn upload(&mut self, device: &Device, data: &[u8]) -> (wgpu::Buffer, u64, u64) {
        let align = device.min_uniform_align;
        let len = (data.len() as u64).max(4).next_multiple_of(4);
        let aligned_cursor = self.cursor.next_multiple_of(align);
        let end = aligned_cursor.saturating_add(len);
        let slot = &mut self.slots[self.active];
        if end > slot.capacity {
            let new_cap = len.next_power_of_two().max(slot.capacity.saturating_mul(2));
            *slot = UniformSlot::new(&device.device, new_cap);
            device.bump_eviction_gen();
            write_buffer_padded(&device.queue, &slot.buffer, 0, data);
            self.cursor = len.next_multiple_of(align);
            return (slot.buffer.clone(), slot.buf_id, 0);
        }
        write_buffer_padded(&device.queue, &slot.buffer, aligned_cursor, data);
        self.cursor = end.next_multiple_of(align);
        (slot.buffer.clone(), slot.buf_id, aligned_cursor)
    }

    fn upload_scratch(&mut self, device: &Device) -> (wgpu::Buffer, u64, u64) {
        let data = std::mem::take(&mut self.scratch);
        let uploaded = self.upload(device, &data);
        self.scratch = data;
        uploaded
    }

    fn reset(&mut self) {
        self.active = (self.active + 1) % UNIFORM_ARENA_SLOTS;
        self.cursor = 0;
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct BindGroupKey {
    pub(crate) kernel: &'static str,
    pub(crate) uniform: Option<(u64, u64, u64)>,
    pub(crate) buffer_count: u8,
    pub(crate) buffers: [u64; MAX_CACHED_BIND_BUFFERS],
}

#[derive(Default)]
struct BindGroupCache {
    entries: HashMap<BindGroupKey, (wgpu::BindGroup, u64)>,
    clock: u64,
    eviction_gen: u64,
}

impl BindGroupCache {
    fn sync_gen(&mut self, eviction_gen: u64) {
        if self.eviction_gen != eviction_gen {
            self.entries.clear();
            self.eviction_gen = eviction_gen;
        }
    }

    fn get(&mut self, eviction_gen: u64, key: &BindGroupKey) -> Option<wgpu::BindGroup> {
        self.sync_gen(eviction_gen);
        let entry = self.entries.get_mut(key)?;
        self.clock = self.clock.wrapping_add(1);
        entry.1 = self.clock;
        Some(entry.0.clone())
    }

    fn insert(&mut self, eviction_gen: u64, key: BindGroupKey, group: wgpu::BindGroup) {
        self.sync_gen(eviction_gen);
        if self.entries.len() >= BIND_GROUP_CACHE_LIMIT
            && !self.entries.contains_key(&key)
            && let Some(oldest) = self
                .entries
                .iter()
                .min_by_key(|(_, (_, stamp))| *stamp)
                .map(|(k, _)| *k)
        {
            self.entries.remove(&oldest);
        }
        self.clock = self.clock.wrapping_add(1);
        self.entries.insert(key, (group, self.clock));
    }
}

struct UnpackSlot {
    full_view: wgpu::TextureView,
    mip_views: Vec<wgpu::TextureView>,
    mip_bind_groups: Vec<wgpu::BindGroup>,
}

impl UnpackSlot {
    fn new(
        device: &wgpu::Device,
        pipelines: &crate::device::UnpackPipelines,
        linear_sampler: &wgpu::Sampler,
        size: [u32; 2],
        mip_level_count: u32,
    ) -> Self {
        let texture = ika::gpu::texture_2d_with_mips(
            device,
            "Ika preview texture",
            size,
            mip_level_count,
            1,
            wgpu::TextureFormat::Rgba8Unorm,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let full_view = texture.create_view(&Default::default());
        let mip_views: Vec<wgpu::TextureView> = (0..mip_level_count)
            .map(|level| wgpu_util::mip_view(&texture, level))
            .collect();
        let mip_bind_groups: Vec<wgpu::BindGroup> = (1..mip_level_count as usize)
            .map(|level| {
                wgpu_util::bind_group(
                    device,
                    "Ika preview mip",
                    &pipelines.blit_linear.layout,
                    &[
                        wgpu_util::bg_tex(2, &mip_views[level - 1]),
                        wgpu_util::bg_sampler(3, linear_sampler),
                    ],
                )
            })
            .collect();
        Self {
            full_view,
            mip_views,
            mip_bind_groups,
        }
    }
}

/// One retained preview stream. A pooled scratch view can be overwritten by
/// another stream while this one is paused.
pub struct PreviewTexture {
    buffer_id: u64,
    slot: UnpackSlot,
}

impl PreviewTexture {
    pub fn view_for(&self, buffer: &Buffer, size: [u32; 2]) -> Option<wgpu::TextureView> {
        let texture = self.slot.full_view.texture();
        (self.buffer_id == buffer.id() && [texture.width(), texture.height()] == size)
            .then(|| self.slot.full_view.clone())
    }
}

struct UnpackPoolEntry {
    slots: Vec<UnpackSlot>,
    next: usize,
    last_used: u64,
}

struct FrameBatch {
    encoder: Option<wgpu::CommandEncoder>,
    keepalive: Vec<Buffer>,
    submission_state: Arc<SubmissionState>,
    submitted: bool,
}

impl FrameBatch {
    fn new() -> Self {
        Self {
            encoder: None,
            keepalive: Vec::new(),
            submission_state: SubmissionState::pending(),
            submitted: false,
        }
    }

    fn encoder_and_keepalive(
        &mut self,
        device: &wgpu::Device,
    ) -> (&mut wgpu::CommandEncoder, &mut Vec<Buffer>) {
        let encoder = self.encoder.get_or_insert_with(|| {
            device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Ika frame batch"),
            })
        });
        (encoder, &mut self.keepalive)
    }

    fn finish(mut self, device: &Arc<Device>) -> Option<Submission> {
        self.submitted = true;
        let Some(encoder) = self.encoder.take() else {
            self.submission_state.mark_done();
            return None;
        };
        let keepalive = std::mem::take(&mut self.keepalive);
        self.submission_state
            .attach_submit(device, Some(encoder.finish()), keepalive);
        Some(Submission::from_state(
            device.clone(),
            self.submission_state.clone(),
        ))
    }
}

impl Drop for FrameBatch {
    fn drop(&mut self) {
        if !self.submitted {
            self.submission_state.mark_done();
        }
    }
}

pub struct Renderer {
    pub(crate) device: Arc<Device>,
    pub(crate) gaussian: Option<gaussian::State>,
    pub(crate) obj: Option<obj::State>,
    raster_3d: Option<ika::gpu::scene::GpuRenderer>,
    pub(crate) background: Option<Arc<Stage<wgpu::ComputePipeline>>>,
    pub(crate) linear_sampler: wgpu::Sampler,
    pub(crate) export_staging: Option<wgpu::Buffer>,
    #[cfg(any(target_os = "linux", windows))]
    cuda_input: ika_video::cuda::Transfer,
    #[cfg(any(target_os = "linux", windows))]
    cuda_output: ika_video::cuda::Transfer,
    #[cfg(target_os = "android")]
    pub(crate) android_images: crate::android_image::Importer,
    #[cfg(windows)]
    pub(crate) windows_images: crate::windows_image::Importer,
    pub(crate) nv12_upload: Option<video_surface::Nv12UploadTextures>,
    pub(crate) sw_scaler: Option<ika_video::RgbFrameConverter>,
    batch: Mutex<Option<FrameBatch>>,
    batch_gen: std::sync::atomic::AtomicU64,
    uniforms: Mutex<UniformArena>,
    bind_groups: Mutex<BindGroupCache>,
    unpack_pool: HashMap<([u32; 2], bool), UnpackPoolEntry>,
    unpack_clock: u64,
    unpack_width: u32,
    unpack_width_buf: wgpu::Buffer,
    unpack_bg_cache: HashMap<u64, wgpu::BindGroup>,
    unpack_bg_eviction_gen: u64,
}

impl Renderer {
    pub fn new() -> Result<Self, String> {
        let device = Device::get()?;
        let linear_sampler = wgpu_util::sampler(
            &device.device,
            "Ika linear sampler",
            true,
            true,
            [wgpu::AddressMode::ClampToEdge; 2],
        );
        let uniforms = UniformArena::new(&device.device);
        let unpack_width_buf = wgpu_util::buffer(
            &device.device,
            "Ika unpack width",
            16,
            wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        );
        let eviction_gen = device.pool_eviction_gen();
        Ok(Self {
            device,
            gaussian: None,
            obj: None,
            raster_3d: None,
            background: None,
            linear_sampler,
            export_staging: None,
            #[cfg(any(target_os = "linux", windows))]
            cuda_input: Default::default(),
            #[cfg(any(target_os = "linux", windows))]
            cuda_output: Default::default(),
            #[cfg(target_os = "android")]
            android_images: Default::default(),
            #[cfg(windows)]
            windows_images: Default::default(),
            nv12_upload: None,
            sw_scaler: None,
            batch: Mutex::new(None),
            batch_gen: std::sync::atomic::AtomicU64::new(0),
            uniforms: Mutex::new(uniforms),
            bind_groups: Mutex::new(BindGroupCache {
                eviction_gen,
                ..Default::default()
            }),
            unpack_pool: HashMap::new(),
            unpack_clock: 0,
            unpack_width: 0,
            unpack_width_buf,
            unpack_bg_cache: HashMap::new(),
            unpack_bg_eviction_gen: eviction_gen,
        })
    }

    pub fn device(&self) -> &wgpu::Device {
        &self.device.device
    }

    pub fn trim_buffer_pool(&self) {
        self.device.trim_buffer_pool();
    }

    pub fn queue(&self) -> &wgpu::Queue {
        &self.device.queue
    }

    pub fn set_video_context_limit(&mut self, _maximum: usize) {}
    pub fn clear_video_contexts(&mut self) {
        #[cfg(any(target_os = "linux", windows))]
        {
            let cuda_input = std::mem::take(&mut self.cuda_input);
            let cuda_output = std::mem::take(&mut self.cuda_output);
            wgpu_util::defer_slow_drop((cuda_input, cuda_output));
        }
        #[cfg(target_os = "android")]
        wgpu_util::defer_drop(std::mem::take(&mut self.android_images));
        #[cfg(windows)]
        wgpu_util::defer_drop(std::mem::take(&mut self.windows_images));
        if let Some(nv12) = self.nv12_upload.take() {
            wgpu_util::defer_drop(nv12);
        }
    }
    pub fn retire_native_transfers(&mut self) -> Result<(), String> {
        Ok(())
    }

    pub fn warmup(&mut self) -> Result<(), String> {
        if self.device.warmed.load(Ordering::Acquire) {
            return Ok(());
        }
        // Compile the general composite_layer fallback (NIS, xBRZ, motion blur)
        // only when a layer actually requires it.
        for name in [
            "clear_canvas",
            "composite_layer_rgba_normal",
            "composite_layer_rgba",
            "composite_layer_rgba_scaled",
            "point_pipeline",
            "video_420_to_rgba",
            "video_nv12_texture_to_rgba",
        ] {
            if let Some(kernel) = KERNELS.iter().find(|k| k.name == name) {
                let _ = self.device.pipeline(kernel.name, kernel.wgsl);
            }
        }
        let _ = self.device.compositor();
        let _ = self.device.unpack_pipelines();
        self.device.warmed.store(true, Ordering::Release);
        wgpu_util::flush_pipeline_cache_async();
        Ok(())
    }

    pub fn batch_generation(&self) -> u64 {
        self.batch_gen.load(Ordering::Acquire)
    }

    pub fn begin_frame_encoder(&self) {
        self.batch_gen.fetch_add(1, Ordering::AcqRel);
        let previous = {
            let mut guard = self.batch.lock().expect("frame batch poisoned");
            let prev = guard.take();
            *guard = Some(FrameBatch::new());
            prev
        };
        if previous.is_some() {
            drop(previous);
            self.reset_uniform_cursor();
        }
    }

    fn take_and_submit_batch(&self, reopen: bool) -> Option<Submission> {
        let batch = {
            let mut guard = self.batch.lock().expect("frame batch poisoned");
            let existing = guard.take()?;
            if reopen {
                *guard = Some(FrameBatch::new());
            }
            existing
        };
        let submission = batch.finish(&self.device);
        if submission.is_some() {
            self.batch_gen.fetch_add(1, Ordering::AcqRel);
            self.reset_uniform_cursor();
        }
        submission
    }

    pub fn flush_frame_encoder(&self) -> Option<Submission> {
        self.take_and_submit_batch(true)
    }

    pub fn finish_frame_encoder(&self) -> Option<Submission> {
        self.take_and_submit_batch(false)
    }

    pub(crate) fn upload_uniform(&self, bytes: &[u8]) -> (wgpu::Buffer, u64, u64) {
        self.uniforms
            .lock()
            .expect("uniform arena poisoned")
            .upload(&self.device, bytes)
    }

    pub(crate) fn reset_uniform_cursor(&self) {
        self.uniforms
            .lock()
            .expect("uniform arena poisoned")
            .reset();
    }

    pub(crate) fn cached_bind_group(
        &self,
        key: BindGroupKey,
        create: impl FnOnce() -> wgpu::BindGroup,
    ) -> wgpu::BindGroup {
        let eviction_gen = self.device.pool_eviction_gen();
        if let Some(cached) = self
            .bind_groups
            .lock()
            .expect("bind group cache poisoned")
            .get(eviction_gen, &key)
        {
            return cached;
        }
        let created = create();
        self.bind_groups
            .lock()
            .expect("bind group cache poisoned")
            .insert(eviction_gen, key, created.clone());
        created
    }

    pub fn encode_with_batch<T>(
        &self,
        label: &str,
        encode: impl FnOnce(&mut wgpu::CommandEncoder) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut guard = self.batch.lock().expect("frame batch poisoned");
        if let Some(batch) = guard.as_mut() {
            let (encoder, _) = batch.encoder_and_keepalive(&self.device.device);
            return encode(encoder);
        }
        drop(guard);
        let mut encoder = self
            .device
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some(label) });
        let result = encode(&mut encoder)?;
        let _ = Submission::submit(self.device.clone(), encoder.finish());
        self.reset_uniform_cursor();
        Ok(result)
    }

    pub(crate) fn with_encoder(
        &self,
        label: &str,
        encode: impl FnOnce(&mut wgpu::CommandEncoder, Option<&mut Vec<Buffer>>) -> Result<(), String>,
    ) -> Result<Submission, String> {
        let mut guard = self.batch.lock().expect("frame batch poisoned");
        if let Some(batch) = guard.as_mut() {
            let (encoder, keepalive) = batch.encoder_and_keepalive(&self.device.device);
            encode(encoder, Some(keepalive))?;
            return Ok(Submission::from_state(
                self.device.clone(),
                batch.submission_state.clone(),
            ));
        }
        drop(guard);
        let mut encoder = self
            .device
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some(label) });
        encode(&mut encoder, None)?;
        let submission = Submission::submit(self.device.clone(), encoder.finish());
        self.reset_uniform_cursor();
        Ok(submission)
    }

    pub fn arguments(&self, name: &str) -> Result<Arguments, String> {
        let kernel = KERNELS
            .iter()
            .find(|k| k.name == name)
            .ok_or_else(|| format!("Unknown GPU compute kernel {name}"))?;
        Ok(Arguments::new(kernel))
    }

    pub fn upload(&self, bytes: &[u8]) -> Result<Buffer, String> {
        Buffer::upload(&self.device, bytes)
    }

    pub fn allocate(&self, length: usize) -> Result<Buffer, String> {
        Buffer::allocate(&self.device, length)
    }

    pub fn readback(&self, source: &Buffer) -> Result<Vec<u8>, String> {
        let _ = self.flush_frame_encoder();
        source.readback()
    }

    pub fn pack_texture_view(
        &self,
        source: &wgpu::TextureView,
    ) -> Result<(Buffer, Submission), String> {
        self.pack_texture_view_opaque(source, false)
    }

    pub fn pack_texture_view_opaque(
        &self,
        source: &wgpu::TextureView,
        opaque: bool,
    ) -> Result<(Buffer, Submission), String> {
        let texture = source.texture();
        let size = texture.size();
        let output = self.allocate(checked_rgba_bytes(
            size.width,
            size.height,
            "Packed texture",
        )?)?;
        let bytes_per_row = size.width.saturating_mul(4);
        let direct_dma = opaque
            && texture.format() == wgpu::TextureFormat::Rgba8Unorm
            && texture.usage().contains(wgpu::TextureUsages::COPY_SRC)
            && bytes_per_row.is_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let submission = self.with_encoder("Ika pack texture", |encoder, keepalive| {
            if direct_dma {
                encoder.copy_texture_to_buffer(
                    wgpu::TexelCopyTextureInfo {
                        texture,
                        mip_level: 0,
                        origin: wgpu::Origin3d::ZERO,
                        aspect: wgpu::TextureAspect::All,
                    },
                    wgpu::TexelCopyBufferInfo {
                        buffer: output.raw(),
                        layout: wgpu::TexelCopyBufferLayout {
                            offset: 0,
                            bytes_per_row: Some(bytes_per_row),
                            rows_per_image: Some(size.height),
                        },
                    },
                    wgpu::Extent3d {
                        width: size.width,
                        height: size.height,
                        depth_or_array_layers: 1,
                    },
                );
            } else {
                self.device.compositor().pack_rgba(
                    &self.device.device,
                    encoder,
                    source,
                    output.raw(),
                );
            }
            if let Some(keepalive) = keepalive {
                keepalive.push(output.clone());
            }
            Ok(())
        })?;
        Ok((output, submission))
    }

    fn prepare_unpack_bg(&mut self, buffer: &Buffer, width: u32) -> wgpu::BindGroup {
        if self.unpack_width != width {
            self.device
                .queue
                .write_buffer(&self.unpack_width_buf, 0, &width.to_ne_bytes());
            self.unpack_width = width;
        }
        let eviction_gen = self.device.pool_eviction_gen();
        if self.unpack_bg_eviction_gen != eviction_gen {
            self.unpack_bg_cache.clear();
            self.unpack_bg_eviction_gen = eviction_gen;
        }
        let raw_id = buffer.raw_id();
        if let Some(bg) = self.unpack_bg_cache.get(&raw_id) {
            return bg.clone();
        }
        if self.unpack_bg_cache.len() >= UNPACK_BG_CACHE_LIMIT {
            self.unpack_bg_cache.clear();
        }
        let pipelines = self.device.unpack_pipelines();
        let bg = wgpu_util::bind_group(
            &self.device.device,
            "Ika unpack rgba",
            &pipelines.buffer_rgba.layout,
            &[
                wgpu_util::bg_buf(0, buffer.raw()),
                wgpu_util::bg_buf(1, &self.unpack_width_buf),
            ],
        );
        self.unpack_bg_cache.insert(raw_id, bg.clone());
        bg
    }

    fn submit_unpack_slot(&self, buffer: &Buffer, unpack_bg: &wgpu::BindGroup, slot: &UnpackSlot) {
        let pipelines = self.device.unpack_pipelines();
        let encode_unpack = |encoder: &mut wgpu::CommandEncoder| {
            {
                let mut pass = wgpu_util::render_pass(
                    encoder,
                    "Ika unpack preview",
                    &[Some(wgpu_util::color_attachment(
                        &slot.mip_views[0],
                        None,
                        // SAFETY: Fullscreen triangle with `blend: None` overwrites every texel.
                        wgpu::LoadOp::DontCare(unsafe { wgpu::LoadOpDontCare::enabled() }),
                        wgpu::StoreOp::Store,
                    ))],
                    None,
                );
                pass.set_pipeline(&pipelines.buffer_rgba.pipeline);
                pass.set_bind_group(0, unpack_bg, &[]);
                pass.draw(0..3, 0..1);
            }
            for (level, bg) in slot.mip_bind_groups.iter().enumerate() {
                let mut pass = wgpu_util::render_pass(
                    encoder,
                    "Ika preview mip",
                    &[Some(wgpu_util::color_attachment(
                        &slot.mip_views[level + 1],
                        None,
                        // SAFETY: Fullscreen triangle with `blend: None` overwrites every texel.
                        wgpu::LoadOp::DontCare(unsafe { wgpu::LoadOpDontCare::enabled() }),
                        wgpu::StoreOp::Store,
                    ))],
                    None,
                );
                pass.set_pipeline(&pipelines.blit_linear.pipeline);
                pass.set_bind_group(0, bg, &[]);
                pass.draw(0..3, 0..1);
            }
        };

        let mut guard = self.batch.lock().expect("frame batch poisoned");
        if let Some(batch) = guard.as_mut() {
            encode_unpack(batch.encoder_and_keepalive(&self.device.device).0);
            batch.keepalive.push(buffer.clone());
            drop(guard);
            let _ = self.flush_frame_encoder();
        } else {
            drop(guard);
            let mut encoder =
                self.device
                    .device
                    .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                        label: Some("Ika unpack preview"),
                    });
            encode_unpack(&mut encoder);
            self.device.queue.submit(Some(encoder.finish()));
        }
    }

    pub fn unpack_to_texture(
        &mut self,
        buffer: &Buffer,
        size: [u32; 2],
        mipmaps: bool,
    ) -> wgpu::TextureView {
        let size = [size[0].max(1), size[1].max(1)];
        let mip_level_count = if mipmaps {
            size[0].max(size[1]).ilog2() + 1
        } else {
            1
        };
        let unpack_bg = self.prepare_unpack_bg(buffer, size[0]);
        let key = (size, mipmaps);
        let slot_index = {
            if !self.unpack_pool.contains_key(&key)
                && self.unpack_pool.len() >= UNPACK_POOL_MAX_KEYS
                && let Some(oldest) = self
                    .unpack_pool
                    .iter()
                    .min_by_key(|(_, entry)| entry.last_used)
                    .map(|(&k, _)| k)
                && let Some(old) = self.unpack_pool.remove(&oldest)
            {
                wgpu_util::defer_drop(old);
            }
            self.unpack_clock = self.unpack_clock.wrapping_add(1);
            let clock = self.unpack_clock;
            let pipelines = self.device.unpack_pipelines();
            let device = &self.device.device;
            let linear_sampler = &self.linear_sampler;
            let entry = self
                .unpack_pool
                .entry(key)
                .or_insert_with(|| UnpackPoolEntry {
                    slots: Vec::with_capacity(UNPACK_POOL_SLOTS),
                    next: 0,
                    last_used: clock,
                });
            entry.last_used = clock;
            if entry.slots.len() < UNPACK_POOL_SLOTS {
                entry.slots.push(UnpackSlot::new(
                    device,
                    pipelines,
                    linear_sampler,
                    size,
                    mip_level_count,
                ));
                entry.slots.len() - 1
            } else {
                let idx = entry.next;
                entry.next = (idx + 1) % entry.slots.len();
                idx
            }
        };
        let slot = &self.unpack_pool[&key].slots[slot_index];
        let full_view = slot.full_view.clone();
        self.submit_unpack_slot(buffer, &unpack_bg, slot);
        full_view
    }

    /// Unpack into a dedicated texture that will never alias pooled preview slots.
    pub fn unpack_to_owned_texture(
        &mut self,
        buffer: &Buffer,
        size: [u32; 2],
        mipmaps: bool,
    ) -> wgpu::TextureView {
        let levels = if mipmaps { u32::MAX } else { 1 };
        self.unpack_preview(&mut None, buffer, size, levels)
    }

    /// Reuse a stream's target in queue order. Non-mipped draws explicitly
    /// sample level zero, so the inspector can share a larger mip chain.
    pub fn unpack_preview(
        &mut self,
        stream: &mut Option<PreviewTexture>,
        buffer: &Buffer,
        size: [u32; 2],
        levels: u32,
    ) -> wgpu::TextureView {
        let size = size.map(|axis| axis.max(1));
        let levels = levels.clamp(1, size[0].max(size[1]).ilog2() + 1);
        if let Some(target) = stream {
            let texture = target.slot.full_view.texture();
            if texture.mip_level_count() >= levels
                && let Some(view) = target.view_for(buffer, size)
            {
                return view;
            }
            if [texture.width(), texture.height()] != size || texture.mip_level_count() != levels {
                *stream = None;
            }
        }
        let unpack_bg = self.prepare_unpack_bg(buffer, size[0]);
        let target = stream.get_or_insert_with(|| PreviewTexture {
            buffer_id: buffer.id(),
            slot: UnpackSlot::new(
                &self.device.device,
                self.device.unpack_pipelines(),
                &self.linear_sampler,
                size,
                levels,
            ),
        });
        target.buffer_id = buffer.id();
        self.submit_unpack_slot(buffer, &unpack_bg, &target.slot);
        target.slot.full_view.clone()
    }

    pub(crate) fn upload_mipmapped_texture(
        &self,
        label: &str,
        size: [u32; 2],
        format: wgpu::TextureFormat,
        bytes_per_pixel: u32,
        bytes: &[u8],
    ) -> wgpu::TextureView {
        let [w, h] = [size[0].max(1), size[1].max(1)];
        let levels = w.max(h).ilog2() + 1;
        let texture = ika::gpu::texture_2d_with_mips(
            &self.device.device,
            label,
            [w, h],
            levels,
            1,
            format,
            wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST
                | wgpu::TextureUsages::RENDER_ATTACHMENT,
        );
        self.device.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            bytes,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w * bytes_per_pixel),
                rows_per_image: Some(h),
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        if levels > 1 {
            let mut encoder = self
                .device
                .device
                .create_command_encoder(&Default::default());
            self.generate_mips(&mut encoder, &texture, levels);
            self.device.queue.submit(Some(encoder.finish()));
        }
        texture.create_view(&Default::default())
    }

    pub(crate) fn generate_mips(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        texture: &wgpu::Texture,
        levels: u32,
    ) {
        self.device.compositor().generate_mips(
            &self.device.device,
            encoder,
            &self.linear_sampler,
            texture,
            levels,
        );
    }

    pub fn dispatch(&self, arguments: Arguments, extent: [usize; 3]) -> Result<Submission, String> {
        self.dispatch_batch_extents(std::iter::once((&arguments, extent)))
    }

    pub fn dispatch_batch<'a>(
        &self,
        stages: impl IntoIterator<Item = &'a Arguments>,
        extent: [usize; 3],
    ) -> Result<Submission, String> {
        self.dispatch_batch_extents(stages.into_iter().map(|args| (args, extent)))
    }

    fn encode_active_extents(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        active: &[(&Arguments, [usize; 3])],
        mut keepalive: Option<&mut Vec<Buffer>>,
    ) {
        let align = self.device.min_uniform_align as usize;
        let mut uniform_slices = Vec::with_capacity(active.len());
        let uniform_upload = {
            let mut arena = self.uniforms.lock().expect("uniform arena poisoned");
            arena.scratch.clear();
            for (args, _) in active {
                if args.kernel.uniform_binding.is_some() {
                    let offset = arena.scratch.len();
                    let bytes = if args.uniform_bytes.is_empty() {
                        &[0u8; 16][..]
                    } else {
                        &args.uniform_bytes
                    };
                    arena.scratch.extend_from_slice(bytes);
                    let padded = arena.scratch.len().next_multiple_of(align);
                    arena.scratch.resize(padded, 0);
                    uniform_slices.push(Some((offset as u64, bytes.len() as u64)));
                } else {
                    uniform_slices.push(None);
                }
            }
            (!arena.scratch.is_empty()).then(|| arena.upload_scratch(&self.device))
        };
        let mut entries = Vec::new();
        let mut prepared = Vec::with_capacity(active.len());
        for ((args, extent), slice) in active.iter().zip(uniform_slices) {
            let compiled = self.device.pipeline(args.kernel.name, args.kernel.wgsl);
            let uniform_binding =
                match (args.kernel.uniform_binding, slice, uniform_upload.as_ref()) {
                    (Some(binding), Some((rel_offset, size)), Some((buf, buf_id, base_offset))) => {
                        Some((binding, buf, *buf_id, base_offset + rel_offset, size))
                    }
                    _ => None,
                };
            if let Some(keepalive) = keepalive.as_deref_mut() {
                for (_, value) in &args.bindings {
                    if let arguments::BindingValue::Buffer(buf) = value {
                        keepalive.push(buf.clone());
                    }
                }
            }

            let buffer_only = args.bindings.iter().all(|(_, value)| {
                matches!(
                    value,
                    arguments::BindingValue::Unset | arguments::BindingValue::Buffer(_)
                )
            });
            let cache_key =
                (buffer_only && args.bindings.len() <= MAX_CACHED_BIND_BUFFERS).then(|| {
                    let mut buffers = [0u64; MAX_CACHED_BIND_BUFFERS];
                    for (slot, (_, value)) in buffers.iter_mut().zip(&args.bindings) {
                        *slot = match value {
                            arguments::BindingValue::Buffer(buf) => buf.raw_id(),
                            _ => 0,
                        };
                    }
                    BindGroupKey {
                        kernel: args.kernel.name,
                        uniform: uniform_binding
                            .map(|(_, _, buf_id, offset, size)| (buf_id, offset, size)),
                        buffer_count: args.bindings.len() as u8,
                        buffers,
                    }
                });

            let mut build_bg = || {
                entries.clear();
                if let Some((binding, buf, _, offset, size)) = uniform_binding {
                    entries.push(wgpu_util::bg_entry(
                        binding,
                        wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                            buffer: buf,
                            offset,
                            size: NonZeroU64::new(size),
                        }),
                    ));
                }
                for (spec, (_, value)) in args.kernel.bindings.iter().zip(&args.bindings) {
                    let entry = match value {
                        arguments::BindingValue::Buffer(buf) => {
                            wgpu_util::bg_buf(spec.binding, buf.raw())
                        }
                        #[cfg(any(target_os = "linux", windows))]
                        arguments::BindingValue::BufferSlice {
                            buffer,
                            offset,
                            size,
                        } => wgpu_util::bg_entry(
                            spec.binding,
                            wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                                buffer,
                                offset: *offset,
                                size: NonZeroU64::new(*size),
                            }),
                        ),
                        arguments::BindingValue::Texture(view) => {
                            wgpu_util::bg_tex(spec.binding, view)
                        }
                        arguments::BindingValue::Sampler(sampler) => {
                            wgpu_util::bg_sampler(spec.binding, sampler)
                        }
                        arguments::BindingValue::Unset => {
                            wgpu_util::bg_buf(spec.binding, &self.device.dummy_storage)
                        }
                    };
                    entries.push(entry);
                }
                wgpu_util::bind_group(
                    &self.device.device,
                    args.kernel.name,
                    &compiled.layout,
                    &entries,
                )
            };
            let bg = match cache_key {
                Some(key) => self.cached_bind_group(key, build_bg),
                None => build_bg(),
            };

            let groups = [
                (extent[0] as u32).div_ceil(args.kernel.workgroup[0]),
                (extent[1] as u32).div_ceil(args.kernel.workgroup[1]),
                (extent[2] as u32).div_ceil(args.kernel.workgroup[2]),
            ];
            prepared.push((compiled, bg, groups));
        }

        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("Ika compute batch"),
            timestamp_writes: None,
        });
        for (compiled, bg, [gx, gy, gz]) in &prepared {
            pass.set_pipeline(&compiled.pipeline);
            pass.set_bind_group(0, bg, &[]);
            pass.dispatch_workgroups(*gx, *gy, *gz);
        }
    }

    pub(crate) fn encode_batch_extents<'a>(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        stages: impl IntoIterator<Item = (&'a Arguments, [usize; 3])>,
    ) -> bool {
        let active: Vec<_> = stages
            .into_iter()
            .filter(|(_, extent)| !extent.contains(&0))
            .collect();
        if active.is_empty() {
            return false;
        }
        self.encode_active_extents(encoder, &active, None);
        true
    }

    pub fn dispatch_batch_extents<'a>(
        &self,
        stages: impl IntoIterator<Item = (&'a Arguments, [usize; 3])>,
    ) -> Result<Submission, String> {
        let active: Vec<_> = stages
            .into_iter()
            .filter(|(_, extent)| !extent.contains(&0))
            .collect();
        if active.is_empty() {
            return Ok(Submission::empty(self.device.clone()));
        }
        self.with_encoder("Ika compute batch", |encoder, keepalive| {
            self.encode_active_extents(encoder, &active, keepalive);
            Ok(())
        })
    }

    pub fn composite_buffers(
        &mut self,
        layers: &[(Nv12LayerParams, Buffer)],
        width: u32,
        height: u32,
        background: u32,
    ) -> Result<Frame, String> {
        self.composite_buffers_with_transforms(layers, &[], width, height, background)
    }

    pub fn composite_buffers_in_place(
        &mut self,
        layers: &[(Nv12LayerParams, Buffer)],
        width: u32,
        height: u32,
        background: u32,
        layer0_exclusive: bool,
    ) -> Result<Frame, String> {
        self.composite_region_inner(
            layers,
            &[],
            Region::full([width, height]),
            background,
            layer0_exclusive,
        )
    }

    pub fn composite_buffers_with_transforms(
        &mut self,
        layers: &[(Nv12LayerParams, Buffer)],
        transforms: &[panko::Mat3],
        width: u32,
        height: u32,
        background: u32,
    ) -> Result<Frame, String> {
        self.composite_region(
            layers,
            transforms,
            Region::full([width, height]),
            background,
        )
    }

    pub fn composite_region(
        &mut self,
        layers: &[(Nv12LayerParams, Buffer)],
        transforms: &[panko::Mat3],
        region: Region,
        background: u32,
    ) -> Result<Frame, String> {
        self.composite_region_inner(layers, transforms, region, background, false)
    }

    fn composite_region_inner(
        &mut self,
        layers: &[(Nv12LayerParams, Buffer)],
        transforms: &[panko::Mat3],
        region: Region,
        background: u32,
        layer0_exclusive: bool,
    ) -> Result<Frame, String> {
        let [width, height] = region.size;
        let bytes = checked_rgba_bytes(width, height, "Composite output")?;
        let count = width * height;
        let visible: Vec<&(Nv12LayerParams, Buffer)> = layers
            .iter()
            .filter(|(p, _)| p.opacity > 0.0 && p.source_width > 0 && p.source_height > 0)
            .collect();
        if visible.is_empty() {
            let output = self.allocate(bytes)?;
            let mut args = self.arguments("clear_canvas")?;
            args.set_buffer("output", &output)?
                .set_val("output_count", count)?
                .set_val("background", background)?;
            let submission = self.dispatch(args, [count as usize, 1, 1])?;
            return Ok(Frame {
                buffer: output,
                submission,
            });
        }
        let has_motion =
            !transforms.is_empty() && visible.iter().any(|(p, _)| p.motion_sample_count != 0);
        let transforms_buf = if !has_motion {
            None
        } else {
            let packed: Vec<[[f32; 4]; 3]> = transforms
                .iter()
                .map(|m| {
                    [
                        m.x_axis.extend(0.0).to_array(),
                        m.y_axis.extend(0.0).to_array(),
                        m.z_axis.extend(0.0).to_array(),
                    ]
                })
                .collect();
            Some(self.upload(pod_bytes(&packed))?)
        };
        let transform_count = if has_motion {
            u32::try_from(transforms.len()).map_err(|_| "Motion transform count overflow")?
        } else {
            0
        };
        let layer0_direct_copy = visible.first().is_some_and(|(p, buf)| {
            region.origin == [0, 0]
                && p.motion_sample_count == 0
                && p.clipping_base == 0
                && p.blend_mode == panko::LayerBlendMode::Normal
                && matches!(p.kind, LayerKind::Rgba | LayerKind::RgbaOpaque)
                && (background == 0 || p.kind == LayerKind::RgbaOpaque)
                && p.opacity >= 1.0
                && p.crop == [0.0; 4]
                && p.padding == [0.0; 4]
                && p.source_width == width
                && p.source_height == height
                && p.rgba_pitch == width * 4
                && p.inverse == panko::Mat3::IDENTITY
                && p.sample_method.samples_texel_centers_exactly()
                && buf.len() >= bytes
        });
        let layer0_in_place = layer0_direct_copy
            && layer0_exclusive
            && std::ptr::eq(visible[0], &layers[0])
            && !visible[1..]
                .iter()
                .any(|(_, b)| b.raw_id() == visible[0].1.raw_id());
        let output = if layer0_in_place {
            visible[0].1.clone()
        } else {
            self.allocate(bytes)?
        };
        let mut stages = Vec::with_capacity(visible.len());
        let start_index = if layer0_direct_copy { 1 } else { 0 };
        for (index, (params, buffer)) in visible.iter().enumerate().skip(start_index) {
            let [dst_x, dst_y, dst_w, dst_h] = if index == 0 {
                [0, 0, width, height]
            } else {
                let bounds = layer_output_bounds(params, transforms, region);
                if bounds[2] == 0 || bounds[3] == 0 {
                    continue;
                }
                bounds
            };
            // Ordinary still-image upscaling must not compile the full NV12,
            // motion blur and pixel-art pipeline at the first accurate frame.
            let normal_affine = params.blend_mode == panko::LayerBlendMode::Normal
                && params.clipping_base == 0
                && has_affine_bounds(params);
            let scaled_rgba = normal_affine
                && params.motion_sample_count == 0
                && matches!(
                    params.sample_method,
                    VideoSampleMethod::Lanczos2
                        | VideoSampleMethod::Lanczos3
                        | VideoSampleMethod::Fsr1Easu
                );
            let use_fast_rgba = params.kind != LayerKind::Nv12
                && matches!(
                    params.address_mode,
                    TextureAddressMode::Transparent
                        | TextureAddressMode::ClampToEdge
                        | TextureAddressMode::DefaultPixel
                )
                && (scaled_rgba
                    || matches!(
                        params.sample_method,
                        VideoSampleMethod::Nearest
                            | VideoSampleMethod::Bilinear
                            | VideoSampleMethod::Bicubic
                            | VideoSampleMethod::Mitchell
                            | VideoSampleMethod::Anime4k
                            | VideoSampleMethod::Anime4kSrgan
                    ));
            let mut args = if use_fast_rgba && params.motion_sample_count == 0 {
                let mut args = self.arguments(if scaled_rgba {
                    "composite_layer_rgba_scaled"
                } else if normal_affine {
                    "composite_layer_rgba_normal"
                } else {
                    "composite_layer_rgba"
                })?;
                args.set_buffer("rgba", buffer)?
                    .set_buffer("output", &output)?;
                let mut p = *params;
                if !normal_affine {
                    let clip = p
                        .clipping_base
                        .checked_sub(1)
                        .map(|idx| layers.get(idx as usize).ok_or("invalid clipping base"))
                        .transpose()?;
                    let mut rect = [0i32; 4];
                    let mut pitch = 0;
                    if let Some((base, _)) = clip {
                        let origin = base.inverse.z_axis;
                        rect = [
                            (-origin.x) as i32,
                            (-origin.y) as i32,
                            base.source_width as i32,
                            base.source_height as i32,
                        ];
                        pitch = base.rgba_pitch;
                        p.opacity *= base.opacity;
                    }
                    args.set_opt_buffer("clip_rgba", clip.map(|(_, b)| b))?
                        .set_val("clip_rect", rect)?
                        .set_val("clip_pitch", pitch)?;
                }
                set_layer_params(&mut args, &p)?;
                args
            } else if use_fast_rgba {
                let mut args = self.arguments("composite_layer_rgba_motion")?;
                args.set_buffer("rgba", buffer)?
                    .set_opt_buffer("transforms", transforms_buf.as_ref())?
                    .set_buffer("output", &output)?;
                set_layer_params(&mut args, params)?;
                args.set_val("transform_count", transform_count)?;
                args
            } else {
                let mut args = self.arguments("composite_layer")?;
                if params.kind == LayerKind::Nv12 {
                    args.set_buffer("y_plane", buffer)?
                        .set_buffer("uv_plane", buffer)?
                        .set_opt_buffer("rgba", None)?;
                } else {
                    args.set_opt_buffer("y_plane", None)?
                        .set_opt_buffer("uv_plane", None)?
                        .set_buffer("rgba", buffer)?;
                }
                args.set_opt_buffer("transforms", transforms_buf.as_ref())?
                    .set_buffer("output", &output)?;
                set_layer_params(&mut args, params)?;
                args.set_val("transform_count", transform_count)?;
                args
            };
            args.set_val("width", dst_w)?
                .set_val("height", dst_h)?
                .set_val("output_stride", width)?
                .set_val("dst_x", dst_x)?
                .set_val("dst_y", dst_y)?
                .set_val("origin_x", region.origin[0])?
                .set_val("origin_y", region.origin[1])?
                .set_val("clear_first", u32::from(index == 0))?
                .set_val("background", background)?;
            stages.push((args, [dst_w as usize, dst_h as usize, 1]));
        }
        let submission = if layer0_in_place {
            self.dispatch_batch_extents(stages.iter().map(|(args, extent)| (args, *extent)))?
        } else if layer0_direct_copy {
            let src_buf = visible[0].1.clone();
            let active: Vec<_> = stages
                .iter()
                .map(|(args, extent)| (args, *extent))
                .filter(|(_, extent)| !extent.contains(&0))
                .collect();
            self.with_encoder("Ika composite batch", |encoder, mut keepalive| {
                encoder.copy_buffer_to_buffer(src_buf.raw(), 0, output.raw(), 0, bytes as u64);
                if let Some(keepalive) = keepalive.as_deref_mut() {
                    keepalive.push(src_buf);
                    keepalive.push(output.clone());
                }
                if !active.is_empty() {
                    self.encode_active_extents(encoder, &active, keepalive);
                }
                Ok(())
            })?
        } else {
            self.dispatch_batch_extents(stages.iter().map(|(args, extent)| (args, *extent)))?
        };
        Ok(Frame {
            buffer: output,
            submission,
        })
    }
}

fn set_layer_params(args: &mut Arguments, p: &Nv12LayerParams) -> Result<(), String> {
    args.set_val("p.crop", p.crop)?
        .set_val("p.padding", p.padding)?
        .set_val("p.y_pitch", p.y_pitch)?
        .set_val("p.uv_pitch", p.uv_pitch)?
        .set_val("p.rgba_pitch", p.rgba_pitch)?
        .set_val("p.source_width", p.source_width)?
        .set_val("p.source_height", p.source_height)?
        .set_val("p.canvas_width", p.canvas_width)?
        .set_matrix3("p.inverse", p.inverse)?
        .set_val("p.motion_transform_offset", p.motion_transform_offset)?
        .set_val("p.motion_transform_count", p.motion_transform_count)?
        .set_val("p.motion_sample_count", p.motion_sample_count)?
        .set_val("p.noise_seed", p.noise_seed)?
        .set_val("p.clipping_base", p.clipping_base)?
        .set_val("p.opacity", p.opacity)?
        .set_val("p.blend_mode", p.blend_mode as u32)?
        .set_val("p.sample_method", p.sample_method as u32)?
        .set_val("p.address_mode", p.address_mode as u32)?
        .set_val("p.kind", p.kind as u32)?;
    Ok(())
}

fn has_affine_bounds(p: &Nv12LayerParams) -> bool {
    p.kind != LayerKind::RgbaTiles && p.inverse.transpose().z_axis == panko::Vec3::Z
}

fn layer_output_bounds(
    p: &Nv12LayerParams,
    transforms: &[panko::Mat3],
    region: Region,
) -> [u32; 4] {
    let [width, height] = region.size;
    let full = [0, 0, width, height];
    if !has_affine_bounds(p) {
        return full;
    }
    let left = p.source_width as f32 * p.crop[3];
    let right = p.source_width as f32 * (1.0 - p.crop[1]);
    let top = p.source_height as f32 * p.crop[0];
    let bottom = p.source_height as f32 * (1.0 - p.crop[2]);
    let (min_sx, max_sx, min_sy, max_sy) = if p.address_mode == TextureAddressMode::Transparent {
        (left, right, top, bottom)
    } else {
        (
            left - p.padding[3],
            right + p.padding[1],
            top - p.padding[0],
            bottom + p.padding[2],
        )
    };
    if min_sx >= max_sx || min_sy >= max_sy {
        return [0, 0, 0, 0];
    }
    let corners = [
        [min_sx, min_sy],
        [max_sx, min_sy],
        [min_sx, max_sy],
        [max_sx, max_sy],
    ];
    let motion = p.motion_sample_count != 0;
    let slice: &[panko::Mat3] = if motion {
        let start = p.motion_transform_offset as usize;
        let end = start.saturating_add(p.motion_transform_count as usize);
        if end > transforms.len() || start == end {
            return full;
        }
        &transforms[start..end]
    } else {
        std::slice::from_ref(&p.inverse)
    };
    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for t in slice {
        let a = t.x_axis.x;
        let b = t.y_axis.x;
        let c = t.x_axis.y;
        let d = t.y_axis.y;
        let det = a * d - b * c;
        if !det.is_finite() || det.abs() < 1e-8 {
            return full;
        }
        let inv_det = 1.0 / det;
        for [sx, sy] in corners {
            let rx = sx - t.z_axis.x;
            let ry = sy - t.z_axis.y;
            let cx = (d * rx - b * ry) * inv_det;
            let cy = (-c * rx + a * ry) * inv_det;
            if !cx.is_finite() || !cy.is_finite() {
                return full;
            }
            min_x = min_x.min(cx);
            max_x = max_x.max(cx);
            min_y = min_y.min(cy);
            max_y = max_y.max(cy);
        }
    }
    let ox = region.origin[0] as f32;
    let oy = region.origin[1] as f32;
    let x0 = ((min_x - ox - 0.5).floor() - 1.0).clamp(0.0, width as f32) as u32;
    let x1 = ((max_x - ox - 0.5).ceil() + 1.0).clamp(0.0, width as f32) as u32;
    let y0 = ((min_y - oy - 0.5).floor() - 1.0).clamp(0.0, height as f32) as u32;
    let y1 = ((max_y - oy - 0.5).ceil() + 1.0).clamp(0.0, height as f32) as u32;
    if x1 <= x0 || y1 <= y0 {
        return [0, 0, 0, 0];
    }
    [x0, y0, x1 - x0, y1 - y0]
}

impl Drop for Renderer {
    fn drop(&mut self) {
        wgpu_util::flush_pipeline_cache();
    }
}
