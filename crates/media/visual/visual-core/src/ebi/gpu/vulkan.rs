use super::{RecordedVisual, Renderer, VectorOperation, generated, wgpu};
use ebi_runtime::ebi_render::VideoFrame;
use shrimply_gpu_vulkan::{ExportedFrame, ExternalImage, device_for_uuid};
use shrimply_project_document::project::CanvasSize;
use shrimply_resource_pipeline::cache::Cache;
use std::rc::Rc;

struct Bridge<T> {
    native: T,
    image: ExternalImage,
}

pub struct VulkanOutput<T> {
    renderer: Renderer,
    target: Option<([u32; 2], ExternalImage)>,
    bridges: Cache<[u32; 2], Bridge<T>, Rc<Bridge<T>>>,
    video: Cache<u64, wgpu::TextureView>,
}

impl<T> VulkanOutput<T> {
    pub fn new(uuid: [u8; 16]) -> Result<Self, String> {
        let (device, queue) = device_for_uuid(uuid)?;
        Ok(Self {
            renderer: Renderer::new(device, queue),
            target: None,
            bridges: Cache::new(64 * 1024 * 1024, 4),
            video: Cache::new(128 * 1024 * 1024, 4),
        })
    }

    pub fn import_video(
        &mut self,
        input: &VideoFrame,
        import: impl FnOnce(ExportedFrame) -> Result<T, String>,
        transfer: impl FnOnce(&T, u64) -> Result<(), String>,
    ) -> Result<(u64, wgpu::TextureView), String> {
        let id = input.frame.id();
        if let Some(texture) = self.video.get(&id) {
            return Ok((id, texture.as_ref().clone()));
        }
        let frame = input.frame.native();
        let size = [frame.width(), frame.height()];
        let (device, queue) = (&self.renderer.device, &self.renderer.queue);
        let bridge = if let Some(bridge) = self.bridges.get(&size) {
            bridge
        } else {
            let target = ExternalImage::new(device, size)?;
            let mut encoder = device.create_command_encoder(&Default::default());
            {
                let view = target.output.create_view(&Default::default());
                encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                });
            }
            queue
                .submit([encoder.finish()])
                .ok_or("initialize Ebi external video texture")?;
            let export = target.export(device)?;
            let bytes = usize::try_from(export.allocation_size)
                .map_err(|_| "Video bridge allocation exceeds addressable memory")?;
            let bridge = Rc::new(Bridge {
                native: import(export)?,
                image: target,
            });
            self.bridges.insert(size, bridge.clone(), bytes);
            bridge
        };
        let target = &bridge.image;
        let semaphore = submit_external(target, device, queue)?;
        transfer(&bridge.native, semaphore)?;
        acquire_external(target, device, queue)?;
        let texture = super::texture_2d(
            device,
            "Ika Vulkan video frame",
            size,
            super::RGBA,
            1,
            wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_texture(
            target.output.as_image_copy(),
            texture.as_image_copy(),
            texture.size(),
        );
        queue
            .submit([encoder.finish()])
            .ok_or("cache imported Vulkan video frame")?;
        let bytes = size[0] as usize * size[1] as usize * 4;
        let view = texture.create_view(&Default::default());
        self.video
            .insert(id, std::sync::Arc::new(view.clone()), bytes);
        Ok((id, view))
    }

    pub fn render(
        &mut self,
        visual: &RecordedVisual,
        render_size: CanvasSize,
        canvas_size: CanvasSize,
        operations: &[VectorOperation],
        video: Vec<(u64, wgpu::TextureView)>,
    ) -> Result<(u64, Option<ExportedFrame>), String> {
        self.render_target(generated::size(render_size), |renderer, target| {
            renderer.render_with_inputs(visual, render_size, canvas_size, operations, target, video)
        })
    }

    pub fn render_canvas(
        &mut self,
        canvas: &ika::gpu::canvas::Canvas,
    ) -> Result<(u64, Option<ExportedFrame>), String> {
        self.render_canvas_region(canvas, ika::gpu::scene::Region::full(canvas.size()))
    }

    pub fn render_canvas_region(
        &mut self,
        canvas: &ika::gpu::canvas::Canvas,
        region: ika::gpu::scene::Region,
    ) -> Result<(u64, Option<ExportedFrame>), String> {
        self.render_target(region.size, |renderer, target| {
            let pixels = renderer.record_canvas_region(canvas, region)?;
            renderer.convert(&pixels, target)
        })
    }

    fn render_target(
        &mut self,
        size: [u32; 2],
        draw: impl FnOnce(&mut Renderer, &wgpu::TextureView) -> Result<(), String>,
    ) -> Result<(u64, Option<ExportedFrame>), String> {
        let device = &self.renderer.device;
        let mut exported = None;
        if self
            .target
            .as_ref()
            .is_none_or(|(current, _)| *current != size)
        {
            let target = ExternalImage::new(device, size)?;
            exported = Some(target.export(device)?);
            self.target = Some((size, target));
        }
        let target = &self.target.as_ref().expect("Ebi Vulkan target").1;
        acquire_external(target, device, &self.renderer.queue)?;
        draw(
            &mut self.renderer,
            &target.output.create_view(&Default::default()),
        )?;
        let semaphore = submit_external(target, &self.renderer.device, &self.renderer.queue)?;
        Ok((semaphore, exported))
    }
}

fn acquire_external(
    target: &ExternalImage,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
) -> Result<(), String> {
    let mut acquire = device.create_command_encoder(&Default::default());
    target.acquire_external(&mut acquire)?;
    queue
        .submit([acquire.finish()])
        .ok_or("acquire Ebi Vulkan texture")?;
    Ok(())
}

fn submit_external(
    target: &ExternalImage,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
) -> Result<u64, String> {
    let mut layout = device.create_command_encoder(&Default::default());
    target.prepare_external_layout(&mut layout);
    let mut release = device.create_command_encoder(&Default::default());
    target.release_external(&mut release)?;
    target.submit(queue, [layout.finish(), release.finish()], true)
}
