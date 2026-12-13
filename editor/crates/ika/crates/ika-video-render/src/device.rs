use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
};

use ffmpeg_next as ffmpeg;

static SHARED: OnceLock<(wgpu::Device, wgpu::Queue)> = OnceLock::new();
static DEVICE: OnceLock<Result<Arc<Device>, String>> = OnceLock::new();
static NEXT_BUFFER_ID: AtomicU64 = AtomicU64::new(1);

pub fn set_shared_device(device: wgpu::Device, queue: wgpu::Queue) {
    let _ = SHARED.set((device, queue));
}

pub struct CompiledPipeline {
    pub pipeline: wgpu::ComputePipeline,
    pub layout: wgpu::BindGroupLayout,
}

pub struct Device {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub dummy_storage: wgpu::Buffer,
    pipelines: Mutex<HashMap<&'static str, Arc<CompiledPipeline>>>,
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
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                label: Some("Ika video renderer"),
                required_limits: adapter.limits(),
                ..Default::default()
            }))
            .map_err(|error| format!("Could not create wgpu device: {error}"))?
        };
        let dummy_storage = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Ika dummy storage"),
            size: 64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Ok(Self {
            device,
            queue,
            dummy_storage,
            pipelines: Mutex::new(HashMap::new()),
        })
    }

    pub fn next_buffer_id() -> u64 {
        NEXT_BUFFER_ID.fetch_add(1, Ordering::Relaxed)
    }

    pub fn pipeline(&self, name: &'static str, wgsl: &str) -> Arc<CompiledPipeline> {
        let mut cache = self.pipelines.lock().expect("pipeline cache poisoned");
        cache
            .entry(name)
            .or_insert_with(|| {
                let module = self
                    .device
                    .create_shader_module(wgpu::ShaderModuleDescriptor {
                        label: Some(name),
                        source: wgpu::ShaderSource::Wgsl(wgsl.trim_end_matches('\0').into()),
                    });
                let pipeline =
                    self.device
                        .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                            label: Some(name),
                            layout: None,
                            module: &module,
                            entry_point: Some(name),
                            compilation_options: Default::default(),
                            cache: None,
                        });
                let layout = pipeline.get_bind_group_layout(0);
                Arc::new(CompiledPipeline { pipeline, layout })
            })
            .clone()
    }
}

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

pub(crate) fn checked_rgba_bytes(width: u32, height: u32, label: &str) -> Result<usize, String> {
    checked_pixel_bytes(width, height, size_of::<u32>(), label)
}

pub(crate) fn pod_bytes<T: Copy>(slice: &[T]) -> &[u8] {
    unsafe { std::slice::from_raw_parts(slice.as_ptr().cast::<u8>(), size_of_val(slice)) }
}

pub(crate) struct VideoColor {
    pub coefficients: [i32; 4],
    pub chroma_offset: [f32; 2],
    pub full_range: bool,
}

pub(crate) fn color_range(frame: &ffmpeg::frame::Video) -> VideoColor {
    use ffmpeg::color::{Range, Space};
    let coefficients = match frame.color_space() {
        Space::BT470BG | Space::SMPTE170M => [1402, 344, 714, 1772],
        Space::BT2020NCL | Space::BT2020CL => [1475, 165, 571, 1881],
        _ => [1575, 187, 468, 1856],
    };
    let full_range = frame.color_range() == Range::JPEG;
    let chroma_offset = match unsafe { (*frame.as_ptr()).chroma_location } {
        ffmpeg::sys::AVChromaLocation::AVCHROMA_LOC_CENTER => [0.5, 0.5],
        ffmpeg::sys::AVChromaLocation::AVCHROMA_LOC_TOPLEFT => [0.0, 0.0],
        ffmpeg::sys::AVChromaLocation::AVCHROMA_LOC_TOP => [0.5, 0.0],
        ffmpeg::sys::AVChromaLocation::AVCHROMA_LOC_BOTTOMLEFT => [0.0, 1.0],
        ffmpeg::sys::AVChromaLocation::AVCHROMA_LOC_BOTTOM => [0.5, 1.0],
        _ => [0.0, 0.5],
    };
    VideoColor {
        coefficients,
        chroma_offset,
        full_range,
    }
}
