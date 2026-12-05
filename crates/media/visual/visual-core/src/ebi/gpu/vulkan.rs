use super::{RecordedVisual, Renderer, VectorOperation, generated, wgpu};
use shrimply_gpu_vulkan::{ExportedFrame, ExternalImage, device_for_uuid};
use shrimply_project_document::project::CanvasSize;

pub struct VulkanOutput {
    renderer: Renderer,
    target: Option<([u32; 2], ExternalImage)>,
}

impl VulkanOutput {
    pub fn new(uuid: [u8; 16]) -> Result<Self, String> {
        let (device, queue) = device_for_uuid(uuid)?;
        Ok(Self {
            renderer: Renderer::new(device, queue),
            target: None,
        })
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
            let mut acquire = self
                .renderer
                .device
                .create_command_encoder(&Default::default());
            target.acquire_external(&mut acquire)?;
            self.renderer
                .queue
                .submit([acquire.finish()])
                .ok_or("acquire Ebi Vulkan target")?;
        }
        self.renderer.render(
            visual,
            render_size,
            canvas_size,
            operations,
            &target.output.create_view(&Default::default()),
        )?;
        let mut layout = self
            .renderer
            .device
            .create_command_encoder(&Default::default());
        target.prepare_external_layout(&mut layout);
        let mut commands = vec![layout.finish()];
        if transfer_ownership {
            let mut release = self
                .renderer
                .device
                .create_command_encoder(&Default::default());
            target.release_external(&mut release)?;
            commands.push(release.finish());
        }
        let semaphore = target.submit(&self.renderer.queue, commands, transfer_ownership)?;
        Ok((semaphore, exported))
    }
}
