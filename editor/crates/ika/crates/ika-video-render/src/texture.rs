use crate::device::{Device, image_2d_info};
use ash::{vk, vk::Handle};
#[cfg(target_os = "linux")]
use std::os::fd::{FromRawFd, OwnedFd as SharedHandle};
#[cfg(windows)]
use std::os::windows::io::{FromRawHandle, OwnedHandle as SharedHandle};
#[cfg(any(target_os = "linux", windows))]
use std::sync::Mutex;
use std::sync::{Arc, OnceLock};

#[cfg(target_os = "linux")]
pub(crate) const MEMORY_HANDLE: vk::ExternalMemoryHandleTypeFlags =
    vk::ExternalMemoryHandleTypeFlags::OPAQUE_FD;
#[cfg(windows)]
pub(crate) const MEMORY_HANDLE: vk::ExternalMemoryHandleTypeFlags =
    vk::ExternalMemoryHandleTypeFlags::OPAQUE_WIN32;
#[cfg(target_os = "linux")]
pub(crate) const SEMAPHORE_HANDLE: vk::ExternalSemaphoreHandleTypeFlags =
    vk::ExternalSemaphoreHandleTypeFlags::OPAQUE_FD;
#[cfg(windows)]
pub(crate) const SEMAPHORE_HANDLE: vk::ExternalSemaphoreHandleTypeFlags =
    vk::ExternalSemaphoreHandleTypeFlags::OPAQUE_WIN32;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum TextureKind {
    Local,
    Video,
}

impl TextureKind {
    pub(crate) fn mipmapped(self) -> bool {
        self == Self::Video
    }

    pub(crate) fn exportable(self) -> bool {
        cfg!(any(target_os = "linux", windows)) && self != Self::Local
    }
}

#[derive(Clone)]
pub struct Texture(Arc<Storage>);

impl PartialEq for Texture {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
impl Eq for Texture {}

struct Storage {
    device: Arc<Device>,
    image: vk::Image,
    view: OnceLock<Result<vk::ImageView, vk::Result>>,
    memory: vk::DeviceMemory,
    #[cfg(any(target_os = "linux", windows))]
    exports: Mutex<Vec<(vk::Semaphore, vk::Fence)>>,
    allocation_size: u64,
    width: u32,
    height: u32,
    levels: u32,
    kind: TextureKind,
}

impl Texture {
    pub(crate) fn new(
        device: Arc<Device>,
        width: u32,
        height: u32,
        kind: TextureKind,
    ) -> Result<Self, String> {
        if width == 0 || height == 0 {
            return Err("Vulkan presentation dimensions must be positive".into());
        }
        let mipmapped = kind.mipmapped();
        let levels = if mipmapped { width.max(height).ilog2() + 1 } else { 1 };
        let mut usage = vk::ImageUsageFlags::SAMPLED
            | vk::ImageUsageFlags::COLOR_ATTACHMENT
            | vk::ImageUsageFlags::TRANSFER_SRC
            | vk::ImageUsageFlags::TRANSFER_DST;
        if mipmapped || kind.exportable() {
            usage |= vk::ImageUsageFlags::STORAGE;
        }
        #[cfg(any(target_os = "linux", windows))]
        let mut external = vk::ExternalMemoryImageCreateInfo::default().handle_types(MEMORY_HANDLE);
        let mut info = image_2d_info(width, height, vk::Format::R8G8B8A8_UNORM, levels, usage);
        #[cfg(any(target_os = "linux", windows))]
        if kind.exportable() {
            info = info.push_next(&mut external);
        }
        let image = unsafe { device.raw.create_image(&info, None) }
            .map_err(|e| format!("Create Vulkan presentation texture: {e:?}"))?;
        let mut storage = Storage {
            device,
            image,
            view: OnceLock::new(),
            memory: vk::DeviceMemory::null(),
            #[cfg(any(target_os = "linux", windows))]
            exports: Mutex::new(Vec::new()),
            allocation_size: 0,
            width,
            height,
            levels,
            kind,
        };
        let requirements = unsafe { storage.device.raw.get_image_memory_requirements(image) };
        let index = storage
            .device
            .find_memory_type(requirements.memory_type_bits, vk::MemoryPropertyFlags::DEVICE_LOCAL, false)
            .ok_or("Vulkan texture has no device-local memory type")?;
        #[cfg(any(target_os = "linux", windows))]
        let mut export = vk::ExportMemoryAllocateInfo::default().handle_types(MEMORY_HANDLE);
        let mut dedicated = vk::MemoryDedicatedAllocateInfo::default().image(image);
        let mut alloc = vk::MemoryAllocateInfo::default()
            .allocation_size(requirements.size)
            .memory_type_index(index)
            .push_next(&mut dedicated);
        #[cfg(any(target_os = "linux", windows))]
        if kind.exportable() {
            alloc = alloc.push_next(&mut export);
        }
        storage.memory = unsafe { storage.device.raw.allocate_memory(&alloc, None) }
            .map_err(|e| format!("Allocate Vulkan presentation texture: {e:?}"))?;
        storage.allocation_size = requirements.size;
        unsafe { storage.device.raw.bind_image_memory(image, storage.memory, 0) }
            .map_err(|e| format!("Bind Vulkan presentation texture: {e:?}"))?;
        Ok(Self(Arc::new(storage)))
    }

    pub(crate) fn bytes(&self) -> u64 {
        self.0.allocation_size
    }
    pub(crate) fn cacheable(&self) -> bool {
        !self.0.kind.exportable()
    }
    pub(crate) fn unused(&self) -> bool {
        Arc::strong_count(&self.0) == 1 && self.cacheable()
    }
    pub fn id(&self) -> u64 {
        self.0.image.as_raw()
    }
    pub fn width(&self) -> u32 {
        self.0.width
    }
    pub fn height(&self) -> u32 {
        self.0.height
    }
    pub fn levels(&self) -> u32 {
        self.0.levels
    }
    pub(crate) fn image(&self) -> vk::Image {
        self.0.image
    }
    pub(crate) fn image_view(&self) -> Result<vk::ImageView, vk::Result> {
        *self.0.view.get_or_init(|| {
            self.0
                .device
                .create_image_view_2d(self.0.image, vk::Format::R8G8B8A8_UNORM, self.0.levels)
        })
    }
    pub(crate) fn kind(&self) -> TextureKind {
        self.0.kind
    }

    #[cfg(any(target_os = "linux", windows))]
    pub fn export(&self) -> Result<(SharedHandle, u64, SharedHandle), String> {
        let memory = export_memory_handle(&self.0.device, self.0.memory)?;
        let mut export = vk::ExportSemaphoreCreateInfo::default().handle_types(SEMAPHORE_HANDLE);
        let semaphore = unsafe {
            self.0
                .device
                .raw
                .create_semaphore(&vk::SemaphoreCreateInfo::default().push_next(&mut export), None)
        }
        .map_err(|e| format!("Create Vulkan presentation semaphore: {e:?}"))?;
        let fence = match unsafe {
            self.0.device.raw.create_fence(&vk::FenceCreateInfo::default(), None)
        } {
            Ok(fence) => fence,
            Err(error) => {
                unsafe { self.0.device.raw.destroy_semaphore(semaphore, None) };
                return Err(format!("Create Vulkan export fence: {error:?}"));
            }
        };
        if let Err(error) = self.0.device.submit(&[], fence, &[semaphore]) {
            unsafe {
                self.0.device.raw.destroy_fence(fence, None);
                self.0.device.raw.destroy_semaphore(semaphore, None);
            }
            return Err(error);
        }
        self.0
            .exports
            .lock()
            .expect("Vulkan export mutex poisoned")
            .push((semaphore, fence));
        let signal = export_semaphore_handle(&self.0.device, semaphore)?;
        Ok((memory, self.0.allocation_size, signal))
    }
}

#[cfg(target_os = "linux")]
fn export_memory_handle(device: &Device, memory: vk::DeviceMemory) -> Result<SharedHandle, String> {
    let ext = ash::khr::external_memory_fd::Device::new(&device.instance, &device.raw);
    let fd = unsafe {
        ext.get_memory_fd(
            &vk::MemoryGetFdInfoKHR::default()
                .memory(memory)
                .handle_type(MEMORY_HANDLE),
        )
    }
    .map_err(|e| format!("Export texture memory: {e:?}"))?;
    Ok(unsafe { SharedHandle::from_raw_fd(fd) })
}

#[cfg(windows)]
fn export_memory_handle(device: &Device, memory: vk::DeviceMemory) -> Result<SharedHandle, String> {
    let ext = ash::khr::external_memory_win32::Device::new(&device.instance, &device.raw);
    let handle = unsafe {
        ext.get_memory_win32_handle(
            &vk::MemoryGetWin32HandleInfoKHR::default()
                .memory(memory)
                .handle_type(MEMORY_HANDLE),
        )
    }
    .map_err(|e| format!("Export texture memory: {e:?}"))?;
    Ok(unsafe { SharedHandle::from_raw_handle(handle as *mut _) })
}

#[cfg(target_os = "linux")]
fn export_semaphore_handle(
    device: &Device,
    semaphore: vk::Semaphore,
) -> Result<SharedHandle, String> {
    let ext = ash::khr::external_semaphore_fd::Device::new(&device.instance, &device.raw);
    let fd = unsafe {
        ext.get_semaphore_fd(
            &vk::SemaphoreGetFdInfoKHR::default()
                .semaphore(semaphore)
                .handle_type(SEMAPHORE_HANDLE),
        )
    }
    .map_err(|e| format!("Export presentation semaphore: {e:?}"))?;
    Ok(unsafe { SharedHandle::from_raw_fd(fd) })
}

#[cfg(windows)]
fn export_semaphore_handle(
    device: &Device,
    semaphore: vk::Semaphore,
) -> Result<SharedHandle, String> {
    let ext = ash::khr::external_semaphore_win32::Device::new(&device.instance, &device.raw);
    let handle = unsafe {
        ext.get_semaphore_win32_handle(
            &vk::SemaphoreGetWin32HandleInfoKHR::default()
                .semaphore(semaphore)
                .handle_type(SEMAPHORE_HANDLE),
        )
    }
    .map_err(|e| format!("Export presentation semaphore: {e:?}"))?;
    Ok(unsafe { SharedHandle::from_raw_handle(handle as *mut _) })
}

impl Drop for Storage {
    fn drop(&mut self) {
        #[cfg(any(target_os = "linux", windows))]
        for &(semaphore, fence) in self
            .exports
            .get_mut()
            .expect("Vulkan export mutex poisoned")
            .iter()
        {
            unsafe {
                if self.device.raw.wait_for_fences(&[fence], true, u64::MAX).is_err() {
                    std::process::abort();
                }
                self.device.raw.destroy_fence(fence, None);
                self.device.raw.destroy_semaphore(semaphore, None);
            }
        }
        unsafe {
            if let Some(Ok(view)) = self.view.get().copied() {
                self.device.raw.destroy_image_view(view, None);
            }
            self.device.raw.destroy_image(self.image, None);
            self.device.raw.free_memory(self.memory, None);
        }
    }
}
