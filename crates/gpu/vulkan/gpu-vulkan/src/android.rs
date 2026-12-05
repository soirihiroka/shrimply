use ash_wgpu::{android::external_memory_android_hardware_buffer, vk};
use ndk::{
    hardware_buffer::{HardwareBuffer, HardwareBufferDesc, HardwareBufferRef, HardwareBufferUsage},
    hardware_buffer_format::HardwareBufferFormat,
};

pub struct HardwareOutput {
    pub buffer: HardwareBufferRef,
    pub texture: wgpu::Texture,
    external: bool,
}

impl HardwareOutput {
    pub fn new(device: &wgpu::Device, [width, height]: [u32; 2]) -> Result<Self, String> {
        let buffer = HardwareBuffer::allocate(HardwareBufferDesc {
            width,
            height,
            layers: 1,
            format: HardwareBufferFormat::R8G8B8A8_UNORM,
            usage: HardwareBufferUsage::GPU_COLOR_OUTPUT | HardwareBufferUsage::GPU_SAMPLED_IMAGE,
            stride: 0,
        })
        .map_err(|error| format!("allocate Android GPU render target: {error}"))?;
        let hal = unsafe { device.as_hal::<wgpu::hal::api::Vulkan>() }
            .ok_or("Android render target requires Vulkan")?;
        let raw = hal.raw_device();
        let external = external_memory_android_hardware_buffer::Device::new(
            hal.shared_instance().raw_instance(),
            raw,
        );
        let mut properties = vk::AndroidHardwareBufferPropertiesANDROID::default();
        unsafe {
            external.get_android_hardware_buffer_properties(buffer.as_ptr().cast(), &mut properties)
        }
        .map_err(|error| format!("query Android render target: {error:?}"))?;
        let memory_type = (properties.memory_type_bits != 0)
            .then(|| properties.memory_type_bits.trailing_zeros())
            .ok_or("Android render target has no Vulkan memory type")?;
        let mut info = vk::ExternalMemoryImageCreateInfo::default()
            .handle_types(vk::ExternalMemoryHandleTypeFlags::ANDROID_HARDWARE_BUFFER_ANDROID);
        let image = unsafe {
            raw.create_image(
                &vk::ImageCreateInfo::default()
                    .image_type(vk::ImageType::TYPE_2D)
                    .format(vk::Format::R8G8B8A8_UNORM)
                    .extent(vk::Extent3D {
                        width,
                        height,
                        depth: 1,
                    })
                    .mip_levels(1)
                    .array_layers(1)
                    .samples(vk::SampleCountFlags::TYPE_1)
                    .tiling(vk::ImageTiling::OPTIMAL)
                    .usage(vk::ImageUsageFlags::COLOR_ATTACHMENT)
                    .sharing_mode(vk::SharingMode::EXCLUSIVE)
                    .push_next(&mut info),
                None,
            )
        }
        .map_err(|error| format!("create Android Vulkan render target: {error:?}"))?;
        let mut import =
            vk::ImportAndroidHardwareBufferInfoANDROID::default().buffer(buffer.as_ptr().cast());
        let mut dedicated = vk::MemoryDedicatedAllocateInfo::default().image(image);
        let memory = match unsafe {
            raw.allocate_memory(
                &vk::MemoryAllocateInfo::default()
                    .allocation_size(properties.allocation_size)
                    .memory_type_index(memory_type)
                    .push_next(&mut import)
                    .push_next(&mut dedicated),
                None,
            )
        } {
            Ok(memory) => memory,
            Err(error) => {
                unsafe { raw.destroy_image(image, None) };
                return Err(format!("import Android GPU render target: {error:?}"));
            }
        };
        if let Err(error) = unsafe { raw.bind_image_memory(image, memory, 0) } {
            unsafe {
                raw.destroy_image(image, None);
                raw.free_memory(memory, None);
            }
            return Err(format!("bind Android GPU render target: {error:?}"));
        }
        let descriptor = wgpu::TextureDescriptor {
            label: Some("Android GPU render target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: super::COLOR_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            texture_binding_view_dimension: None,
            view_formats: &[],
        };
        let native = unsafe {
            hal.texture_from_raw(
                image,
                &wgpu::hal::TextureDescriptor {
                    label: descriptor.label,
                    size: descriptor.size,
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: descriptor.dimension,
                    format: descriptor.format,
                    usage: wgpu::TextureUses::COLOR_TARGET,
                    memory_flags: wgpu::hal::MemoryFlags::empty(),
                    texture_binding_view_dimension: None,
                    view_formats: Vec::new(),
                },
                None,
                wgpu::hal::vulkan::TextureMemory::Dedicated(memory),
            )
        };
        drop(hal);
        let texture = unsafe {
            device.create_texture_from_hal::<wgpu::hal::api::Vulkan>(
                native,
                &descriptor,
                wgpu::TextureUses::UNINITIALIZED,
                false,
            )
        };
        Ok(Self {
            buffer,
            texture,
            external: false,
        })
    }

    pub fn transfer(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        acquire: bool,
    ) -> Result<(), String> {
        if self.external != acquire {
            return Ok(());
        }
        let hal = unsafe { device.as_hal::<wgpu::hal::api::Vulkan>() }
            .ok_or("Android render target device is unavailable")?;
        let image = unsafe { self.texture.as_hal::<wgpu::hal::api::Vulkan>() }
            .ok_or("Android render target is unavailable")?;
        let family = hal.queue_family_index();
        let foreign = vk::QUEUE_FAMILY_FOREIGN_EXT;
        let render = vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL;
        let shared = vk::ImageLayout::GENERAL;
        let write = vk::AccessFlags::COLOR_ATTACHMENT_WRITE;
        let none = vk::AccessFlags::empty();
        let (src, dst, old, new, read, write) = if acquire {
            (foreign, family, shared, render, none, write)
        } else {
            (family, foreign, render, shared, write, none)
        };
        let barrier = [vk::ImageMemoryBarrier::default()
            .src_queue_family_index(src)
            .dst_queue_family_index(dst)
            .old_layout(old)
            .new_layout(new)
            .src_access_mask(read)
            .dst_access_mask(write)
            .image(unsafe { image.raw_handle() })
            .subresource_range(
                vk::ImageSubresourceRange::default()
                    .aspect_mask(vk::ImageAspectFlags::COLOR)
                    .level_count(1)
                    .layer_count(1),
            )];
        let mut encoder = device.create_command_encoder(&Default::default());
        unsafe {
            encoder.as_hal_mut::<wgpu::hal::api::Vulkan, _, _>(|encoder| {
                let encoder =
                    encoder.ok_or("Android render target command encoder is unavailable")?;
                hal.raw_device().cmd_pipeline_barrier(
                    encoder.raw_handle(),
                    vk::PipelineStageFlags::ALL_COMMANDS,
                    vk::PipelineStageFlags::ALL_COMMANDS,
                    vk::DependencyFlags::empty(),
                    &[],
                    &[],
                    &barrier,
                );
                Ok::<_, String>(())
            })?;
        }
        drop(image);
        drop(hal);
        let index = queue
            .submit([encoder.finish()])
            .ok_or("submit Android external image transfer")?;
        self.external = !acquire;
        if !acquire {
            device
                .poll(wgpu::PollType::Wait {
                    submission_index: Some(index),
                    timeout: None,
                })
                .map_err(|error| format!("wait for Android GPU render target: {error}"))?;
        }
        Ok(())
    }
}
