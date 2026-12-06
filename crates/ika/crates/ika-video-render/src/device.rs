use ash::vk;
#[cfg(any(target_os = "linux", windows))]
use ffmpeg_next::sys;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
mod cache;

#[cfg(target_os = "linux")]
mod adapters;
#[cfg(target_os = "android")]
mod android;
#[cfg(any(target_os = "linux", windows))]
mod desktop;
#[cfg(target_os = "linux")]
pub use adapters::{Adapter, adapters, cached_adapters, warm_up_adapters};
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
            let context = (*self._device.vulkan).data.cast::<sys::AVHWDeviceContext>();
            let native = &*(*context).hwctx.cast::<sys::AVVulkanDeviceContext>();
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
    /// Device-wide waits synchronize every queue FFmpeg created, not just the
    /// graphics/compute queue used by our renderers.
    pub(crate) fn wait_idle(&self) -> Result<(), vk::Result> {
        let _guard = self
            .submission
            .lock()
            .expect("Vulkan submission mutex poisoned");
        #[cfg(any(target_os = "linux", windows))]
        let (context, native, queues) = unsafe {
            let context = (*self.vulkan).data.cast::<sys::AVHWDeviceContext>();
            let native = &*(*context).hwctx.cast::<sys::AVVulkanDeviceContext>();
            let mut queues = native.qf[..native.nb_qf as usize]
                .iter()
                .flat_map(|family| {
                    (0..family.num).map(move |index| (family.idx as u32, index as u32))
                })
                .collect::<Vec<_>>();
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
        let mut identity = vk::PhysicalDeviceIDProperties::default();
        let mut properties = vk::PhysicalDeviceProperties2::default().push_next(&mut identity);
        unsafe {
            self.instance
                .get_physical_device_properties2(self.physical, &mut properties);
        }
        identity.device_uuid
    }

    pub fn get() -> Result<Arc<Self>, String> {
        static DEVICE: OnceLock<Result<Arc<Device>, String>> = OnceLock::new();
        DEVICE.get_or_init(|| Self::new().map(Arc::new)).clone()
    }

    pub fn queue_lock(&self) -> QueueLock<'_> {
        let waiting = shrimply_profiling::measure("Vulkan queue / Wait for ownership");
        let guard = self
            .submission
            .lock()
            .expect("Vulkan submission mutex poisoned");
        #[cfg(any(target_os = "linux", windows))]
        unsafe {
            let context = (*self.vulkan).data.cast::<sys::AVHWDeviceContext>();
            let native = &*(*context).hwctx.cast::<sys::AVVulkanDeviceContext>();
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
