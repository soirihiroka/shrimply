use super::{RGBA, Renderer, generated, texture_2d, wgpu};
use crate::generated::GeneratedFrame;
use shrimply_gpu_metal::webgpu;
use shrimply_render_metal::{Buffer, Renderer as MetalRenderer};

pub struct MetalOutput {
    renderer: Renderer,
    target: Option<([u32; 2], wgpu::Texture)>,
}

impl MetalOutput {
    pub fn new(metal: &MetalRenderer) -> Result<Self, String> {
        let (device, queue) = webgpu::for_device(metal.device())?;
        Ok(Self {
            renderer: Renderer::new(device, queue),
            target: None,
        })
    }

    pub fn render(
        &mut self,
        metal: &MetalRenderer,
        frame: &GeneratedFrame,
    ) -> Result<(Buffer, usize), String> {
        let size = generated::size(frame.render_size);
        let visual = frame.visual.ebi().ok_or("expected an Ebi GPU recording")?;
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
        self.renderer.render(
            visual,
            frame.render_size,
            frame.canvas_size,
            &frame.operations,
            &texture.create_view(&Default::default()),
        )?;
        let row_bytes = webgpu::rgba_row_bytes(size[0])? as usize;
        let length = row_bytes
            .checked_mul(size[1] as usize)
            .ok_or("Ebi Metal output overflow")?;
        let buffer = metal.allocate(length)?;
        let device = &self.renderer.device;
        let mut encoder = device.create_command_encoder(&Default::default());
        webgpu::copy_rgba_to_buffer(device, &mut encoder, texture, &buffer)?;
        let submission_index = self
            .renderer
            .queue
            .submit([encoder.finish()])
            .ok_or("submit Ebi Metal frame")?;
        device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(submission_index),
                timeout: None,
            })
            .map_err(|error| format!("wait for Ebi Metal output: {error}"))?;
        Ok((buffer, row_bytes))
    }
}
