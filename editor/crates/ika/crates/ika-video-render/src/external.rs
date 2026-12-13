use super::texture::{MEMORY_HANDLE, SEMAPHORE_HANDLE};
use crate::{
    Buffer, Renderer, Submission,
    device::{
        Device, buffer_image_copy, checked_rgba_bytes, color_range, image_2d_info, image_barrier,
        mem_barrier,
    },
};
use ash::vk;
use shrimply_gpu_vulkan::ExportedFrame;
#[cfg(target_os = "linux")]
use std::os::fd::{AsRawFd, IntoRawFd};
#[cfg(windows)]
use std::os::windows::io::AsRawHandle;
use std::{rc::Rc, sync::Arc};

/// A persistent import of a WGPU render target on the same physical GPU.
pub struct ExternalImage {
    device: Arc<Device>,
    image: vk::Image,
    memory: vk::DeviceMemory,
    semaphore: vk::Semaphore,
    width: u32,
    height: u32,
}

impl ExternalImage {
    fn ownership(&self, acquire: bool, access: vk::AccessFlags) -> vk::ImageMemoryBarrier<'static> {
        let (from, to, src_a, dst_a) = if acquire {
            (vk::QUEUE_FAMILY_EXTERNAL, self.device.family, vk::AccessFlags::empty(), access)
        } else {
            (self.device.family, vk::QUEUE_FAMILY_EXTERNAL, access, vk::AccessFlags::empty())
        };
        image_barrier(
            self.image,
            vk::ImageLayout::GENERAL,
            vk::ImageLayout::GENERAL,
            src_a,
            dst_a,
            from,
            to,
            color_range(1),
        )
    }

    pub fn new(exported: ExportedFrame) -> Result<Self, String> {
        let device = Device::get()?;
        let mut external = vk::ExternalMemoryImageCreateInfo::default().handle_types(MEMORY_HANDLE);
        let usage = vk::ImageUsageFlags::COLOR_ATTACHMENT
            | vk::ImageUsageFlags::STORAGE
            | vk::ImageUsageFlags::TRANSFER_SRC
            | vk::ImageUsageFlags::TRANSFER_DST
            | vk::ImageUsageFlags::SAMPLED;
        let info = image_2d_info(exported.width, exported.height, vk::Format::R8G8B8A8_UNORM, 1, usage)
            .push_next(&mut external);
        let image = unsafe { device.raw.create_image(&info, None) }
            .map_err(|e| format!("Create shared Vulkan image: {e:?}"))?;
        let mut imported = Self {
            device,
            image,
            memory: vk::DeviceMemory::null(),
            semaphore: vk::Semaphore::null(),
            width: exported.width,
            height: exported.height,
        };
        let requirements = unsafe { imported.device.raw.get_image_memory_requirements(image) };
        if exported.memory_type_index >= imported.device.memory.memory_type_count
            || requirements.memory_type_bits & (1 << exported.memory_type_index) == 0
            || requirements.size > exported.allocation_size
        {
            return Err(
                "Shared Vulkan image allocation is incompatible with the compositor".into(),
            );
        }
        #[cfg(target_os = "linux")]
        let mut handle = vk::ImportMemoryFdInfoKHR::default()
            .handle_type(MEMORY_HANDLE)
            .fd(exported.fd.as_raw_fd());
        #[cfg(windows)]
        let mut handle = vk::ImportMemoryWin32HandleInfoKHR::default()
            .handle_type(MEMORY_HANDLE)
            .handle(exported.handle.as_raw_handle() as isize);
        let mut dedicated = vk::MemoryDedicatedAllocateInfo::default().image(image);
        imported.memory = unsafe {
            imported.device.raw.allocate_memory(
                &vk::MemoryAllocateInfo::default()
                    .allocation_size(exported.allocation_size)
                    .memory_type_index(exported.memory_type_index)
                    .push_next(&mut handle)
                    .push_next(&mut dedicated),
                None,
            )
        }
        .map_err(|e| format!("Import shared Vulkan memory: {e:?}"))?;
        #[cfg(target_os = "linux")]
        let _ = exported.fd.into_raw_fd();
        unsafe { imported.device.raw.bind_image_memory(image, imported.memory, 0) }
            .map_err(|e| format!("Bind shared Vulkan image: {e:?}"))?;
        let mut timeline =
            vk::SemaphoreTypeCreateInfo::default().semaphore_type(vk::SemaphoreType::TIMELINE);
        imported.semaphore = unsafe {
            imported
                .device
                .raw
                .create_semaphore(&vk::SemaphoreCreateInfo::default().push_next(&mut timeline), None)
        }
        .map_err(|e| format!("Create shared Vulkan semaphore: {e:?}"))?;
        #[cfg(target_os = "linux")]
        {
            let ext = ash::khr::external_semaphore_fd::Device::new(
                &imported.device.instance,
                &imported.device.raw,
            );
            unsafe {
                ext.import_semaphore_fd(
                    &vk::ImportSemaphoreFdInfoKHR::default()
                        .semaphore(imported.semaphore)
                        .handle_type(SEMAPHORE_HANDLE)
                        .fd(exported.semaphore_fd.as_raw_fd()),
                )
            }
            .map_err(|e| format!("Import shared Vulkan semaphore: {e:?}"))?;
            let _ = exported.semaphore_fd.into_raw_fd();
        }
        #[cfg(windows)]
        unsafe {
            let ext = ash::khr::external_semaphore_win32::Device::new(
                &imported.device.instance,
                &imported.device.raw,
            );
            ext.import_semaphore_win32_handle(
                &vk::ImportSemaphoreWin32HandleInfoKHR::default()
                    .semaphore(imported.semaphore)
                    .handle_type(SEMAPHORE_HANDLE)
                    .handle(exported.semaphore_handle.as_raw_handle() as isize),
            )
        }
        .map_err(|e| format!("Import shared Vulkan semaphore: {e:?}"))?;
        Ok(imported)
    }
}

impl Drop for ExternalImage {
    fn drop(&mut self) {
        unsafe {
            self.device.raw.destroy_semaphore(self.semaphore, None);
            self.device.raw.destroy_image(self.image, None);
            self.device.raw.free_memory(self.memory, None);
        }
    }
}

impl Renderer {
    /// Copies GPU storage only. Completing the transfer lets WGPU reuse its target.
    pub fn copy_external(&self, source: &ExternalImage, value: u64) -> Result<Buffer, String> {
        let (output, transfer) = self.read_external(source, value, None)?;
        transfer.wait()?;
        Ok(output)
    }

    pub fn copy_external_async(
        &mut self,
        source: &Rc<ExternalImage>,
        ready: u64,
        done: u64,
    ) -> Result<(Buffer, Submission), String> {
        self.retire_native_transfers()?;
        let (output, mut transfer) = self.read_external(source, ready, Some(done))?;
        transfer._external_image = Some(source.clone());
        Ok((output, transfer))
    }

    fn read_external(
        &self,
        source: &ExternalImage,
        ready: u64,
        done: Option<u64>,
    ) -> Result<(Buffer, Submission), String> {
        let output = self.allocate(checked_rgba_bytes(source.width, source.height, "External frame")?)?;
        let transfer = self.transfer_external(source, &output, ready, done, false)?;
        Ok((output, transfer))
    }

    pub fn copy_video_to_external(
        &mut self,
        source: &Arc<shrimply_visual_frame::VideoFrame>,
        target: &Rc<ExternalImage>,
        ready: u64,
        done: u64,
    ) -> Result<(), String> {
        self.retire_native_transfers()?;
        let (buffer, import) = self.import_video(source)?;
        let mut transfer = self.copy_to_external_async(target, &buffer, ready, done)?;
        transfer._prior.push(import);
        transfer._external_image = Some(target.clone());
        transfer._video_source = Some(source.clone());
        self.native_transfers.push_back(transfer);
        Ok(())
    }

    pub(crate) fn copy_to_external_async(
        &self,
        image: &ExternalImage,
        input: &Buffer,
        ready: u64,
        done: u64,
    ) -> Result<Submission, String> {
        if (input.len() as u64) < image.width as u64 * image.height as u64 * 4 {
            return Err("external Vulkan image input is smaller than its dimensions".into());
        }
        self.transfer_external(image, input, ready, Some(done), true)
    }

    fn transfer_external(
        &self,
        source: &ExternalImage,
        buffer: &Buffer,
        ready: u64,
        done: Option<u64>,
        write: bool,
    ) -> Result<Submission, String> {
        let command = self.command()?;
        let access = if write {
            vk::AccessFlags::TRANSFER_WRITE
        } else {
            vk::AccessFlags::TRANSFER_READ
        };
        let source_buffer = mem_barrier(vk::AccessFlags::MEMORY_WRITE, vk::AccessFlags::TRANSFER_READ);
        let regions = [buffer_image_copy(source.width, source.height, vk::ImageAspectFlags::COLOR, 0)];
        unsafe {
            self.device.cmd_barrier(
                command,
                vk::PipelineStageFlags::ALL_COMMANDS,
                vk::PipelineStageFlags::TRANSFER,
                if write { &source_buffer } else { &[] },
                &[],
                &[source.ownership(true, access)],
            );
            if write {
                self.device.raw.cmd_copy_buffer_to_image(command, buffer.raw(), source.image, vk::ImageLayout::GENERAL, &regions);
            } else {
                self.device.raw.cmd_copy_image_to_buffer(command, source.image, vk::ImageLayout::GENERAL, buffer.raw(), &regions);
            }
            self.device.cmd_barrier(
                command,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::ALL_COMMANDS,
                &mem_barrier(vk::AccessFlags::TRANSFER_WRITE, vk::AccessFlags::MEMORY_READ),
                &[],
                &[source.ownership(false, access)],
            );
        }
        let signal = done.map(|value| (source.semaphore, value));
        self.submit_with_semaphores(
            command,
            vec![buffer.clone()],
            &[(source.semaphore, ready)],
            signal.as_slice(),
        )
    }
}
