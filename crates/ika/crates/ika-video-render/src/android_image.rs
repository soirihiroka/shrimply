//! Android supplies the acquired image and native allocation. Sampling,
//! dispatch, synchronization and downstream effects use the shared GPU renderer.
use super::{Buffer, DispatchBindings, Renderer, Submission, device::Device};
use ash::vk;
use ndk::hardware_buffer::HardwareBuffer;
use shrimply_gpu_vulkan::{SyncFd, SyncSemaphore};
use shrimply_visual_frame::{VideoFrame, android::AndroidFramePool};
use std::{cell::Cell, os::fd::OwnedFd, rc::Rc, sync::Arc};

pub fn decoder_backend(
    maximum_images: u32,
) -> Result<shrimply_video_decoder::DecoderBackend, String> {
    let device = Device::get()?;
    Ok(shrimply_video_decoder::DecoderBackend::Android(Arc::new(
        move |parameters| {
            let native = unsafe { &*parameters.as_ptr() };
            let width = u32::try_from(native.width).map_err(|_| "Invalid decoder width")?;
            let height = u32::try_from(native.height).map_err(|_| "Invalid decoder height")?;
            let device = device.clone();
            AndroidFramePool::new(width, height, maximum_images, move |buffer| {
                device
                    .hardware_buffer_properties(buffer)
                    .map(|properties| properties.allocation_size)
            })
        },
    )))
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct SamplerKey {
    format: vk::Format,
    external: u64,
    model: vk::SamplerYcbcrModelConversion,
    range: vk::SamplerYcbcrRange,
    components: [vk::ComponentSwizzle; 4],
    chroma: [vk::ChromaLocation; 2],
    converted: bool,
}

pub(super) struct Sampler {
    device: Arc<Device>,
    conversion: vk::SamplerYcbcrConversion,
    sampler: vk::Sampler,
    layout: vk::DescriptorSetLayout,
    pipeline_layout: vk::PipelineLayout,
    descriptors_per_image: Cell<u32>,
}

impl Sampler {
    fn new(device: Arc<Device>, key: SamplerKey) -> Result<Self, String> {
        let mut result = Self {
            device,
            conversion: vk::SamplerYcbcrConversion::null(),
            sampler: vk::Sampler::null(),
            layout: vk::DescriptorSetLayout::null(),
            pipeline_layout: vk::PipelineLayout::null(),
            descriptors_per_image: Cell::new(1),
        };
        let raw = &result.device.raw;
        if key.converted {
            let mut external = vk::ExternalFormatANDROID::default().external_format(key.external);
            let mut info = vk::SamplerYcbcrConversionCreateInfo::default()
                .format(key.format)
                .ycbcr_model(key.model)
                .ycbcr_range(key.range)
                .components(vk::ComponentMapping {
                    r: key.components[0],
                    g: key.components[1],
                    b: key.components[2],
                    a: key.components[3],
                })
                .x_chroma_offset(key.chroma[0])
                .y_chroma_offset(key.chroma[1])
                .chroma_filter(vk::Filter::NEAREST);
            if key.format == vk::Format::UNDEFINED {
                info = info.push_next(&mut external);
            }
            result.conversion = unsafe { raw.create_sampler_ycbcr_conversion(&info, None) }
                .map_err(|error| format!("Create hardware color conversion: {error:?}"))?;
        }
        let mut conversion =
            vk::SamplerYcbcrConversionInfo::default().conversion(result.conversion);
        let mut info = vk::SamplerCreateInfo::default()
            .mag_filter(vk::Filter::NEAREST)
            .min_filter(vk::Filter::NEAREST)
            .mipmap_mode(vk::SamplerMipmapMode::NEAREST)
            .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_EDGE);
        if key.converted {
            info = info.push_next(&mut conversion);
        }
        result.sampler = unsafe { raw.create_sampler(&info, None) }
            .map_err(|error| format!("Create hardware image sampler: {error:?}"))?;
        let samplers = [result.sampler];
        let bindings = [vk::DescriptorSetLayoutBinding::default()
            .binding(0)
            .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::COMPUTE)
            .immutable_samplers(&samplers)];
        result.layout = unsafe {
            raw.create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings),
                None,
            )
        }
        .map_err(|error| format!("Create hardware sampler layout: {error:?}"))?;
        let layouts = [result.layout];
        let push = [vk::PushConstantRange::default()
            .stage_flags(vk::ShaderStageFlags::COMPUTE)
            .size(super::PUSH_CONSTANT_BYTES)];
        result.pipeline_layout = unsafe {
            raw.create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default()
                    .set_layouts(&layouts)
                    .push_constant_ranges(&push),
                None,
            )
        }
        .map_err(|error| format!("Create hardware image pipeline layout: {error:?}"))?;
        Ok(result)
    }
}

impl Drop for Sampler {
    fn drop(&mut self) {
        unsafe {
            self.device
                .raw
                .destroy_pipeline_layout(self.pipeline_layout, None);
            self.device
                .raw
                .destroy_descriptor_set_layout(self.layout, None);
            self.device.raw.destroy_sampler(self.sampler, None);
            self.device
                .raw
                .destroy_sampler_ycbcr_conversion(self.conversion, None);
        }
    }
}

pub(super) struct ImportedImage {
    // The lease returns the AImage only after Submission has waited for GPU readers.
    _allocation: Rc<HardwareImage>,
    _source: Option<Arc<dyn std::any::Any + Send + Sync>>,
}

pub(super) struct HardwareImage {
    device: Arc<Device>,
    image: vk::Image,
    memory: vk::DeviceMemory,
    view: vk::ImageView,
    descriptors: vk::DescriptorPool,
    sampler: Rc<Sampler>,
    set: vk::DescriptorSet,
    bytes: u64,
    transfer_dst: bool,
    // Imported VkDeviceMemory retains the native AHardwareBuffer allocation;
    // only each submission's source lease keeps an ImageReader slot acquired.
}

impl Drop for HardwareImage {
    fn drop(&mut self) {
        // Submission waits before dropping its retained images. Its release
        // barrier has already returned ownership to the foreign producer.
        unsafe {
            self.device
                .raw
                .destroy_descriptor_pool(self.descriptors, None);
            self.device.raw.destroy_image_view(self.view, None);
            self.device.raw.destroy_image(self.image, None);
            self.device.raw.free_memory(self.memory, None);
        }
    }
}

const UNSAMPLEABLE_IMAGE: &str = "Android hardware buffer cannot be sampled on this GPU";

enum ReleaseTo<'a> {
    WebGpu {
        semaphore: &'a SyncSemaphore,
        premultiplied: bool,
    },
    Egl(&'a SyncSemaphore),
}

impl Renderer {
    pub fn import_rgba_hardware(
        &mut self,
        buffer: &HardwareBuffer,
        ready: SyncFd,
        premultiplied: bool,
    ) -> Result<(Buffer, SyncFd, Submission), String> {
        self.retire_native_transfers()?;
        let done = unsafe { SyncSemaphore::new(&self.device.instance, &self.device.raw, true) }?;
        let description = buffer.describe();
        let size = (description.width, description.height);
        let (output, mut submission) = self
            .import_hardware_image(
                buffer,
                size,
                [0, 0, size.0 as i32, size.1 as i32],
                || Ok(ready.0),
                // The imported Vulkan allocation retains the buffer; no ImageReader slot is involved.
                None,
                Some(ReleaseTo::WebGpu {
                    semaphore: &done,
                    premultiplied,
                }),
            )?
            .ok_or(UNSAMPLEABLE_IMAGE)?;
        let fence = done.export()?;
        submission._native_semaphores.push(done);
        Ok((output, fence, submission))
    }

    pub fn copy_video_to_hardware(
        &mut self,
        source: &Arc<VideoFrame>,
        target: &HardwareBuffer,
        ready: Option<SyncFd>,
    ) -> Result<SyncFd, String> {
        let (buffer, import) = self.import_video(source)?;
        self.native_transfers.push_back(import);
        self.copy_buffer_to_hardware(&buffer, target, ready)
    }

    /// Copy a composited RGBA8 buffer into an AHardwareBuffer and release it to
    /// `QUEUE_FAMILY_EXTERNAL` in `SHADER_READ_ONLY_OPTIMAL` for WGPU sampling.
    pub fn copy_buffer_to_hardware(
        &mut self,
        source: &Buffer,
        target: &HardwareBuffer,
        ready: Option<SyncFd>,
    ) -> Result<SyncFd, String> {
        self.retire_native_transfers()?;
        let description = target.describe();
        let (width, height) = (description.width, description.height);
        if (width as usize)
            .checked_mul(height as usize)
            .and_then(|count| count.checked_mul(size_of::<u32>()))
            != Some(source.len())
        {
            return Err("Android hardware buffer dimensions do not match RGBA buffer".into());
        }
        let imported = self.hardware_image(target)?.ok_or(UNSAMPLEABLE_IMAGE)?;
        if !imported.transfer_dst {
            return Err("Android hardware buffer does not support TRANSFER_DST on this GPU".into());
        }
        let written = unsafe { SyncSemaphore::new(&self.device.instance, &self.device.raw, true) }?;
        let reused = ready.is_some();
        let read = unsafe {
            SyncSemaphore::from_fd(
                &self.device.instance,
                &self.device.raw,
                ready.and_then(|ready| ready.0),
            )
        }?;
        let command = self.command()?;
        let range = vk::ImageSubresourceRange::default()
            .aspect_mask(vk::ImageAspectFlags::COLOR)
            .level_count(1)
            .layer_count(1);
        let prepare = vk::ImageMemoryBarrier::default()
            .image(imported.image)
            .subresource_range(range)
            .new_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
            .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE);
        let prepare = if reused {
            prepare
                .old_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                .src_queue_family_index(vk::QUEUE_FAMILY_EXTERNAL)
                .dst_queue_family_index(self.device.family)
        } else {
            prepare
                .old_layout(vk::ImageLayout::UNDEFINED)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        };
        let release = [vk::ImageMemoryBarrier::default()
            .image(imported.image)
            .subresource_range(range)
            .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
            .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
            .src_queue_family_index(self.device.family)
            .dst_queue_family_index(vk::QUEUE_FAMILY_EXTERNAL)
            .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)];
        unsafe {
            let gpu = &self.device.raw;
            gpu.cmd_pipeline_barrier(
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
                &[prepare],
            );
            gpu.cmd_copy_buffer_to_image(
                command,
                source.raw(),
                imported.image,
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
            gpu.cmd_pipeline_barrier(
                command,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &release,
            );
        }
        let wait = read.as_ref().map(|semaphore| (semaphore.raw(), 0));
        let mut submission = self.submit_with_semaphores(
            command,
            vec![source.clone()],
            wait.as_slice(),
            &[(written.raw(), 0)],
        )?;
        submission._native_images.push(ImportedImage {
            _allocation: imported,
            _source: None,
        });
        let ready = written.export();
        submission._native_semaphores.push(written);
        submission._native_semaphores.extend(read);
        self.native_transfers.push_back(submission);
        ready
    }

    pub(super) fn import_video(
        &mut self,
        source: &Arc<VideoFrame>,
    ) -> Result<(Buffer, Submission), String> {
        let native = source
            .android()
            .ok_or("Video frame is not an acquired Android hardware image")?;
        let buffer = native.buffer();
        let size = (source.native().width(), source.native().height());
        let crop = native.crop_rect()?;
        if let Some(imported) = self.import_hardware_image(
            buffer,
            size,
            crop,
            || native.ready_fence(),
            Some(source.clone()),
            None,
        )? {
            return Ok(imported);
        }

        if self.android_egl.is_none() {
            let description = buffer.describe();
            tracing::info!(format = ?description.format, "Use EGL to sample a MediaCodec hardware format not supported by Vulkan");
            self.android_egl = Some(super::android_egl::Converter::new()?);
        }
        let done = unsafe { SyncSemaphore::new(&self.device.instance, &self.device.raw, true) }?;
        let (slot, rgba, ready) = self.android_egl.as_mut().expect("EGL converter").convert(
            buffer,
            size,
            crop,
            native.ready_fence()?,
        )?;
        let imported = self
            .import_hardware_image(
                &rgba,
                size,
                [0, 0, size.0 as i32, size.1 as i32],
                || Ok(Some(ready)),
                Some(source.clone()),
                Some(ReleaseTo::Egl(&done)),
            )
            .and_then(|image| image.ok_or_else(|| UNSAMPLEABLE_IMAGE.into()));
        let (output, mut submission) = match imported {
            Ok(result) => result,
            Err(error) => {
                // Vulkan never took ownership, so keep the source until EGL finishes.
                self.android_egl.as_ref().expect("EGL converter").finish();
                return Err(format!("Import EGL conversion output into Vulkan: {error}"));
            }
        };
        let returned = done.export()?;
        submission._native_semaphores.push(done);
        self.android_egl
            .as_mut()
            .expect("EGL converter")
            .returned(slot, returned.0);
        shrimply_profiling::increment("Video decode / EGL GPU format conversions");
        Ok((output, submission))
    }

    pub fn import_android_image(
        &mut self,
        native: &Arc<shrimply_visual_frame::android::AndroidImage>,
        size: (u32, u32),
    ) -> Result<(Buffer, Submission), String> {
        let buffer = native.buffer();
        let crop = native.crop_rect().unwrap_or_else(|_| {
            let description = buffer.describe();
            [0, 0, description.width as i32, description.height as i32]
        });
        self.import_hardware_image(
            buffer,
            size,
            crop,
            || native.ready_fence(),
            Some(native.clone()),
            None,
        )?
        .ok_or_else(|| UNSAMPLEABLE_IMAGE.into())
    }

    fn import_hardware_image(
        &mut self,
        buffer: &HardwareBuffer,
        size: (u32, u32),
        crop: [i32; 4],
        ready: impl FnOnce() -> Result<Option<OwnedFd>, String>,
        source: Option<Arc<dyn std::any::Any + Send + Sync>>,
        release_to: Option<ReleaseTo<'_>>,
    ) -> Result<Option<(Buffer, Submission)>, String> {
        let Some(imported) = self.hardware_image(buffer)? else {
            return Ok(None);
        };
        let description = buffer.describe();
        let range = vk::ImageSubresourceRange::default()
            .aspect_mask(vk::ImageAspectFlags::COLOR)
            .level_count(1)
            .layer_count(1);
        let (producer, producer_layout) = if matches!(release_to, Some(ReleaseTo::WebGpu { .. })) {
            (
                vk::QUEUE_FAMILY_EXTERNAL,
                vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
            )
        } else {
            (vk::QUEUE_FAMILY_FOREIGN_EXT, vk::ImageLayout::GENERAL)
        };
        let acquire = [vk::ImageMemoryBarrier::default()
            .image(imported.image)
            .subresource_range(range)
            .old_layout(producer_layout)
            .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
            .src_queue_family_index(producer)
            .dst_queue_family_index(self.device.family)
            .dst_access_mask(vk::AccessFlags::SHADER_READ)];
        let release = [vk::ImageMemoryBarrier::default()
            .image(imported.image)
            .subresource_range(range)
            .old_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
            .new_layout(producer_layout)
            .src_queue_family_index(self.device.family)
            .dst_queue_family_index(producer)
            .src_access_mask(vk::AccessFlags::SHADER_READ)];
        if crop[0] < 0
            || crop[1] < 0
            || crop[2] <= crop[0]
            || crop[3] <= crop[1]
            || crop[2] as u32 > description.width
            || crop[3] as u32 > description.height
        {
            return Err("Hardware image crop lies outside its hardware buffer".into());
        }
        let length = (size.0 as usize)
            .checked_mul(size.1 as usize)
            .and_then(|count| count.checked_mul(4))
            .ok_or("Hardware image size overflow")?;
        let output = self.allocate(length)?;
        let crop = [
            crop[0] as f32,
            crop[1] as f32,
            (crop[2] - crop[0]) as f32,
            (crop[3] - crop[1]) as f32,
        ];
        let dimensions = [description.width as f32, description.height as f32];
        let premultiplied = matches!(
            release_to,
            Some(ReleaseTo::WebGpu {
                premultiplied: true,
                ..
            })
        );
        let mut arguments = self.arguments("sample_image_to_rgba")?;
        arguments
            .set("output", &output.address().to_ne_bytes())?
            .set("width", &size.0.to_ne_bytes())?
            .set("height", &size.1.to_ne_bytes())?
            .set("crop", &crop.map(f32::to_ne_bytes).concat())?
            .set("source_size", &dimensions.map(f32::to_ne_bytes).concat())?
            .set("premultiplied", &u32::from(premultiplied).to_ne_bytes())?;
        let ready =
            unsafe { SyncSemaphore::from_fd(&self.device.instance, &self.device.raw, ready()?) }?;
        let wait = ready.as_ref().map(|semaphore| (semaphore.raw(), 0));
        let signal = release_to.map(|release| match release {
            ReleaseTo::WebGpu { semaphore, .. } | ReleaseTo::Egl(semaphore) => (semaphore.raw(), 0),
        });
        let mut submission = unsafe {
            self.dispatch_bound(
                arguments,
                vec![output.clone()],
                [size.0 as usize, size.1 as usize, 1],
                DispatchBindings {
                    layout: imported.sampler.pipeline_layout,
                    sets: &[imported.set],
                    acquire: &acquire,
                    release: &release,
                    waits: wait.as_slice(),
                    signals: signal.as_slice(),
                },
            )
        }?;
        submission._native_images.push(ImportedImage {
            _allocation: imported,
            _source: source,
        });
        submission._native_semaphores.extend(ready);
        Ok(Some((output, submission)))
    }

    fn hardware_image(
        &mut self,
        buffer: &HardwareBuffer,
    ) -> Result<Option<Rc<HardwareImage>>, String> {
        let id = buffer
            .id()
            .map_err(|error| format!("Identify decoder allocation: {error}"))?;
        if let Some(index) = self.native_images.iter().position(|(key, _)| *key == id) {
            let entry = self
                .native_images
                .remove(index)
                .expect("cached hardware allocation");
            let image = entry.1.clone();
            self.native_images.push_back(entry);
            shrimply_profiling::increment("Vulkan rendering / Hardware allocations reused");
            return Ok(Some(image));
        }
        let _measurement =
            shrimply_profiling::measure("Vulkan rendering / Import hardware allocation");
        let description = buffer.describe();
        let properties = self.device.hardware_buffer_properties(buffer)?;
        let format = properties.format;
        if !format
            .format_features
            .contains(vk::FormatFeatureFlags::SAMPLED_IMAGE)
        {
            return Ok(None);
        }
        let converted = format.format == vk::Format::UNDEFINED
            || format.format_features.intersects(
                vk::FormatFeatureFlags::MIDPOINT_CHROMA_SAMPLES
                    | vk::FormatFeatureFlags::COSITED_CHROMA_SAMPLES,
            );
        if format.format == vk::Format::UNDEFINED && format.external_format == 0 {
            return Ok(None);
        }
        let components = format.sampler_ycbcr_conversion_components;
        let key = SamplerKey {
            format: format.format,
            external: if format.format == vk::Format::UNDEFINED {
                format.external_format
            } else {
                0
            },
            model: format.suggested_ycbcr_model,
            range: format.suggested_ycbcr_range,
            components: [components.r, components.g, components.b, components.a],
            chroma: [
                format.suggested_x_chroma_offset,
                format.suggested_y_chroma_offset,
            ],
            converted,
        };
        if !self.native_samplers.contains_key(&key) {
            self.native_samplers
                .insert(key, Rc::new(Sampler::new(self.device.clone(), key)?));
        }
        let sampler = self
            .native_samplers
            .get(&key)
            .expect("initialized hardware sampler")
            .clone();
        let transfer_dst = key.format == vk::Format::R8G8B8A8_UNORM
            && format
                .format_features
                .contains(vk::FormatFeatureFlags::TRANSFER_DST);
        let mut imported = HardwareImage {
            device: self.device.clone(),
            image: vk::Image::null(),
            memory: vk::DeviceMemory::null(),
            view: vk::ImageView::null(),
            descriptors: vk::DescriptorPool::null(),
            sampler,
            set: vk::DescriptorSet::null(),
            bytes: properties.allocation_size,
            transfer_dst,
        };
        let raw = &self.device.raw;
        let mut external = vk::ExternalMemoryImageCreateInfo::default()
            .handle_types(vk::ExternalMemoryHandleTypeFlags::ANDROID_HARDWARE_BUFFER_ANDROID);
        let mut external_format =
            vk::ExternalFormatANDROID::default().external_format(key.external);
        let mut usage = vk::ImageUsageFlags::SAMPLED;
        if transfer_dst {
            usage |= vk::ImageUsageFlags::TRANSFER_DST;
        }
        if key.format != vk::Format::UNDEFINED
            && description
                .usage
                .contains(ndk::hardware_buffer::HardwareBufferUsage::GPU_COLOR_OUTPUT)
            && format
                .format_features
                .contains(vk::FormatFeatureFlags::COLOR_ATTACHMENT)
        {
            usage |= vk::ImageUsageFlags::COLOR_ATTACHMENT;
        }
        let mut info = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(key.format)
            .extent(vk::Extent3D {
                width: description.width,
                height: description.height,
                depth: 1,
            })
            .mip_levels(1)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(usage)
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .push_next(&mut external);
        if key.format == vk::Format::UNDEFINED {
            info = info.push_next(&mut external_format);
        }
        imported.image = unsafe { raw.create_image(&info, None) }
            .map_err(|error| format!("Import decoder image: {error:?}"))?;
        let memory_type = (0..self.device.memory.memory_type_count)
            .filter(|index| properties.memory_type_bits & (1 << index) != 0)
            .max_by_key(|index| {
                self.device.memory.memory_types[*index as usize]
                    .property_flags
                    .contains(vk::MemoryPropertyFlags::DEVICE_LOCAL)
            })
            .ok_or("Decoder image has no compatible Vulkan memory type")?;
        let mut hardware =
            vk::ImportAndroidHardwareBufferInfoANDROID::default().buffer(buffer.as_ptr().cast());
        let mut dedicated = vk::MemoryDedicatedAllocateInfo::default().image(imported.image);
        let info = vk::MemoryAllocateInfo::default()
            .allocation_size(properties.allocation_size)
            .memory_type_index(memory_type)
            .push_next(&mut hardware)
            .push_next(&mut dedicated);
        imported.memory = unsafe { raw.allocate_memory(&info, None) }
            .map_err(|error| format!("Bind decoder hardware allocation: {error:?}"))?;
        unsafe { raw.bind_image_memory(imported.image, imported.memory, 0) }
            .map_err(|error| format!("Bind decoder image memory: {error:?}"))?;
        let range = vk::ImageSubresourceRange::default()
            .aspect_mask(vk::ImageAspectFlags::COLOR)
            .level_count(1)
            .layer_count(1);
        let mut conversion =
            vk::SamplerYcbcrConversionInfo::default().conversion(imported.sampler.conversion);
        let mut info = vk::ImageViewCreateInfo::default()
            .image(imported.image)
            .view_type(vk::ImageViewType::TYPE_2D)
            .format(key.format)
            .subresource_range(range);
        if key.converted {
            info = info.push_next(&mut conversion);
        }
        imported.view = unsafe { raw.create_image_view(&info, None) }
            .map_err(|error| format!("Create decoder image view: {error:?}"))?;
        // Opaque YCbCr formats can consume several sampler descriptors. Vulkan
        // 1.2 reports an undersized pool through OUT_OF_POOL_MEMORY; grow only
        // until this layout fits, then retain that size for subsequent images.
        let limit = self.device.limits.max_per_stage_descriptor_samplers;
        let mut count = imported.sampler.descriptors_per_image.get();
        let layouts = [imported.sampler.layout];
        let sets = loop {
            let sizes = [vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                .descriptor_count(count)];
            let pool = unsafe {
                raw.create_descriptor_pool(
                    &vk::DescriptorPoolCreateInfo::default()
                        .max_sets(1)
                        .pool_sizes(&sizes),
                    None,
                )
            }
            .map_err(|error| format!("Allocate decoder image descriptors: {error:?}"))?;
            let result = unsafe {
                raw.allocate_descriptor_sets(
                    &vk::DescriptorSetAllocateInfo::default()
                        .descriptor_pool(pool)
                        .set_layouts(&layouts),
                )
            };
            match result {
                Ok(sets) => {
                    imported.descriptors = pool;
                    imported.sampler.descriptors_per_image.set(count);
                    break sets;
                }
                Err(error) => {
                    unsafe {
                        raw.destroy_descriptor_pool(pool, None);
                    }
                    if error == vk::Result::ERROR_OUT_OF_POOL_MEMORY && count < limit {
                        count = count.saturating_mul(2).min(limit);
                    } else {
                        return Err(format!("Bind decoder image descriptor: {error:?}"));
                    }
                }
            }
        };
        imported.set = sets[0];
        let images = [vk::DescriptorImageInfo::default()
            .image_view(imported.view)
            .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
        unsafe {
            raw.update_descriptor_sets(
                &[vk::WriteDescriptorSet::default()
                    .dst_set(sets[0])
                    .dst_binding(0)
                    .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                    .image_info(&images)],
                &[],
            )
        };
        shrimply_profiling::increment("Vulkan rendering / Hardware allocations imported");
        let imported = Rc::new(imported);
        let mut retained = self
            .native_images
            .iter()
            .map(|(_, image)| image.bytes)
            .sum::<u64>();
        while !self.native_images.is_empty()
            && (self.native_images.len() >= super::MAX_CACHED_BUFFERS
                || retained.saturating_add(imported.bytes) > super::MAX_CACHED_BUFFER_BYTES as u64)
        {
            retained -= self
                .native_images
                .pop_front()
                .expect("nonempty hardware cache")
                .1
                .bytes;
        }
        if imported.bytes <= super::MAX_CACHED_BUFFER_BYTES as u64 {
            self.native_images.push_back((id, imported.clone()));
        }
        Ok(Some(imported))
    }
}
