use crate::device::Device;
use ash::vk;
use std::sync::Arc;
#[cfg(target_os = "linux")]
use std::sync::OnceLock;

#[derive(Clone)]
pub struct Buffer(Arc<Storage>);

struct Storage {
    #[cfg(target_os = "linux")]
    oidn: OnceLock<Result<shrimply_denoise_oidn::SharedBuffer, String>>,
    device: Arc<Device>,
    buffer: vk::Buffer,
    memory: vk::DeviceMemory,
    size: u64,
    capacity: u64,
    address: u64,
    mapped: Option<*mut u8>,
    exportable: bool,
    #[cfg(target_os = "linux")]
    allocation_size: usize,
}

unsafe impl Send for Storage {}
unsafe impl Sync for Storage {}

impl Buffer {
    pub(crate) fn new(
        device: Arc<Device>,
        size: usize,
        upload: bool,
        exportable: bool,
    ) -> Result<Self, String> {
        if size == 0 {
            return Err("Vulkan buffers must not be empty".into());
        }
        let mut external = vk::ExternalMemoryBufferCreateInfo::default()
            .handle_types(vk::ExternalMemoryHandleTypeFlags::OPAQUE_FD);
        // Word-backed sub-byte shader access may touch the last partial word.
        let storage_size = if device.word_storage {
            size.next_multiple_of(size_of::<u32>())
        } else {
            size
        };
        let mut info = vk::BufferCreateInfo::default()
            .size(storage_size as u64)
            .usage(
                vk::BufferUsageFlags::SHADER_DEVICE_ADDRESS
                    | vk::BufferUsageFlags::STORAGE_BUFFER
                    | vk::BufferUsageFlags::TRANSFER_SRC
                    | vk::BufferUsageFlags::TRANSFER_DST,
            )
            .sharing_mode(vk::SharingMode::EXCLUSIVE);
        if exportable {
            info = info.push_next(&mut external);
        }
        let buffer = unsafe { device.raw.create_buffer(&info, None) }
            .map_err(|e| format!("create Vulkan buffer: {e:?}"))?;
        let requirements = unsafe { device.raw.get_buffer_memory_requirements(buffer) };
        let flags = if upload {
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT
        } else {
            vk::MemoryPropertyFlags::DEVICE_LOCAL
        };
        let index = (0..device.memory.memory_type_count)
            .filter(|&index| requirements.memory_type_bits & (1 << index) != 0)
            .filter(|&index| {
                device.memory.memory_types[index as usize]
                    .property_flags
                    .contains(flags)
            })
            .max_by_key(|&index| {
                device.memory.memory_types[index as usize]
                    .property_flags
                    .contains(vk::MemoryPropertyFlags::DEVICE_LOCAL)
            });
        let Some(index) = index else {
            unsafe {
                device.raw.destroy_buffer(buffer, None);
            }
            return Err(format!("Vulkan buffer has no memory type for {flags:?}"));
        };
        let mut address =
            vk::MemoryAllocateFlagsInfo::default().flags(vk::MemoryAllocateFlags::DEVICE_ADDRESS);
        let mut export = vk::ExportMemoryAllocateInfo::default()
            .handle_types(vk::ExternalMemoryHandleTypeFlags::OPAQUE_FD);
        let mut info = vk::MemoryAllocateInfo::default()
            .allocation_size(requirements.size)
            .memory_type_index(index)
            .push_next(&mut address);
        if exportable {
            info = info.push_next(&mut export);
        }
        let memory = match unsafe { device.raw.allocate_memory(&info, None) } {
            Ok(memory) => memory,
            Err(e) => {
                unsafe {
                    device.raw.destroy_buffer(buffer, None);
                }
                return Err(format!("allocate Vulkan memory: {e:?}"));
            }
        };
        if let Err(e) = unsafe { device.raw.bind_buffer_memory(buffer, memory, 0) } {
            unsafe {
                device.raw.destroy_buffer(buffer, None);
                device.raw.free_memory(memory, None);
            }
            return Err(format!("bind Vulkan memory: {e:?}"));
        }
        let address = device.buffer_address(buffer);
        if address == 0 {
            unsafe {
                device.raw.destroy_buffer(buffer, None);
                device.raw.free_memory(memory, None);
            }
            return Err("Vulkan buffer device addresses are unavailable".into());
        }
        let host_visible = device.memory.memory_types[index as usize]
            .property_flags
            .contains(
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
            );
        let mapped = if upload && host_visible {
            match unsafe {
                device
                    .raw
                    .map_memory(memory, 0, vk::WHOLE_SIZE, vk::MemoryMapFlags::empty())
            } {
                Ok(pointer) => Some(pointer.cast::<u8>()),
                Err(e) => {
                    unsafe {
                        device.raw.destroy_buffer(buffer, None);
                        device.raw.free_memory(memory, None);
                    }
                    return Err(format!("map Vulkan host buffer: {e:?}"));
                }
            }
        } else {
            None
        };
        Ok(Self(Arc::new(Storage {
            #[cfg(target_os = "linux")]
            oidn: OnceLock::new(),
            device,
            buffer,
            memory,
            size: size as u64,
            capacity: storage_size as u64,
            address,
            mapped,
            exportable,
            #[cfg(target_os = "linux")]
            allocation_size: requirements.size as usize,
        })))
    }

    pub(crate) fn exportable(&self) -> bool {
        self.0.exportable
    }

    #[cfg(target_os = "linux")]
    pub(crate) fn oidn(
        &self,
        device: &Arc<shrimply_denoise_oidn::Device>,
    ) -> Result<&shrimply_denoise_oidn::SharedBuffer, String> {
        self.0
            .oidn
            .get_or_init(|| {
                use std::os::fd::{FromRawFd, OwnedFd};
                if !self.0.exportable {
                    return Err("Vulkan buffer was not allocated for external GPU access".into());
                }
                let loader = ash::khr::external_memory_fd::Device::new(
                    &self.0.device.instance,
                    &self.0.device.raw,
                );
                let fd = unsafe {
                    loader.get_memory_fd(
                        &vk::MemoryGetFdInfoKHR::default()
                            .memory(self.0.memory)
                            .handle_type(vk::ExternalMemoryHandleTypeFlags::OPAQUE_FD),
                    )
                }
                .map_err(|error| error.to_string())?;
                device.import_fd(unsafe { OwnedFd::from_raw_fd(fd) }, self.0.allocation_size)
            })
            .as_ref()
            .map_err(Clone::clone)
    }

    pub fn address(&self) -> u64 {
        self.0.address
    }
    pub(crate) fn unused(&self) -> bool {
        // Submissions retain their resources until their GPU fence completes.
        // The pool's sole reference therefore proves there are no pending users.
        Arc::strong_count(&self.0) == 1
    }
    pub fn len(&self) -> usize {
        self.0.size as usize
    }
    pub(crate) fn capacity(&self) -> usize {
        self.0.capacity as usize
    }
    pub(crate) fn resize_unused(&mut self, length: usize) -> bool {
        let required = if self.0.device.word_storage {
            length.next_multiple_of(size_of::<u32>())
        } else {
            length
        };
        if required as u64 > self.0.capacity {
            return false;
        }
        let Some(storage) = Arc::get_mut(&mut self.0) else {
            return false;
        };
        storage.size = length as u64;
        true
    }
    pub fn is_empty(&self) -> bool {
        self.0.size == 0
    }
    pub(crate) fn raw(&self) -> vk::Buffer {
        self.0.buffer
    }
    pub(crate) fn write(&self, bytes: &[u8]) -> Result<(), String> {
        let Some(destination) = self.0.mapped else {
            return Err("Invalid Vulkan upload buffer".into());
        };
        if bytes.len() != self.len() {
            return Err("Invalid Vulkan upload buffer".into());
        }
        unsafe {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), destination, bytes.len());
        }
        Ok(())
    }

    /// Explicit capture only. Presentation imports GPU memory into OpenGL instead.
    pub fn copy_bytes(&self) -> Result<Vec<u8>, String> {
        let Some(pointer) = self.0.mapped else {
            return Err("Vulkan capture requires a readback buffer".into());
        };
        Ok(unsafe { std::slice::from_raw_parts(pointer, self.len()).to_vec() })
    }

    /// Read back a device-local buffer with a single fence wait and no `vkQueueWaitIdle`.
    pub fn readback(&self) -> Result<Vec<u8>, String> {
        if self.0.mapped.is_some() {
            return self.copy_bytes();
        }
        let device = &self.0.device;
        let output = Buffer::new(device.clone(), self.len(), true, false)?;
        let pool = unsafe {
            device.raw.create_command_pool(
                &vk::CommandPoolCreateInfo::default()
                    .queue_family_index(device.family)
                    .flags(vk::CommandPoolCreateFlags::TRANSIENT),
                None,
            )
        }
        .map_err(|e| format!("create Vulkan readback pool: {e:?}"))?;
        let result = (|| {
            let command = unsafe {
                device.raw.allocate_command_buffers(
                    &vk::CommandBufferAllocateInfo::default()
                        .command_pool(pool)
                        .level(vk::CommandBufferLevel::PRIMARY)
                        .command_buffer_count(1),
                )
            }
            .map_err(|e| format!("allocate Vulkan readback command: {e:?}"))?[0];
            unsafe {
                device.raw.begin_command_buffer(
                    command,
                    &vk::CommandBufferBeginInfo::default()
                        .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
                )
            }
            .map_err(|e| format!("begin Vulkan readback command: {e:?}"))?;
            unsafe {
                device.raw.cmd_pipeline_barrier(
                    command,
                    vk::PipelineStageFlags::COMPUTE_SHADER | vk::PipelineStageFlags::TRANSFER,
                    vk::PipelineStageFlags::TRANSFER,
                    vk::DependencyFlags::empty(),
                    &[vk::MemoryBarrier::default()
                        .src_access_mask(
                            vk::AccessFlags::SHADER_WRITE | vk::AccessFlags::TRANSFER_WRITE,
                        )
                        .dst_access_mask(vk::AccessFlags::TRANSFER_READ)],
                    &[],
                    &[],
                );
                device.raw.cmd_copy_buffer(
                    command,
                    self.raw(),
                    output.raw(),
                    &[vk::BufferCopy::default().size(self.0.size)],
                );
                device.raw.cmd_pipeline_barrier(
                    command,
                    vk::PipelineStageFlags::TRANSFER,
                    vk::PipelineStageFlags::HOST,
                    vk::DependencyFlags::empty(),
                    &[vk::MemoryBarrier::default()
                        .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                        .dst_access_mask(vk::AccessFlags::HOST_READ)],
                    &[],
                    &[],
                );
                device.raw.end_command_buffer(command)
            }
            .map_err(|e| format!("finish Vulkan readback command: {e:?}"))?;
            let fence = unsafe {
                device
                    .raw
                    .create_fence(&vk::FenceCreateInfo::default(), None)
            }
            .map_err(|e| format!("create Vulkan readback fence: {e:?}"))?;
            let submit = device.submit(&[command], fence, &[]);
            let wait = if submit.is_ok() {
                unsafe { device.raw.wait_for_fences(&[fence], true, u64::MAX) }
                    .map_err(|e| format!("wait for Vulkan readback: {e:?}"))
            } else {
                Ok(())
            };
            unsafe {
                device.raw.destroy_fence(fence, None);
            }
            submit?;
            wait?;
            output.copy_bytes()
        })();
        unsafe {
            device.raw.destroy_command_pool(pool, None);
        }
        result
    }
}

impl Drop for Storage {
    fn drop(&mut self) {
        #[cfg(target_os = "linux")]
        drop(self.oidn.take());
        unsafe {
            if self.mapped.is_some() {
                self.device.raw.unmap_memory(self.memory);
            }
            self.device.raw.destroy_buffer(self.buffer, None);
            self.device.raw.free_memory(self.memory, None);
        }
    }
}
