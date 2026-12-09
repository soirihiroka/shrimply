use super::{Renderer, generated, wgpu};
use crate::generated::{CanvasExtent, GeneratedFrame, Source};
use ebi_runtime::ebi_render::VideoFrame;
use ika::gpu::scene::Region;
use shrimply_gpu_vulkan::{HardwareInput, HardwareOutput, SyncFd, device_for_uuid};
use std::collections::VecDeque;

const MAX_TARGETS: usize = 8;
const MAX_TARGET_BYTES: u64 = 64 * 1024 * 1024;

struct Target {
    extent: [u32; 2],
    output: HardwareOutput,
    ready: Option<SyncFd>,
}

pub struct AndroidOutput {
    renderer: Renderer,
    targets: VecDeque<Target>,
    video: Vec<(Option<u64>, HardwareInput)>,
}

impl AndroidOutput {
    pub fn new(uuid: [u8; 16]) -> Result<Self, String> {
        let (device, queue) = device_for_uuid(uuid)?;
        Ok(Self {
            renderer: Renderer::new(device, queue),
            targets: VecDeque::new(),
            video: Vec::new(),
        })
    }

    pub fn render(
        &mut self,
        frame: &GeneratedFrame,
        extent: CanvasExtent,
        premultiplied: bool,
        recording: Option<(ika::gpu::canvas::Canvas, Region)>,
        mut upload: impl FnMut(&VideoFrame, &HardwareInput, Option<SyncFd>) -> Result<SyncFd, String>,
    ) -> Result<(&HardwareOutput, Region, SyncFd), String> {
        let recording = match recording {
            Some(recording) => Some(recording),
            None => frame.record_canvas(extent)?,
        };
        let region = recording.as_ref().map_or_else(
            || Region::full(generated::size(frame.render_size)),
            |(_, region)| *region,
        );
        let size = region.size;
        let renderer = &mut self.renderer;
        if let Some(index) = self.targets.iter().position(|target| target.extent == size) {
            let target = self
                .targets
                .remove(index)
                .expect("Android GPU target index");
            self.targets.push_front(target);
        } else {
            let requested = target_bytes(size);
            let mut used = self
                .targets
                .iter()
                .map(|target| target_bytes(target.extent))
                .sum::<u64>();
            while !self.targets.is_empty()
                && (self.targets.len() >= MAX_TARGETS
                    || used.saturating_add(requested) > MAX_TARGET_BYTES)
            {
                let removed = self
                    .targets
                    .pop_back()
                    .expect("nonempty Android target pool");
                used -= target_bytes(removed.extent);
            }
            self.targets.push_front(Target {
                extent: size,
                output: HardwareOutput::new(&renderer.device, size)?,
                ready: None,
            });
        }
        let target = self.targets.front_mut().expect("Android Ebi render target");
        target
            .output
            .acquire(&renderer.device, &renderer.queue, target.ready.take())?;
        let view = target
            .output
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
                let (canvas, _) = recording.expect("generated canvas");
                if premultiplied {
                    renderer
                        .renderer
                        .render_canvas_region(&canvas, &view, region)?;
                } else {
                    let pixels = renderer.record_canvas_region(&canvas, region)?;
                    renderer.convert(&pixels, &view)?;
                }
            }
        }
        let ready = target.output.release(&renderer.device, &renderer.queue)?;
        Ok((&target.output, region, ready))
    }

    pub fn complete_transfer(&mut self, ready: SyncFd) {
        self.targets
            .front_mut()
            .expect("Android Ebi render target")
            .ready = Some(ready);
    }
}

fn target_bytes([width, height]: [u32; 2]) -> u64 {
    (u64::from(width) * u64::from(height)).saturating_mul(size_of::<u32>() as u64)
}
