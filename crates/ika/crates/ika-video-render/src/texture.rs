use crate::device::Device;
use ash::{vk, vk::Handle};
#[cfg(target_os = "linux")]
use std::os::fd::{FromRawFd, OwnedFd as SharedHandle};
#[cfg(windows)]
use std::os::windows::io::{FromRawHandle, OwnedHandle as SharedHandle};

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
#[cfg(any(target_os = "linux", windows))]
use std::sync::Mutex;
use std::sync::{Arc, OnceLock};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum TextureKind {
    Local,
    Video,
    #[cfg(all(any(target_os = "linux", windows), feature = "preview"))]
    Shared,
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
        let levels = if mipmapped {
            width.max(height).ilog2() + 1
        } else {
            1
        };
        #[cfg(any(target_os = "linux", windows))]
        let mut external = vk::ExternalMemoryImageCreateInfo::default().handle_types(MEMORY_HANDLE);
        let info = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(vk::Format::R8G8B8A8_UNORM)
            .extent(vk::Extent3D {
                width,
                height,
                depth: 1,
            })
            .mip_levels(levels)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(if mipmapped || kind.exportable() {
                vk::ImageUsageFlags::SAMPLED
                    | vk::ImageUsageFlags::STORAGE
                    | vk::ImageUsageFlags::COLOR_ATTACHMENT
                    | vk::ImageUsageFlags::TRANSFER_SRC
                    | vk::ImageUsageFlags::TRANSFER_DST
            } else {
                vk::ImageUsageFlags::SAMPLED
                    | vk::ImageUsageFlags::COLOR_ATTACHMENT
                    | vk::ImageUsageFlags::TRANSFER_SRC
                    | vk::ImageUsageFlags::TRANSFER_DST
            })
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .initial_layout(vk::ImageLayout::UNDEFINED);
        #[cfg(any(target_os = "linux", windows))]
        let info = if kind.exportable() {
            info.push_next(&mut external)
        } else {
            info
        };
        let image = unsafe { device.raw.create_image(&info, None) }
            .map_err(|e| format!("Create Vulkan presentation texture: {e:?}"))?;
        let requirements = unsafe { device.raw.get_image_memory_requirements(image) };
        let index = (0..device.memory.memory_type_count).find(|&index| {
            requirements.memory_type_bits & (1 << index) != 0
                && device.memory.memory_types[index as usize]
                    .property_flags
                    .contains(vk::MemoryPropertyFlags::DEVICE_LOCAL)
        });
        let Some(index) = index else {
            unsafe {
                device.raw.destroy_image(image, None);
            }
            return Err("Vulkan texture has no device-local memory type".into());
        };
        #[cfg(any(target_os = "linux", windows))]
        let mut export = vk::ExportMemoryAllocateInfo::default().handle_types(MEMORY_HANDLE);
        let mut dedicated = vk::MemoryDedicatedAllocateInfo::default().image(image);
        let info = vk::MemoryAllocateInfo::default()
            .allocation_size(requirements.size)
            .memory_type_index(index)
            .push_next(&mut dedicated);
        #[cfg(any(target_os = "linux", windows))]
        let info = if kind.exportable() {
            info.push_next(&mut export)
        } else {
            info
        };
        let memory = match unsafe { device.raw.allocate_memory(&info, None) } {
            Ok(memory) => memory,
            Err(e) => {
                unsafe {
                    device.raw.destroy_image(image, None);
                }
                return Err(format!("Allocate Vulkan presentation texture: {e:?}"));
            }
        };
        if let Err(e) = unsafe { device.raw.bind_image_memory(image, memory, 0) } {
            unsafe {
                device.raw.destroy_image(image, None);
                device.raw.free_memory(memory, None);
            }
            return Err(format!("Bind Vulkan presentation texture: {e:?}"));
        }
        Ok(Self(Arc::new(Storage {
            device,
            image,
            view: OnceLock::new(),
            memory,
            #[cfg(any(target_os = "linux", windows))]
            exports: Mutex::new(Vec::new()),
            allocation_size: requirements.size,
            width,
            height,
            levels,
            kind,
        })))
    }
    pub(crate) fn bytes(&self) -> u64 {
        self.0.allocation_size
    }
    pub(crate) fn cacheable(&self) -> bool {
        // Linux releases every presentation image to EXTERNAL ownership, even
        // frames dropped before GL import. Only fence-bearing Vulkan borrowers
        // currently return ownership through their Rust allocation leases.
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
    pub fn import_uuids(&self) -> ([u8; vk::UUID_SIZE], [u8; vk::UUID_SIZE]) {
        let mut identity = vk::PhysicalDeviceIDProperties::default();
        let mut properties = vk::PhysicalDeviceProperties2::default().push_next(&mut identity);
        unsafe {
            self.0
                .device
                .instance
                .get_physical_device_properties2(self.0.device.physical, &mut properties);
        }
        (identity.device_uuid, identity.driver_uuid)
    }
    pub(crate) fn image(&self) -> vk::Image {
        self.0.image
    }
    pub(crate) fn image_view(&self) -> Result<vk::ImageView, vk::Result> {
        *self.0.view.get_or_init(|| unsafe {
            self.0.device.raw.create_image_view(
                &vk::ImageViewCreateInfo::default()
                    .image(self.0.image)
                    .view_type(vk::ImageViewType::TYPE_2D)
                    .format(vk::Format::R8G8B8A8_UNORM)
                    .subresource_range(
                        vk::ImageSubresourceRange::default()
                            .aspect_mask(vk::ImageAspectFlags::COLOR)
                            .level_count(self.0.levels)
                            .layer_count(1),
                    ),
                None,
            )
        })
    }
    pub(crate) fn kind(&self) -> TextureKind {
        self.0.kind
    }
    pub(crate) fn mipmapped(&self) -> bool {
        self.0.kind.mipmapped()
    }
    #[cfg(any(target_os = "linux", windows))]
    pub fn export(&self) -> Result<(SharedHandle, u64, SharedHandle), String> {
        #[cfg(target_os = "linux")]
        let memory = {
            let extension = ash::khr::external_memory_fd::Device::new(
                &self.0.device.instance,
                &self.0.device.raw,
            );
            let fd = unsafe {
                extension.get_memory_fd(
                    &vk::MemoryGetFdInfoKHR::default()
                        .memory(self.0.memory)
                        .handle_type(MEMORY_HANDLE),
                )
            }
            .map_err(|error| format!("Export texture memory: {error:?}"))?;
            unsafe { SharedHandle::from_raw_fd(fd) }
        };
        #[cfg(windows)]
        let memory = {
            let extension = ash::khr::external_memory_win32::Device::new(
                &self.0.device.instance,
                &self.0.device.raw,
            );
            let handle = unsafe {
                extension.get_memory_win32_handle(
                    &vk::MemoryGetWin32HandleInfoKHR::default()
                        .memory(self.0.memory)
                        .handle_type(MEMORY_HANDLE),
                )
            }
            .map_err(|error| format!("Export texture memory: {error:?}"))?;
            unsafe { SharedHandle::from_raw_handle(handle as *mut _) }
        };
        // Each GL import consumes one binary semaphore signal. A fresh signal
        // permits multiple preview surfaces and recreated OpenGL contexts.
        let mut export = vk::ExportSemaphoreCreateInfo::default().handle_types(SEMAPHORE_HANDLE);
        let semaphore = unsafe {
            self.0.device.raw.create_semaphore(
                &vk::SemaphoreCreateInfo::default().push_next(&mut export),
                None,
            )
        }
        .map_err(|e| format!("Create Vulkan presentation semaphore: {e:?}"))?;
        let fence = match unsafe {
            self.0
                .device
                .raw
                .create_fence(&vk::FenceCreateInfo::default(), None)
        } {
            Ok(fence) => fence,
            Err(error) => {
                unsafe {
                    self.0.device.raw.destroy_semaphore(semaphore, None);
                }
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
        #[cfg(target_os = "linux")]
        let signal = {
            let extension = ash::khr::external_semaphore_fd::Device::new(
                &self.0.device.instance,
                &self.0.device.raw,
            );
            let fd = unsafe {
                extension.get_semaphore_fd(
                    &vk::SemaphoreGetFdInfoKHR::default()
                        .semaphore(semaphore)
                        .handle_type(SEMAPHORE_HANDLE),
                )
            }
            .map_err(|error| format!("Export presentation semaphore: {error:?}"))?;
            unsafe { SharedHandle::from_raw_fd(fd) }
        };
        #[cfg(windows)]
        let signal = {
            let extension = ash::khr::external_semaphore_win32::Device::new(
                &self.0.device.instance,
                &self.0.device.raw,
            );
            let handle = unsafe {
                extension.get_semaphore_win32_handle(
                    &vk::SemaphoreGetWin32HandleInfoKHR::default()
                        .semaphore(semaphore)
                        .handle_type(SEMAPHORE_HANDLE),
                )
            }
            .map_err(|error| format!("Export presentation semaphore: {error:?}"))?;
            unsafe { SharedHandle::from_raw_handle(handle as *mut _) }
        };
        Ok((memory, self.0.allocation_size, signal))
    }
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
                if self
                    .device
                    .raw
                    .wait_for_fences(&[fence], true, u64::MAX)
                    .is_err()
                {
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
