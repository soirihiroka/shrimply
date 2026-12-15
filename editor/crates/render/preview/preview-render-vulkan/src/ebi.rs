//! Ebi's WebGPU output sharing the exact same wgpu::Device as ika-video-render.
use super::{Buffer, Renderer, Scene, Submission};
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
) -> Result<(Buffer, Region, bool), String> {
    let state = output.get_or_insert_with(|| Output {
        ebi: EbiGpuRenderer::new(renderer.device().clone(), renderer.queue().clone()),
        canvases: CanvasCache::default(),
        batch_gen: u64::MAX,
        uses_in_batch: 0,
    });
    let key = frame.canvas_key(extent);
    if let Some((buffer, region)) = state.canvases.get(key.as_ref()) {
        return Ok((buffer, region, false));
    }
    let batch_gen = renderer.batch_generation();
    if state.batch_gen != batch_gen {
        state.batch_gen = batch_gen;
        state.uses_in_batch = 0;
    }
    if state.uses_in_batch >= shrimply_visual_core::ebi::gpu::TARGET_RING_SLOTS {
        // Flush any queued pack_texture_view before wrapping around Ebi's target ring.
        let _ = renderer.flush_frame_encoder();
        state.batch_gen = renderer.batch_generation();
        state.uses_in_batch = 0;
    }
    state.uses_in_batch += 1;
    let (view, region, opaque) = match &frame.visual {
        Source::Canvas(_) => {
            let (canvas, region) = frame.record_canvas(extent)?.expect("generated canvas");
            let view = renderer.encode_with_batch("Ika canvas frame", |encoder| {
                state.ebi.encode_canvas_region(encoder, &canvas, region)
            })?;
            (view, region, false)
        }
        Source::Ebi(visual) => {
            let frames = visual.video_frames();
            let owned = frames.len() > 3;
            let mut inputs = Vec::with_capacity(frames.len());
            for input in frames {
                let imported = super::gpu::ImportedFrame::import(renderer, input.frame.clone())?;
                let size = [input.frame.native().width(), input.frame.native().height()];
                let view = if owned {
                    renderer.unpack_to_owned_texture(&imported.output, size, false)
                } else {
                    renderer.unpack_to_texture(&imported.output, size, false)
                };
                inputs.push((input.frame.id(), view));
            }
            let (view, opaque) = {
                let _m = shrimply_profiling::measure("Vulkan rendering / Ebi render_premultiplied");
                renderer.encode_with_batch("Ika Ebi frame", |encoder| {
                    state.ebi.encode_premultiplied(
                        encoder,
                        visual,
                        frame.render_size,
                        frame.canvas_size,
                        &frame.operations,
                        inputs,
                    )
                })?
            };
            let size = frame.render_size;
            (
                view,
                Region::full([size.width.max(1), size.height.max(1)]),
                opaque,
            )
        }
    };
    let (buffer, submission) = {
        let _m = shrimply_profiling::measure("Vulkan rendering / Ebi pack_texture_view");
        renderer.pack_texture_view_opaque(&view, opaque)?
    };
    submissions.push(submission);
    let result = (buffer.clone(), region);
    state.canvases.insert(key, &result, result.0.len());
    Ok((buffer, region, opaque))
}

pub(super) struct Output {
    ebi: EbiGpuRenderer,
    canvases: CanvasCache<Buffer>,
    batch_gen: u64,
    uses_in_batch: usize,
}
