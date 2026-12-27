//! Ika retargeting through GPU textures for the native compositors.
use super::RecordedVisual;
use crate::generated::{self, VectorOperation};
use ebi_runtime::ebi_render::GpuRenderer;
pub use ika::gpu::wgpu;
use ika::gpu::{
    canvas::Operation,
    scene::{self, MAX_BATCH_ENCODINGS},
    texture_2d,
};
use shrimply_project_document::project::CanvasSize;
use shrimply_resource_pipeline::cache::Cache;

const RGBA: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

pub struct Renderer {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    renderer: GpuRenderer,
    pub canvas: ika::gpu::canvas::Canvas,
    compositor: shrimply_render_core::webgpu::Compositor,
    main: Target,
    effected: Target,
}

struct Target {
    views: Cache<([u32; 2], usize), wgpu::TextureView, wgpu::TextureView>,
    last_slot: usize,
    share_divisor: usize,
    min_bytes: usize,
    configured_bytes: usize,
    budget_gen: u64,
}

impl Target {
    fn tex_bytes(size: [u32; 2]) -> usize {
        (size[0] as usize * size[1] as usize * size_of::<u32>()).max(1)
    }

    fn with_share(share_divisor: usize, min_bytes: usize) -> Self {
        let divisor = share_divisor.max(1);
        let bytes = Self::budget_bytes_for(divisor, min_bytes);
        Self {
            views: Cache::new(bytes, MAX_BATCH_ENCODINGS * 4),
            last_slot: MAX_BATCH_ENCODINGS - 1,
            share_divisor: divisor,
            min_bytes,
            configured_bytes: bytes,
            budget_gen: ika::gpu::memory::gpu_cache_budget_generation(),
        }
    }

    fn budget_bytes_for(share_divisor: usize, min_bytes: usize) -> usize {
        (ika::gpu::memory::gpu_cache_budget().ebi_target_bytes / share_divisor).max(min_bytes)
    }

    fn budget_bytes(&self) -> usize {
        Self::budget_bytes_for(self.share_divisor, self.min_bytes)
    }

    fn ring_slots(&self, size: [u32; 2]) -> usize {
        (self.budget_bytes() / Self::tex_bytes(size)).clamp(1, MAX_BATCH_ENCODINGS)
    }

    fn clear(&mut self) {
        self.views.clear();
    }

    fn view(&mut self, device: &wgpu::Device, size: [u32; 2]) -> wgpu::TextureView {
        let tex_bytes = Self::tex_bytes(size);
        let generation = ika::gpu::memory::gpu_cache_budget_generation();
        let target_bytes = self.budget_bytes().max(tex_bytes);
        if self.budget_gen != generation || self.configured_bytes != target_bytes {
            self.views.configure(target_bytes, MAX_BATCH_ENCODINGS * 4);
            self.configured_bytes = target_bytes;
            self.budget_gen = generation;
        }
        let ring_slots = self.ring_slots(size);
        let slot = (self.last_slot + 1) % ring_slots;
        self.last_slot = slot;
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
            self.views.insert(key, view.clone(), tex_bytes);
            view
        })
    }
}

enum Path {
    Direct,
    Affine,
    Raster,
}

pub struct Frame<'a> {
    visual: &'a RecordedVisual,
    pub out_size: [u32; 2],
    canvas_size: CanvasSize,
    operations: Vec<Operation>,
    path: Path,
}

impl<'a> Frame<'a> {
    pub fn new(
        visual: &'a RecordedVisual,
        render_size: CanvasSize,
        canvas_size: CanvasSize,
        operations: &[VectorOperation],
    ) -> Result<Self, String> {
        let recording = &visual.recording;
        let size = [recording.width, recording.height];
        let out_size = generated::size(render_size);
        let operations = generated::canvas_operations(operations)?;
        let path = if operations.is_empty() && size == out_size && render_size == canvas_size {
            Path::Direct
        } else if recording.supports_operations(&operations) {
            Path::Affine
        } else {
            Path::Raster
        };
        Ok(Self {
            visual,
            out_size,
            canvas_size,
            path,
            operations,
        })
    }

    pub fn encodings(&self) -> usize {
        // A rasterized recording is sampled by a second canvas pass.
        1 + usize::from(matches!(self.path, Path::Raster))
    }
}

impl Renderer {
    pub fn memory_usage(&self) -> ika::gpu::memory::MemoryUsage {
        let mut usage = self.renderer.memory_usage();
        let vram = usage.vram.as_mut().expect("device supplied");
        vram.caches.extend([
            ("ebi_main", self.main.views.usage().into()),
            ("ebi_effected", self.effected.views.usage().into()),
        ]);
        usage
    }

    pub fn enqueue_animation_pipelines(
        &mut self,
        animation: &ebi_core::Animation,
        wake: Option<std::sync::Arc<dyn Fn() + Send + Sync>>,
    ) -> bool {
        self.renderer.enqueue_animation_pipelines(animation, wake)
    }

    pub fn poll_compiled_pipelines(&mut self) -> bool {
        self.renderer.poll_compiled_pipelines()
    }

    pub fn new(device: wgpu::Device, queue: wgpu::Queue) -> Self {
        Self {
            canvas: ika::gpu::canvas::Canvas::new([1, 1]),
            renderer: GpuRenderer::new(device.clone(), queue.clone(), RGBA),
            compositor: shrimply_render_core::webgpu::Compositor::new(&device, RGBA),
            device,
            queue,
            main: Target::with_share(2, 24 * 1024 * 1024),
            effected: Target::with_share(4, 16 * 1024 * 1024),
        }
    }

    pub fn begin_batch(&mut self) {
        self.renderer.begin_batch();
    }

    pub fn main_ring_slots(&self, size: [u32; 2]) -> usize {
        self.main.ring_slots(size)
    }

    pub fn trim_critical(&mut self) {
        self.main.clear();
        self.effected.clear();
        self.renderer.trim_critical();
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
        let frame = Frame::new(visual, render_size, canvas_size, operations)?;
        self.begin_batch();
        let (view, _) = self.encode_premultiplied(&mut encoder, frame, inputs)?;
        self.queue
            .submit([encoder.finish()])
            .ok_or("submit Ebi frame")?;
        Ok(view)
    }

    pub fn encode_premultiplied(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        frame: Frame<'_>,
        inputs: Vec<(u64, wgpu::TextureView)>,
    ) -> Result<(wgpu::TextureView, bool), String> {
        let Frame {
            visual,
            out_size,
            canvas_size,
            operations,
            path,
        } = frame;
        let recording = &visual.recording;
        let size = [recording.width, recording.height];
        let output = self.main.view(&self.device, out_size);
        if matches!(path, Path::Affine) {
            self.renderer.encode_affine_into(
                encoder,
                recording,
                out_size,
                generated::size(canvas_size),
                &operations,
                &output,
                inputs,
            )?;
            return Ok((output, false));
        }
        let raw = matches!(path, Path::Raster).then(|| self.effected.view(&self.device, size));
        self.renderer.encode_with_inputs_into(
            encoder,
            recording,
            raw.as_ref().unwrap_or(&output),
            inputs,
        )?;
        if let Some(raw) = raw {
            self.canvas.reset(out_size);
            let canvas = &self.canvas;
            generated::scale_canvas(canvas, canvas_size);
            let [width, height] = size.map(|side| side as f32);
            let bounds = ika::draw::rect([0., 0., width, height]);
            canvas.draw_operations(&operations, || {
                canvas.image_view_premultiplied(bounds, &raw, 1., scene::ImageSampling::Linear);
                Ok(())
            })?;
            self.renderer.encode_canvas_into(encoder, canvas, &output)?;
        }
        Ok((
            output,
            matches!(path, Path::Direct) && recording.is_opaque(),
        ))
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
