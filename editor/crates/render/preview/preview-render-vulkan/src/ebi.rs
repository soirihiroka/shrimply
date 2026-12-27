//! Ebi's WebGPU output sharing the exact same wgpu::Device as ika-video-render.
use super::{Buffer, Renderer, Scene, Submission};
use ika::gpu::{
    canvas::Canvas,
    scene::{ImageSampling, MAX_BATCH_ENCODINGS},
};
use shrimply_preview_render_core::{Layer, Source as LayerSource};
use shrimply_render_core::RetainedLayers;
use shrimply_visual_core::{
    ebi::gpu::{Frame as EbiFrame, Renderer as EbiGpuRenderer},
    generated::{self, CanvasExtent, CanvasKey, GeneratedFrame, Region, Source},
};
use shrimply_visual_frame::GpuFrame;

pub(super) fn scene() -> Scene {
    let mut scene = Scene::default();
    scene.set_ebi_video_backend(shrimply_visual_core::ebi::VideoBackend::Automatic);
    scene
}

pub(super) enum Drawing<'a> {
    Frame(&'a GeneratedFrame),
    Stack {
        children: &'a [Layer],
        size: (u32, u32),
        sources: &'a mut crate::sources::Sources,
    },
}

#[derive(Clone, Hash, Eq, PartialEq)]
enum Key {
    Frame(CanvasKey),
    Stack((u32, u32), Box<[(StackSource, u32)]>),
}

#[derive(Clone, Hash, Eq, PartialEq)]
enum StackSource {
    Canvas(CanvasKey),
    Image(u64),
    Background(Box<[u8]>),
}

impl Drawing<'_> {
    pub fn bounded(&self) -> bool {
        match self {
            Self::Frame(frame) => frame.canvas_bounds_supported(),
            Self::Stack { .. } => true,
        }
    }

    fn key(&self, extent: CanvasExtent) -> Option<Key> {
        match self {
            Self::Frame(frame) => frame.canvas_key(extent).map(Key::Frame),
            Self::Stack { children, size, .. } => {
                let keys = children
                    .iter()
                    .map(|layer| {
                        let source = match &layer.source {
                            LayerSource::Generated(frame) => {
                                StackSource::Canvas(frame.canvas_key(extent)?)
                            }
                            LayerSource::Image(image) => StackSource::Image(image.identity()),
                            LayerSource::Background(uniforms) => {
                                StackSource::Background(uniforms.as_bytes().into())
                            }
                            _ => return None,
                        };
                        Some((source, layer.parameters.opacity.to_bits()))
                    })
                    .collect::<Option<_>>()?;
                Some(Key::Stack(*size, keys))
            }
        }
    }

    fn record(
        self,
        canvas: &mut Canvas,
        renderer: &mut Renderer,
        submissions: &mut Vec<Submission>,
    ) -> Result<(), String> {
        match self {
            Self::Frame(frame) => {
                canvas.reset([frame.render_size.width, frame.render_size.height]);
                generated::scale_canvas(canvas, frame.canvas_size);
                frame.draw_on(canvas, 1.)
            }
            Self::Stack {
                children,
                size,
                sources,
            } => {
                canvas.reset([size.0, size.1]);
                let (width, height) = children[0].render_size;
                generated::scale_canvas(
                    canvas,
                    shrimply_project_document::project::CanvasSize { width, height },
                );
                let bounds = ika::draw::rect([0., 0., width as f32, height as f32]);
                let mut textures = 0;
                for layer in children {
                    let opacity = layer.parameters.opacity;
                    if let LayerSource::Generated(frame) = &layer.source {
                        frame.draw_on(canvas, opacity)?;
                    } else {
                        let pixels = sources.raster(
                            renderer,
                            &layer.source,
                            layer.cache_tag(),
                            submissions,
                        )?;
                        // All textures in this display list must survive until encoding.
                        let view = if textures < super::gpu::UNPACK_POOL_SLOTS {
                            renderer.unpack_to_texture(&pixels, [width, height], false)
                        } else {
                            renderer.unpack_to_owned_texture(&pixels, [width, height], false)
                        };
                        textures += 1;
                        canvas.image_view(bounds, &view, opacity, ImageSampling::Nearest);
                    }
                }
                Ok(())
            }
        }
    }
}

fn ensure_output<'a>(renderer: &Renderer, output: &'a mut Option<Output>) -> &'a mut Output {
    output.get_or_insert_with(|| Output {
        ebi: EbiGpuRenderer::new(renderer.device().clone(), renderer.queue().clone()),
        canvases: RetainedLayers::default(),
        enqueued_animations: std::collections::HashSet::new(),
        batch_gen: u64::MAX,
        targets_in_batch: 0,
        encodings_in_batch: 0,
    })
}

pub(super) fn warmup(renderer: &Renderer, output: &mut Option<Output>) {
    ensure_output(renderer, output);
}

const MAX_ENQUEUED_ANIMATIONS: usize = 128;

pub(super) fn invalidate(output: &mut Option<Output>) {
    if let Some(state) = output.as_mut() {
        state.enqueued_animations.clear();
        state.canvases.clear();
    }
}

pub(super) fn trim_if_critical(output: &mut Option<Output>) {
    if ika_video_render::device::vram_pressure()
        == ika_video_render::device::MemoryPressure::Critical
        && let Some(state) = output.as_mut()
    {
        state.canvases.clear();
        state.ebi.trim_critical();
    }
}

pub(super) fn poll_compiled_pipelines(output: &mut Option<Output>) -> bool {
    let Some(state) = output.as_mut() else {
        return false;
    };
    if state.ebi.poll_compiled_pipelines() {
        ika::gpu::wgpu_util::flush_pipeline_cache_async();
        true
    } else {
        false
    }
}

pub(super) fn enqueue_animation_pipelines(
    renderer: &Renderer,
    output: &mut Option<Output>,
    fingerprint: &str,
    animation: &shrimply_visual_core::ebi::Animation,
    wake: Option<std::sync::Arc<dyn Fn() + Send + Sync>>,
) -> bool {
    let state = ensure_output(renderer, output);
    if state.enqueued_animations.contains(fingerprint) {
        return false;
    }
    if state.enqueued_animations.len() >= MAX_ENQUEUED_ANIMATIONS {
        state.enqueued_animations.clear();
    }
    state.enqueued_animations.insert(fingerprint.to_owned());
    state.ebi.enqueue_animation_pipelines(animation, wake)
}

pub(super) fn render_generated(
    renderer: &mut Renderer,
    output: &mut Option<Output>,
    drawing: Drawing<'_>,
    extent: CanvasExtent,
    submissions: &mut Vec<Submission>,
) -> Result<(Buffer, Region, bool), String> {
    let state = ensure_output(renderer, output);
    let key = drawing.key(extent);
    if let Some(((buffer, ready), region)) = state.canvases.get(key.as_ref()) {
        // A retained canvas can be the final output even while its producer is in flight.
        submissions.push(ready);
        return Ok((buffer, region, false));
    }
    let (view, region, opaque) = match drawing {
        Drawing::Frame(
            frame @ GeneratedFrame {
                visual: Source::Ebi(visual),
                ..
            },
        ) => {
            let frame = EbiFrame::new(
                visual,
                frame.render_size,
                frame.canvas_size,
                &frame.operations,
            )?;
            let frames = visual.video_frames();
            let owned = frames.len() > super::gpu::UNPACK_POOL_SLOTS;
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
            let size = frame.out_size;
            state.reserve_batch(renderer, size, frame.encodings());
            let (view, opaque) = {
                let _m = shrimply_profiling::measure("Vulkan rendering / Ebi render_premultiplied");
                renderer.encode_with_batch("Ika Ebi frame", |encoder| {
                    state.ebi.encode_premultiplied(encoder, frame, inputs)
                })?
            };
            (view, Region::full(size), opaque)
        }
        drawing => {
            drawing.record(&mut state.ebi.canvas, renderer, submissions)?;
            let region = generated::canvas_region(&state.ebi.canvas, extent)?;
            state.reserve_batch(renderer, region.size, 1);
            let view = renderer.encode_with_batch("Ika canvas frame", |encoder| {
                state.ebi.encode_canvas_region(encoder, region)
            })?;
            state.ebi.canvas.reset(state.ebi.canvas.size());
            (view, region, false)
        }
    };
    let (buffer, submission) = {
        let _m = shrimply_profiling::measure("Vulkan rendering / Ebi pack_texture_view");
        renderer.pack_texture_view_opaque(&view, opaque)?
    };
    let bytes = buffer.len();
    let result = ((buffer, submission), region);
    state.canvases.insert(key, &result, bytes);
    let ((buffer, submission), region) = result;
    submissions.push(submission);
    Ok((buffer, region, opaque))
}

pub(super) struct Output {
    ebi: EbiGpuRenderer,
    canvases: RetainedLayers<Key, (Buffer, Submission)>,
    enqueued_animations: std::collections::HashSet<String>,
    batch_gen: u64,
    targets_in_batch: usize,
    encodings_in_batch: usize,
}

impl Output {
    fn reserve_batch(&mut self, renderer: &Renderer, size: [u32; 2], encodings: usize) {
        if self.batch_gen == renderer.batch_generation() {
            if self.encodings_in_batch + encodings <= MAX_BATCH_ENCODINGS
                && self.targets_in_batch < self.ebi.main_ring_slots(size)
            {
                self.targets_in_batch += 1;
                self.encodings_in_batch += encodings;
                return;
            }
            // Queue uploads must not wrap before the previous draws have been submitted.
            let _ = renderer.flush_frame_encoder();
        }
        self.batch_gen = renderer.batch_generation();
        self.ebi.begin_batch();
        self.targets_in_batch = 1;
        self.encodings_in_batch = encodings;
    }
}
