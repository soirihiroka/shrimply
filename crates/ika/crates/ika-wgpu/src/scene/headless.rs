//! Shared headless scene renderer for native frame and shader readback.

use super::GpuRenderer;
use std::sync::{Mutex, MutexGuard, OnceLock};

pub fn headless_renderer() -> Result<MutexGuard<'static, GpuRenderer>, String> {
    static GPU: OnceLock<Result<Mutex<GpuRenderer>, String>> = OnceLock::new();
    Ok(GPU
        .get_or_init(|| create_renderer().map(Mutex::new))
        .as_ref()
        .map_err(Clone::clone)?
        .lock()
        .expect("Ika GPU renderer lock"))
}

fn create_renderer() -> Result<GpuRenderer, String> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = pollster::block_on(instance.request_adapter(&Default::default()))
        .map_err(|error| format!("request Ika WebGPU adapter: {error}"))?;
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("Ika headless device"),
        ..Default::default()
    }))
    .map_err(|error| format!("create Ika WebGPU device: {error}"))?;
    let errors = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let renderer = GpuRenderer::new(device, queue, wgpu::TextureFormat::Rgba8Unorm);
    if let Some(error) = pollster::block_on(errors.pop()) {
        return Err(format!("create Ika WebGPU pipeline: {error}"));
    }
    Ok(renderer)
}
