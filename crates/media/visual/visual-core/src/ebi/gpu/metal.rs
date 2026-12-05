use super::{RGBA, Renderer, generated, texture_2d, wgpu};
use crate::generated::GeneratedFrame;
use shrimply_gpu_metal::webgpu;
use shrimply_render_metal::{Buffer, ImportedFrame, Renderer as MetalRenderer};
use shrimply_resource_pipeline::cache::Cache;
use shrimply_visual_frame::GpuFrame;

pub struct MetalOutput {
    renderer: Renderer,
    target: Option<([u32; 2], wgpu::Texture)>,
    video: Cache<u64, wgpu::TextureView>,
}

impl MetalOutput {
    pub fn new(metal: &MetalRenderer) -> Result<Self, String> {
        let (device, queue) = webgpu::for_device(metal.device())?;
        Ok(Self {
            renderer: Renderer::new(device, queue),
            target: None,
            video: Cache::new(128 * 1024 * 1024, 4),
        })
    }

    pub fn render(
        &mut self,
        metal: &mut MetalRenderer,
        frame: &GeneratedFrame,
    ) -> Result<(Buffer, usize), String> {
        let size = generated::size(frame.render_size);
        let visual = frame.visual.ebi().ok_or("expected an Ebi GPU recording")?;
        let mut video = Vec::new();
        for input in visual.recording.video_frames() {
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
        self.renderer.render_with_inputs(
            visual,
            frame.render_size,
            frame.canvas_size,
            &frame.operations,
            &texture.create_view(&Default::default()),
            video,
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

    fn video_texture(
        &self,
        metal: &mut MetalRenderer,
        input: &ebi_runtime::ebi_render::VideoFrame,
    ) -> Result<wgpu::TextureView, String> {
        let imported = ImportedFrame::import(metal, input.frame.clone())?;
        imported.wait()?;
        let source = input.frame.native();
        let coded = [source.width(), source.height()];
        let size = if input.rotation.rem_euclid(180) == 90 {
            [coded[1], coded[0]]
        } else {
            coded
        };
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
        let buffer = unsafe {
            device.create_buffer_from_hal::<wgpu::hal::api::Metal>(
                wgpu::hal::metal::Device::buffer_from_raw(imported.output.metal().clone()),
                &wgpu::BufferDescriptor {
                    label: Some("Ika GPU-decoded Metal pixels"),
                    size: u64::from(coded[0]) * u64::from(coded[1]) * 4,
                    usage: wgpu::BufferUsages::STORAGE,
                    mapped_at_creation: false,
                },
            )
        };
        let mut encoder = device.create_command_encoder(&Default::default());
        let shape = [coded[0], coded[1], input.rotation.rem_euclid(360) as u32];
        self.renderer
            .compositor
            .unpack_rgba(device, &mut encoder, &buffer, shape, &view);
        self.renderer
            .queue
            .submit([encoder.finish()])
            .ok_or("submit decoded Metal video texture")?;
        Ok(view)
    }
}
