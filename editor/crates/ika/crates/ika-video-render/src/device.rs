use ika_compositing::wgpu_util::{self, Stage};
#[cfg(feature = "renderer")]
use std::{collections::BTreeMap, sync::atomic::AtomicBool};
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
};

static SHARED: OnceLock<(wgpu::Device, wgpu::Queue)> = OnceLock::new();
static DEVICE: OnceLock<Result<Arc<Device>, String>> = OnceLock::new();
static NEXT_BUFFER_ID: AtomicU64 = AtomicU64::new(1);
#[cfg(feature = "renderer")]
static NEXT_RAW_BUFFER_ID: AtomicU64 = AtomicU64::new(1);

#[cfg(feature = "renderer")]
fn buffer_pool_limits() -> (u64, usize) {
    let budget = gpu_cache_budget();
    (budget.buffer_pool_bytes, budget.buffer_pool_count)
}
#[cfg(feature = "renderer")]
const BUFFER_POOL_GRANULARITY: u64 = 64 * 1024;
#[cfg(feature = "renderer")]
const BUFFER_POOL_MIN_BUCKET: u64 = 256;

#[cfg(feature = "renderer")]
const UNPACK_WGSL: &str = r#"
struct BlitVarying {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

struct BufferParameters {
    width: u32,
}

@group(0) @binding(0) var<storage, read> packed_rgba: array<u32>;
@group(0) @binding(1) var<uniform> buffer_params: BufferParameters;
@group(0) @binding(2) var foreground: texture_2d<f32>;
@group(0) @binding(3) var linear_filter: sampler;

@vertex
fn full_screen(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn buffer_rgba(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let pixel = vec2<u32>(position.xy);
    let value = packed_rgba[pixel.y * buffer_params.width + pixel.x];
    let c = unpack4x8unorm(value);
    return vec4<f32>(c.rgb * c.a, c.a);
}

@vertex
fn blit_vertex(@builtin(vertex_index) index: u32) -> BlitVarying {
    let uv = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return BlitVarying(
        vec4<f32>(uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0),
        uv,
    );
}

@fragment
fn blit_linear(input: BlitVarying) -> @location(0) vec4<f32> {
    return textureSample(foreground, linear_filter, input.uv);
}
"#;

#[cfg(feature = "renderer")]
pub(crate) struct UnpackPipelines {
    pub(crate) buffer_rgba: Stage<wgpu::RenderPipeline>,
    pub(crate) blit_linear: Stage<wgpu::RenderPipeline>,
}

#[cfg(feature = "renderer")]
impl UnpackPipelines {
    fn new(device: &wgpu::Device) -> Self {
        let module = wgpu_util::wgsl_module(device, "Ika unpack preview", UNPACK_WGSL);
        Self {
            buffer_rgba: Stage::fullscreen(
                device,
                &module,
                "full_screen",
                "buffer_rgba",
                wgpu::TextureFormat::Rgba8Unorm,
                0,
            ),
            blit_linear: Stage::fullscreen(
                device,
                &module,
                "blit_vertex",
                "blit_linear",
                wgpu::TextureFormat::Rgba8Unorm,
                0,
            ),
        }
    }
}

#[cfg(feature = "renderer")]
pub(crate) struct PooledBuffer {
    pub(crate) raw: wgpu::Buffer,
    pub(crate) raw_id: u64,
}

#[cfg(feature = "renderer")]
#[derive(Default)]
struct BufferPool {
    buckets: BTreeMap<u64, Vec<(PooledBuffer, u64)>>,
    total_bytes: u64,
    total_count: usize,
    clock: u64,
}

#[cfg(feature = "renderer")]
impl BufferPool {
    fn pop(&mut self, min_size: u64, max_size: u64) -> Option<PooledBuffer> {
        let mut remove_key = None;
        let mut found = None;
        for (&key, list) in self.buckets.range_mut(min_size..=max_size) {
            if let Some((buf, _)) = list.pop() {
                self.total_bytes = self.total_bytes.saturating_sub(key);
                self.total_count = self.total_count.saturating_sub(1);
                if list.is_empty() {
                    remove_key = Some(key);
                }
                found = Some(buf);
                break;
            }
        }
        if let Some(key) = remove_key {
            self.buckets.remove(&key);
        }
        found
    }

    fn evict_oldest(&mut self) -> Option<PooledBuffer> {
        let oldest_key = self
            .buckets
            .iter()
            .filter_map(|(&key, list)| list.first().map(|(_, stamp)| (key, *stamp)))
            .min_by_key(|&(_, stamp)| stamp)
            .map(|(key, _)| key)?;
        let list = self.buckets.get_mut(&oldest_key)?;
        let (buffer, _) = list.remove(0);
        self.total_bytes = self.total_bytes.saturating_sub(oldest_key);
        self.total_count = self.total_count.saturating_sub(1);
        if list.is_empty() {
            self.buckets.remove(&oldest_key);
        }
        Some(buffer)
    }

    fn trim_to_budget(&mut self) -> Vec<PooledBuffer> {
        let (max_bytes, max_count) = buffer_pool_limits();
        let mut evicted = Vec::new();
        while self.total_count > max_count || self.total_bytes > max_bytes {
            let Some(buffer) = self.evict_oldest() else {
                break;
            };
            evicted.push(buffer);
        }
        evicted
    }

    fn recycle(&mut self, buffer: PooledBuffer) -> Vec<PooledBuffer> {
        let (max_bytes, max_count) = buffer_pool_limits();
        let size = buffer.raw.size();
        if size == 0 || max_count == 0 || size > max_bytes {
            return vec![buffer];
        }
        let mut evicted = Vec::new();
        while self.total_count >= max_count || self.total_bytes.saturating_add(size) > max_bytes {
            let Some(old) = self.evict_oldest() else {
                break;
            };
            evicted.push(old);
        }
        self.clock = self.clock.wrapping_add(1);
        self.buckets
            .entry(size)
            .or_default()
            .push((buffer, self.clock));
        self.total_bytes = self.total_bytes.saturating_add(size);
        self.total_count += 1;
        evicted
    }
}

#[cfg(feature = "renderer")]
fn pool_bucket_size(size: u64, max_buffer_size: u64) -> u64 {
    let bucket = if size <= BUFFER_POOL_GRANULARITY {
        size.max(BUFFER_POOL_MIN_BUCKET).next_power_of_two()
    } else {
        size.next_multiple_of(BUFFER_POOL_GRANULARITY)
    };
    bucket.min(max_buffer_size)
}

pub fn set_shared_device(device: wgpu::Device, queue: wgpu::Queue) {
    let _ = SHARED.set((device, queue));
}

pub use ika_compositing::memory::{
    GpuCacheBudget, HostCacheBudget, MemoryPressure, gpu_cache_budget, gpu_cache_budget_generation,
    host_cache_budget, host_cache_budget_generation, host_ram_pressure, poll_host_ram_pressure,
    poll_vram_pressure, register_host_memory_bytes, report_vram_pressure_critical,
    set_user_gpu_memory_budget_bytes, vram_headroom_bytes, vram_pressure,
};
pub use ika_compositing::wgpu_util::{defer_drop, defer_slow_drop};

pub type CompiledPipeline = Stage<wgpu::ComputePipeline>;

pub struct Device {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub dummy_storage: wgpu::Buffer,
    pipelines: Mutex<HashMap<&'static str, Arc<CompiledPipeline>>>,
    pub(crate) readback_staging: Mutex<Option<(wgpu::Buffer, u64)>>,
    #[cfg(feature = "renderer")]
    pub(crate) warmed: AtomicBool,
    #[cfg(feature = "renderer")]
    pub(crate) min_uniform_align: u64,
    #[cfg(all(feature = "renderer", any(target_os = "linux", windows)))]
    pub(crate) min_storage_align: u64,
    #[cfg(feature = "renderer")]
    max_storage_binding_size: u64,
    #[cfg(feature = "renderer")]
    buffer_pool: Mutex<BufferPool>,
    #[cfg(feature = "renderer")]
    pool_eviction_gen: AtomicU64,
    #[cfg(feature = "renderer")]
    compositor: OnceLock<ika_compositing::Compositor>,
    #[cfg(feature = "renderer")]
    unpack_pipelines: OnceLock<UnpackPipelines>,
}

impl Device {
    pub fn get() -> Result<Arc<Self>, String> {
        DEVICE
            .get_or_init(|| Self::create().map(Arc::new))
            .as_ref()
            .cloned()
            .map_err(Clone::clone)
    }

    fn create() -> Result<Self, String> {
        let (device, queue) = if let Some((device, queue)) = SHARED.get() {
            (device.clone(), queue.clone())
        } else {
            let instance =
                wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
            let adapter =
                pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::HighPerformance,
                    ..Default::default()
                }))
                .map_err(|error| format!("No wgpu adapter for video renderer: {error}"))?;
            let (device, queue) = pollster::block_on(wgpu_util::request_device(
                &adapter,
                &wgpu::DeviceDescriptor {
                    label: Some("Ika video renderer"),
                    required_features: wgpu_util::pipeline_cache_features(&adapter),
                    required_limits: adapter.limits(),
                    ..Default::default()
                },
            ))
            .map_err(|error| format!("Could not create wgpu device: {error}"))?;
            ika_compositing::memory::register_adapter_memory_budget(&adapter);
            wgpu_util::init_default_named_pipeline_cache(&adapter, &device, "video");
            (device, queue)
        };
        #[cfg(feature = "renderer")]
        let limits = device.limits();
        let dummy_storage = wgpu_util::buffer(
            &device,
            "Ika dummy storage",
            64,
            wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        );
        Ok(Self {
            device,
            queue,
            dummy_storage,
            pipelines: Mutex::new(HashMap::new()),
            readback_staging: Mutex::new(None),
            #[cfg(feature = "renderer")]
            warmed: AtomicBool::new(false),
            #[cfg(feature = "renderer")]
            min_uniform_align: u64::from(limits.min_uniform_buffer_offset_alignment.max(4)),
            #[cfg(all(feature = "renderer", any(target_os = "linux", windows)))]
            min_storage_align: u64::from(limits.min_storage_buffer_offset_alignment.max(4)),
            #[cfg(feature = "renderer")]
            max_storage_binding_size: limits
                .max_buffer_size
                .min(limits.max_storage_buffer_binding_size),
            #[cfg(feature = "renderer")]
            buffer_pool: Mutex::new(BufferPool::default()),
            #[cfg(feature = "renderer")]
            pool_eviction_gen: AtomicU64::new(0),
            #[cfg(feature = "renderer")]
            compositor: OnceLock::new(),
            #[cfg(feature = "renderer")]
            unpack_pipelines: OnceLock::new(),
        })
    }

    pub fn next_buffer_id() -> u64 {
        NEXT_BUFFER_ID.fetch_add(1, Ordering::Relaxed)
    }

    #[cfg(feature = "renderer")]
    pub(crate) fn next_raw_buffer_id() -> u64 {
        NEXT_RAW_BUFFER_ID.fetch_add(1, Ordering::Relaxed)
    }

    pub fn pipeline(&self, name: &'static str, wgsl: &str) -> Arc<CompiledPipeline> {
        let mut cache = self.pipelines.lock().expect("pipeline cache poisoned");
        let mut compiled_lazy = false;
        let stage = cache
            .entry(name)
            .or_insert_with(|| {
                let _compile = shrimply_profiling::measure(name);
                let module = wgpu_util::wgsl_module(&self.device, name, wgsl);
                compiled_lazy = self.warmed.load(Ordering::Acquire);
                Arc::new(Stage::compute(&self.device, &module, name, 0))
            })
            .clone();
        drop(cache);
        if compiled_lazy {
            wgpu_util::flush_pipeline_cache_async();
        }
        stage
    }

    #[cfg(feature = "renderer")]
    pub(crate) fn compositor(&self) -> &ika_compositing::Compositor {
        self.compositor.get_or_init(|| {
            ika_compositing::Compositor::new(&self.device, wgpu::TextureFormat::Rgba8Unorm)
        })
    }

    #[cfg(feature = "renderer")]
    pub(crate) fn unpack_pipelines(&self) -> &UnpackPipelines {
        self.unpack_pipelines
            .get_or_init(|| UnpackPipelines::new(&self.device))
    }

    #[cfg(feature = "renderer")]
    pub(crate) fn pool_eviction_gen(&self) -> u64 {
        self.pool_eviction_gen.load(Ordering::Acquire)
    }

    #[cfg(feature = "renderer")]
    pub(crate) fn bump_eviction_gen(&self) {
        self.pool_eviction_gen.fetch_add(1, Ordering::Release);
    }

    #[cfg(feature = "renderer")]
    pub(crate) fn acquire_buffer(&self, size: u64) -> Result<PooledBuffer, String> {
        let limit = self.max_storage_binding_size;
        if size > limit {
            return Err(format!(
                "GPU storage buffer requires {size} bytes, device limit is {limit}"
            ));
        }
        let aligned = size.max(4).next_multiple_of(4);
        let bucket = pool_bucket_size(aligned, limit);
        let max_match = bucket.max(aligned.saturating_mul(2)).min(limit);
        if let Some(buffer) = self
            .buffer_pool
            .lock()
            .expect("buffer pool poisoned")
            .pop(aligned, max_match)
        {
            return Ok(buffer);
        }
        let raw = wgpu_util::buffer(
            &self.device,
            "Ika GPU buffer",
            bucket,
            wgpu::BufferUsages::STORAGE
                | wgpu::BufferUsages::COPY_SRC
                | wgpu::BufferUsages::COPY_DST,
        );
        Ok(PooledBuffer {
            raw,
            raw_id: Self::next_raw_buffer_id(),
        })
    }

    #[cfg(feature = "renderer")]
    pub(crate) fn recycle_buffer(&self, buffer: PooledBuffer) {
        let evicted = self
            .buffer_pool
            .lock()
            .expect("buffer pool poisoned")
            .recycle(buffer);
        if !evicted.is_empty() {
            self.pool_eviction_gen.fetch_add(1, Ordering::Release);
            wgpu_util::defer_drop(evicted);
        }
    }

    #[cfg(feature = "renderer")]
    pub fn trim_buffer_pool(&self) {
        let evicted = self
            .buffer_pool
            .lock()
            .expect("buffer pool poisoned")
            .trim_to_budget();
        if !evicted.is_empty() {
            self.pool_eviction_gen.fetch_add(1, Ordering::Release);
            wgpu_util::defer_drop(evicted);
        }
        if vram_pressure() == MemoryPressure::Critical {
            let staging = self
                .readback_staging
                .lock()
                .expect("readback staging poisoned")
                .take();
            if let Some(staging) = staging {
                wgpu_util::defer_drop(staging);
            }
        }
    }
}

#[cfg(feature = "renderer")]
pub(crate) fn write_buffer_padded(
    queue: &wgpu::Queue,
    buffer: &wgpu::Buffer,
    offset: u64,
    bytes: &[u8],
) {
    let aligned = bytes.len() & !3;
    if aligned > 0 {
        queue.write_buffer(buffer, offset, &bytes[..aligned]);
    }
    if aligned < bytes.len() {
        let mut tail = [0u8; 4];
        tail[..bytes.len() - aligned].copy_from_slice(&bytes[aligned..]);
        queue.write_buffer(buffer, offset + aligned as u64, &tail);
    }
}

#[cfg(feature = "renderer")]
pub(crate) fn checked_pixel_bytes(
    width: u32,
    height: u32,
    stride: usize,
    label: &str,
) -> Result<usize, String> {
    usize::try_from(width)
        .ok()
        .and_then(|w| usize::try_from(height).ok().and_then(|h| w.checked_mul(h)))
        .and_then(|pixels| pixels.checked_mul(stride))
        .filter(|&bytes| bytes != 0)
        .ok_or_else(|| format!("{label} dimensions overflow GPU storage"))
}

#[cfg(feature = "renderer")]
pub(crate) fn checked_rgba_bytes(width: u32, height: u32, label: &str) -> Result<usize, String> {
    checked_pixel_bytes(width, height, size_of::<u32>(), label)
}

#[cfg(feature = "renderer")]
pub(crate) fn pod_bytes<T: Copy>(slice: &[T]) -> &[u8] {
    unsafe { std::slice::from_raw_parts(slice.as_ptr().cast::<u8>(), size_of_val(slice)) }
}
