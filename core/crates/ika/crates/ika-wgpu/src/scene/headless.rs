//! Shared headless scene renderer for native frame and shader readback.

use super::{DrawCommand, GpuRenderer, RgbaReadback, Shader};
use std::sync::{Mutex, MutexGuard, OnceLock};

static SHARED_DEVICE: OnceLock<(wgpu::Device, wgpu::Queue)> = OnceLock::new();

/// Register a shared WebGPU device so headless readbacks and shader bakes reuse it
/// instead of opening an extra logical GPU device.
pub fn set_shared_device(device: wgpu::Device, queue: wgpu::Queue) {
    let _ = SHARED_DEVICE.set((device, queue));
}

fn headless_renderer() -> Result<MutexGuard<'static, GpuRenderer>, String> {
    static GPU: OnceLock<Result<Mutex<GpuRenderer>, String>> = OnceLock::new();
    Ok(GPU
        .get_or_init(|| create_renderer().map(Mutex::new))
        .as_ref()
        .map_err(Clone::clone)?
        .lock()
        .expect("Ika GPU renderer lock"))
}

/// Render an offscreen frame and wait for its private staging buffer.
pub fn copy_headless_frame(
    size: [u32; 2],
    commands: &[impl DrawCommand],
    clear: wgpu::Color,
) -> Result<RgbaReadback, String> {
    copy_with_background(size, commands, clear, None)
}

pub(crate) fn copy_with_background(
    size: [u32; 2],
    commands: &[impl DrawCommand],
    clear: wgpu::Color,
    background: Option<&[u8]>,
) -> Result<RgbaReadback, String> {
    let mut renderer = headless_renderer()?;
    let (readback, submission) =
        renderer.copy_frame_with_background(size, commands, clear, background)?;
    let device = renderer.device().clone();
    drop(renderer);
    readback.wait(&device, submission)?;
    Ok(readback)
}

pub fn bake_shader(shader: Shader<'_>) -> Result<Vec<u8>, String> {
    pollster::block_on(headless_renderer()?.shader_rgba(shader))
}

fn create_renderer() -> Result<GpuRenderer, String> {
    let (device, queue) = if let Some((device, queue)) = SHARED_DEVICE.get() {
        (device.clone(), queue.clone())
    } else {
        let descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        // Android system drivers such as PanVK on Mali-G52 report a zero Vulkan
        // conformance version even though they can render Ika's offscreen scenes.
        #[cfg(target_os = "android")]
        let descriptor = wgpu::InstanceDescriptor {
            flags: descriptor.flags | wgpu::InstanceFlags::ALLOW_UNDERLYING_NONCOMPLIANT_ADAPTER,
            ..descriptor
        };
        let instance = wgpu::Instance::new(descriptor);
        let adapter = pollster::block_on(instance.request_adapter(&Default::default()))
            .map_err(|error| format!("request Ika WebGPU adapter: {error}"))?;
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("Ika headless device"),
            #[cfg(target_os = "android")]
            required_limits: wgpu::Limits::default().or_worse_values_from(&adapter.limits()),
            ..Default::default()
        }))
        .map_err(|error| format!("create Ika WebGPU device: {error}"))?
    };
    let errors = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let renderer = GpuRenderer::new(device, queue, wgpu::TextureFormat::Rgba8Unorm);
    if let Some(error) = pollster::block_on(errors.pop()) {
        return Err(format!("create Ika WebGPU pipeline: {error}"));
    }
    Ok(renderer)
}
