use crate::gpu::{Arguments, Buffer, Renderer, Submission};
use shrimply_preview_render_core::Layer;
use shrimply_render_core::Nv12LayerParams;
use shrimply_render_core::effects::{BufferSlot, PixelEffect, PointOp, SpatialState, Value};
use shrimply_render_core::math::{Mat3, Vec2};
use shrimply_visual_core::alpha_mask::ResolvedShapeAlphaMask;
use shrimply_visual_core::raster_modifiers::Operation;

pub(super) struct LayerResources<'a> {
    pub sources: &'a mut crate::sources::Sources,
    pub external_inputs: &'a crate::compositor::ExternalInputs,
    pub canvas_size: (u32, u32),
    pub sam2_target: Option<&'a shrimply_visual_core::sam2::analysis::AnalysisTarget>,
    pub sam2_proxy: &'a mut Option<Buffer>,
}

pub(super) fn composite_into(
    renderer: &mut Renderer,
    layers: &[(Nv12LayerParams, Buffer)],
    size: (u32, u32),
    background: u32,
    submissions: &mut Vec<Submission>,
) -> Result<Buffer, String> {
    let (buffer, submission) = renderer
        .composite_buffers(layers, size.0, size.1, background)?
        .into_parts();
    submissions.push(submission);
    Ok(buffer)
}

pub(super) fn composite_into_in_place(
    renderer: &mut Renderer,
    layers: &[(Nv12LayerParams, Buffer)],
    size: (u32, u32),
    background: u32,
    layer0_exclusive: bool,
    submissions: &mut Vec<Submission>,
) -> Result<Buffer, String> {
    let (buffer, submission) = renderer
        .composite_buffers_in_place(layers, size.0, size.1, background, layer0_exclusive)?
        .into_parts();
    submissions.push(submission);
    Ok(buffer)
}

pub(super) fn rgba_counts(
    (width, height): (u32, u32),
    label: &str,
) -> Result<(usize, u64, usize), String> {
    let count = usize::try_from(u64::from(width) * u64::from(height))
        .map_err(|_| format!("{label} canvas is too large"))?;
    let output_count = u64::try_from(count).map_err(|_| format!("{label} canvas is too large"))?;
    let bytes = count
        .checked_mul(size_of::<u32>())
        .ok_or_else(|| format!("{label} output size overflow"))?;
    Ok((count, output_count, bytes))
}

fn alloc_rgba(
    renderer: &Renderer,
    size: (u32, u32),
    label: &str,
) -> Result<(usize, u64, Buffer), String> {
    let (count, output_count, bytes) = rgba_counts(size, label)?;
    Ok((count, output_count, renderer.allocate(bytes)?))
}

/// SAFETY: `T` must be a plain primitive or tightly packed `#[repr(C)]` type without padding.
unsafe fn upload_pod<T: Copy>(renderer: &Renderer, slice: &[T]) -> Result<Buffer, String> {
    let bytes = unsafe {
        std::slice::from_raw_parts(slice.as_ptr().cast::<u8>(), std::mem::size_of_val(slice))
    };
    renderer.upload(bytes)
}

fn materialize(
    renderer: &mut Renderer,
    input: Buffer,
    state: SpatialState,
    size: (u32, u32),
    submissions: &mut Vec<Submission>,
) -> Result<(SpatialState, Buffer), String> {
    if !state.needs_materialization(size) {
        return Ok((state, input));
    }
    let (source, baked) = state.materialization(size);
    Ok((
        baked,
        composite_into(renderer, &[(source, input)], size, 0, submissions)?,
    ))
}

/// Allocate RGBA output, bind kernel arguments, and submit a 1D (or 2D) dispatch.
fn dispatch_rgba(
    renderer: &mut Renderer,
    size: (u32, u32),
    label: &str,
    kernel: &str,
    extent_2d: bool,
    bind: impl FnOnce(&mut Arguments, &Buffer, u64) -> Result<(), String>,
    submissions: &mut Vec<Submission>,
) -> Result<Buffer, String> {
    let (count, output_count, output) = alloc_rgba(renderer, size, label)?;
    let mut args = renderer.arguments(kernel)?;
    bind(&mut args, &output, output_count)?;
    let extent = if extent_2d {
        [size.0 as usize, size.1 as usize, 1]
    } else {
        [count, 1, 1]
    };
    submissions.push(renderer.dispatch(args, extent)?);
    Ok(output)
}

#[allow(clippy::too_many_arguments)]
fn dispatch_shape_mask(
    renderer: &mut Renderer,
    input: &Buffer,
    base: Option<&Buffer>,
    size: (u32, u32),
    canvas_to_local: Mat3,
    local_size: Vec2,
    mask: &ResolvedShapeAlphaMask,
    submissions: &mut Vec<Submission>,
) -> Result<Buffer, String> {
    let vertices = (!mask.vertices.is_empty())
        .then(|| {
            let coords: Vec<[f32; 2]> = mask.vertices.iter().map(|p| p.to_array()).collect();
            unsafe { upload_pod(renderer, coords.as_flattened()) }
        })
        .transpose()?;
    let vertex_count = u32::try_from(mask.vertices.len())
        .map_err(|_| "Shape mask has too many polygon vertices")?;
    dispatch_rgba(
        renderer,
        size,
        "Shape mask",
        "shape_alpha_mask",
        false,
        |args, output, output_count| {
            args.set_buffer("input", input)?
                .set_opt_buffer("base", base)?
                .set_opt_buffer("vertices", vertices.as_ref())?
                .set_buffer("output", output)?
                .set_val("output_count", output_count)?
                .set_val("params.input_width", size.0)?
                .set_matrix3("params.canvas_to_local", canvas_to_local)?
                .set_val("params.local_width", local_size.x)?
                .set_val("params.local_height", local_size.y)?
                .set_val("params.center", mask.center.to_array())?
                .set_val("params.size", mask.size.to_array())?
                .set_val("params.rotation_degrees", mask.rotation_degrees)?
                .set_val("params.feather", mask.feather)?
                .set_val("params.rounding", mask.rounding)?
                .set_val("params.shape", mask.shape as u32)?
                .set_val("params.vertex_count", vertex_count)?
                .set_val("params.invert", u32::from(mask.invert))?
                .set_val("params.has_base", u32::from(base.is_some()))?;
            Ok(())
        },
        submissions,
    )
}

pub(super) fn apply_layer(
    renderer: &mut Renderer,
    layer: &Layer,
    (parameters, mut buffer): (Nv12LayerParams, Buffer),
    resources: LayerResources<'_>,
    submissions: &mut Vec<Submission>,
) -> Result<(Nv12LayerParams, Buffer), String> {
    let mut state = SpatialState::new(parameters, layer.transform);
    if let Some(stabilization) = &layer.stabilization {
        let size = layer.render_size;
        let (source, baked) = state.materialization(size);
        let input = composite_into(renderer, &[(source, buffer)], size, 0, submissions)?;
        buffer = match stabilization {
            shrimply_visual_core::stabilization::StabilizationWarp::Affine(source_transform) => {
                dispatch_rgba(
                    renderer,
                    size,
                    "Stabilization",
                    "affine_stabilization",
                    false,
                    |args, output, output_count| {
                        args.set_buffer("input", &input)?
                            .set_val("params.width", size.0)?
                            .set_val("params.height", size.1)?
                            .set_matrix3("params.source_transform", *source_transform)?
                            .set_buffer("out", output)?
                            .set_val("out_len", output_count)?;
                        Ok(())
                    },
                    submissions,
                )?
            }
            shrimply_visual_core::stabilization::StabilizationWarp::Mesh {
                grid_width,
                grid_height,
                source_offsets,
            } => {
                let offsets: Vec<_> = source_offsets.iter().map(|o| o.to_array()).collect();
                let (output, sub) = renderer.mesh_flow(
                    input,
                    size.0,
                    size.1,
                    *grid_width,
                    *grid_height,
                    &offsets,
                )?;
                submissions.push(sub);
                output
            }
        };
        state = baked;
    }
    if let Some(mask) = &layer.video_mask {
        let mask_buffer = resources.sources.decoded(renderer, &mask.image)?;
        let (mut params, _) = shrimply_render_core::effects::materialization(
            layer.parameters,
            mask.size.0,
            mask.size.1,
        );
        params.source_width = mask.image.width() as u32;
        params.source_height = mask.image.height() as u32;
        params.rgba_pitch = params.source_width * size_of::<u32>() as u32;
        params.inverse = Mat3::IDENTITY;
        params.sample_method = mask.sampling;
        let mask_buffer = composite_into(
            renderer,
            &[(params, mask_buffer)],
            mask.size,
            0,
            submissions,
        )?;
        let input_size = (
            state.parameters.source_width,
            state.parameters.source_height,
        );
        buffer = dispatch_rgba(
            renderer,
            input_size,
            "Video mask",
            "alpha_mask",
            false,
            |args, output, output_count| {
                args.set_buffer("input", &buffer)?
                    .set_buffer("mask_pixels", &mask_buffer)?
                    .set_buffer("output", output)?
                    .set_val("output_count", output_count)?
                    .set_val("params.input_width", input_size.0)?
                    .set_val("params.input_height", input_size.1)?
                    .set_val("params.mask_width", mask.size.0)?
                    .set_val("params.mask_height", mask.size.1)?
                    .set_val("params.has_mask", 1u32)?;
                Ok(())
            },
            submissions,
        )?;
    }
    (state, buffer) = apply_modifiers(renderer, buffer, state, layer, resources, submissions)?;
    if let Some(samples) = &layer.motion_blur {
        let motion = shrimply_render_core::effects::motion_materialization(
            state,
            samples,
            layer.render_size,
        )?;
        let (blurred, sub) = renderer
            .composite_buffers_with_transforms(
                &[(motion.source, buffer)],
                &motion.inverses,
                layer.render_size.0,
                layer.render_size.1,
                0,
            )?
            .into_parts();
        submissions.push(sub);
        (state, buffer) = (motion.baked, blurred);
    }
    for transition in &layer.transitions {
        state.transform = transition.transform * state.transform;
        if let Some(effect) = transition.effect {
            use shrimply_visual_core::transition::RasterTransition;
            (state, buffer) = match effect {
                RasterTransition::Pixel(effect) => apply_pixels(
                    renderer,
                    buffer,
                    state,
                    &[effect],
                    layer.render_size,
                    submissions,
                )?,
                RasterTransition::Origami(effect) => {
                    let size = layer.render_size;
                    let (state, input) = materialize(renderer, buffer, state, size, submissions)?;
                    let verts = effect.vertices(size.into());
                    let verts = unsafe { upload_pod(renderer, &verts) }?;
                    let out = dispatch_rgba(
                        renderer,
                        size,
                        "Origami",
                        "origami_transition",
                        false,
                        |args, output, output_count| {
                            args.set_buffer("input", &input)?
                                .set_val("width", size.0)?
                                .set_val("height", size.1)?
                                .set_buffer("output", output)?
                                .set_val("output_count", output_count)?
                                .set_buffer("vertices", &verts)?
                                .set_val("grid", effect.grid)?
                                .set_val("visibility", effect.visibility)?;
                            Ok(())
                        },
                        submissions,
                    )?;
                    (state, out)
                }
            };
        }
    }
    state.transform = layer.output_transform * state.transform;
    if let Some(mask) = &layer.alpha_mask {
        let size = (
            state.parameters.source_width,
            state.parameters.source_height,
        );
        buffer = dispatch_shape_mask(
            renderer,
            &buffer,
            None,
            size,
            Mat3::IDENTITY,
            Vec2::new(size.0 as f32, size.1 as f32),
            mask,
            submissions,
        )?;
    }
    Ok((state.sampled(), buffer))
}

fn validate_mask_len(actual: usize, a: u32, b: u32, label: &str, unit: &str) -> Result<(), String> {
    let expected = usize::try_from(a)
        .ok()
        .and_then(|x| usize::try_from(b).ok().and_then(|y| x.checked_mul(y)))
        .ok_or_else(|| format!("{label} mask dimensions overflow"))?;
    if actual != expected {
        return Err(format!(
            "{label} mask has {actual} {unit}; expected {expected}"
        ));
    }
    Ok(())
}

fn apply_modifiers(
    renderer: &mut Renderer,
    mut input: Buffer,
    mut state: SpatialState,
    layer: &Layer,
    resources: LayerResources<'_>,
    submissions: &mut Vec<Submission>,
) -> Result<(SpatialState, Buffer), String> {
    let LayerResources {
        sources,
        external_inputs,
        canvas_size,
        sam2_target,
        sam2_proxy,
    } = resources;
    let size = layer.render_size;
    let mut pixel_batch = Vec::new();
    let mut point_batch: Vec<PointOp> = Vec::new();
    let flush_pixels = |batch: &mut Vec<PixelEffect>,
                        renderer: &mut Renderer,
                        input: Buffer,
                        state: SpatialState,
                        submissions: &mut Vec<Submission>| {
        if batch.is_empty() {
            return Ok((state, input));
        }
        let res = apply_pixels(renderer, input, state, batch, size, submissions);
        batch.clear();
        res
    };
    let flush_points = |batch: &mut Vec<PointOp>,
                        renderer: &mut Renderer,
                        sources: &mut crate::sources::Sources,
                        input: Buffer,
                        state: SpatialState,
                        submissions: &mut Vec<Submission>| {
        if batch.is_empty() {
            return Ok((state, input));
        }
        let res = apply_point_pipeline(renderer, sources, input, state, batch, size, submissions);
        batch.clear();
        res
    };
    for modifier in &layer.effects {
        if modifier.alpha_mask.is_none() {
            if let Some(op) = modifier.operation.point_op(None) {
                (state, input) =
                    flush_pixels(&mut pixel_batch, renderer, input, state, submissions)?;
                point_batch.push(op);
                continue;
            }
            if let Operation::Pixel(effect) = modifier.operation {
                (state, input) = flush_points(
                    &mut point_batch,
                    renderer,
                    sources,
                    input,
                    state,
                    submissions,
                )?;
                pixel_batch.push(effect);
                continue;
            }
        }
        (state, input) = flush_points(
            &mut point_batch,
            renderer,
            sources,
            input,
            state,
            submissions,
        )?;
        (state, input) = flush_pixels(&mut pixel_batch, renderer, input, state, submissions)?;
        let original = modifier
            .alpha_mask
            .as_ref()
            .map(|mask| (mask, input.clone(), state));
        if !modifier.apply_spatial(&mut state) {
            (state, input) = match &modifier.operation {
                Operation::Pixel(effect) => {
                    apply_pixels(renderer, input, state, &[*effect], size, submissions)?
                }
                Operation::Opacity(opacity) => {
                    let (mut source, baked) = state.materialization(size);
                    source.opacity *= opacity;
                    (
                        baked,
                        composite_into(renderer, &[(source, input)], size, 0, submissions)?,
                    )
                }
                Operation::Resample(grid, method) => {
                    let (state, mut pixels) =
                        materialize(renderer, input, state, size, submissions)?;
                    let passes = shrimply_visual_core::raster_modifiers::resample_passes(
                        [size.0, size.1],
                        *grid,
                        *method,
                    );
                    for (params, output) in passes.into_iter().zip([(grid[0], grid[1]), size]) {
                        pixels =
                            composite_into(renderer, &[(params, pixels)], output, 0, submissions)?;
                    }
                    (state, pixels)
                }
                Operation::Dithering(effect) => {
                    let (state, input) = materialize(renderer, input, state, size, submissions)?;
                    let palette = (!effect.palette.is_empty())
                        .then(|| unsafe { upload_pod(renderer, &effect.palette) })
                        .transpose()?;
                    let palette_len = u32::try_from(effect.palette.len())
                        .map_err(|_| "Dithering palette is too large")?;
                    let out = dispatch_rgba(
                        renderer,
                        size,
                        "Dithering",
                        "dithering",
                        false,
                        |args, output, output_count| {
                            args.set_buffer("input", &input)?
                                .set_opt_buffer("palette", palette.as_ref())?
                                .set_val("width", size.0)?
                                .set_buffer("out", output)?
                                .set_val("out_len", output_count)?
                                .set_val("params.levels", effect.levels)?
                                .set_val("params.amount", effect.amount)?
                                .set_val("params.palette_len", palette_len)?
                                .set_val("params.pattern", effect.pattern as u32)?
                                .set_val("params.color_mode", effect.color_mode as u32)?;
                            Ok(())
                        },
                        submissions,
                    )?;
                    (state, out)
                }
                op @ (Operation::ColorSpaceTransform(_)
                | Operation::ColorCurves(_)
                | Operation::ColorGrading(_)
                | Operation::Lut(_)) => {
                    let point_op = op.point_op(None).expect("color point op");
                    apply_point_pipeline(
                        renderer,
                        sources,
                        input,
                        state,
                        &[point_op],
                        size,
                        submissions,
                    )?
                }
                Operation::Sam2Mask(effect) if sam2_target == Some(&effect.target) => {
                    let (state, input) = materialize(renderer, input, state, size, submissions)?;
                    if sam2_proxy.is_none() {
                        if size.0 == 0 || size.1 == 0 {
                            return Err("SAM2 proxy source dimensions must be nonzero".into());
                        }
                        let side = shrimply_visual_core::sam2::MODEL_SIZE;
                        *sam2_proxy = Some(dispatch_rgba(
                            renderer,
                            (side, side),
                            "SAM2 proxy",
                            "sam2_proxy",
                            false,
                            |args, output, _| {
                                args.set_buffer("input", &input)?
                                    .set_buffer("output", output)?
                                    .set_val("params.input_width", size.0)?
                                    .set_val("params.input_height", size.1)?
                                    .set_val("params.model_size", side)?;
                                Ok(())
                            },
                            submissions,
                        )?);
                    }
                    (state, input)
                }
                Operation::Sam2Mask(effect) => {
                    if let Some(mask) = &effect.mask {
                        let mask_size = shrimply_visual_core::sam2::MASK_SIZE;
                        validate_mask_len(mask.len(), mask_size, mask_size, "SAM2", "samples")?;
                        let (state, input) =
                            materialize(renderer, input, state, size, submissions)?;
                        let mask = unsafe { upload_pod(renderer, mask) }?;
                        let out = dispatch_rgba(
                            renderer,
                            size,
                            "SAM2",
                            "sam2_apply_mask",
                            false,
                            |args, output, output_count| {
                                args.set_buffer("input", &input)?
                                    .set_buffer("masks", &mask)?
                                    .set_buffer("output", output)?
                                    .set_val("output_count", output_count)?
                                    .set_val("params.output_width", size.0)?
                                    .set_val("params.output_height", size.1)?
                                    .set_val("params.mask_size", mask_size)?
                                    .set_val("params.threshold", effect.threshold)?
                                    .set_val("params.softness", effect.softness)?
                                    .set_val(
                                        "params.quantization_scale",
                                        shrimply_visual_core::sam2::MASK_LOGIT_QUANTIZATION_SCALE,
                                    )?
                                    .set_val("params.invert", u32::from(effect.invert))?;
                                Ok(())
                            },
                            submissions,
                        )?;
                        (state, out)
                    } else {
                        (state, input)
                    }
                }
                Operation::TransparentFillMask(effect) => {
                    if let Some(mask) = &effect.mask {
                        let stride = size.0.div_ceil(u8::BITS);
                        validate_mask_len(mask.len(), stride, size.1, "Transparent Fill", "bytes")?;
                        let (state, input) =
                            materialize(renderer, input, state, size, submissions)?;
                        let mask = renderer.upload(mask)?;
                        let out = dispatch_rgba(
                            renderer,
                            size,
                            "Transparent Fill",
                            "transparent_fill_apply_mask",
                            false,
                            |args, output, output_count| {
                                args.set_buffer("input", &input)?
                                    .set_buffer("mask_bits", &mask)?
                                    .set_buffer("output", output)?
                                    .set_val("output_count", output_count)?
                                    .set_val("params.width", size.0)?
                                    .set_val("params.height", size.1)?
                                    .set_val("params.stride", stride)?;
                                Ok(())
                            },
                            submissions,
                        )?;
                        (state, out)
                    } else {
                        (state, input)
                    }
                }
                Operation::Sampled(samples) => {
                    let (state, mut current) =
                        materialize(renderer, input, state, size, submissions)?;
                    let original = current.clone();
                    for sample in samples {
                        let mut reference = if let Some(source) = &sample.source {
                            let buffer = external_inputs
                                .get(source)
                                .ok_or("Missing visual modifier input")?;
                            if size == canvas_size {
                                buffer.clone()
                            } else {
                                let params = shrimply_visual_core::raster_modifiers::rgba_params(
                                    canvas_size.0,
                                    canvas_size.1,
                                    size.0,
                                    layer.output_transform,
                                    1.0,
                                    shrimply_render_core::LayerBlendMode::Normal,
                                    state.parameters.sample_method,
                                );
                                composite_into(
                                    renderer,
                                    &[(params, buffer.clone())],
                                    size,
                                    0,
                                    submissions,
                                )?
                            }
                        } else {
                            current.clone()
                        };
                        if sample.pass.needs_flow() && size.0.min(size.1) > 1 {
                            let flow = renderer.optical_flow(
                                original.clone(),
                                reference.clone(),
                                size,
                                submissions,
                            )?;
                            reference = dispatch_rgba(
                                renderer,
                                size,
                                "Temporal alignment",
                                "align_history",
                                false,
                                |args, output, _| {
                                    args.set_buffer("reference", &reference)?
                                        .set_buffer("forward", &flow.forward)?
                                        .set_buffer("backward", &flow.backward)?
                                        .set_val("width", size.0)?
                                        .set_val("height", size.1)?
                                        .set_val("grid_width", flow.grid.0)?
                                        .set_val("grid_height", flow.grid.1)?
                                        .set_buffer("output", output)?;
                                    Ok(())
                                },
                                submissions,
                            )?;
                        }
                        let kernel = sample.pass.kernel();
                        current = dispatch_rgba(
                            renderer,
                            size,
                            kernel,
                            kernel,
                            false,
                            |args, output, count| {
                                args.set_buffer("input", &current)?
                                    .set_buffer("reference", &reference)?
                                    .set_buffer("output", output)?
                                    .set_val("width", size.0)?
                                    .set_val("height", size.1)?
                                    .set_val("params", sample.pass.params())?
                                    .set_val("output_count", count)?;
                                Ok(())
                            },
                            submissions,
                        )?;
                    }
                    (state, current)
                }
                Operation::Mask(effect) => {
                    let (w, h) = (
                        state.parameters.source_width,
                        state.parameters.source_height,
                    );
                    let mask = effect
                        .source
                        .as_ref()
                        .and_then(|src| external_inputs.get(src));
                    let out = dispatch_rgba(
                        renderer,
                        (w, h),
                        "Mask",
                        "mask",
                        false,
                        |args, output, output_count| {
                            args.set_buffer("input", &input)?
                                .set_opt_buffer("pixels", mask)?
                                .set_val("params.input_width", w)?
                                .set_val("params.mask_width", canvas_size.0)?
                                .set_val("params.mask_height", canvas_size.1)?
                                .set_matrix3(
                                    "params.transform",
                                    layer.output_transform * state.transform,
                                )?
                                .set_val("params.luminance", u32::from(effect.luminance))?
                                .set_val("params.invert", u32::from(effect.invert))?
                                .set_val("params.has_mask", u32::from(mask.is_some()))?
                                .set_buffer("output", output)?
                                .set_val("output_count", output_count)?;
                            Ok(())
                        },
                        submissions,
                    )?;
                    (state, out)
                }
                _ => unreachable!("spatial operation was applied"),
            };
        }
        if let Some((mask, orig_buf, orig_state)) = original {
            let local_size = Vec2::new(
                orig_state.parameters.source_width as f32,
                orig_state.parameters.source_height as f32,
            );
            let opacity = orig_state.parameters.opacity;
            let plan = shrimply_visual_core::alpha_mask::branch(
                orig_state.transform,
                opacity,
                state.parameters.opacity,
            )?;
            let (_, mut baked_params) =
                shrimply_render_core::effects::materialization(state.parameters, size.0, size.1);
            baked_params.opacity = opacity;
            let mut render_branch = |buf, mut st: SpatialState, op| {
                st.parameters.opacity = op;
                st.parameters.blend_mode = shrimply_render_core::LayerBlendMode::Normal;
                composite_into(renderer, &[(st.sampled(), buf)], size, 0, submissions)
            };
            let base = render_branch(orig_buf, orig_state, 1.0)?;
            let affected = render_branch(input, state, plan.affected_opacity)?;
            input = dispatch_shape_mask(
                renderer,
                &affected,
                Some(&base),
                size,
                plan.canvas_to_local,
                local_size,
                mask,
                submissions,
            )?;
            state = SpatialState::identity(baked_params);
        }
    }
    (state, input) = flush_points(
        &mut point_batch,
        renderer,
        sources,
        input,
        state,
        submissions,
    )?;
    flush_pixels(&mut pixel_batch, renderer, input, state, submissions)
}

fn apply_point_pipeline(
    renderer: &mut Renderer,
    sources: &mut crate::sources::Sources,
    input: Buffer,
    state: SpatialState,
    ops: &[PointOp],
    size: (u32, u32),
    submissions: &mut Vec<Submission>,
) -> Result<(SpatialState, Buffer), String> {
    let Some(encoded) = shrimply_render_core::effects::encode_point_pipeline(ops) else {
        return Ok((state, input));
    };
    let (state, input) = materialize(renderer, input, state, size, submissions)?;
    let op_buf = unsafe { upload_pod(renderer, &encoded.op_words) }?;
    let lut_buf = match encoded.luts.as_slice() {
        [] => None,
        [single] => Some(sources.lut(renderer, single)?),
        many => Some(renderer.upload(&shrimply_render_core::effects::pack_luts_bytes(many))?),
    };
    let op_word_count = u32::try_from(encoded.op_words.len())
        .map_err(|_| "Point pipeline op stream is too large")?;
    let out = dispatch_rgba(
        renderer,
        size,
        "Point pipeline",
        "point_pipeline",
        true,
        |args, output, _| {
            args.set_buffer("input", &input)?
                .set_buffer("out", output)?
                .set_buffer("op_words", &op_buf)?
                .set_opt_buffer("lut_data", lut_buf.as_ref())?
                .set_val("width", size.0)?
                .set_val("height", size.1)?
                .set_val("op_word_count", op_word_count)?;
            Ok(())
        },
        submissions,
    )?;
    Ok((state, out))
}

fn apply_pixels(
    renderer: &mut Renderer,
    input: Buffer,
    state: SpatialState,
    effects: &[PixelEffect],
    size: (u32, u32),
    submissions: &mut Vec<Submission>,
) -> Result<(SpatialState, Buffer), String> {
    let mut effects = effects.iter().filter(|e| !e.is_identity()).peekable();
    if effects.peek().is_none() {
        return Ok((state, input));
    }
    let (width, height) = size;
    let (baked, mut input) = materialize(renderer, input, state, size, submissions)?;
    let bytes = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(size_of::<u32>()))
        .ok_or("Effect buffer size overflow")?;
    let mut stages = Vec::new();
    for effect in effects {
        let output = renderer.allocate(bytes)?;
        let scratch_bytes = bytes
            .checked_mul(effect.scratch_words_per_pixel())
            .ok_or("Effect scratch size overflow")?;
        let scratch = (scratch_bytes != 0)
            .then(|| renderer.allocate(scratch_bytes))
            .transpose()?;
        for pass in effect.passes(width, height) {
            let extent = pass.dispatch_extent(width, height);
            let mut args = renderer.arguments(pass.kernel)?;
            for (name, value) in pass.arguments {
                match value {
                    Value::Buffer(slot) => {
                        let buf = match slot {
                            BufferSlot::Input => &input,
                            BufferSlot::Output => &output,
                            BufferSlot::Scratch => {
                                scratch.as_ref().expect("effect requires scratch")
                            }
                        };
                        args.set_buffer(name, buf)?;
                    }
                    Value::Bytes(packed) => {
                        args.set(name, packed.as_slice())?;
                    }
                }
            }
            stages.push((args, extent));
        }
        input = output;
    }
    if !stages.is_empty() {
        submissions.push(renderer.dispatch_batch_extents(stages.iter().map(|(a, e)| (a, *e)))?);
    }
    Ok((baked, input))
}
