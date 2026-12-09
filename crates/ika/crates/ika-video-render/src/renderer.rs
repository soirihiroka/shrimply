#[cfg(any(target_os = "linux", windows, feature = "android-media"))]
#[path = "imported_frame.rs"]
mod imported_frame;
#[cfg(any(target_os = "linux", windows, feature = "android-media"))]
pub use imported_frame::ImportedFrame;
#[cfg(all(target_os = "android", feature = "android-media"))]
#[path = "android_egl.rs"]
mod android_egl;
#[cfg(all(target_os = "android", feature = "android-media"))]
#[path = "android_image.rs"]
mod android_image;
#[cfg(all(target_os = "android", feature = "android-media"))]
pub use android_image::decoder_backend;
#[path = "arguments.rs"]
mod arguments;
pub use arguments::Arguments;
#[path = "buffer.rs"]
mod buffer;
#[path = "texture.rs"]
mod texture;
use crate::device;
pub use texture::Texture;
pub(crate) use texture::TextureKind;
#[path = "effects.rs"]
mod effects;
#[cfg(any(target_os = "linux", windows))]
#[path = "external.rs"]
mod external;
#[cfg(any(target_os = "linux", windows))]
#[path = "video_surface.rs"]
mod video_surface;
#[cfg(any(target_os = "linux", windows))]
pub use external::ExternalImage;
#[path = "denoise.rs"]
mod denoise;
#[path = "gaussian.rs"]
mod gaussian;
#[path = "obj.rs"]
mod obj;
#[cfg(target_os = "linux")]
#[path = "oidn.rs"]
mod oidn;
#[path = "optical_flow.rs"]
mod optical_flow;
pub use buffer::Buffer;
pub use optical_flow::OpticalFlow;
#[cfg(any(target_os = "linux", windows))]
pub use video_surface::decoder_backend;

use ash::vk::{self, Handle};
use device::Device;
use shrimply_render_core::{Nv12LayerParams, Region};
use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
    ffi::CString,
    rc::Rc,
    sync::Arc,
};

// Vulkan guarantees at least 128 bytes. Larger argument blocks use a buffer.
const PUSH_CONSTANT_BYTES: u32 = 128;
// Match the optional paths in preview.slang's sampler specialization mask.
const ADVANCED_BLEND: u32 = 1 << 31;
const MOTION_SAMPLES: u32 = 1 << 30;
const EXTENDED_BORDER: u32 = 1 << 29;
const GENERAL_ADDRESS: u32 = 1 << 28;
const ALIGNED_RGBA: u32 = 1 << 27;
const OPAQUE_BASE: u32 = 1 << 26;
// Bound retained allocations across changing canvas sizes and effect graphs.
const MAX_CACHED_BUFFER_BYTES: usize = 256 * 1024 * 1024;
const MAX_CACHED_BUFFERS: usize = 64;
// Current, bounded GPU submissions and two presentation readers.
const MAX_CACHED_PRESENTATION_TEXTURES: usize =
    shrimply_render_core::PREVIEW_FRAMES_IN_FLIGHT * 3 + 3;

struct Field {
    name: &'static str,
    offset: usize,
    size: usize,
    boolean: bool,
    unsigned: bool,
}
struct KernelLayout {
    name: &'static str,
    entry: &'static str,
    buffered: bool,
    group: [usize; 3],
    fields: &'static [Field],
}
struct Module {
    code: &'static [u8],
    kernels: &'static [KernelLayout],
}

struct DispatchBindings<'a> {
    layout: vk::PipelineLayout,
    sets: &'a [vk::DescriptorSet],
    acquire: &'a [vk::ImageMemoryBarrier<'a>],
    release: &'a [vk::ImageMemoryBarrier<'a>],
    waits: &'a [(vk::Semaphore, u64)],
    signals: &'a [(vk::Semaphore, u64)],
}
include!(concat!(env!("OUT_DIR"), "/kernels.rs"));

struct Pool {
    device: Arc<Device>,
    raw: vk::CommandPool,
}
impl Drop for Pool {
    fn drop(&mut self) {
        unsafe {
            self.device.raw.destroy_command_pool(self.raw, None);
        }
    }
}

pub struct Submission {
    pool: Rc<Pool>,
    command: vk::CommandBuffer,
    fence: vk::Fence,
    submitted: bool,
    _resources: Vec<Buffer>,
    #[cfg(any(target_os = "linux", windows))]
    _video: Option<video_surface::MappedVideo>,
    #[cfg(any(target_os = "linux", windows))]
    _external_image: Option<Rc<ExternalImage>>,
    #[cfg(any(target_os = "linux", windows))]
    _video_source: Option<Arc<shrimply_visual_frame::VideoFrame>>,
    _prior: Vec<Submission>,
    _textures: Vec<Texture>,
    #[cfg(all(target_os = "android", feature = "android-media"))]
    _native_images: Vec<android_image::ImportedImage>,
    #[cfg(all(target_os = "android", feature = "android-media"))]
    _native_semaphores: Vec<shrimply_gpu_vulkan::SyncSemaphore>,
}
impl Submission {
    pub fn completed(&self) -> Result<bool, String> {
        unsafe { self.pool.device.raw.get_fence_status(self.fence) }
            .map_err(|e| format!("poll Vulkan GPU: {e:?}"))
    }
    pub fn wait(&self) -> Result<(), String> {
        unsafe {
            self.pool
                .device
                .raw
                .wait_for_fences(&[self.fence], true, u64::MAX)
        }
        .map_err(|e| format!("wait for Vulkan GPU: {e:?}"))
    }
}
impl Drop for Submission {
    fn drop(&mut self) {
        if self.submitted && self.wait().is_err() {
            std::process::abort();
        }
        unsafe {
            let device = &self.pool.device.raw;
            device.destroy_fence(self.fence, None);
            device.free_command_buffers(self.pool.raw, &[self.command]);
        }
    }
}

pub struct Frame {
    submission: Submission,
    pub output: Buffer,
}
impl Frame {
    pub fn into_parts(self) -> (Buffer, Submission) {
        (self.output, self.submission)
    }
    pub fn completed(&self) -> Result<bool, String> {
        self.submission.completed()
    }
}

pub struct Renderer {
    #[cfg(all(target_os = "android", feature = "android-media"))]
    android_egl: Option<android_egl::Converter>,
    #[cfg(all(target_os = "android", feature = "android-media"))]
    native_samplers: HashMap<android_image::SamplerKey, Rc<android_image::Sampler>>,
    #[cfg(all(target_os = "android", feature = "android-media"))]
    native_images: VecDeque<(u64, Rc<android_image::HardwareImage>)>,
    #[cfg(any(target_os = "linux", windows, feature = "android-media"))]
    native_transfers: VecDeque<Submission>,
    gaussian: Option<shrimply_3dgs_vulkan::Renderer>,
    object: Option<obj::Uploaded>,
    object_environment: Option<obj::Environment>,
    object_sampling: Option<obj::SamplingCache>,
    #[cfg(target_os = "linux")]
    oidn: Option<oidn::State>,
    device: Arc<Device>,
    pool: Rc<Pool>,
    pipeline_layout: vk::PipelineLayout,
    kernels: HashMap<(&'static str, u32, u64), vk::Pipeline>,
    #[cfg(any(target_os = "linux", windows))]
    video_contexts: VecDeque<(
        video_surface::VideoContextKey,
        Rc<video_surface::FramesContext>,
    )>,
    #[cfg(any(target_os = "linux", windows))]
    video_context_limit: usize,
    buffers: RefCell<Vec<(bool, Buffer)>>,
    textures: RefCell<VecDeque<Texture>>,
}
impl Renderer {
    pub fn device_uuid(&self) -> [u8; vk::UUID_SIZE] {
        self.device.device_uuid()
    }

    pub fn new() -> Result<Self, String> {
        let device = Device::get()?;
        let pool = unsafe {
            device.raw.create_command_pool(
                &vk::CommandPoolCreateInfo::default()
                    .queue_family_index(device.family)
                    .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER),
                None,
            )
        }
        .map_err(|e| format!("create Vulkan command pool: {e:?}"))?;
        let pool = Rc::new(Pool {
            device: device.clone(),
            raw: pool,
        });
        let pipeline_layout = unsafe {
            device.raw.create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default().push_constant_ranges(&[
                    vk::PushConstantRange::default()
                        .stage_flags(vk::ShaderStageFlags::COMPUTE)
                        .size(PUSH_CONSTANT_BYTES),
                ]),
                None,
            )
        }
        .map_err(|e| format!("create Vulkan pipeline layout: {e:?}"))?;
        Ok(Self {
            #[cfg(all(target_os = "android", feature = "android-media"))]
            android_egl: None,
            #[cfg(all(target_os = "android", feature = "android-media"))]
            native_samplers: HashMap::new(),
            #[cfg(all(target_os = "android", feature = "android-media"))]
            native_images: VecDeque::new(),
            #[cfg(any(target_os = "linux", windows, feature = "android-media"))]
            native_transfers: VecDeque::new(),
            gaussian: None,
            object: None,
            object_environment: None,
            object_sampling: None,
            #[cfg(target_os = "linux")]
            oidn: None,
            pool,
            device,
            pipeline_layout,
            kernels: HashMap::new(),
            #[cfg(any(target_os = "linux", windows))]
            video_contexts: VecDeque::new(),
            // A source decoder and an encoder; the compositor applies its decoder limit.
            #[cfg(any(target_os = "linux", windows))]
            video_context_limit: 2,
            buffers: RefCell::new(Vec::new()),
            textures: RefCell::new(VecDeque::new()),
        })
    }
    #[cfg(any(target_os = "linux", windows))]
    pub fn set_video_context_limit(&mut self, maximum: usize) {
        assert!(maximum > 0, "video context limit must be positive");
        self.video_context_limit = maximum;
        while self.video_contexts.len() > maximum {
            self.video_contexts.pop_front();
        }
    }
    pub fn clear_video_contexts(&mut self) {
        #[cfg(any(target_os = "linux", windows))]
        self.video_contexts.clear();
        #[cfg(all(target_os = "android", feature = "android-media"))]
        self.native_images.clear();
    }
    #[cfg(any(target_os = "linux", windows, feature = "android-media"))]
    pub fn retire_native_transfers(&mut self) -> Result<(), String> {
        while let Some(transfer) = self.native_transfers.front() {
            if !transfer.completed()? {
                break;
            }
            self.native_transfers.pop_front();
        }
        Ok(())
    }
    pub fn warmup(&mut self) -> Result<(), String> {
        let mut arguments = self.arguments("composite_normal_rgba")?;
        for options in [0, OPAQUE_BASE] {
            arguments.specialization = options;
            self.kernel(&arguments, self.pipeline_layout)?;
        }
        Ok(())
    }
    fn kernel(
        &mut self,
        arguments: &Arguments,
        pipeline_layout: vk::PipelineLayout,
    ) -> Result<vk::Pipeline, String> {
        let layout = arguments.layout;
        let key = (
            layout.name,
            arguments.specialization,
            pipeline_layout.as_raw(),
        );
        if !self.kernels.contains_key(&key) {
            if layout.name == "composite_nv12_layers" {
                shrimply_profiling::set_counter(
                    "Vulkan rendering / Composite options",
                    u64::from(arguments.specialization),
                );
                shrimply_profiling::set_counter(
                    "Vulkan rendering / Composite workgroup size",
                    layout.group.iter().product::<usize>() as u64,
                );
            }
            let code = ash::util::read_spv(&mut std::io::Cursor::new(arguments.code))
                .map_err(|e| e.to_string())?;
            let shader = unsafe {
                self.device
                    .raw
                    .create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&code), None)
            }
            .map_err(|e| format!("load Slang Vulkan module: {e:?}"))?;
            let entry = CString::new(layout.entry).map_err(|e| e.to_string())?;
            let entries = [vk::SpecializationMapEntry::default()
                .constant_id(0)
                .size(size_of::<u32>())];
            let data = arguments.specialization.to_ne_bytes();
            let specialization = vk::SpecializationInfo::default()
                .map_entries(&entries)
                .data(&data);
            let mut stage = vk::PipelineShaderStageCreateInfo::default()
                .stage(vk::ShaderStageFlags::COMPUTE)
                .module(shader)
                .name(&entry)
                .specialization_info(&specialization);
            let mut subgroup = vk::PipelineShaderStageRequiredSubgroupSizeCreateInfo::default();
            if layout.name == "obj_compute"
                && let Some((size, maximum_groups)) = self.device.compute_subgroup
                && layout.group.iter().product::<usize>() <= size as usize * maximum_groups as usize
            {
                // Narrow ray-tracing waves reduce register pressure on Intel GPUs.
                subgroup.required_subgroup_size = size;
                stage = stage.push_next(&mut subgroup);
            }
            let pipeline = self.device.compute_pipeline(
                vk::ComputePipelineCreateInfo::default()
                    .stage(stage)
                    .layout(pipeline_layout),
            );
            unsafe {
                self.device.raw.destroy_shader_module(shader, None);
            }
            let pipeline = pipeline
                .map_err(|error| format!("Slang Vulkan kernel {}: {error}", layout.name))?;
            self.kernels.insert(key, pipeline);
        }
        Ok(*self.kernels.get(&key).expect("inserted Vulkan kernel"))
    }
    pub fn arguments(&self, name: &str) -> Result<Arguments, String> {
        let modules = if self.device.word_storage {
            WORD_STORAGE_MODULES
        } else if self.device.portable_indices {
            PORTABLE_MODULES
        } else {
            MODULES
        };
        let (module, layout) = modules
            .iter()
            .find_map(|m| m.kernels.iter().find(|k| k.name == name).map(|k| (m, k)))
            .ok_or_else(|| format!("Unknown Vulkan kernel {name}"))?;
        let size = layout
            .fields
            .iter()
            .map(|f| f.offset + f.size)
            .max()
            .unwrap_or(0)
            .next_multiple_of(16);
        Ok(Arguments {
            layout,
            code: module.code,
            specialization: u32::MAX,
            bytes: vec![0; size],
            portable: self.device.portable_indices,
        })
    }
    pub fn upload(&self, bytes: &[u8]) -> Result<Buffer, String> {
        let buffer = self.buffer(bytes.len(), true, false)?;
        buffer.write(bytes)?;
        Ok(buffer)
    }
    pub fn allocate(&self, length: usize) -> Result<Buffer, String> {
        self.buffer(length, false, false)
    }
    fn buffer(&self, length: usize, upload: bool, exportable: bool) -> Result<Buffer, String> {
        if self.device.portable_indices && u32::try_from(length).is_err() {
            return Err("Allocation exceeds the GPU's 32-bit buffer index range".into());
        }
        let mut buffers = self.buffers.borrow_mut();
        let required = if self.device.word_storage {
            length.next_multiple_of(size_of::<u32>())
        } else {
            length
        };
        let max_capacity = required.saturating_mul(2);
        if let Some((_, buffer)) = buffers
            .iter_mut()
            .filter(|(host, buffer)| {
                *host == upload
                    && buffer.exportable() == exportable
                    && buffer.unused()
                    && buffer.capacity() >= required
                    && buffer.capacity() <= max_capacity
            })
            .min_by_key(|(_, buffer)| buffer.capacity())
            && buffer.resize_unused(length)
        {
            return Ok(buffer.clone());
        }
        let mut retained = buffers
            .iter()
            .map(|(_, buffer)| buffer.capacity())
            .sum::<usize>();
        while buffers.len() >= MAX_CACHED_BUFFERS
            || retained > MAX_CACHED_BUFFER_BYTES.saturating_sub(required)
        {
            let Some(index) = buffers.iter().position(|(_, buffer)| buffer.unused()) else {
                break;
            };
            retained -= buffers.swap_remove(index).1.capacity();
        }
        let buffer = Buffer::new(self.device.clone(), length, upload, exportable)?;
        if buffers.len() < MAX_CACHED_BUFFERS
            && buffer.capacity() <= MAX_CACHED_BUFFER_BYTES
            && retained <= MAX_CACHED_BUFFER_BYTES - buffer.capacity()
        {
            buffers.push((upload, buffer.clone()));
        }
        Ok(buffer)
    }
    fn command(&self) -> Result<vk::CommandBuffer, String> {
        let command = unsafe {
            self.device.raw.allocate_command_buffers(
                &vk::CommandBufferAllocateInfo::default()
                    .command_pool(self.pool.raw)
                    .level(vk::CommandBufferLevel::PRIMARY)
                    .command_buffer_count(1),
            )
        }
        .map_err(|e| format!("allocate Vulkan command: {e:?}"))?[0];
        unsafe {
            self.device.raw.begin_command_buffer(
                command,
                &vk::CommandBufferBeginInfo::default()
                    .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
            )
        }
        .map_err(|e| {
            unsafe {
                self.device
                    .raw
                    .free_command_buffers(self.pool.raw, &[command]);
            }
            format!("begin Vulkan command: {e:?}")
        })?;
        Ok(command)
    }
    fn submit(
        &self,
        command: vk::CommandBuffer,
        resources: Vec<Buffer>,
    ) -> Result<Submission, String> {
        self.submit_with_semaphores(command, resources, &[], &[])
    }
    fn submit_with_semaphores(
        &self,
        command: vk::CommandBuffer,
        resources: Vec<Buffer>,
        waits: &[(vk::Semaphore, u64)],
        signals: &[(vk::Semaphore, u64)],
    ) -> Result<Submission, String> {
        let mut submission = Submission {
            pool: self.pool.clone(),
            command,
            fence: vk::Fence::null(),
            submitted: false,
            _resources: resources,
            #[cfg(any(target_os = "linux", windows))]
            _video: None,
            #[cfg(any(target_os = "linux", windows))]
            _external_image: None,
            #[cfg(any(target_os = "linux", windows))]
            _video_source: None,
            _prior: Vec::new(),
            _textures: Vec::new(),
            #[cfg(all(target_os = "android", feature = "android-media"))]
            _native_images: Vec::new(),
            #[cfg(all(target_os = "android", feature = "android-media"))]
            _native_semaphores: Vec::new(),
        };
        if !self.device.timeline_semaphores
            && waits.iter().chain(signals).any(|(_, value)| *value != 0)
        {
            return Err("Timeline synchronization was requested on a binary-semaphore GPU".into());
        }
        unsafe { self.device.raw.end_command_buffer(command) }
            .map_err(|e| format!("finish Vulkan command: {e:?}"))?;
        let fence = unsafe {
            self.device
                .raw
                .create_fence(&vk::FenceCreateInfo::default(), None)
        }
        .map_err(|e| format!("create Vulkan fence: {e:?}"))?;
        submission.fence = fence;
        let wait_semaphores = waits.iter().map(|wait| wait.0).collect::<Vec<_>>();
        let wait_values = waits.iter().map(|wait| wait.1).collect::<Vec<_>>();
        let signal_semaphores = signals.iter().map(|signal| signal.0).collect::<Vec<_>>();
        let signal_values = signals.iter().map(|signal| signal.1).collect::<Vec<_>>();
        let stages = vec![vk::PipelineStageFlags::ALL_COMMANDS; waits.len()];
        let mut timeline = vk::TimelineSemaphoreSubmitInfo::default()
            .wait_semaphore_values(&wait_values)
            .signal_semaphore_values(&signal_values);
        let commands = [command];
        let mut info = vk::SubmitInfo::default()
            .command_buffers(&commands)
            .wait_semaphores(&wait_semaphores)
            .wait_dst_stage_mask(&stages)
            .signal_semaphores(&signal_semaphores);
        if self.device.timeline_semaphores {
            info = info.push_next(&mut timeline);
        }
        {
            let _guard = self.device.queue_lock();
            let _measurement = shrimply_profiling::measure("Vulkan queue / Submit commands");
            unsafe {
                self.device
                    .raw
                    .queue_submit(self.device.queue, &[info], fence)
            }
            .map_err(|error| format!("Submit Vulkan commands: {error:?}"))?;
        }
        submission.submitted = true;
        Ok(submission)
    }
    /// # Safety
    /// Every GPU address in arguments must reference a retained resource of sufficient size.
    pub unsafe fn dispatch(
        &mut self,
        arguments: Arguments,
        resources: Vec<Buffer>,
        extent: [usize; 3],
    ) -> Result<Submission, String> {
        unsafe {
            self.dispatch_bound(
                arguments,
                resources,
                extent,
                DispatchBindings {
                    layout: self.pipeline_layout,
                    sets: &[],
                    acquire: &[],
                    release: &[],
                    waits: &[],
                    signals: &[],
                },
            )
        }
    }

    unsafe fn dispatch_bound(
        &mut self,
        arguments: Arguments,
        mut resources: Vec<Buffer>,
        extent: [usize; 3],
        bindings: DispatchBindings<'_>,
    ) -> Result<Submission, String> {
        let command = self.command()?;
        let waits = bindings.waits;
        let signals = bindings.signals;
        if let Err(error) =
            unsafe { self.record_dispatch(command, &arguments, &mut resources, extent, bindings) }
        {
            unsafe {
                self.device
                    .raw
                    .free_command_buffers(self.pool.raw, &[command]);
            }
            return Err(error);
        }
        self.submit_with_semaphores(command, resources, waits, signals)
    }

    /// Record dependent compute stages once, retaining their buffers through completion.
    ///
    /// # Safety
    /// Every GPU address in the stages must reference a retained resource of sufficient size.
    pub unsafe fn dispatch_batch<'a>(
        &mut self,
        stages: impl IntoIterator<Item = &'a Arguments>,
        resources: Vec<Buffer>,
        extent: [usize; 3],
    ) -> Result<Submission, String> {
        unsafe {
            self.dispatch_batch_extents(stages.into_iter().map(|stage| (stage, extent)), resources)
        }
    }

    /// Record dependent compute stages with individual extents into one command buffer.
    ///
    /// # Safety
    /// Every GPU address in the stages must reference a retained resource of sufficient size.
    unsafe fn dispatch_batch_extents<'a>(
        &mut self,
        stages: impl IntoIterator<Item = (&'a Arguments, [usize; 3])>,
        mut resources: Vec<Buffer>,
    ) -> Result<Submission, String> {
        let command = self.command()?;
        let mut count = 0;
        for (stage, extent) in stages {
            if let Err(error) = unsafe {
                self.record_dispatch(
                    command,
                    stage,
                    &mut resources,
                    extent,
                    DispatchBindings {
                        layout: self.pipeline_layout,
                        sets: &[],
                        acquire: &[],
                        release: &[],
                        waits: &[],
                        signals: &[],
                    },
                )
            } {
                unsafe {
                    self.device
                        .raw
                        .free_command_buffers(self.pool.raw, &[command]);
                }
                return Err(error);
            }
            count += 1;
        }
        if count == 0 {
            unsafe {
                self.device
                    .raw
                    .free_command_buffers(self.pool.raw, &[command]);
            }
            return Err("Vulkan compute batch is empty".into());
        }
        self.submit(command, resources)
    }

    unsafe fn record_dispatch(
        &mut self,
        command: vk::CommandBuffer,
        arguments: &Arguments,
        resources: &mut Vec<Buffer>,
        extent: [usize; 3],
        bindings: DispatchBindings<'_>,
    ) -> Result<(), String> {
        if extent.contains(&0) {
            return Err("Vulkan dispatch dimensions must be nonzero".into());
        }
        let pipeline = self.kernel(arguments, bindings.layout)?;
        let group = arguments.layout.group;
        let mut groups = [0_u32; 3];
        for axis in 0..groups.len() {
            groups[axis] = u32::try_from(extent[axis].div_ceil(group[axis]))
                .map_err(|_| "Vulkan dispatch group count overflow")?;
            if groups[axis] > self.device.limits.max_compute_work_group_count[axis] {
                return Err(format!(
                    "Vulkan dispatch exceeds the GPU workgroup limit on axis {axis}: {} > {}",
                    groups[axis], self.device.limits.max_compute_work_group_count[axis]
                ));
            }
        }
        let address;
        let push_data = if arguments.layout.buffered {
            let uniforms = self.upload(&arguments.bytes)?;
            address = uniforms.address().to_ne_bytes();
            resources.push(uniforms);
            address.as_slice()
        } else {
            arguments.bytes.as_slice()
        };
        if push_data.len() > PUSH_CONSTANT_BYTES as usize {
            return Err(format!(
                "{} requires an argument buffer",
                arguments.layout.name
            ));
        }
        unsafe {
            self.device.raw.cmd_pipeline_barrier(
                command,
                vk::PipelineStageFlags::COMPUTE_SHADER | vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::DependencyFlags::empty(),
                &[vk::MemoryBarrier::default()
                    .src_access_mask(
                        vk::AccessFlags::SHADER_WRITE | vk::AccessFlags::TRANSFER_WRITE,
                    )
                    .dst_access_mask(
                        vk::AccessFlags::SHADER_READ
                            | vk::AccessFlags::SHADER_WRITE
                            | vk::AccessFlags::UNIFORM_READ,
                    )],
                &[],
                bindings.acquire,
            );
            self.device
                .raw
                .cmd_bind_pipeline(command, vk::PipelineBindPoint::COMPUTE, pipeline);
            self.device.raw.cmd_push_constants(
                command,
                bindings.layout,
                vk::ShaderStageFlags::COMPUTE,
                0,
                push_data,
            );
            if !bindings.sets.is_empty() {
                self.device.raw.cmd_bind_descriptor_sets(
                    command,
                    vk::PipelineBindPoint::COMPUTE,
                    bindings.layout,
                    0,
                    bindings.sets,
                    &[],
                );
            }
            self.device
                .raw
                .cmd_dispatch(command, groups[0], groups[1], groups[2]);
            if !bindings.release.is_empty() {
                self.device.raw.cmd_pipeline_barrier(
                    command,
                    vk::PipelineStageFlags::COMPUTE_SHADER,
                    vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                    vk::DependencyFlags::empty(),
                    &[],
                    &[],
                    bindings.release,
                );
            }
        }
        Ok(())
    }

    pub fn composite_buffers(
        &mut self,
        layers: &[(Nv12LayerParams, Buffer)],
        width: u32,
        height: u32,
        background: u32,
    ) -> Result<Frame, String> {
        self.composite_buffers_with_transforms(layers, width, height, background, &[])
    }
    pub fn composite_buffers_with_transforms(
        &mut self,
        layers: &[(Nv12LayerParams, Buffer)],
        width: u32,
        height: u32,
        background: u32,
        transforms: &[shrimply_render_core::math::Mat3],
    ) -> Result<Frame, String> {
        self.composite_region_with_transforms(
            layers,
            Region::full([width, height]),
            background,
            transforms,
        )
    }

    pub fn composite_region(
        &mut self,
        layers: &[(Nv12LayerParams, Buffer)],
        region: Region,
        background: u32,
    ) -> Result<Frame, String> {
        if !region.fits([u32::MAX; 2]) {
            return Err("Invalid RGBA composition region".into());
        }
        self.composite_region_with_transforms(layers, region, background, &[])
    }

    fn composite_region_with_transforms(
        &mut self,
        layers: &[(Nv12LayerParams, Buffer)],
        region: Region,
        background: u32,
        transforms: &[shrimply_render_core::math::Mat3],
    ) -> Result<Frame, String> {
        let [width, height] = region.size;
        if transforms.iter().any(|transform| !transform.is_finite()) {
            return Err("Vulkan motion transforms must be finite".into());
        }
        let count = (width as usize)
            .checked_mul(height as usize)
            .ok_or("Canvas size overflow")?;
        u32::try_from(count).map_err(|_| "Canvas exceeds the Slang pixel index range")?;
        let length = count.checked_mul(4).ok_or("Canvas byte size overflow")?;
        if layers.is_empty() {
            let output = self.allocate(length)?;
            let command = self.command()?;
            unsafe {
                self.device.raw.cmd_fill_buffer(
                    command,
                    output.raw(),
                    0,
                    output.len() as u64,
                    background,
                );
            }
            let submission = self.submit(command, vec![output.clone()])?;
            return Ok(Frame { submission, output });
        }
        let mut resources = Vec::new();
        let mut parameters = Vec::with_capacity(layers.len());
        for (params, buffer) in layers {
            let mut params = *params;
            if params.source_width == 0
                || params.source_height == 0
                || !matches!(
                    params.kind,
                    shrimply_render_core::LayerKind::Rgba
                        | shrimply_render_core::LayerKind::RgbaOpaque
                )
                || params.rgba_pitch < params.source_width as usize * size_of::<u32>()
                || !params.rgba_pitch.is_multiple_of(size_of::<u32>())
                || params.motion_transform_count > params.motion_sample_count
                || params
                    .motion_transform_offset
                    .checked_add(params.motion_transform_count)
                    .is_none_or(|end| end as usize > transforms.len())
                || params
                    .rgba_pitch
                    .checked_mul(params.source_height as usize)
                    .is_none_or(|length| length > buffer.len())
            {
                return Err("Invalid Vulkan layer dimensions".into());
            }
            params.rgba = buffer.address() as usize as *const u32;
            params.y_plane = std::ptr::null();
            params.uv_plane = std::ptr::null();
            params.canvas_width = width;
            // At texel centers these filters are exactly nearest sampling. Select
            // it before pipeline specialization so unused filter code and its
            // register pressure disappear from the native GPU kernel entirely.
            if params.inverse == shrimply_render_core::math::Mat3::IDENTITY
                && params.motion_sample_count == 0
                && matches!(
                    params.sample_method,
                    shrimply_render_core::VideoSampleMethod::Bilinear
                        | shrimply_render_core::VideoSampleMethod::Bicubic
                )
                && !matches!(
                    params.address_mode,
                    shrimply_render_core::TextureAddressMode::BlurredMirror
                        | shrimply_render_core::TextureAddressMode::Stochastic
                )
            {
                params.sample_method = shrimply_render_core::VideoSampleMethod::Nearest;
            }
            parameters.push(params);
            resources.push(buffer.clone());
        }
        let aligned = region.origin == [0; 2]
            && parameters
                .iter()
                .all(|p| shrimply_render_core::aligned_rgba_region(p, [width, height]).is_some());
        let normal = !aligned
            && parameters
                .iter()
                .all(shrimply_render_core::normal_rgba_layer);
        if aligned {
            shrimply_profiling::increment("Vulkan rendering / Aligned RGBA compositions");
        } else if normal {
            shrimply_profiling::increment("Vulkan rendering / Normal RGBA compositions");
        }
        let output = self.allocate(length)?;
        resources.push(output.clone());
        let bytes = unsafe {
            std::slice::from_raw_parts(
                parameters.as_ptr().cast(),
                std::mem::size_of_val(parameters.as_slice()),
            )
        };
        let layers = self.upload(bytes)?;
        let layers_address = layers.address();
        resources.push(layers);
        if !normal && region.origin != [0; 2] {
            return Err("Offset composition requires normal RGBA sampling".into());
        }
        let transforms_address = if normal || aligned || transforms.is_empty() {
            0
        } else {
            let bytes = unsafe {
                std::slice::from_raw_parts(
                    transforms.as_ptr().cast(),
                    std::mem::size_of_val(transforms),
                )
            };
            let buffer = self.upload(bytes)?;
            let address = buffer.address();
            resources.push(buffer);
            address
        };
        let mut arguments = self.arguments(if normal {
            "composite_normal_rgba"
        } else {
            "composite_nv12_layers"
        })?;
        arguments
            .set("layers", &layers_address.to_ne_bytes())?
            .set("layer_count", &(parameters.len() as u64).to_ne_bytes())?
            .set("output", &output.address().to_ne_bytes())?
            .set("background", &background.to_ne_bytes())?;
        if normal {
            arguments.specialization = 0;
            if region.origin == [0; 2]
                && parameters.first().is_some_and(|base| {
                    base.kind == shrimply_render_core::LayerKind::RgbaOpaque
                        && base.opacity >= 1.
                        && shrimply_render_core::aligned_rgba_region(base, [width, height])
                            .is_some_and(|region| {
                                region.origin == [0, 0] && region.size == [width, height]
                            })
                })
            {
                arguments.specialization = OPAQUE_BASE;
                shrimply_profiling::increment("Vulkan rendering / Full opaque backdrops");
            }
            arguments
                .set("width", &width.to_ne_bytes())?
                .set("height", &height.to_ne_bytes())?
                .set("origin_x", &region.origin[0].to_ne_bytes())?
                .set("origin_y", &region.origin[1].to_ne_bytes())?;
            let submission = unsafe {
                self.dispatch(arguments, resources, [width as usize, height as usize, 1])
            }?;
            return Ok(Frame { submission, output });
        }
        arguments.specialization = parameters.iter().fold(0, |mask, layer| {
            use shrimply_render_core::{LayerBlendMode, TextureAddressMode};
            mask | (1 << layer.sample_method as u32)
                | if layer.address_mode == TextureAddressMode::Transparent {
                    0
                } else {
                    GENERAL_ADDRESS
                }
                | if matches!(
                    layer.blend_mode,
                    LayerBlendMode::Normal | LayerBlendMode::PassThrough
                ) {
                    0
                } else {
                    ADVANCED_BLEND
                }
                | if layer.motion_sample_count == 0 {
                    0
                } else {
                    MOTION_SAMPLES
                }
                | if matches!(
                    layer.address_mode,
                    TextureAddressMode::BlurredMirror | TextureAddressMode::Stochastic
                ) {
                    EXTENDED_BORDER
                } else {
                    0
                }
        });
        if aligned {
            arguments.specialization |= ALIGNED_RGBA;
        }
        arguments
            .set("transforms", &transforms_address.to_ne_bytes())?
            .set("transform_count", &(transforms.len() as u64).to_ne_bytes())?
            .set("output_count", &(count as u64).to_ne_bytes())?;
        let submission = unsafe { self.dispatch(arguments, resources, [count, 1, 1]) }?;
        Ok(Frame { submission, output })
    }

    fn presentation_allocation(
        &self,
        width: u32,
        height: u32,
        kind: TextureKind,
    ) -> Result<Texture, String> {
        let mut textures = self.textures.borrow_mut();
        let levels = if kind.mipmapped() {
            width.max(height).ilog2() + 1
        } else {
            1
        };
        textures.retain(Texture::cacheable);
        if let Some(texture) = textures.iter().find(|texture| {
            texture.width() == width
                && texture.height() == height
                && texture.levels() == levels
                && texture.kind() == kind
                && texture.unused()
        }) {
            shrimply_profiling::increment("Vulkan rendering / Presentation textures reused");
            return Ok(texture.clone());
        }
        let _measurement =
            shrimply_profiling::measure("Vulkan rendering / Allocate presentation texture");
        let texture = Texture::new(self.device.clone(), width, height, kind)?;
        shrimply_profiling::increment("Vulkan rendering / Presentation textures allocated");
        let mut retained = textures.iter().map(Texture::bytes).sum::<u64>();
        while !textures.is_empty()
            && (textures.len() >= MAX_CACHED_PRESENTATION_TEXTURES
                || retained.saturating_add(texture.bytes()) > MAX_CACHED_BUFFER_BYTES as u64)
        {
            // Eviction drops only the cache reference. In-flight reader leases
            // continue to own their allocation until their fence has completed.
            retained -= textures
                .pop_front()
                .expect("nonempty texture cache")
                .bytes();
        }
        if texture.cacheable() && texture.bytes() <= MAX_CACHED_BUFFER_BYTES as u64 {
            textures.push_back(texture.clone());
        }
        Ok(texture)
    }

    pub fn display_texture(
        &self,
        source: &Buffer,
        width: u32,
        height: u32,
    ) -> Result<(Texture, Submission), String> {
        self.upload_texture(source, (width, height), TextureKind::Video)
    }

    /// Upload a 1:1 non-mipmapped texture without generating a mip chain (e.g. hardware video export).
    pub fn display_texture_flat(
        &self,
        source: &Buffer,
        width: u32,
        height: u32,
    ) -> Result<(Texture, Submission), String> {
        self.upload_texture(source, (width, height), TextureKind::Local)
    }

    pub(crate) fn upload_texture(
        &self,
        source: &Buffer,
        (width, height): (u32, u32),
        kind: TextureKind,
    ) -> Result<(Texture, Submission), String> {
        if (width as usize)
            .checked_mul(height as usize)
            .and_then(|count| count.checked_mul(size_of::<u32>()))
            != Some(source.len())
        {
            return Err("Presentation dimensions do not match the composited buffer".into());
        }
        let texture = self.presentation_allocation(width, height, kind)?;
        let command = self.command()?;
        let range = vk::ImageSubresourceRange::default()
            .aspect_mask(vk::ImageAspectFlags::COLOR)
            .level_count(texture.levels())
            .layer_count(1);
        let begin = vk::ImageMemoryBarrier::default()
            .old_layout(vk::ImageLayout::UNDEFINED)
            .new_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE)
            .image(texture.image())
            .subresource_range(range);
        unsafe {
            self.device.raw.cmd_pipeline_barrier(
                command,
                vk::PipelineStageFlags::ALL_COMMANDS,
                vk::PipelineStageFlags::TRANSFER,
                vk::DependencyFlags::empty(),
                &[vk::MemoryBarrier::default()
                    .src_access_mask(vk::AccessFlags::MEMORY_WRITE)
                    .dst_access_mask(vk::AccessFlags::TRANSFER_READ)],
                &[],
                &[begin],
            );
            self.device.raw.cmd_copy_buffer_to_image(
                command,
                source.raw(),
                texture.image(),
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                &[vk::BufferImageCopy::default()
                    .image_subresource(
                        vk::ImageSubresourceLayers::default()
                            .aspect_mask(vk::ImageAspectFlags::COLOR)
                            .layer_count(1),
                    )
                    .image_extent(vk::Extent3D {
                        width,
                        height,
                        depth: 1,
                    })],
            );
            // Build mipmaps once so presentation surfaces only sample the image.
            for level in 1..texture.levels() {
                let previous = vk::ImageSubresourceRange::default()
                    .aspect_mask(vk::ImageAspectFlags::COLOR)
                    .base_mip_level(level - 1)
                    .level_count(1)
                    .layer_count(1);
                self.device.raw.cmd_pipeline_barrier(
                    command,
                    vk::PipelineStageFlags::TRANSFER,
                    vk::PipelineStageFlags::TRANSFER,
                    vk::DependencyFlags::empty(),
                    &[],
                    &[],
                    &[vk::ImageMemoryBarrier::default()
                        .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
                        .new_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)
                        .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                        .dst_access_mask(vk::AccessFlags::TRANSFER_READ)
                        .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                        .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                        .image(texture.image())
                        .subresource_range(previous)],
                );
                let layers = vk::ImageSubresourceLayers::default()
                    .aspect_mask(vk::ImageAspectFlags::COLOR)
                    .layer_count(1);
                self.device.raw.cmd_blit_image(
                    command,
                    texture.image(),
                    vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                    texture.image(),
                    vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                    &[vk::ImageBlit::default()
                        .src_subresource(layers.mip_level(level - 1))
                        .src_offsets([
                            vk::Offset3D::default(),
                            vk::Offset3D {
                                x: (width >> (level - 1)).max(1) as i32,
                                y: (height >> (level - 1)).max(1) as i32,
                                z: 1,
                            },
                        ])
                        .dst_subresource(layers.mip_level(level))
                        .dst_offsets([
                            vk::Offset3D::default(),
                            vk::Offset3D {
                                x: (width >> level).max(1) as i32,
                                y: (height >> level).max(1) as i32,
                                z: 1,
                            },
                        ])],
                    vk::Filter::LINEAR,
                );
            }
            let (source_family, destination_family, access, stage) = if kind.exportable() {
                (
                    self.device.family,
                    vk::QUEUE_FAMILY_EXTERNAL,
                    vk::AccessFlags::empty(),
                    vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                )
            } else {
                (
                    vk::QUEUE_FAMILY_IGNORED,
                    vk::QUEUE_FAMILY_IGNORED,
                    vk::AccessFlags::SHADER_READ,
                    vk::PipelineStageFlags::FRAGMENT_SHADER
                        | vk::PipelineStageFlags::COMPUTE_SHADER,
                )
            };
            let mut releases = Vec::new();
            for (base, count, layout) in [
                (
                    0,
                    texture.levels() - 1,
                    vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                ),
                (
                    texture.levels() - 1,
                    1,
                    vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                ),
            ] {
                if count != 0 {
                    releases.push(
                        vk::ImageMemoryBarrier::default()
                            .old_layout(layout)
                            .new_layout(if kind.exportable() {
                                vk::ImageLayout::GENERAL
                            } else {
                                vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL
                            })
                            .src_queue_family_index(source_family)
                            .dst_queue_family_index(destination_family)
                            .dst_access_mask(access)
                            .src_access_mask(
                                vk::AccessFlags::TRANSFER_READ | vk::AccessFlags::TRANSFER_WRITE,
                            )
                            .image(texture.image())
                            .subresource_range(range.base_mip_level(base).level_count(count)),
                    );
                }
            }
            self.device.raw.cmd_pipeline_barrier(
                command,
                vk::PipelineStageFlags::TRANSFER,
                stage,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &releases,
            );
        }
        let mut submission = self.submit(command, vec![source.clone()])?;
        submission._textures.push(texture.clone());
        Ok((texture, submission))
    }

    pub fn readback(&self, source: &Buffer) -> Result<Vec<u8>, String> {
        let output = self.buffer(source.len(), true, false)?;
        let command = self.command()?;
        unsafe {
            buffer::record_readback(&self.device, command, source, &output);
        }
        self.submit(command, vec![source.clone(), output.clone()])?
            .wait()?;
        output.copy_bytes()
    }
}
impl Drop for Renderer {
    fn drop(&mut self) {
        {
            let _guard = self.device.queue_lock();
            if unsafe { self.device.raw.queue_wait_idle(self.device.queue) }.is_err() {
                std::process::abort();
            }
            // This borrowed renderer calls the raw queue APIs itself.
            self.gaussian.take();
        }
        unsafe {
            for pipeline in self.kernels.values() {
                self.device.raw.destroy_pipeline(*pipeline, None);
            }
            self.device
                .raw
                .destroy_pipeline_layout(self.pipeline_layout, None);
        }
    }
}
