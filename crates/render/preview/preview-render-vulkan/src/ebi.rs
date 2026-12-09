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
    pub(super) fn warm_generated_output(&mut self) -> Result<(), String> {
        if self.ebi_gpu.is_none() {
            self.ebi_gpu = Some(Output::new(self.renderer.device_uuid())?);
        }
        Ok(())
    }

    pub(super) fn render_generated(
        &mut self,
        frame: &GeneratedFrame,
        bounded: bool,
        submissions: &mut Vec<Submission>,
    ) -> Result<(Buffer, Region), String> {
        self.warm_generated_output()?;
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
        #[cfg(target_os = "android")]
        let native = NativeOutput::new(uuid)?;
        #[cfg(any(target_os = "linux", windows))]
        let native = NativeOutput::new(uuid, super::gpu::ExternalImage::new)?;
        Ok(Self {
            native,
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
        let (buffer, region, submission) =
            render_native(&mut self.native, renderer, frame, bounded)?;
        submissions.push(submission);
        let output = (buffer, region);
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
) -> Result<(Buffer, Region, Submission), String> {
    let (target, region, ready) = output.render(frame, bounded, |input, target, ready| {
        native.copy_video_to_hardware(&input.frame, &target.buffer, ready)
    })?;
    let (buffer, ready, submission) = native.import_rgba_hardware(&target.buffer, ready)?;
    output.complete_transfer(ready);
    Ok((buffer, region, submission))
}

#[cfg(any(target_os = "linux", windows))]
type NativeOutput = shrimply_visual_core::ebi::gpu::VulkanOutput<super::gpu::ExternalImage>;

#[cfg(any(target_os = "linux", windows))]
fn render_native(
    output: &mut NativeOutput,
    native: &mut Renderer,
    frame: &GeneratedFrame,
    bounded: bool,
) -> Result<(Buffer, Region, Submission), String> {
    let ((image, ready, done), region) = match &frame.visual {
        Source::Canvas(_) => {
            let (canvas, region) = frame.record_canvas(bounded)?.expect("generated canvas");
            (output.render_canvas_region(&canvas, region)?, region)
        }
        Source::Ebi(visual) => {
            let mut video = Vec::new();
            for input in visual.video_frames() {
                video.push(output.import_video(input, |target, ready, done| {
                    native.copy_video_to_external(&input.frame, target, ready, done)
                })?);
            }
            let target = output.render(
                visual,
                frame.render_size,
                frame.canvas_size,
                &frame.operations,
                video,
            )?;
            let size = frame.render_size;
            (
                target,
                Region::full([size.width.max(1), size.height.max(1)]),
            )
        }
    };
    let (buffer, submission) = native.copy_external_async(&image, ready, done)?;
    Ok((buffer, region, submission))
}
