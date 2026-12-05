use objc2::{rc::Retained, runtime::ProtocolObject};
use objc2_metal::{MTLCommandQueue, MTLDevice};

pub fn for_device(
    native: &Retained<ProtocolObject<dyn MTLDevice>>,
) -> Result<(wgpu::Device, wgpu::Queue), String> {
    let queue = native
        .newCommandQueue()
        .ok_or("create shared Metal queue")?;
    for_queue(native, &queue)
}

pub fn for_queue(
    native: &Retained<ProtocolObject<dyn MTLDevice>>,
    queue: &Retained<ProtocolObject<dyn MTLCommandQueue>>,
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
    // Timestamps returned by Metal are expressed in nanoseconds.
    const TIMESTAMP_PERIOD_NS: f32 = 1.0;
    let hal = unsafe {
        wgpu::hal::OpenDevice::<wgpu::hal::api::Metal> {
            device: wgpu::hal::metal::Device::device_from_raw(
                native.clone(),
                descriptor.required_features,
                &descriptor.required_limits,
            ),
            queue: wgpu::hal::metal::Queue::queue_from_raw(queue.clone(), TIMESTAMP_PERIOD_NS),
        }
    };
    unsafe { adapter.create_device_from_hal::<wgpu::hal::api::Metal>(hal, &descriptor) }
        .map_err(|error| format!("create WebGPU device from Metal: {error}"))
}

pub fn buffer(
    device: &wgpu::Device,
    buffer: &super::Buffer,
    size: u64,
    usage: wgpu::BufferUsages,
) -> Result<wgpu::Buffer, String> {
    use objc2_metal::MTLBuffer;
    if size == 0 || size > buffer.metal().length() as u64 || size > device.limits().max_buffer_size
    {
        return Err("Metal buffer does not cover the requested WebGPU range".into());
    }
    // Command buffer ordering on the native queue protects GPU producers and consumers.
    Ok(unsafe {
        device.create_buffer_from_hal::<wgpu::hal::api::Metal>(
            wgpu::hal::metal::Device::buffer_from_raw(buffer.metal().clone()),
            &wgpu::BufferDescriptor {
                label: Some("Shared Metal buffer"),
                size,
                usage,
                mapped_at_creation: false,
            },
        )
    })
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
    let buffer = self::buffer(device, buffer, size, wgpu::BufferUsages::COPY_DST)?;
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
