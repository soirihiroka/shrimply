//! Ika retargeting through GPU textures for the native compositors.
use super::RecordedVisual;
use crate::generated::{self, VectorOperation};
use ebi_runtime::ebi_render::GpuRenderer;
pub use ika::gpu::wgpu;
use ika::gpu::{scene, texture_2d};
use shrimply_project_document::project::CanvasSize;
use shrimply_resource_pipeline::cache::Cache;

const RGBA: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "android")]
pub use android::AndroidOutput;

#[cfg(any(target_os = "linux", windows))]
mod vulkan;
#[cfg(any(target_os = "linux", windows))]
pub use shrimply_gpu_vulkan::ExportedFrame;
#[cfg(any(target_os = "linux", windows))]
pub use vulkan::VulkanOutput;
#[cfg(target_os = "macos")]
mod metal;
#[cfg(target_os = "macos")]
pub use metal::MetalOutput;

pub struct Renderer {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    renderer: GpuRenderer,
    compositor: shrimply_render_core::webgpu::Compositor,
    main: Target,
    effected: Target,
    straight: Target,
}

struct Target {
    current: Option<([u32; 2], wgpu::TextureView)>,
    views: Cache<[u32; 2], wgpu::TextureView, wgpu::TextureView>,
}

impl Default for Target {
    fn default() -> Self {
        Self {
            current: None,
            views: Cache::new(64 * 1024 * 1024, 8),
        }
    }
}

impl Target {
    fn view(&mut self, device: &wgpu::Device, size: [u32; 2]) -> wgpu::TextureView {
        if let Some((current, view)) = &self.current
            && *current == size
        {
            return view.clone();
        }
        let view = self.views.get(&size).unwrap_or_else(|| {
            let view = texture_2d(
                device,
                "Ika Ebi compositor texture",
                size,
                RGBA,
                1,
                wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            )
            .create_view(&Default::default());
            let bytes = size[0] as usize * size[1] as usize * size_of::<u32>();
            self.views.insert(size, view.clone(), bytes);
            view
        });
        self.current = Some((size, view.clone()));
        view
    }
}

impl Renderer {
    pub fn new(device: wgpu::Device, queue: wgpu::Queue) -> Self {
        Self {
            renderer: GpuRenderer::new(device.clone(), queue.clone(), RGBA),
            compositor: shrimply_render_core::webgpu::Compositor::new(&device, RGBA),
            device,
            queue,
            main: Target::default(),
            effected: Target::default(),
            straight: Target::default(),
        }
    }

    pub fn render(
        &mut self,
        visual: &RecordedVisual,
        render_size: CanvasSize,
        canvas_size: CanvasSize,
        operations: &[VectorOperation],
        output: &wgpu::TextureView,
    ) -> Result<(), String> {
        self.render_with_inputs(
            visual,
            render_size,
            canvas_size,
            operations,
            output,
            Vec::new(),
        )
    }

    fn render_with_inputs(
        &mut self,
        visual: &RecordedVisual,
        render_size: CanvasSize,
        canvas_size: CanvasSize,
        operations: &[VectorOperation],
        output: &wgpu::TextureView,
        inputs: Vec<(u64, wgpu::TextureView)>,
    ) -> Result<(), String> {
        let premultiplied =
            self.render_premultiplied(visual, render_size, canvas_size, operations, inputs)?;
        self.convert(&premultiplied, output)
    }

    fn render_premultiplied(
        &mut self,
        visual: &RecordedVisual,
        render_size: CanvasSize,
        canvas_size: CanvasSize,
        operations: &[VectorOperation],
        inputs: Vec<(u64, wgpu::TextureView)>,
    ) -> Result<wgpu::TextureView, String> {
        let recording = &visual.recording;
        let size = [recording.width, recording.height];
        let mut premultiplied = self.main.view(&self.device, size);
        if inputs.is_empty() {
            self.renderer.render(recording, &premultiplied)?;
        } else {
            self.renderer
                .render_with_inputs(recording, &premultiplied, inputs)?;
        }
        if !operations.is_empty()
            || size != generated::size(render_size)
            || render_size != canvas_size
        {
            let straight = self.straight.view(&self.device, size);
            self.convert(&premultiplied, &straight)?;
            let canvas = generated::ika_canvas(render_size, canvas_size);
            let [width, height] = size.map(|side| side as f32);
            let bounds = ika::draw::rect([0., 0., width, height]);
            generated::draw_ika_operations(&canvas, operations, &mut || {
                canvas.image_view(bounds, &straight, 1., scene::ImageSampling::Nearest);
                Ok(())
            })?;
            premultiplied = self
                .effected
                .view(&self.device, generated::size(render_size));
            self.renderer.render_canvas(&canvas, &premultiplied)?;
        }
        Ok(premultiplied)
    }

    fn record_canvas(
        &mut self,
        canvas: &ika::gpu::canvas::Canvas,
    ) -> Result<wgpu::TextureView, String> {
        let pixels = self.main.view(&self.device, canvas.size());
        self.renderer.render_canvas(canvas, &pixels)?;
        Ok(pixels)
    }

    fn record_canvas_region(
        &mut self,
        canvas: &ika::gpu::canvas::Canvas,
        region: ika::gpu::scene::Region,
    ) -> Result<wgpu::TextureView, String> {
        if region == ika::gpu::scene::Region::full(canvas.size()) {
            return self.record_canvas(canvas);
        }
        let pixels = self.main.view(&self.device, region.size);
        self.renderer
            .render_canvas_region(canvas, &pixels, region)?;
        Ok(pixels)
    }

    fn convert(&self, input: &wgpu::TextureView, output: &wgpu::TextureView) -> Result<(), String> {
        let mut encoder = self.device.create_command_encoder(&Default::default());
        self.compositor
            .straight_alpha(&self.device, &mut encoder, input, output);
        self.queue
            .submit([encoder.finish()])
            .ok_or("submit Ebi straight-alpha output")?;
        Ok(())
    }
}
