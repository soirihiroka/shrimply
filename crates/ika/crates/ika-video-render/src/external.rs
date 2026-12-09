use super::texture::{MEMORY_HANDLE, SEMAPHORE_HANDLE};
#[cfg(feature = "preview")]
use super::texture::{Texture, TextureKind};
use crate::{Buffer, Renderer, Submission, device::Device};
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
        let (from, to) = if acquire {
            (vk::QUEUE_FAMILY_EXTERNAL, self.device.family)
        } else {
            (self.device.family, vk::QUEUE_FAMILY_EXTERNAL)
        };
        let barrier = vk::ImageMemoryBarrier::default()
            .image(self.image)
            .subresource_range(color_range())
            .old_layout(vk::ImageLayout::GENERAL)
            .new_layout(vk::ImageLayout::GENERAL)
            .src_queue_family_index(from)
            .dst_queue_family_index(to);
        if acquire {
            barrier.dst_access_mask(access)
        } else {
            barrier.src_access_mask(access)
        }
    }

    pub fn new(exported: ExportedFrame) -> Result<Self, String> {
        let device = Device::get()?;
        let mut external = vk::ExternalMemoryImageCreateInfo::default().handle_types(MEMORY_HANDLE);
        let image = unsafe {
            device.raw.create_image(
                &vk::ImageCreateInfo::default()
                    .image_type(vk::ImageType::TYPE_2D)
                    .format(vk::Format::R8G8B8A8_UNORM)
                    .extent(vk::Extent3D {
                        width: exported.width,
                        height: exported.height,
                        depth: 1,
                    })
                    .mip_levels(1)
                    .array_layers(1)
                    .samples(vk::SampleCountFlags::TYPE_1)
                    .tiling(vk::ImageTiling::OPTIMAL)
                    .usage(
                        vk::ImageUsageFlags::COLOR_ATTACHMENT
                            | vk::ImageUsageFlags::STORAGE
                            | vk::ImageUsageFlags::TRANSFER_SRC
                            | vk::ImageUsageFlags::TRANSFER_DST
                            | vk::ImageUsageFlags::SAMPLED,
                    )
                    .sharing_mode(vk::SharingMode::EXCLUSIVE)
                    .push_next(&mut external),
                None,
            )
        }
        .map_err(|error| format!("Create shared Vulkan image: {error:?}"))?;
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
        .map_err(|error| format!("Import shared Vulkan memory: {error:?}"))?;
        #[cfg(target_os = "linux")]
        let _ = exported.fd.into_raw_fd(); // Vulkan owns the FD after a successful import.
        unsafe {
            imported
                .device
                .raw
                .bind_image_memory(image, imported.memory, 0)
        }
        .map_err(|error| format!("Bind shared Vulkan image: {error:?}"))?;
        let mut timeline =
            vk::SemaphoreTypeCreateInfo::default().semaphore_type(vk::SemaphoreType::TIMELINE);
        imported.semaphore = unsafe {
            imported.device.raw.create_semaphore(
                &vk::SemaphoreCreateInfo::default().push_next(&mut timeline),
                None,
            )
        }
        .map_err(|error| format!("Create shared Vulkan semaphore: {error:?}"))?;
        #[cfg(target_os = "linux")]
        {
            let extension = ash::khr::external_semaphore_fd::Device::new(
                &imported.device.instance,
                &imported.device.raw,
            );
            unsafe {
                extension.import_semaphore_fd(
                    &vk::ImportSemaphoreFdInfoKHR::default()
                        .semaphore(imported.semaphore)
                        .handle_type(SEMAPHORE_HANDLE)
                        .fd(exported.semaphore_fd.as_raw_fd()),
                )
            }
            .map_err(|error| format!("Import shared Vulkan semaphore: {error:?}"))?;
            let _ = exported.semaphore_fd.into_raw_fd();
        }
        #[cfg(windows)]
        unsafe {
            let extension = ash::khr::external_semaphore_win32::Device::new(
                &imported.device.instance,
                &imported.device.raw,
            );
            extension.import_semaphore_win32_handle(
                &vk::ImportSemaphoreWin32HandleInfoKHR::default()
                    .semaphore(imported.semaphore)
                    .handle_type(SEMAPHORE_HANDLE)
                    .handle(exported.semaphore_handle.as_raw_handle() as isize),
            )
        }
        .map_err(|error| format!("Import shared Vulkan semaphore: {error:?}"))?;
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
    #[cfg(feature = "preview")]
    pub(crate) fn copy_external_to_display(
        &self,
        source: &ExternalImage,
        ready: u64,
        done: u64,
    ) -> Result<(Texture, Submission), String> {
        let display = Texture::new(
            self.device.clone(),
            source.width,
            source.height,
            TextureKind::Shared,
        )?;
        let command = self.command()?;
        let target = vk::ImageMemoryBarrier::default()
            .image(display.image())
            .subresource_range(color_range());
        let pixel = vk::ImageSubresourceLayers::default()
            .aspect_mask(vk::ImageAspectFlags::COLOR)
            .layer_count(1);
        unsafe {
            let gpu = &self.device.raw;
            gpu.cmd_pipeline_barrier(
                command,
                vk::PipelineStageFlags::TOP_OF_PIPE,
                vk::PipelineStageFlags::TRANSFER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &[
                    source.ownership(true, vk::AccessFlags::TRANSFER_READ),
                    target
                        .old_layout(vk::ImageLayout::UNDEFINED)
                        .new_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
                        .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                        .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                        .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE),
                ],
            );
            gpu.cmd_copy_image(
                command,
                source.image,
                vk::ImageLayout::GENERAL,
                display.image(),
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                &[vk::ImageCopy::default()
                    .src_subresource(pixel)
                    .dst_subresource(pixel)
                    .extent(vk::Extent3D {
                        width: source.width,
                        height: source.height,
                        depth: 1,
                    })],
            );
            gpu.cmd_pipeline_barrier(
                command,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &[
                    source.ownership(false, vk::AccessFlags::TRANSFER_READ),
                    target
                        .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
                        .new_layout(vk::ImageLayout::GENERAL)
                        .src_queue_family_index(self.device.family)
                        .dst_queue_family_index(vk::QUEUE_FAMILY_EXTERNAL)
                        .src_access_mask(vk::AccessFlags::TRANSFER_WRITE),
                ],
            );
        }
        let mut submission = self.submit_with_semaphores(
            command,
            Vec::new(),
            &[(source.semaphore, ready)],
            &[(source.semaphore, done)],
        )?;
        submission._textures.push(display.clone());
        Ok((display, submission))
    }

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
    ) -> Result<Buffer, String> {
        self.retire_native_transfers()?;
        let (output, mut transfer) = self.read_external(source, ready, Some(done))?;
        transfer._external_image = Some(source.clone());
        self.native_transfers.push_back(transfer);
        Ok(output)
    }

    fn read_external(
        &self,
        source: &ExternalImage,
        ready: u64,
        done: Option<u64>,
    ) -> Result<(Buffer, Submission), String> {
        let length = (source.width as usize)
            .checked_mul(source.height as usize)
            .and_then(|count| count.checked_mul(4))
            .ok_or("External frame size overflow")?;
        let output = self.allocate(length)?;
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
        let required = image.width as u64 * image.height as u64 * 4;
        if (input.len() as u64) < required {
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
        let source_buffer = [vk::MemoryBarrier::default()
            .src_access_mask(vk::AccessFlags::MEMORY_WRITE)
            .dst_access_mask(vk::AccessFlags::TRANSFER_READ)];
        unsafe {
            self.device.raw.cmd_pipeline_barrier(
                command,
                vk::PipelineStageFlags::ALL_COMMANDS,
                vk::PipelineStageFlags::TRANSFER,
                vk::DependencyFlags::empty(),
                if write { &source_buffer } else { &[] },
                &[],
                &[source.ownership(true, access)],
            );
            let regions = &[vk::BufferImageCopy::default()
                .image_subresource(
                    vk::ImageSubresourceLayers::default()
                        .aspect_mask(vk::ImageAspectFlags::COLOR)
                        .layer_count(1),
                )
                .image_extent(vk::Extent3D {
                    width: source.width,
                    height: source.height,
                    depth: 1,
                })];
            if write {
                self.device.raw.cmd_copy_buffer_to_image(
                    command,
                    buffer.raw(),
                    source.image,
                    vk::ImageLayout::GENERAL,
                    regions,
                );
            } else {
                self.device.raw.cmd_copy_image_to_buffer(
                    command,
                    source.image,
                    vk::ImageLayout::GENERAL,
                    buffer.raw(),
                    regions,
                );
            }
            self.device.raw.cmd_pipeline_barrier(
                command,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::ALL_COMMANDS,
                vk::DependencyFlags::empty(),
                &[vk::MemoryBarrier::default()
                    .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                    .dst_access_mask(vk::AccessFlags::MEMORY_READ)],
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

fn color_range() -> vk::ImageSubresourceRange {
    vk::ImageSubresourceRange::default()
        .aspect_mask(vk::ImageAspectFlags::COLOR)
        .level_count(1)
        .layer_count(1)
}
