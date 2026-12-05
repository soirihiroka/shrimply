use super::{RecordedVisual, Renderer, VectorOperation, generated, wgpu};
use ebi_runtime::ebi_render::VideoFrame;
use shrimply_gpu_vulkan::{ExportedFrame, ExternalImage, device_for_uuid};
use shrimply_project_document::project::CanvasSize;
use shrimply_resource_pipeline::cache::Cache;

pub struct VulkanOutput {
    renderer: Renderer,
    target: Option<([u32; 2], ExternalImage)>,
    bridge: Option<([u32; 2], ExternalImage)>,
    video: Cache<u64, wgpu::TextureView>,
}

impl VulkanOutput {
    pub fn new(uuid: [u8; 16]) -> Result<Self, String> {
        let (device, queue) = device_for_uuid(uuid)?;
        Ok(Self {
            renderer: Renderer::new(device, queue),
            target: None,
            bridge: None,
            video: Cache::new(128 * 1024 * 1024, 4),
        })
    }

    pub fn import_video(
        &mut self,
        input: &VideoFrame,
        transfer_ownership: bool,
        transfer: impl FnOnce(ExportedFrame, u64) -> Result<(), String>,
    ) -> Result<(), String> {
        let id = input.frame.id();
        if self.video.get(&id).is_some() {
            return Ok(());
        }
        let frame = input.frame.native();
        let size = [frame.width(), frame.height()];
        let (device, queue) = (&self.renderer.device, &self.renderer.queue);
        if self
            .bridge
            .as_ref()
            .is_none_or(|(current, _)| *current != size)
        {
            self.bridge = Some((size, ExternalImage::new(device, size)?));
        }
        let target = &self.bridge.as_ref().expect("Ebi video import target").1;
        let exported = target.export(device)?;
        let semaphore = submit_external(target, device, queue, transfer_ownership)?;
        transfer(exported, semaphore)?;
        if transfer_ownership {
            acquire_external(target, device, queue)?;
        }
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
        self.video.insert(
            id,
            std::sync::Arc::new(texture.create_view(&Default::default())),
            bytes,
        );
        Ok(())
    }

    pub fn render(
        &mut self,
        visual: &RecordedVisual,
        render_size: CanvasSize,
        canvas_size: CanvasSize,
        operations: &[VectorOperation],
        transfer_ownership: bool,
    ) -> Result<(u64, Option<ExportedFrame>), String> {
        let size = generated::size(render_size);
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
        if transfer_ownership {
            acquire_external(target, device, &self.renderer.queue)?;
        }
        let video = visual
            .recording
            .video_frames()
            .into_iter()
            .map(|input| {
                let id = input.frame.id();
                let texture = self
                    .video
                    .get(&id)
                    .ok_or("Ebi video frame is missing its GPU import")?;
                Ok((id, texture.as_ref().clone()))
            })
            .collect::<Result<Vec<_>, String>>()?;
        self.renderer.render_with_inputs(
            visual,
            render_size,
            canvas_size,
            operations,
            &target.output.create_view(&Default::default()),
            video,
        )?;
        let semaphore = submit_external(
            target,
            &self.renderer.device,
            &self.renderer.queue,
            transfer_ownership,
        )?;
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
    transfer_ownership: bool,
) -> Result<u64, String> {
    let mut layout = device.create_command_encoder(&Default::default());
    target.prepare_external_layout(&mut layout);
    let mut commands = vec![layout.finish()];
    if transfer_ownership {
        let mut release = device.create_command_encoder(&Default::default());
        target.release_external(&mut release)?;
        commands.push(release.finish());
    }
    target.submit(queue, commands, transfer_ownership)
}
