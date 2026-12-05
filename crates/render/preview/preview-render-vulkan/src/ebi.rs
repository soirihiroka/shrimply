//! Ebi's WebGPU output handed off to the native Vulkan renderer.
use super::{Buffer, Compositor, Renderer, Scene};
use shrimply_visual_core::generated::GeneratedFrame;
#[cfg(target_os = "linux")]
use shrimply_visual_core::generated::Source;

pub(super) fn scene() -> Scene {
    #[cfg(target_os = "android")]
    {
        Scene::default()
    }
    #[cfg(target_os = "linux")]
    {
        let mut scene = Scene::default();
        if let Ok(backend) = super::gpu::decoder_backend() {
            scene.set_ebi_video_backend(backend);
        }
        scene
    }
}

impl Compositor {
    pub(super) fn render_generated(&mut self, frame: &GeneratedFrame) -> Result<Buffer, String> {
        if self.ebi_gpu.is_none() {
            self.ebi_gpu = Some(Output::new(self.renderer.device_uuid())?);
        }
        let result = self
            .ebi_gpu
            .as_mut()
            .expect("initialized Ebi GPU output")
            .render(&mut self.renderer, frame);
        if result.is_err() {
            self.ebi_gpu = None;
        }
        result
    }
}

#[cfg(target_os = "android")]
pub(super) struct Output(shrimply_visual_core::ebi::gpu::AndroidOutput);

#[cfg(target_os = "android")]
impl Output {
    fn new(uuid: [u8; 16]) -> Result<Self, String> {
        Ok(Self(shrimply_visual_core::ebi::gpu::AndroidOutput::new(
            uuid,
        )?))
    }

    fn render(&mut self, native: &mut Renderer, frame: &GeneratedFrame) -> Result<Buffer, String> {
        let output = self.0.render(frame)?;
        native.import_rgba_hardware(&output.buffer)
    }
}

#[cfg(target_os = "linux")]
pub(super) struct Output {
    renderer: shrimply_visual_core::ebi::gpu::VulkanOutput<super::gpu::ExternalImage>,
    image: Option<super::gpu::ExternalImage>,
}

#[cfg(target_os = "linux")]
impl Output {
    fn new(uuid: [u8; 16]) -> Result<Self, String> {
        Ok(Self {
            renderer: shrimply_visual_core::ebi::gpu::VulkanOutput::new(uuid)?,
            image: None,
        })
    }

    fn render(&mut self, native: &mut Renderer, frame: &GeneratedFrame) -> Result<Buffer, String> {
        use super::gpu::{ExternalImage, ImportedFrame};
        use shrimply_visual_frame::GpuFrame;

        let (semaphore, exported) = match &frame.visual {
            Source::Canvas(visual) => {
                let canvas =
                    visual.record(frame.render_size, frame.canvas_size, &frame.operations)?;
                self.renderer.render_canvas(&canvas)?
            }
            Source::Ebi(visual) => {
                let mut video = Vec::new();
                for input in visual.video_frames() {
                    video.push(self.renderer.import_video(
                        input,
                        ExternalImage::new,
                        |target, semaphore| {
                            let source = ImportedFrame::import(native, input.frame.clone())?;
                            native.copy_to_external(target, &source.output, semaphore)
                        },
                    )?);
                }
                self.renderer.render(
                    visual,
                    frame.render_size,
                    frame.canvas_size,
                    &frame.operations,
                    video,
                )?
            }
        };
        if let Some(exported) = exported {
            self.image = Some(ExternalImage::new(exported)?);
        }
        native.copy_external(
            self.image.as_ref().ok_or("missing Ebi Vulkan image")?,
            semaphore,
        )
    }
}
