//! Ebi's WebGPU output handed off to the native Vulkan renderer.
use super::{Buffer, Compositor, Renderer, Scene, Submission};
#[cfg(any(target_os = "linux", windows))]
use shrimply_visual_core::generated::Source;
use shrimply_visual_core::generated::{CanvasCache, GeneratedFrame, Region};

pub(super) fn scene() -> Scene {
    #[cfg(target_os = "android")]
    {
        Scene::default()
    }
    #[cfg(any(target_os = "linux", windows))]
    {
        let mut scene = Scene::default();
        if let Ok(backend) = super::gpu::decoder_backend() {
            scene.set_ebi_video_backend(backend);
        }
        scene
    }
}

impl Compositor {
    pub(super) fn render_generated(
        &mut self,
        frame: &GeneratedFrame,
        bounded: bool,
        submissions: &mut Vec<Submission>,
    ) -> Result<(Buffer, Region), String> {
        if self.ebi_gpu.is_none() {
            self.ebi_gpu = Some(Output::new(self.renderer.device_uuid())?);
        }
        let result = self
            .ebi_gpu
            .as_mut()
            .expect("initialized Ebi GPU output")
            .render(&mut self.renderer, frame, bounded, submissions);
        if result.is_err() {
            self.ebi_gpu = None;
        }
        result
    }
}

pub(super) struct Output {
    native: NativeOutput,
    canvases: CanvasCache<Buffer>,
}

impl Output {
    fn new(uuid: [u8; 16]) -> Result<Self, String> {
        Ok(Self {
            native: NativeOutput::new(uuid)?,
            canvases: CanvasCache::default(),
        })
    }

    fn render(
        &mut self,
        renderer: &mut Renderer,
        frame: &GeneratedFrame,
        bounded: bool,
        submissions: &mut Vec<Submission>,
    ) -> Result<(Buffer, Region), String> {
        let key = frame.canvas_key(bounded);
        if let Some(output) = self.canvases.get(key.as_ref()) {
            return Ok(output);
        }
        let output = render_native(&mut self.native, renderer, frame, bounded, submissions)?;
        self.canvases.insert(key, &output, output.0.len());
        Ok(output)
    }
}

#[cfg(target_os = "android")]
type NativeOutput = shrimply_visual_core::ebi::gpu::AndroidOutput;

#[cfg(target_os = "android")]
fn render_native(
    output: &mut NativeOutput,
    native: &mut Renderer,
    frame: &GeneratedFrame,
    bounded: bool,
    submissions: &mut Vec<Submission>,
) -> Result<(Buffer, Region), String> {
    let (output, region) = output.render(frame, bounded)?;
    let (buffer, submission) = native.import_rgba_hardware(&output.buffer)?;
    submissions.push(submission);
    Ok((buffer, region))
}

#[cfg(any(target_os = "linux", windows))]
struct NativeOutput {
    renderer: shrimply_visual_core::ebi::gpu::VulkanOutput<super::gpu::ExternalImage>,
    image: Option<super::gpu::ExternalImage>,
}

#[cfg(any(target_os = "linux", windows))]
impl NativeOutput {
    fn new(uuid: [u8; 16]) -> Result<Self, String> {
        Ok(Self {
            renderer: shrimply_visual_core::ebi::gpu::VulkanOutput::new(uuid)?,
            image: None,
        })
    }
}

#[cfg(any(target_os = "linux", windows))]
fn render_native(
    output: &mut NativeOutput,
    native: &mut Renderer,
    frame: &GeneratedFrame,
    bounded: bool,
    _submissions: &mut Vec<Submission>,
) -> Result<(Buffer, Region), String> {
    use super::gpu::{ExternalImage, ImportedFrame};
    use shrimply_visual_frame::GpuFrame;

    let ((semaphore, exported), region) = match &frame.visual {
        Source::Canvas(_) => {
            let (canvas, region) = frame.record_canvas(bounded)?.expect("generated canvas");
            (
                output.renderer.render_canvas_region(&canvas, region)?,
                region,
            )
        }
        Source::Ebi(visual) => {
            let mut video = Vec::new();
            for input in visual.video_frames() {
                video.push(output.renderer.import_video(
                    input,
                    ExternalImage::new,
                    |target, semaphore| {
                        let source = ImportedFrame::import(native, input.frame.clone())?;
                        native.copy_to_external(target, &source.output, semaphore)
                    },
                )?);
            }
            let exported = output.renderer.render(
                visual,
                frame.render_size,
                frame.canvas_size,
                &frame.operations,
                video,
            )?;
            let size = frame.render_size;
            (
                exported,
                Region::full([size.width.max(1), size.height.max(1)]),
            )
        }
    };
    if let Some(exported) = exported {
        output.image = Some(ExternalImage::new(exported)?);
    }
    let buffer = native.copy_external(
        output.image.as_ref().ok_or("missing Ebi Vulkan image")?,
        semaphore,
    )?;
    Ok((buffer, region))
}
