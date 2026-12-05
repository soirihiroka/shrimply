use super::{Renderer, generated, wgpu};
use crate::generated::GeneratedFrame;
use crate::generated::Source;
use shrimply_gpu_vulkan::{HardwareOutput, device_for_uuid};

pub struct AndroidOutput {
    renderer: Renderer,
    target: Option<HardwareOutput>,
}

impl AndroidOutput {
    pub fn new(uuid: [u8; 16]) -> Result<Self, String> {
        let (device, queue) = device_for_uuid(uuid)?;
        Ok(Self {
            renderer: Renderer::new(device, queue),
            target: None,
        })
    }

    pub fn render(&mut self, frame: &GeneratedFrame) -> Result<&HardwareOutput, String> {
        let size = generated::size(frame.render_size);
        let renderer = &mut self.renderer;
        if self
            .target
            .as_ref()
            .is_none_or(|target| size != [target.texture.width(), target.texture.height()])
        {
            self.target = Some(HardwareOutput::new(&renderer.device, size)?);
        }
        let target = self.target.as_mut().expect("Android Ebi render target");
        target.transfer(&renderer.device, &renderer.queue, true)?;
        let view = target
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        match &frame.visual {
            Source::Ebi(visual) => renderer.render(
                visual,
                frame.render_size,
                frame.canvas_size,
                &frame.operations,
                &view,
            )?,
            Source::Canvas(visual) => {
                let canvas =
                    visual.record(frame.render_size, frame.canvas_size, &frame.operations)?;
                let pixels = renderer.record_canvas(&canvas)?;
                renderer.convert(&pixels, &view)?;
            }
        }
        target.transfer(&renderer.device, &renderer.queue, false)?;
        Ok(target)
    }
}
