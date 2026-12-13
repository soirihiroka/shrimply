use crate::gpu::{Buffer, Renderer, Submission};
use shrimply_preview_render_core::{
    ExternalLayers, Layer, LivePreviewFrame, LivePreviewPixels, ManimFrame, RasterMorph,
    ScopeSource, Source,
};
use shrimply_render_core::{
    LayerBlendMode, LayerKind, Nv12LayerParams, VideoSampleMethod, math::Mat3,
};
use shrimply_visual_core::{
    gaussian::Prepared as GaussianPlan,
    generated::{CanvasExtent, GeneratedFrame, Region},
    layered_image::Prepared as LayeredImagePlan,
    obj::Prepared as ObjPlan,
    raster_modifiers::ExternalDependency,
    sam2::analysis::AnalysisTarget,
};

pub(super) type ExternalMasks = Vec<(ExternalDependency, Buffer)>;
pub(super) type RasterLayer = (Nv12LayerParams, Buffer);

pub(super) struct GeneratedOutput {
    pub buffer: Buffer,
    pub pitch: Option<usize>,
    pub region: Region,
    pub sampling: Option<Mat3>,
}

pub(super) struct Shared<'a> {
    pub renderer: &'a mut Renderer,
    pub sources: &'a mut crate::sources::Sources,
    pub sam2_target: Option<&'a AnalysisTarget>,
    pub sam2_proxy: &'a mut Option<Buffer>,
}

pub(super) trait Backend {
    fn shared(&mut self) -> Shared<'_>;

    fn mark_opaque_native(&self) -> bool {
        false
    }

    fn render_generated(
        &mut self,
        frame: &GeneratedFrame,
        extent: CanvasExtent,
        submissions: &mut Vec<Submission>,
    ) -> Result<GeneratedOutput, String>;

    fn render_layered_image(
        &mut self,
        plan: &LayeredImagePlan,
        submissions: &mut Vec<Submission>,
    ) -> Result<Buffer, String>;

    fn render_live_native(
        &mut self,
        _frame: &LivePreviewFrame,
        _submissions: &mut Vec<Submission>,
    ) -> Result<(Buffer, bool), String> {
        Err("Unsupported native live preview frame on this platform".into())
    }

    fn render_gaussian(
        &mut self,
        plan: &GaussianPlan,
        submissions: &mut Vec<Submission>,
    ) -> Result<(Buffer, Option<usize>), String>;

    fn render_obj(
        &mut self,
        plan: &ObjPlan,
        background: Option<&Buffer>,
        size: (u32, u32),
        submissions: &mut Vec<Submission>,
    ) -> Result<(Buffer, Option<usize>), String>;

    fn render_manim(&mut self, frame: &ManimFrame) -> Result<(Buffer, Option<usize>), String>;

    fn render_raster_morph(
        &mut self,
        morph: &RasterMorph,
        size: (u32, u32),
        external_masks: &ExternalMasks,
        submissions: &mut Vec<Submission>,
    ) -> Result<Option<Vec<RasterLayer>>, String>;
}

pub(super) fn render_external_masks<B: Backend>(
    backend: &mut B,
    external_layers: &[ExternalLayers],
    size: (u32, u32),
    submissions: &mut Vec<Submission>,
) -> Result<Option<ExternalMasks>, String> {
    let mut external_masks = Vec::with_capacity(external_layers.len());
    for external in external_layers {
        let Some(layers) = render_layers(
            backend,
            &external.layers,
            size,
            &external_masks,
            submissions,
            None,
            None,
        )?
        else {
            return Ok(None);
        };
        let (buffer, submission) = backend
            .shared()
            .renderer
            .composite_buffers(&layers, size.0, size.1, 0)?
            .into_parts();
        submissions.push(submission);
        external_masks.push((external.dependency.clone(), buffer));
    }
    Ok(Some(external_masks))
}

pub(super) fn render_layers<B: Backend>(
    backend: &mut B,
    source_layers: &[Layer],
    size: (u32, u32),
    external_masks: &ExternalMasks,
    submissions: &mut Vec<Submission>,
    mut scope: Option<&mut Option<RasterLayer>>,
    viewport_canvases: Option<&[bool]>,
) -> Result<Option<Vec<RasterLayer>>, String> {
    #[cfg(not(target_os = "macos"))]
    let _measurement = shrimply_profiling::measure("Vulkan rendering / Prepare layers");
    let mut result = Vec::with_capacity(source_layers.len());
    for (index, layer) in source_layers.iter().enumerate() {
        if let Source::RasterMorph(morph) = &layer.source {
            let Some(mut rendered) =
                backend.render_raster_morph(morph, size, external_masks, submissions)?
            else {
                return Ok(None);
            };
            if let Some(scope) = scope.as_deref_mut()
                && let Some(idx) = morph.scope_endpoint_index()
            {
                *scope = Some(rendered[idx].clone());
            }
            result.append(&mut rendered);
            continue;
        }
        let mut generated_region = None;
        let mut generated_sampling = None;
        let mut opaque_live = false;
        let (mut buffer, rgba_pitch) = match &layer.source {
            Source::Image(image) => {
                let s = backend.shared();
                (s.sources.image(s.renderer, image)?, None)
            }
            Source::LivePreview(frame) => match &frame.pixels {
                LivePreviewPixels::Rgba(rgba) => {
                    let s = backend.shared();
                    (s.sources.live_rgba(s.renderer, frame.serial, rgba)?, None)
                }
                LivePreviewPixels::Native(_) => {
                    let (buffer, opaque) = backend.render_live_native(frame, submissions)?;
                    opaque_live = opaque;
                    (buffer, None)
                }
            },
            Source::Video(video) => {
                let s = backend.shared();
                (s.sources.video(s.renderer, video)?, None)
            }
            Source::Generated(frame) => {
                let bounded =
                    viewport_canvases.is_none_or(|c| c[index]) && frame.canvas_bounds_supported();
                let extent = layer.canvas_extent(bounded);
                let out = backend.render_generated(frame, extent, submissions)?;
                generated_region = (extent != CanvasExtent::Full).then_some(out.region);
                generated_sampling = out.sampling;
                (out.buffer, out.pitch)
            }
            Source::Background(uniforms) => {
                let (buffer, submission) = backend.shared().renderer.background(uniforms)?;
                submissions.push(submission);
                (buffer, None)
            }
            Source::Group(children) => {
                let Some(children) = render_layers(
                    backend,
                    children,
                    size,
                    external_masks,
                    submissions,
                    scope.as_deref_mut(),
                    None,
                )?
                else {
                    return Ok(None);
                };
                let (buffer, submission) = backend
                    .shared()
                    .renderer
                    .composite_buffers(&children, size.0, size.1, 0)?
                    .into_parts();
                submissions.push(submission);
                (buffer, None)
            }
            Source::LayeredImage(plan) => (backend.render_layered_image(plan, submissions)?, None),
            Source::Gaussian(plan) => backend.render_gaussian(plan, submissions)?,
            Source::Obj(plan) => {
                let background = if result.is_empty() {
                    None
                } else {
                    let (buffer, submission) = backend
                        .shared()
                        .renderer
                        .composite_buffers(&result, size.0, size.1, 0)?
                        .into_parts();
                    submissions.push(submission);
                    Some(buffer)
                };
                backend.render_obj(plan, background.as_ref(), size, submissions)?
            }
            Source::Manim(frame) => backend.render_manim(frame)?,
            Source::RasterMorph(_) => unreachable!("handled before source rendering"),
        };

        let mut parameters = layer.parameters;
        if let Some(region) = generated_region {
            shrimply_render_core::place_canvas_region(&mut parameters, region);
            if let Some(inverse) = generated_sampling {
                parameters.inverse *= inverse;
                parameters.sample_method = VideoSampleMethod::Bilinear;
            }
        }
        let packed_pitch = parameters.source_width * size_of::<u32>() as u32;
        if let Some(pitch) = rgba_pitch {
            let pitch = pitch as u32;
            parameters.rgba_pitch = pitch;
            if pitch != packed_pitch {
                let mut source = parameters;
                source.inverse = Mat3::IDENTITY;
                source.opacity = 1.0;
                source.blend_mode = LayerBlendMode::Normal;
                source.sample_method = VideoSampleMethod::Nearest;
                let (packed, submission) = backend
                    .shared()
                    .renderer
                    .composite_buffers(
                        &[(source, buffer)],
                        parameters.source_width,
                        parameters.source_height,
                        0,
                    )?
                    .into_parts();
                submissions.push(submission);
                buffer = packed;
                parameters.rgba_pitch = packed_pitch;
            }
        } else if generated_region.is_some() {
            parameters.rgba_pitch = packed_pitch;
        }

        let rendered = if generated_region.is_some() {
            (parameters, buffer)
        } else {
            let mark_opaque = backend.mark_opaque_native();
            let s = backend.shared();
            let (mut parameters, buffer) = crate::effects::apply_layer(
                s.renderer,
                layer,
                (parameters, buffer),
                crate::effects::LayerResources {
                    sources: s.sources,
                    external_masks,
                    canvas_size: size,
                    sam2_target: s.sam2_target,
                    sam2_proxy: s.sam2_proxy,
                },
                submissions,
            )?;
            if mark_opaque
                && (matches!(layer.source, Source::Video(_)) || opaque_live)
                && !layer.has_effects()
            {
                parameters.kind = LayerKind::RgbaOpaque;
            }
            (parameters, buffer)
        };

        if let Some(scope) = scope.as_deref_mut() {
            match &layer.scope_source {
                Some(ScopeSource::Current) => *scope = Some(rendered.clone()),
                Some(ScopeSource::VectorMorphEndpoint(endpoint)) => {
                    if render_layers(
                        backend,
                        std::slice::from_ref(endpoint.as_ref()),
                        size,
                        external_masks,
                        submissions,
                        Some(scope),
                        None,
                    )?
                    .is_none()
                    {
                        return Ok(None);
                    }
                }
                None => {}
            }
        }
        result.push(rendered);
    }
    Ok(Some(result))
}

pub(super) fn materialize_morph_endpoint<B: Backend>(
    backend: &mut B,
    layer: &Layer,
    size: (u32, u32),
    external_masks: &ExternalMasks,
    submissions: &mut Vec<Submission>,
) -> Result<RasterLayer, String> {
    let Some(mut rendered) = render_layers(
        backend,
        std::slice::from_ref(layer),
        size,
        external_masks,
        submissions,
        None,
        None,
    )?
    else {
        return Err("Nested raster Morph endpoints are unsupported".into());
    };
    if rendered.len() != 1 {
        return Err("Morph endpoint did not produce one composited layer".into());
    }
    let (parameters, buffer) = rendered.pop().expect("one Morph endpoint layer");
    let (source, baked) =
        shrimply_render_core::effects::materialization(parameters, size.0, size.1);
    let (buffer, submission) = backend
        .shared()
        .renderer
        .composite_buffers(&[(source, buffer)], size.0, size.1, 0)?
        .into_parts();
    submissions.push(submission);
    Ok((baked, buffer))
}
