#![cfg(target_os = "macos")]
use shrimply_gpu_metal::webgpu;
use shrimply_manim_wgpu::{PreparedAnimation, Renderer as SharedRenderer};
use shrimply_render_metal::{Buffer, Renderer as MetalRenderer};
use std::collections::HashMap;

pub struct Renderer {
    shared: SharedRenderer,
    targets: HashMap<usize, wgpu::Texture>,
}

pub struct Frame {
    pub buffer: Buffer,
    pub row_bytes: usize,
}

impl Renderer {
    pub fn new(metal: &MetalRenderer) -> Result<Self, String> {
        let (device, queue) = webgpu::for_device(metal.device())?;
        Ok(Self {
            shared: SharedRenderer::from_device(device, queue),
            targets: HashMap::new(),
        })
    }

    /// Returns GPU storage only. Rendering and texture transfer complete on this
    /// worker before the consumer reads it or the target is reused.
    pub fn render(
        &mut self,
        metal: &MetalRenderer,
        slot: usize,
        animation: &PreparedAnimation,
        frame: usize,
    ) -> Result<Frame, String> {
        let descriptor = SharedRenderer::external_frame_descriptor(animation);
        if self.shared.target_descriptor(slot) != Some(descriptor) {
            self.shared.remove_target(slot);
            self.targets.insert(
                slot,
                self.shared.device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("Manim Metal output"),
                    size: wgpu::Extent3d {
                        width: descriptor.width,
                        height: descriptor.height,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                    texture_binding_view_dimension: None,
                    view_formats: &[],
                }),
            );
        }
        let texture = self
            .targets
            .get(&slot)
            .expect("initialized Manim Metal target")
            .clone();
        let row_bytes = webgpu::rgba_row_bytes(descriptor.width)?;
        let size = u64::from(row_bytes) * u64::from(descriptor.height);
        let buffer = metal
            .allocate(usize::try_from(size).map_err(|_| "Manim output exceeds address space")?)?;
        let mut encoder =
            self.shared
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("Manim render and Metal handoff"),
                });
        self.shared
            .encode(slot, animation, frame, texture.clone(), &mut encoder)?;
        webgpu::copy_rgba_to_buffer(&self.shared.device, &mut encoder, &texture, &buffer)?;
        let submission = self
            .shared
            .queue
            .submit([encoder.finish()])
            .ok_or("Manim Metal submission failed")?;
        self.shared
            .device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(submission),
                timeout: None,
            })
            .map_err(|e| format!("Wait for Manim Metal handoff: {e}"))?;
        Ok(Frame {
            buffer,
            row_bytes: row_bytes as usize,
        })
    }

    pub fn retain_slots(&mut self, active: &[usize]) {
        self.targets.retain(|slot, _| {
            if active.contains(slot) {
                true
            } else {
                self.shared.remove_target(*slot);
                false
            }
        });
        self.shared.clear_unused();
    }
}
