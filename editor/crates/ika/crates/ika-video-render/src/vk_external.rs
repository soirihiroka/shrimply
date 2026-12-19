//! Shared Vulkan external-memory texture wrapping and foreign-queue ownership
//! barrier helpers for Android AHardwareBuffer, Linux VAAPI DMA-BUF, and Windows D3D11.
use crate::device::Device;
use ash::vk;
use std::sync::Arc;
use wgpu::hal::api::Vulkan;

pub(crate) struct ExternalTextureDesc<'a> {
    pub(crate) extent: wgpu::Extent3d,
    pub(crate) format: wgpu::TextureFormat,
    pub(crate) label: &'a str,
    pub(crate) ycbcr_conversion: Option<vk::SamplerYcbcrConversion>,
}

pub(crate) fn wrap_external_texture(
    device: &Arc<Device>,
    hal: &wgpu::hal::vulkan::Device,
    image: vk::Image,
    memory: vk::DeviceMemory,
    desc: ExternalTextureDesc<'_>,
) -> wgpu::Texture {
    let ExternalTextureDesc {
        extent,
        format,
        label,
        ycbcr_conversion,
    } = desc;
    let wgpu_desc = wgpu::TextureDescriptor {
        label: Some(label),
        size: extent,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
        texture_binding_view_dimension: None,
    };
    let hal_desc = wgpu::hal::TextureDescriptor {
        label: wgpu_desc.label,
        size: extent,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUses::RESOURCE,
        memory_flags: wgpu::hal::MemoryFlags::empty(),
        view_formats: Vec::new(),
        texture_binding_view_dimension: None,
    };
    let drop_device = device.clone();
    let drop_cb: wgpu::hal::DropCallback = Box::new(move || {
        if let Some(hal) = unsafe { drop_device.device.as_hal::<Vulkan>() } {
            let raw = hal.raw_device();
            unsafe {
                raw.destroy_image(image, None);
                raw.free_memory(memory, None);
            }
        }
    });
    let hal_tex = unsafe {
        if let Some(conversion) = ycbcr_conversion {
            hal.texture_from_raw_external_ycbcr(
                image,
                &hal_desc,
                conversion,
                Some(drop_cb),
                wgpu::hal::vulkan::TextureMemory::External,
            )
        } else {
            hal.texture_from_raw(
                image,
                &hal_desc,
                Some(drop_cb),
                wgpu::hal::vulkan::TextureMemory::External,
            )
        }
    };
    unsafe {
        device.device.create_texture_from_hal::<Vulkan>(
            hal_tex,
            &wgpu_desc,
            wgpu::TextureUses::RESOURCE,
            true,
        )
    }
}

pub(crate) fn encode_external_barriers(
    device: &Device,
    images: &[vk::Image],
    acquire: bool,
    acquire_old_layout: vk::ImageLayout,
    label: &str,
) -> Result<wgpu::CommandBuffer, String> {
    let mut encoder = device
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some(label) });
    let hal = unsafe { device.device.as_hal::<Vulkan>() }
        .ok_or_else(|| "Renderer is not using Vulkan".to_string())?;
    let family = hal.queue_family_index();
    let producer = if hal
        .enabled_device_extensions()
        .contains(&ash::ext::queue_family_foreign::NAME)
    {
        vk::QUEUE_FAMILY_FOREIGN_EXT
    } else {
        vk::QUEUE_FAMILY_EXTERNAL
    };
    let (
        old_layout,
        new_layout,
        src_family,
        dst_family,
        src_stage,
        dst_stage,
        src_access,
        dst_access,
    ) = if acquire {
        (
            acquire_old_layout,
            vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
            producer,
            family,
            vk::PipelineStageFlags::TOP_OF_PIPE,
            vk::PipelineStageFlags::COMPUTE_SHADER,
            vk::AccessFlags::empty(),
            vk::AccessFlags::SHADER_READ,
        )
    } else {
        (
            vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
            vk::ImageLayout::GENERAL,
            family,
            producer,
            vk::PipelineStageFlags::COMPUTE_SHADER,
            vk::PipelineStageFlags::BOTTOM_OF_PIPE,
            vk::AccessFlags::SHADER_READ,
            vk::AccessFlags::empty(),
        )
    };
    let barriers: Vec<vk::ImageMemoryBarrier<'_>> = images
        .iter()
        .map(|&image| {
            vk::ImageMemoryBarrier::default()
                .old_layout(old_layout)
                .new_layout(new_layout)
                .src_queue_family_index(src_family)
                .dst_queue_family_index(dst_family)
                .image(image)
                .subresource_range(
                    vk::ImageSubresourceRange::default()
                        .aspect_mask(vk::ImageAspectFlags::COLOR)
                        .level_count(1)
                        .layer_count(1),
                )
                .src_access_mask(src_access)
                .dst_access_mask(dst_access)
        })
        .collect();
    unsafe {
        encoder.as_hal_mut::<Vulkan, _, _>(|cmd| {
            let cmd = cmd
                .ok_or("Missing Vulkan command buffer for external image barrier")?
                .raw_handle();
            hal.raw_device().cmd_pipeline_barrier(
                cmd,
                src_stage,
                dst_stage,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &barriers,
            );
            Ok::<_, String>(())
        })
    }?;
    Ok(encoder.finish())
}
