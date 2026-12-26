//! Shared headless scene renderer for native frame and shader readback.

use super::{DrawCommand, GpuRenderer, Region, RgbaReadback, Shader};
use shrimply_resource_pipeline::cache::Cache;
use std::sync::{Mutex, MutexGuard, OnceLock};

static SHARED_DEVICE: OnceLock<(wgpu::Device, wgpu::Queue)> = OnceLock::new();

/// Register a shared WebGPU device so headless readbacks and shader bakes reuse it
/// instead of opening an extra logical GPU device.
pub fn set_shared_device(device: wgpu::Device, queue: wgpu::Queue) {
    let _ = SHARED_DEVICE.set((device, queue));
}

pub(crate) fn headless_device() -> Result<(wgpu::Device, wgpu::Queue), String> {
    if let Some((device, queue)) = SHARED_DEVICE.get() {
        return Ok((device.clone(), queue.clone()));
    }
    static FALLBACK_DEVICE: OnceLock<Result<(wgpu::Device, wgpu::Queue), String>> = OnceLock::new();
    FALLBACK_DEVICE
        .get_or_init(|| {
            let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
            // Drivers such as PanVK/Asahi can report a zero Vulkan conformance
            // version even though they render Ika's offscreen scenes.
            descriptor.flags |= wgpu::InstanceFlags::ALLOW_UNDERLYING_NONCOMPLIANT_ADAPTER;
            let instance = wgpu::Instance::new(descriptor);
            let adapter = pollster::block_on(instance.request_adapter(&Default::default()))
                .map_err(|error| format!("request Ika WebGPU adapter: {error}"))?;
            let base_desc = wgpu::DeviceDescriptor {
                label: Some("Ika headless device"),
                required_features: ika_compositing::wgpu_util::pipeline_cache_features(&adapter),
                required_limits: wgpu::Limits::default().or_worse_values_from(&adapter.limits()),
                ..Default::default()
            };
            let mut rt_desc = base_desc.clone();
            ika_compositing::wgpu_util::enable_optional_ray_query(&adapter, &mut rt_desc);
            let rt_added = rt_desc.required_features != base_desc.required_features;
            let (device, queue) = match pollster::block_on(adapter.request_device(&rt_desc)) {
                Ok(pair) => pair,
                Err(_) if rt_added => pollster::block_on(adapter.request_device(&base_desc))
                    .map_err(|error| format!("create Ika WebGPU device: {error}"))?,
                Err(error) => return Err(format!("create Ika WebGPU device: {error}")),
            };
            ika_compositing::memory::register_adapter_memory_budget(&adapter);
            ika_compositing::wgpu_util::init_default_named_pipeline_cache(
                &adapter, &device, "headless",
            );
            Ok((device, queue))
        })
        .clone()
}

struct ShaderBaker {
    device: wgpu::Device,
    queue: wgpu::Queue,
    shaders: Cache<[u8; 32], wgpu::ComputePipeline>,
}

fn shader_baker() -> Result<MutexGuard<'static, ShaderBaker>, String> {
    static BAKER: OnceLock<Result<Mutex<ShaderBaker>, String>> = OnceLock::new();
    Ok(BAKER
        .get_or_init(|| {
            let (device, queue) = headless_device()?;
            Ok(Mutex::new(ShaderBaker {
                device,
                queue,
                shaders: Cache::new(4 * 1024 * 1024, 32),
            }))
        })
        .as_ref()
        .map_err(Clone::clone)?
        .lock()
        .expect("Ika shader baker lock"))
}

static GPU: OnceLock<Result<Mutex<GpuRenderer>, String>> = OnceLock::new();

/// Query an existing renderer only. Profiling CPU-only work must not open a device.
pub fn headless_memory_usage() -> Option<crate::memory::MemoryUsage> {
    Some(
        GPU.get()?
            .as_ref()
            .ok()?
            .lock()
            .expect("Ika GPU renderer lock")
            .memory_usage(),
    )
}

fn headless_renderer() -> Result<MutexGuard<'static, GpuRenderer>, String> {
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
    copy_headless_region(size, commands, clear, Region::full(size))
}

pub(crate) fn copy_headless_region(
    size: [u32; 2],
    commands: &[impl DrawCommand],
    clear: wgpu::Color,
    region: Region,
) -> Result<RgbaReadback, String> {
    let mut renderer = headless_renderer()?;
    let (readback, submission) = renderer.copy_frame_region(size, commands, clear, region)?;
    let device = renderer.device().clone();
    drop(renderer);
    readback.wait(&device, submission)?;
    Ok(readback)
}

pub fn bake_shader(shader: Shader<'_>) -> Result<Vec<u8>, String> {
    let (device, readback, submission) = {
        let mut baker = shader_baker()?;
        let ShaderBaker {
            device,
            queue,
            shaders,
        } = &mut *baker;
        let super::shader::ShaderReadback {
            key,
            readback,
            submission,
            validation,
        } = super::shader::submit_shader_readback(device, queue, shaders, shader)?;
        if let Some(error) = pollster::block_on(validation) {
            shaders.remove(&key);
            return Err(format!("dispatch Ika pixel shader: {error}"));
        }
        (device.clone(), readback, submission)
    };
    readback.wait(&device, submission)?;
    readback.into_pixels()
}

fn create_renderer() -> Result<GpuRenderer, String> {
    let (device, queue) = headless_device()?;
    let errors = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let renderer = GpuRenderer::new(device, queue, wgpu::TextureFormat::Rgba8Unorm);
    if let Some(error) = pollster::block_on(errors.pop()) {
        return Err(format!("create Ika WebGPU pipeline: {error}"));
    }
    Ok(renderer)
}

#[test]
#[ignore = "requires a WebGPU adapter"]
fn retained_repaints_reuse_storage_without_changing_snapshots() {
    use crate::{
        canvas::{Canvas, TileSampling, VectorTile},
        scene::Command,
    };
    use ika_2d::{Corners, Rect};
    use panko::Color;
    use std::sync::Arc;

    let mut renderer = create_renderer().unwrap();
    let rect = |x: f32| Rect::new([x, 0.].into(), [x + 8., 8.].into());
    let paint = |color, old: Option<&VectorTile>| {
        let canvas = Canvas::new([8, 8]);
        canvas.rect(rect(0.), Corners::Round(0.), color);
        canvas.into_tile_replacing(old)
    };
    let mut render = |tiles: &[&VectorTile], expected: &[u8]| {
        let size = [8 * tiles.len() as u32, 8];
        let canvas = Canvas::new(size);
        for (index, tile) in tiles.iter().enumerate() {
            canvas.image_tile(rect(index as f32 * 8.), tile, TileSampling::Retained, 1.);
        }
        let (list, _) = canvas.into_display_list().unwrap();
        let (readback, submission) = renderer
            .copy_frame(size, list.items(), wgpu::Color::TRANSPARENT)
            .unwrap();
        readback.wait(renderer.device(), submission).unwrap();
        let pixels = readback.into_pixels().unwrap();
        for (index, &gray) in expected.iter().enumerate() {
            let offset = 4 * (4 * size[0] as usize + 8 * index + 4);
            assert_eq!(pixels[offset..offset + 4], [gray, gray, gray, 255]);
        }
        let Command::Tile {
            identity, sampling, ..
        } = list.items()[0].draw_command()
        else {
            panic!()
        };
        renderer.retained_layers.get(&(identity, sampling)).unwrap()
    };
    let black = paint(Color::BLACK, None);
    let first = render(&[&black], &[0]);
    let white = paint(Color::WHITE, Some(&black));
    let second = render(&[&white], &[255]);
    assert!(Arc::ptr_eq(&first, &second));

    let dark = paint(Color::BLACK, Some(&white));
    render(&[&white, &dark], &[255, 0]);
    let light = paint(Color::WHITE, Some(&dark));
    render(&[&light, &dark], &[255, 0]);

    let nested = Canvas::new([8, 8]);
    nested.image_tile(rect(0.), &light, TileSampling::Retained, 1.);
    render(&[&nested.into_tile_replacing(Some(&light))], &[255]);
}
