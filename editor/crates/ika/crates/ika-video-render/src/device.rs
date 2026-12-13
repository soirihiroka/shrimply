use ash::vk;
#[cfg(any(target_os = "linux", windows))]
use ffmpeg_next::sys;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

mod cache;
#[cfg(target_os = "android")]
mod android;
#[cfg(any(target_os = "linux", windows))]
mod desktop;
#[cfg(target_os = "android")]
pub use android::{API_VERSION, HardwareBufferProperties};

/// A GPU and its serialized queue, shared by presentation and compute clients.
/// Linux retains FFmpeg's native context; Android owns its Vulkan handles.
pub struct Device {
    pub instance: ash::Instance,
    pub raw: ash::Device,
    pub physical: vk::PhysicalDevice,
    pub queue: vk::Queue,
    pub family: u32,
    pub memory: vk::PhysicalDeviceMemoryProperties,
    pub limits: vk::PhysicalDeviceLimits,
    pub compute_subgroup: Option<(u32, u32)>,
    pub portable_indices: bool,
    pub word_storage: bool,
    pub timeline_semaphores: bool,
    pub api_version: u32,
    #[cfg(target_os = "android")]
    pub presentation_timing: bool,
    submission: Mutex<()>,
    pipeline_cache: Mutex<Option<cache::Cache>>,
    #[cfg(any(target_os = "linux", windows))]
    pub va: *mut sys::AVBufferRef,
    #[cfg(any(target_os = "linux", windows))]
    pub drm_path: Option<std::path::PathBuf>,
    #[cfg(any(target_os = "linux", windows))]
    pub nvdec: Option<ika_video::DecoderBackend>,
    #[cfg(any(target_os = "linux", windows))]
    pub vulkan: *mut sys::AVBufferRef,
    pub entry: ash::Entry,
}

pub struct QueueLock<'a> {
    _device: &'a Device,
    _guard: MutexGuard<'a, ()>,
}

impl Drop for QueueLock<'_> {
    fn drop(&mut self) {
        #[cfg(any(target_os = "linux", windows))]
        unsafe {
            let (context, native) = self._device.vulkan_hwctx();
            if let Some(unlock) = native.unlock_queue {
                unlock(context, self._device.family, 0);
            }
        }
    }
}

// Native handles are shared immutably; queue submissions are serialized.
unsafe impl Send for Device {}
unsafe impl Sync for Device {}

impl Device {
    #[cfg(any(target_os = "linux", windows))]
    pub(crate) unsafe fn vulkan_hwctx(&self) -> (*mut sys::AVHWDeviceContext, &sys::AVVulkanDeviceContext) {
        unsafe {
            let context = (*self.vulkan).data.cast::<sys::AVHWDeviceContext>();
            (context, &*(*context).hwctx.cast::<sys::AVVulkanDeviceContext>())
        }
    }

    /// Device-wide waits synchronize every queue FFmpeg created, not just the
    /// graphics/compute queue used by our renderers.
    #[cfg(feature = "renderer")]
    pub(crate) fn wait_idle(&self) -> Result<(), vk::Result> {
        let _guard = self.submission.lock().expect("Vulkan submission mutex poisoned");
        #[cfg(any(target_os = "linux", windows))]
        let (context, native, queues) = unsafe {
            let (context, native) = self.vulkan_hwctx();
            let mut queues: Vec<_> = native.qf[..native.nb_qf as usize]
                .iter()
                .flat_map(|q| (0..q.num).map(move |i| (q.idx as u32, i as u32)))
                .collect();
            queues.sort_unstable();
            queues.dedup();
            if let Some(lock) = native.lock_queue {
                for &(family, index) in &queues {
                    lock(context, family, index);
                }
            }
            (context, native, queues)
        };
        let result = unsafe { self.raw.device_wait_idle() };
        #[cfg(any(target_os = "linux", windows))]
        if let Some(unlock) = native.unlock_queue {
            for &(family, index) in queues.iter().rev() {
                unsafe { unlock(context, family, index) };
            }
        }
        result
    }

    pub fn buffer_address(&self, buffer: vk::Buffer) -> u64 {
        let info = vk::BufferDeviceAddressInfo::default().buffer(buffer);
        unsafe {
            if self.api_version >= vk::API_VERSION_1_2 {
                self.raw.get_buffer_device_address(&info)
            } else {
                ash::khr::buffer_device_address::Device::new(&self.instance, &self.raw)
                    .get_buffer_device_address(&info)
            }
        }
    }

    pub fn device_uuid(&self) -> [u8; vk::UUID_SIZE] {
        physical_device_uuid(&self.instance, self.physical)
    }

    pub fn get() -> Result<Arc<Self>, String> {
        static DEVICE: OnceLock<Result<Arc<Device>, String>> = OnceLock::new();
        DEVICE.get_or_init(|| Self::new().map(Arc::new)).clone()
    }

    pub fn queue_lock(&self) -> QueueLock<'_> {
        let waiting = shrimply_profiling::measure("Vulkan queue / Wait for ownership");
        let guard = self.submission.lock().expect("Vulkan submission mutex poisoned");
        #[cfg(any(target_os = "linux", windows))]
        unsafe {
            let (context, native) = self.vulkan_hwctx();
            if let Some(lock) = native.lock_queue {
                lock(context, self.family, 0);
            }
        }
        drop(waiting);
        QueueLock {
            _device: self,
            _guard: guard,
        }
    }

    pub fn submit(
        &self,
        commands: &[vk::CommandBuffer],
        fence: vk::Fence,
        signals: &[vk::Semaphore],
    ) -> Result<(), String> {
        let _guard = self.queue_lock();
        let _measurement = shrimply_profiling::measure("Vulkan queue / Submit commands");
        unsafe {
            self.raw.queue_submit(
                self.queue,
                &[vk::SubmitInfo::default()
                    .command_buffers(commands)
                    .signal_semaphores(signals)],
                fence,
            )
        }
        .map_err(|error| format!("submit Vulkan commands: {error:?}"))
    }

    #[cfg(feature = "renderer")]
    pub(crate) fn find_memory_type(
        &self,
        type_bits: u32,
        required: vk::MemoryPropertyFlags,
        prefer_device_local: bool,
    ) -> Option<u32> {
        let candidates = (0..self.memory.memory_type_count).filter(|&i| {
            type_bits & (1 << i) != 0
                && self.memory.memory_types[i as usize]
                    .property_flags
                    .contains(required)
        });
        if prefer_device_local {
            candidates.max_by_key(|&i| {
                self.memory.memory_types[i as usize]
                    .property_flags
                    .contains(vk::MemoryPropertyFlags::DEVICE_LOCAL)
            })
        } else {
            candidates.into_iter().next()
        }
    }

    #[cfg(feature = "renderer")]
    pub(crate) fn create_image_view_2d(
        &self,
        image: vk::Image,
        format: vk::Format,
        levels: u32,
    ) -> Result<vk::ImageView, vk::Result> {
        unsafe {
            self.raw.create_image_view(
                &vk::ImageViewCreateInfo::default()
                    .image(image)
                    .view_type(vk::ImageViewType::TYPE_2D)
                    .format(format)
                    .subresource_range(color_range(levels)),
                None,
            )
        }
    }

    #[cfg(feature = "renderer")]
    pub(crate) fn create_shader_module(&self, spv: &[u8]) -> Result<vk::ShaderModule, String> {
        let words = ash::util::read_spv(&mut std::io::Cursor::new(spv))
            .map_err(|error| error.to_string())?;
        unsafe {
            self.raw
                .create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&words), None)
        }
        .map_err(|error| format!("load Slang Vulkan module: {error:?}"))
    }

    #[cfg(feature = "renderer")]
    pub(crate) fn create_command_pool(
        &self,
        flags: vk::CommandPoolCreateFlags,
    ) -> Result<vk::CommandPool, vk::Result> {
        unsafe {
            self.raw.create_command_pool(
                &vk::CommandPoolCreateInfo::default()
                    .queue_family_index(self.family)
                    .flags(flags),
                None,
            )
        }
    }

    #[cfg(feature = "renderer")]
    pub(crate) fn allocate_primary_command(
        &self,
        pool: vk::CommandPool,
    ) -> Result<vk::CommandBuffer, vk::Result> {
        Ok(unsafe {
            self.raw.allocate_command_buffers(
                &vk::CommandBufferAllocateInfo::default()
                    .command_pool(pool)
                    .level(vk::CommandBufferLevel::PRIMARY)
                    .command_buffer_count(1),
            )?[0]
        })
    }

    #[cfg(feature = "renderer")]
    pub(crate) fn create_pipeline_layout(
        &self,
        set_layouts: &[vk::DescriptorSetLayout],
        push_stages: vk::ShaderStageFlags,
        push_size: u32,
    ) -> Result<vk::PipelineLayout, vk::Result> {
        let range = [vk::PushConstantRange::default().stage_flags(push_stages).size(push_size)];
        unsafe {
            self.raw.create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default()
                    .set_layouts(set_layouts)
                    .push_constant_ranges(&range),
                None,
            )
        }
    }

    #[cfg(feature = "renderer")]
    pub(crate) fn create_clamp_sampler(
        &self,
        filter: vk::Filter,
        mipmap_mode: vk::SamplerMipmapMode,
        max_lod: f32,
        conversion: Option<&mut vk::SamplerYcbcrConversionInfo<'_>>,
    ) -> Result<vk::Sampler, vk::Result> {
        let mut info = vk::SamplerCreateInfo::default()
            .min_filter(filter)
            .mag_filter(filter)
            .mipmap_mode(mipmap_mode)
            .max_lod(max_lod)
            .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_EDGE);
        if let Some(conv) = conversion {
            info = info.push_next(conv);
        }
        unsafe { self.raw.create_sampler(&info, None) }
    }

    #[cfg(feature = "renderer")]
    pub(crate) unsafe fn cmd_barrier(
        &self,
        command: vk::CommandBuffer,
        src_stage: vk::PipelineStageFlags,
        dst_stage: vk::PipelineStageFlags,
        mem: &[vk::MemoryBarrier<'_>],
        bufs: &[vk::BufferMemoryBarrier<'_>],
        imgs: &[vk::ImageMemoryBarrier<'_>],
    ) {
        unsafe {
            self.raw.cmd_pipeline_barrier(
                command,
                src_stage,
                dst_stage,
                vk::DependencyFlags::empty(),
                mem,
                bufs,
                imgs,
            );
        }
    }

    #[cfg(feature = "renderer")]
    pub(crate) fn submit_one_shot(
        &self,
        record: impl FnOnce(vk::CommandBuffer),
    ) -> Result<(), String> {
        let pool = self
            .create_command_pool(vk::CommandPoolCreateFlags::TRANSIENT)
            .map_err(|e| format!("create Vulkan pool: {e:?}"))?;
        let result = (|| {
            let cmd = self
                .allocate_primary_command(pool)
                .map_err(|e| format!("allocate Vulkan command: {e:?}"))?;
            unsafe {
                self.raw.begin_command_buffer(
                    cmd,
                    &vk::CommandBufferBeginInfo::default()
                        .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
                )
            }
            .map_err(|e| format!("begin Vulkan command: {e:?}"))?;
            record(cmd);
            unsafe { self.raw.end_command_buffer(cmd) }
                .map_err(|e| format!("finish Vulkan command: {e:?}"))?;
            let fence = unsafe { self.raw.create_fence(&vk::FenceCreateInfo::default(), None) }
                .map_err(|e| format!("create Vulkan fence: {e:?}"))?;
            let submit = self.submit(&[cmd], fence, &[]);
            let wait = if submit.is_ok() {
                unsafe { self.raw.wait_for_fences(&[fence], true, u64::MAX) }
                    .map_err(|e| format!("wait for Vulkan command: {e:?}"))
            } else {
                Ok(())
            };
            unsafe { self.raw.destroy_fence(fence, None) };
            submit?;
            wait
        })();
        unsafe { self.raw.destroy_command_pool(pool, None) };
        result
    }
}

#[cfg(feature = "renderer")]
pub(crate) fn image_2d_info(
    width: u32,
    height: u32,
    format: vk::Format,
    levels: u32,
    usage: vk::ImageUsageFlags,
) -> vk::ImageCreateInfo<'static> {
    vk::ImageCreateInfo::default()
        .image_type(vk::ImageType::TYPE_2D)
        .format(format)
        .extent(vk::Extent3D { width, height, depth: 1 })
        .mip_levels(levels)
        .array_layers(1)
        .samples(vk::SampleCountFlags::TYPE_1)
        .tiling(vk::ImageTiling::OPTIMAL)
        .usage(usage)
        .sharing_mode(vk::SharingMode::EXCLUSIVE)
        .initial_layout(vk::ImageLayout::UNDEFINED)
}

#[cfg(feature = "renderer")]
pub(crate) fn image_barrier(
    image: vk::Image,
    old_layout: vk::ImageLayout,
    new_layout: vk::ImageLayout,
    src_access: vk::AccessFlags,
    dst_access: vk::AccessFlags,
    src_family: u32,
    dst_family: u32,
    range: vk::ImageSubresourceRange,
) -> vk::ImageMemoryBarrier<'static> {
    vk::ImageMemoryBarrier::default()
        .image(image)
        .old_layout(old_layout)
        .new_layout(new_layout)
        .src_access_mask(src_access)
        .dst_access_mask(dst_access)
        .src_queue_family_index(src_family)
        .dst_queue_family_index(dst_family)
        .subresource_range(range)
}

#[cfg(feature = "renderer")]
pub(crate) fn mem_barrier(
    src: vk::AccessFlags,
    dst: vk::AccessFlags,
) -> [vk::MemoryBarrier<'static>; 1] {
    [vk::MemoryBarrier::default().src_access_mask(src).dst_access_mask(dst)]
}

pub(crate) fn physical_device_uuid(
    instance: &ash::Instance,
    physical: vk::PhysicalDevice,
) -> [u8; vk::UUID_SIZE] {
    let mut identity = vk::PhysicalDeviceIDProperties::default();
    let mut properties = vk::PhysicalDeviceProperties2::default().push_next(&mut identity);
    unsafe { instance.get_physical_device_properties2(physical, &mut properties) };
    identity.device_uuid
}

#[cfg(feature = "renderer")]
pub(crate) fn color_range(levels: u32) -> vk::ImageSubresourceRange {
    vk::ImageSubresourceRange::default()
        .aspect_mask(vk::ImageAspectFlags::COLOR)
        .level_count(levels)
        .layer_count(1)
}

#[cfg(feature = "renderer")]
pub(crate) fn buffer_image_copy(
    width: u32,
    height: u32,
    aspect: vk::ImageAspectFlags,
    offset: u64,
) -> vk::BufferImageCopy {
    vk::BufferImageCopy::default()
        .buffer_offset(offset)
        .image_subresource(
            vk::ImageSubresourceLayers::default()
                .aspect_mask(aspect)
                .layer_count(1),
        )
        .image_extent(vk::Extent3D {
            width,
            height,
            depth: 1,
        })
}

#[cfg(feature = "renderer")]
pub(crate) fn checked_pixel_bytes(
    width: u32,
    height: u32,
    stride: usize,
    context: &str,
) -> Result<usize, String> {
    (width as usize)
        .checked_mul(height as usize)
        .and_then(|count| count.checked_mul(stride))
        .ok_or_else(|| format!("{context} size overflow"))
}

#[cfg(feature = "renderer")]
pub(crate) fn checked_rgba_bytes(width: u32, height: u32, context: &str) -> Result<usize, String> {
    checked_pixel_bytes(width, height, size_of::<u32>(), context)
}

#[cfg(feature = "renderer")]
pub(crate) fn pod_bytes<T>(values: &[T]) -> &[u8] {
    unsafe { std::slice::from_raw_parts(values.as_ptr().cast(), size_of_val(values)) }
}

impl Drop for Device {
    fn drop(&mut self) {
        if unsafe { self.raw.device_wait_idle() }.is_err() {
            std::process::abort();
        }
        self.pipeline_cache
            .get_mut()
            .expect("Vulkan pipeline cache poisoned")
            .take();
        #[cfg(any(target_os = "linux", windows))]
        unsafe {
            sys::av_buffer_unref(&mut self.vulkan);
            sys::av_buffer_unref(&mut self.va);
        }
        #[cfg(target_os = "android")]
        unsafe {
            self.raw.destroy_device(None);
            self.instance.destroy_instance(None);
        }
    }
}
