use super::{Renderer, generated, wgpu};
use crate::generated::GeneratedFrame;
use crate::generated::Source;
use ebi_runtime::ebi_render::VideoFrame;
use ika::gpu::scene::Region;
use shrimply_gpu_vulkan::{HardwareInput, HardwareOutput, SyncFd, device_for_uuid};

pub struct AndroidOutput {
    renderer: Renderer,
    target: Option<HardwareOutput>,
    target_available: Option<SyncFd>,
    video: Vec<(Option<u64>, HardwareInput)>,
}

impl AndroidOutput {
    pub fn new(uuid: [u8; 16]) -> Result<Self, String> {
        let (device, queue) = device_for_uuid(uuid)?;
        Ok(Self {
            renderer: Renderer::new(device, queue),
            target: None,
            target_available: None,
            video: Vec::new(),
        })
    }

    pub fn render(
        &mut self,
        frame: &GeneratedFrame,
        bounded: bool,
        mut upload: impl FnMut(&VideoFrame, &HardwareInput, Option<SyncFd>) -> Result<SyncFd, String>,
    ) -> Result<(&HardwareOutput, Region, SyncFd), String> {
        let recording = frame.record_canvas(bounded)?;
        let region = recording.as_ref().map_or_else(
            || Region::full(generated::size(frame.render_size)),
            |(_, region)| *region,
        );
        let size = region.size;
        let renderer = &mut self.renderer;
        if self
            .target
            .as_ref()
            .is_none_or(|target| size != [target.texture.width(), target.texture.height()])
        {
            self.target = Some(HardwareOutput::new(&renderer.device, size)?);
            self.target_available = None;
        }
        let target = self.target.as_mut().expect("Android Ebi render target");
        target.acquire(
            &renderer.device,
            &renderer.queue,
            self.target_available.take(),
        )?;
        let view = target
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        match &frame.visual {
            Source::Ebi(visual) => {
                let frames = visual.video_frames();
                self.video.truncate(frames.len());
                let mut inputs = Vec::with_capacity(frames.len());
                for (index, input) in frames.into_iter().enumerate() {
                    let native = input.frame.native();
                    let size = [native.width(), native.height()];
                    let id = input.frame.id();
                    if index == self.video.len() {
                        let slot = HardwareInput::new(&renderer.device, size)?;
                        self.video.push((None, slot));
                    }
                    let (previous, slot) = &mut self.video[index];
                    if slot.size() != size {
                        *slot = HardwareInput::new(&renderer.device, size)?;
                        *previous = None;
                    }
                    if *previous != Some(id) {
                        let ready = slot.release(&renderer.device, &renderer.queue)?;
                        let ready = upload(input, slot, ready)?;
                        slot.acquire(&renderer.device, &renderer.queue, ready)?;
                        *previous = Some(id);
                    }
                    inputs.push((id, slot.view.clone()));
                }
                renderer.render_with_inputs(
                    visual,
                    frame.render_size,
                    frame.canvas_size,
                    &frame.operations,
                    &view,
                    inputs,
                )?;
            }
            Source::Canvas(_) => {
                let (canvas, region) = recording.expect("generated canvas");
                let pixels = renderer.record_canvas_region(&canvas, region)?;
                renderer.convert(&pixels, &view)?;
            }
        }
        let ready = target.release(&renderer.device, &renderer.queue)?;
        Ok((target, region, ready))
    }

    pub fn complete_transfer(&mut self, ready: SyncFd) {
        self.target_available = Some(ready);
    }
}
