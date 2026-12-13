use ika::gpu::wgpu;
use objc2::{rc::Retained, runtime::ProtocolObject};
use objc2_metal::{
    MTLCreateSystemDefaultDevice, MTLDevice, MTLPixelFormat, MTLResource, MTLTexture,
    MTLTextureType, MTLTextureUsage,
};

/// Import a completed, immutable Metal playback texture into an Ika device.
///
/// # Safety
/// All producer writes must have finished and the texture may never be written again.
pub unsafe fn import_rgba_texture(
    device: &wgpu::Device,
    texture: &Retained<ProtocolObject<dyn MTLTexture>>,
) -> Result<wgpu::TextureView, String> {
    // The guard is released before creating any assets on the WGPU device.
    let registry_id = unsafe { device.as_hal::<wgpu::hal::metal::Api>() }
        .ok_or("Ika presentation device is not Metal")?
        .raw_device()
        .registryID();
    if texture.device().registryID() != registry_id {
        return Err("preview texture belongs to a different Metal device".into());
    }
    if texture.pixelFormat() != MTLPixelFormat::RGBA8Unorm
        || texture.textureType() != MTLTextureType::Type2D
        || texture.sampleCount() != 1
        || !texture.usage().contains(MTLTextureUsage::ShaderRead)
    {
        return Err("preview texture must be single-sampled shader-readable RGBA8".into());
    }
    let width = u32::try_from(texture.width()).map_err(|error| error.to_string())?;
    let height = u32::try_from(texture.height()).map_err(|error| error.to_string())?;
    let mip_level_count =
        u32::try_from(texture.mipmapLevelCount()).map_err(|error| error.to_string())?;
    let limits = device.limits();
    if width == 0
        || height == 0
        || width.max(height) > limits.max_texture_dimension_2d
        || !(1..=width.max(height).ilog2() + 1).contains(&mip_level_count)
    {
        return Err("preview texture dimensions or mip count exceed WebGPU limits".into());
    }
    let description = wgpu::TextureDescriptor {
        label: Some("Metal playback frame"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING,
        texture_binding_view_dimension: None,
        view_formats: &[],
    };
    // Metal commands have finished writing every mip. The HAL owns a
    // retained reference and needs no initial clear or backing allocation.
    let texture = unsafe {
        let native = wgpu::hal::metal::Device::texture_from_raw(
            texture.clone(),
            description.format,
            MTLTextureType::Type2D,
            1,
            mip_level_count,
            description.size.into(),
            None,
        );
        device.create_texture_from_hal::<wgpu::hal::metal::Api>(
            native,
            &description,
            wgpu::TextureUses::RESOURCE,
            true,
        )
    };
    Ok(texture.create_view(&Default::default()))
}

pub fn presentation_adapter(
    instance: &wgpu::Instance,
    surface: &wgpu::Surface<'_>,
) -> Result<wgpu::Adapter, String> {
    let native = MTLCreateSystemDefaultDevice().ok_or("Metal device unavailable")?;
    let registry_id = native.registryID();
    pollster::block_on(instance.enumerate_adapters(wgpu::Backends::METAL))
        .into_iter()
        .find(|adapter| {
            adapter.is_surface_supported(surface)
                // Only inspect the borrowed native device identity.
                && unsafe { adapter.as_hal::<wgpu::hal::metal::Api>() }
                    .is_some_and(|adapter| adapter.raw_device().registryID() == registry_id)
        })
        .ok_or_else(|| "WebGPU cannot present from the compositor’s Metal device".into())
}
