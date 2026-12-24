//! Ika retargeting through GPU textures for the native compositors.
use super::RecordedVisual;
use crate::generated::{self, VectorOperation};
use ebi_runtime::ebi_render::GpuRenderer;
pub use ika::gpu::wgpu;
use ika::gpu::{scene, texture_2d};
use shrimply_project_document::project::CanvasSize;
use shrimply_resource_pipeline::cache::Cache;

const RGBA: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
pub const TARGET_RING_SLOTS: usize = 3;

pub struct Renderer {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    renderer: GpuRenderer,
    pub canvas: ika::gpu::canvas::Canvas,
    compositor: shrimply_render_core::webgpu::Compositor,
    main: Target,
    effected: Target,
    straight: Target,
}

struct Target {
    views: Cache<([u32; 2], usize), wgpu::TextureView, wgpu::TextureView>,
    next_slot: usize,
    budget_gen: u64,
}

impl Default for Target {
    fn default() -> Self {
        Self {
            views: Cache::new(
                ika::gpu::wgpu_util::gpu_cache_budget().ebi_target_bytes,
                TARGET_RING_SLOTS * 4,
            ),
            next_slot: 0,
            budget_gen: ika::gpu::wgpu_util::gpu_cache_budget_generation(),
        }
    }
}

impl Target {
    fn view(&mut self, device: &wgpu::Device, size: [u32; 2]) -> wgpu::TextureView {
        let generation = ika::gpu::wgpu_util::gpu_cache_budget_generation();
        if self.budget_gen != generation {
            self.views.configure(
                ika::gpu::wgpu_util::gpu_cache_budget().ebi_target_bytes,
                TARGET_RING_SLOTS * 4,
            );
            self.budget_gen = generation;
        }
        let slot = self.next_slot;
        self.next_slot = (slot + 1) % TARGET_RING_SLOTS;
        let key = (size, slot);
        self.views.get(&key).unwrap_or_else(|| {
            let view = texture_2d(
                device,
                "Ika Ebi compositor texture",
                size,
                RGBA,
                1,
                wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_SRC,
            )
            .create_view(&Default::default());
            let bytes = size[0] as usize * size[1] as usize * size_of::<u32>();
            self.views.insert(key, view.clone(), bytes);
            view
        })
    }
}

impl Renderer {
    pub fn prepare_material_pipelines(
        &mut self,
        animation: &ebi_core::Animation,
    ) -> Result<bool, String> {
        self.renderer.prepare_material_pipelines(animation)
    }

    pub fn new(device: wgpu::Device, queue: wgpu::Queue) -> Self {
        Self {
            canvas: ika::gpu::canvas::Canvas::new([1, 1]),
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
        let premultiplied =
            self.render_premultiplied(visual, render_size, canvas_size, operations, Vec::new())?;
        self.convert(&premultiplied, output)
    }

    pub fn render_premultiplied(
        &mut self,
        visual: &RecordedVisual,
        render_size: CanvasSize,
        canvas_size: CanvasSize,
        operations: &[VectorOperation],
        inputs: Vec<(u64, wgpu::TextureView)>,
    ) -> Result<wgpu::TextureView, String> {
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let (view, _) = self.encode_premultiplied(
            &mut encoder,
            visual,
            render_size,
            canvas_size,
            operations,
            inputs,
        )?;
        self.queue
            .submit([encoder.finish()])
            .ok_or("submit Ebi frame")?;
        Ok(view)
    }

    pub fn encode_premultiplied(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        visual: &RecordedVisual,
        render_size: CanvasSize,
        canvas_size: CanvasSize,
        operations: &[VectorOperation],
        inputs: Vec<(u64, wgpu::TextureView)>,
    ) -> Result<(wgpu::TextureView, bool), String> {
        let recording = &visual.recording;
        let size = [recording.width, recording.height];
        let out_size = generated::size(render_size);
        let canvas_px = generated::size(canvas_size);
        if !operations.is_empty() || size != out_size || render_size != canvas_size {
            let canvas_ops = generated::canvas_operations(operations)?;
            let premultiplied = self.main.view(&self.device, out_size);
            if self.renderer.encode_with_operations_into(
                encoder,
                recording,
                out_size,
                canvas_px,
                &canvas_ops,
                &premultiplied,
                inputs.iter().map(|(id, view)| (*id, view.clone())),
            )? {
                return Ok((premultiplied, false));
            }
            // Fallback for non-affine (perspective) transforms.
            let raw = self.effected.view(&self.device, size);
            if inputs.is_empty() {
                self.renderer.encode_into(encoder, recording, &raw)?;
            } else {
                self.renderer
                    .encode_with_inputs_into(encoder, recording, &raw, inputs)?;
            }
            let straight = self.straight.view(&self.device, size);
            self.compositor
                .straight_alpha(&self.device, encoder, &raw, &straight);
            self.canvas.reset(out_size);
            let canvas = &self.canvas;
            generated::scale_canvas(canvas, canvas_size);
            let [width, height] = size.map(|side| side as f32);
            let bounds = ika::draw::rect([0., 0., width, height]);
            generated::draw_ika_operations(canvas, operations, &mut || {
                canvas.image_view(bounds, &straight, 1., scene::ImageSampling::Linear);
                Ok(())
            })?;
            self.renderer
                .encode_canvas_into(encoder, canvas, &premultiplied)?;
            return Ok((premultiplied, false));
        }
        let premultiplied = self.main.view(&self.device, size);
        if inputs.is_empty() {
            self.renderer
                .encode_into(encoder, recording, &premultiplied)?;
        } else {
            self.renderer
                .encode_with_inputs_into(encoder, recording, &premultiplied, inputs)?;
        }
        Ok((premultiplied, recording.is_opaque()))
    }

    pub fn encode_canvas_region(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        region: ika::gpu::scene::Region,
    ) -> Result<wgpu::TextureView, String> {
        let canvas = &self.canvas;
        let pixels = self.main.view(&self.device, region.size);
        if region == ika::gpu::scene::Region::full(canvas.size()) {
            self.renderer.encode_canvas_into(encoder, canvas, &pixels)?;
        } else {
            self.renderer
                .encode_canvas_region_into(encoder, canvas, &pixels, region)?;
        }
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
