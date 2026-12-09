//! Ebi's WebGPU output handed off to the native Vulkan renderer.
use super::{Buffer, Renderer, Scene, Submission};
use shrimply_render_core::math::Mat3;
#[cfg(any(target_os = "linux", windows))]
use shrimply_visual_core::generated::Source;
use shrimply_visual_core::generated::{CanvasCache, CanvasExtent, GeneratedFrame, Region};

pub(super) fn scene() -> Scene {
    #[cfg(target_os = "android")]
    {
        Scene::default()
    }
    #[cfg(any(target_os = "linux", windows))]
    {
        let mut scene = Scene::default();
        if let Ok(backend) = super::gpu::decoder_backend(None) {
            scene.set_ebi_video_backend(backend);
        }
        scene
    }
}

pub(super) fn render_generated(
    renderer: &mut Renderer,
    output: &mut Option<Output>,
    frame: &GeneratedFrame,
    extent: CanvasExtent,
    submissions: &mut Vec<Submission>,
) -> Result<(Buffer, Region, Option<Mat3>), String> {
    if output.is_none() {
        *output = Some(Output::new(renderer.device_uuid())?);
    }
    let result = output.as_mut().expect("initialized Ebi GPU output").render(
        renderer,
        frame,
        extent,
        submissions,
    );
    if result.is_err() {
        *output = None;
    }
    result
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
        extent: CanvasExtent,
        submissions: &mut Vec<Submission>,
    ) -> Result<(Buffer, Region, Option<Mat3>), String> {
        #[cfg(target_os = "android")]
        if extent == CanvasExtent::Tiled
            && frame.viewport_raster
            && frame.render_size != frame.canvas_size
            && let Some((buffer, region, inverse)) =
                self.render_local(renderer, frame, submissions)?
        {
            return Ok((buffer, region, Some(inverse)));
        }
        let key = frame.canvas_key(extent);
        if let Some(output) = self.canvases.get(key.as_ref()) {
            shrimply_profiling::increment("Vulkan rendering / Retained Ika canvases");
            return Ok((output.0, output.1, None));
        }
        let (buffer, region, submission) = render_native(
            &mut self.native,
            renderer,
            frame,
            extent,
            #[cfg(target_os = "android")]
            None,
        )?;
        submissions.push(submission);
        let output = (buffer, region);
        self.canvases.insert(key, &output, output.0.len());
        Ok((output.0, output.1, None))
    }

    #[cfg(target_os = "android")]
    fn render_local(
        &mut self,
        renderer: &mut Renderer,
        frame: &GeneratedFrame,
        submissions: &mut Vec<Submission>,
    ) -> Result<Option<(Buffer, Region, Mat3)>, String> {
        let size = |size: shrimply_project_document::project::CanvasSize| [size.width, size.height];
        let Some((transform, inverse)) = frame.canvas_transform().and_then(|transform| {
            shrimply_preview_render_core::math::rigid_preview_sampling(
                transform,
                size(frame.canvas_size),
                size(frame.render_size),
            )
        }) else {
            return Ok(None);
        };
        let extent = CanvasExtent::LocalRaster;
        let Some(key) = frame.canvas_key_at(extent, transform) else {
            return Ok(None);
        };
        if let Some((buffer, region)) = self.canvases.get(Some(&key)) {
            shrimply_profiling::increment("Vulkan rendering / Retained transformed Ika canvases");
            return Ok(Some((buffer, region, inverse)));
        }
        let Some(recording) = frame.record_local_canvas(transform)? else {
            return Ok(None);
        };
        let (buffer, region, submission) =
            render_native(&mut self.native, renderer, frame, extent, Some(recording))?;
        submissions.push(submission);
        let output = (buffer, region);
        self.canvases.insert(Some(key), &output, output.0.len());
        Ok(Some((output.0, output.1, inverse)))
    }
}

#[cfg(target_os = "android")]
type NativeOutput = shrimply_visual_core::ebi::gpu::AndroidOutput;

#[cfg(target_os = "android")]
fn render_native(
    output: &mut NativeOutput,
    native: &mut Renderer,
    frame: &GeneratedFrame,
    extent: CanvasExtent,
    recording: Option<(ika::gpu::canvas::Canvas, Region)>,
) -> Result<(Buffer, Region, Submission), String> {
    // Viewport canvases can render into the shared attachment directly. The
    // native import already packs a buffer and can straighten alpha in that pass.
    let premultiplied = frame.viewport_raster
        && frame.canvas_bounds_supported()
        && frame.render_size != frame.canvas_size;
    let (target, region, ready) = output.render(
        frame,
        extent,
        premultiplied,
        recording,
        |input, target, ready| native.copy_video_to_hardware(&input.frame, &target.buffer, ready),
    )?;
    let (buffer, ready, submission) =
        native.import_rgba_hardware(&target.buffer, ready, premultiplied)?;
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
    extent: CanvasExtent,
) -> Result<(Buffer, Region, Submission), String> {
    let ((image, ready, done), region) = match &frame.visual {
        Source::Canvas(_) => {
            let (canvas, region) = frame.record_canvas(extent)?.expect("generated canvas");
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
