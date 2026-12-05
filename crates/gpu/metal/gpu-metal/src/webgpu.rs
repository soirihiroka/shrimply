use objc2::{rc::Retained, runtime::ProtocolObject};
use objc2_metal::MTLDevice;

pub fn for_device(
    native: &Retained<ProtocolObject<dyn MTLDevice>>,
) -> Result<(wgpu::Device, wgpu::Queue), String> {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::METAL;
    let instance = wgpu::Instance::new(descriptor);
    let adapter = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::METAL))
        .into_iter()
        .find(|adapter| {
            unsafe { adapter.as_hal::<wgpu::hal::api::Metal>() }
                .is_some_and(|adapter| adapter.raw_device().registryID() == native.registryID())
        })
        .ok_or("WebGPU adapter for the requested Metal device is missing")?;
    let descriptor = wgpu::DeviceDescriptor {
        label: Some("Shrimply shared Metal device"),
        ..Default::default()
    };
    let queue = native
        .newCommandQueue()
        .ok_or("create shared Metal queue")?;
    // Timestamps returned by Metal are expressed in nanoseconds.
    const TIMESTAMP_PERIOD_NS: f32 = 1.0;
    let hal = unsafe {
        wgpu::hal::OpenDevice::<wgpu::hal::api::Metal> {
            device: wgpu::hal::metal::Device::device_from_raw(
                native.clone(),
                descriptor.required_features,
                &descriptor.required_limits,
            ),
            queue: wgpu::hal::metal::Queue::queue_from_raw(queue, TIMESTAMP_PERIOD_NS),
        }
    };
    unsafe { adapter.create_device_from_hal::<wgpu::hal::api::Metal>(hal, &descriptor) }
        .map_err(|error| format!("create WebGPU device from Metal: {error}"))
}

/// Texel copy row pitch for the existing Metal RGBA layer layout.
pub fn rgba_row_bytes(width: u32) -> Result<u32, String> {
    width
        .checked_mul(size_of::<u32>() as u32)
        .and_then(|width| width.checked_next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT))
        .ok_or_else(|| "Metal RGBA row alignment overflow".into())
}

pub fn copy_rgba_to_buffer(
    device: &wgpu::Device,
    encoder: &mut wgpu::CommandEncoder,
    texture: &wgpu::Texture,
    buffer: &super::Buffer,
) -> Result<(), String> {
    let row_bytes = rgba_row_bytes(texture.width())?;
    let size = u64::from(row_bytes) * u64::from(texture.height());
    use objc2_metal::MTLBuffer;
    if size > buffer.metal().length() as u64 {
        return Err("Metal buffer is smaller than the RGBA transfer".into());
    }
    // Both APIs retain the same allocation. No CPU bytes are mapped.
    let buffer = unsafe {
        device.create_buffer_from_hal::<wgpu::hal::api::Metal>(
            wgpu::hal::metal::Device::buffer_from_raw(buffer.metal().clone()),
            &wgpu::BufferDescriptor {
                label: Some("Metal interop output"),
                size,
                usage: wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            },
        )
    };
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row_bytes),
                rows_per_image: Some(texture.height()),
            },
        },
        texture.size(),
    );
    Ok(())
}
