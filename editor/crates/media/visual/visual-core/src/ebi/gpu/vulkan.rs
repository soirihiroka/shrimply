use super::{RecordedVisual, Renderer, VectorOperation, generated, wgpu};
use ebi_runtime::ebi_render::VideoFrame;
use shrimply_gpu_vulkan::{ExportedFrame, ExternalImage, device_for_uuid};
use shrimply_project_document::project::CanvasSize;
use shrimply_resource_pipeline::cache::Cache;
use std::{cell::Cell, rc::Rc};

struct Bridge<T> {
    native: Rc<T>,
    image: ExternalImage,
}

impl<T> Bridge<T> {
    fn new(
        device: &wgpu::Device,
        size: [u32; 2],
        import: fn(ExportedFrame) -> Result<T, String>,
    ) -> Result<(Self, usize), String> {
        let image = ExternalImage::new(device, size)?;
        let export = image.export(device)?;
        let bytes = usize::try_from(export.allocation_size)
            .map_err(|_| "Video bridge allocation exceeds addressable memory")?;
        let native = Rc::new(import(export)?);
        Ok((Self { native, image }, bytes))
    }
}

struct Target<T> {
    size: [u32; 2],
    bridge: Bridge<T>,
    completion: Cell<Option<u64>>,
}

pub struct VulkanOutput<T> {
    renderer: Renderer,
    import: fn(ExportedFrame) -> Result<T, String>,
    target: Option<Rc<Target<T>>>,
    targets: Cache<[u32; 2], Target<T>, Rc<Target<T>>>,
    bridges: Cache<[u32; 2], Bridge<T>, Rc<Bridge<T>>>,
    video: Cache<u64, wgpu::TextureView>,
}

impl<T> VulkanOutput<T> {
    pub fn new(
        uuid: [u8; 16],
        import: fn(ExportedFrame) -> Result<T, String>,
    ) -> Result<Self, String> {
        let (device, queue) = device_for_uuid(uuid)?;
        Ok(Self {
            renderer: Renderer::new(device, queue),
            import,
            target: None,
            targets: Cache::new(64 * 1024 * 1024, 8),
            bridges: Cache::new(64 * 1024 * 1024, 4),
            video: Cache::new(128 * 1024 * 1024, 4),
        })
    }

    pub fn import_video(
        &mut self,
        input: &VideoFrame,
        transfer: impl FnOnce(&Rc<T>, u64, u64) -> Result<(), String>,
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
            let (bridge, bytes) = Bridge::new(device, size, self.import)?;
            let mut encoder = device.create_command_encoder(&Default::default());
            {
                let view = bridge.image.output.create_view(&Default::default());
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
            let bridge = Rc::new(bridge);
            self.bridges.insert(size, bridge.clone(), bytes);
            bridge
        };
        let target = &bridge.image;
        let (ready, done) = target.release_for_transfer(device, queue)?;
        transfer(&bridge.native, ready, done)?;
        target.acquire_after_transfer(device, queue, Some(done))?;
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
    ) -> Result<(Rc<T>, u64, u64), String> {
        self.render_target(generated::size(render_size), |renderer, target| {
            renderer.render_with_inputs(visual, render_size, canvas_size, operations, target, video)
        })
    }

    pub fn render_canvas_region(
        &mut self,
        canvas: &ika::gpu::canvas::Canvas,
        region: ika::gpu::scene::Region,
    ) -> Result<(Rc<T>, u64, u64), String> {
        self.render_target(region.size, |renderer, target| {
            let pixels = renderer.record_canvas_region(canvas, region)?;
            renderer.convert(&pixels, target)
        })
    }

    fn render_target(
        &mut self,
        size: [u32; 2],
        draw: impl FnOnce(&mut Renderer, &wgpu::TextureView) -> Result<(), String>,
    ) -> Result<(Rc<T>, u64, u64), String> {
        let device = &self.renderer.device;
        if self
            .target
            .as_ref()
            .is_none_or(|target| target.size != size)
        {
            self.target = Some(if let Some(target) = self.targets.get(&size) {
                target
            } else {
                let (bridge, bytes) = Bridge::new(device, size, self.import)?;
                let target = Rc::new(Target {
                    size,
                    bridge,
                    completion: Cell::new(None),
                });
                self.targets.insert(size, target.clone(), bytes);
                target
            });
        }
        let target = self.target.as_ref().expect("Ebi Vulkan target");
        let image = &target.bridge.image;
        image.acquire_after_transfer(device, &self.renderer.queue, target.completion.take())?;
        draw(
            &mut self.renderer,
            &image.output.create_view(&Default::default()),
        )?;
        let (ready, done) =
            image.release_for_transfer(&self.renderer.device, &self.renderer.queue)?;
        target.completion.set(Some(done));
        Ok((target.bridge.native.clone(), ready, done))
    }
}
