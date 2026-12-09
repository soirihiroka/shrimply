use super::{RGBA, Renderer, generated, texture_2d, wgpu};
use crate::generated::{CanvasCache, CanvasExtent, GeneratedFrame, Source};
use ika::gpu::scene::Region;
use shrimply_gpu_metal::webgpu;
use shrimply_render_metal::{Buffer, ImportedFrame, Renderer as MetalRenderer};
use shrimply_resource_pipeline::cache::Cache;
use shrimply_visual_frame::GpuFrame;

pub struct MetalOutput {
    renderer: Renderer,
    target: Option<([u32; 2], wgpu::Texture)>,
    video: Cache<u64, wgpu::TextureView>,
    canvases: CanvasCache<(Buffer, usize)>,
    decoding: Vec<ImportedFrame>,
}

impl MetalOutput {
    pub fn new(metal: &MetalRenderer) -> Result<Self, String> {
        let (device, queue) = webgpu::for_queue(metal.device(), metal.queue())?;
        Ok(Self {
            renderer: Renderer::new(device, queue),
            target: None,
            video: Cache::new(128 * 1024 * 1024, 4),
            canvases: CanvasCache::default(),
            decoding: Vec::new(),
        })
    }

    pub fn render(
        &mut self,
        metal: &mut MetalRenderer,
        frame: &GeneratedFrame,
        extent: CanvasExtent,
    ) -> Result<((Buffer, usize), Region), String> {
        let key = frame.canvas_key(extent);
        if let Some(output) = self.canvases.get(key.as_ref()) {
            return Ok(output);
        }
        let (pixels, region) = match &frame.visual {
            Source::Canvas(_) => {
                let (canvas, region) = frame.record_canvas(extent)?.expect("generated canvas");
                (self.renderer.record_canvas_region(&canvas, region)?, region)
            }
            Source::Ebi(visual) => {
                for index in (0..self.decoding.len()).rev() {
                    if self.decoding[index].completed()? {
                        self.decoding.swap_remove(index);
                    }
                }
                let mut video = Vec::new();
                for input in visual.video_frames() {
                    let id = input.frame.id();
                    if let Some(texture) = self.video.get(&id) {
                        video.push((id, texture.as_ref().clone()));
                        continue;
                    }
                    let texture = self.video_texture(metal, input)?;
                    let dimensions = texture.texture().size();
                    let bytes = dimensions.width as usize * dimensions.height as usize * 4;
                    self.video
                        .insert(id, std::sync::Arc::new(texture.clone()), bytes);
                    video.push((id, texture));
                }
                (
                    self.renderer.render_premultiplied(
                        visual,
                        frame.render_size,
                        frame.canvas_size,
                        &frame.operations,
                        video,
                    )?,
                    Region::full(generated::size(frame.render_size)),
                )
            }
        };
        let output = (self.pack_canvas(metal, &pixels, region.size)?, region);
        let ((_, pitch), _) = &output;
        self.canvases
            .insert(key, &output, pitch * region.size[1] as usize);
        Ok(output)
    }

    fn pack_canvas(
        &mut self,
        metal: &mut MetalRenderer,
        pixels: &wgpu::TextureView,
        size: [u32; 2],
    ) -> Result<(Buffer, usize), String> {
        let device = &self.renderer.device;
        let bytes = u64::from(size[0]) * u64::from(size[1]) * 4;
        if bytes <= device.limits().max_storage_buffer_binding_size {
            let length = usize::try_from(bytes).map_err(|_| "Ebi Metal output overflow")?;
            let buffer = metal.allocate(length)?;
            let output = webgpu::buffer(device, &buffer, bytes, wgpu::BufferUsages::STORAGE)?;
            let mut encoder = device.create_command_encoder(&Default::default());
            self.renderer
                .compositor
                .pack_rgba(device, &mut encoder, pixels, &output);
            self.submit(encoder)?;
            return Ok((buffer, size[0] as usize * 4));
        }
        if self
            .target
            .as_ref()
            .is_none_or(|(current, _)| *current != size)
        {
            self.target = Some((
                size,
                texture_2d(
                    &self.renderer.device,
                    "Ebi Metal output",
                    size,
                    RGBA,
                    1,
                    wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                ),
            ));
        }
        let texture = &self.target.as_ref().expect("Ebi Metal target").1;
        self.renderer
            .convert(pixels, &texture.create_view(&Default::default()))?;
        let row_bytes = webgpu::rgba_row_bytes(size[0])? as usize;
        let length = row_bytes
            .checked_mul(size[1] as usize)
            .ok_or("Ebi Metal output overflow")?;
        let buffer = metal.allocate(length)?;
        let mut encoder = device.create_command_encoder(&Default::default());
        webgpu::copy_rgba_to_buffer(device, &mut encoder, texture, &buffer)?;
        self.submit(encoder)?;
        Ok((buffer, row_bytes))
    }

    fn submit(&self, encoder: wgpu::CommandEncoder) -> Result<(), String> {
        self.renderer
            .queue
            .submit([encoder.finish()])
            .ok_or("submit Ebi Metal frame")?;
        self.renderer
            .device
            .poll(wgpu::PollType::Poll)
            .map_err(|error| format!("poll Ebi Metal output: {error}"))?;
        Ok(())
    }

    fn video_texture(
        &mut self,
        metal: &mut MetalRenderer,
        input: &ebi_runtime::ebi_render::VideoFrame,
    ) -> Result<wgpu::TextureView, String> {
        let imported = ImportedFrame::import(metal, input.frame.clone())?;
        let source = input.frame.native();
        let size = [source.width(), source.height()];
        let device = &self.renderer.device;
        let texture = texture_2d(
            device,
            "Ika Metal video frame",
            size,
            RGBA,
            1,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let view = texture.create_view(&Default::default());
        let buffer = webgpu::buffer(
            device,
            &imported.output,
            u64::from(size[0]) * u64::from(size[1]) * 4,
            wgpu::BufferUsages::STORAGE,
        )?;
        let mut encoder = device.create_command_encoder(&Default::default());
        self.renderer
            .compositor
            .unpack_rgba(device, &mut encoder, &buffer, size[0], &view);
        self.renderer
            .queue
            .submit([encoder.finish()])
            .ok_or("submit decoded Metal video texture")?;
        const MAX_IMPORTS_IN_FLIGHT: usize = shrimply_render_core::PREVIEW_FRAMES_IN_FLIGHT * 4;
        if self.decoding.len() >= MAX_IMPORTS_IN_FLIGHT {
            self.decoding.remove(0);
        }
        self.decoding.push(imported);
        Ok(view)
    }
}
