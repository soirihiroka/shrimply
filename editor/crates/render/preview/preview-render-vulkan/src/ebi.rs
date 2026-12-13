//! Ebi's WebGPU output sharing the exact same wgpu::Device as ika-video-render.
use super::{Buffer, Renderer, Scene, Submission};
use shrimply_render_core::math::Mat3;
use shrimply_visual_core::{
    ebi::gpu::Renderer as EbiGpuRenderer,
    generated::{CanvasCache, CanvasExtent, GeneratedFrame, Region, Source},
};
use shrimply_visual_frame::GpuFrame;

pub(super) fn scene() -> Scene {
    let mut scene = Scene::default();
    if let Ok(backend) = super::gpu::decoder_backend(None) {
        scene.set_ebi_video_backend(backend);
    }
    scene
}

pub(super) fn render_generated(
    renderer: &mut Renderer,
    output: &mut Option<Output>,
    frame: &GeneratedFrame,
    extent: CanvasExtent,
    submissions: &mut Vec<Submission>,
) -> Result<(Buffer, Region, Option<Mat3>), String> {
    let state = output.get_or_insert_with(|| Output {
        ebi: EbiGpuRenderer::new(renderer.device().clone(), renderer.queue().clone()),
        canvases: CanvasCache::default(),
    });
    let key = frame.canvas_key(extent);
    if let Some((buffer, region)) = state.canvases.get(key.as_ref()) {
        return Ok((buffer, region, None));
    }
    let (view, region) = match &frame.visual {
        Source::Canvas(_) => {
            let (canvas, region) = frame.record_canvas(extent)?.expect("generated canvas");
            (state.ebi.record_canvas_region(&canvas, region)?, region)
        }
        Source::Ebi(visual) => {
            let mut inputs = Vec::new();
            for input in visual.video_frames() {
                let imported = super::gpu::ImportedFrame::import(renderer, input.frame.clone())?;
                let size = [input.frame.native().width(), input.frame.native().height()];
                let tex = renderer.unpack_to_texture(&imported.output, size, false);
                inputs.push((input.id, tex));
            }
            let view = state.ebi.render_premultiplied(
                visual,
                frame.render_size,
                frame.canvas_size,
                &frame.operations,
                inputs,
            )?;
            let size = frame.render_size;
            (view, Region::full([size.width.max(1), size.height.max(1)]))
        }
    };
    let (buffer, submission) = renderer.pack_texture_view(&view)?;
    submissions.push(submission);
    let result = (buffer, region);
    state.canvases.insert(key, &result, result.0.len());
    Ok((result.0, result.1, None))
}

pub(super) struct Output {
    ebi: EbiGpuRenderer,
    canvases: CanvasCache<Buffer>,
}
