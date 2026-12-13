use crate::gpu::{Buffer, Renderer, Submission};
use shrimply_preview_render_core::Layer;
use shrimply_render_core::Nv12LayerParams;
use shrimply_render_core::effects::{BufferSlot, PixelEffect, SpatialState};

pub(super) struct LayerResources<'a> {
    pub sources: &'a mut crate::sources::Sources,
    pub external_masks: &'a [(
        shrimply_visual_core::raster_modifiers::ExternalDependency,
        Buffer,
    )],
    pub canvas_size: (u32, u32),
    pub sam2_target: Option<&'a shrimply_visual_core::sam2::analysis::AnalysisTarget>,
    pub sam2_proxy: &'a mut Option<Buffer>,
}

pub(super) fn alloc_rgba(
    renderer: &Renderer,
    (width, height): (u32, u32),
    label: &str,
) -> Result<(usize, u64, Buffer), String> {
    let count = usize::try_from(u64::from(width) * u64::from(height))
        .map_err(|_| format!("{label} canvas is too large"))?;
    let output_count = u64::try_from(count).map_err(|_| format!("{label} canvas is too large"))?;
    let output = renderer.allocate(
        count
            .checked_mul(size_of::<u32>())
            .ok_or_else(|| format!("{label} output size overflow"))?,
    )?;
    Ok((count, output_count, output))
}

/// SAFETY: `T` must be a plain primitive or tightly packed `#[repr(C)]` type without padding.
pub(super) unsafe fn upload_pod<T: Copy>(
    renderer: &Renderer,
    slice: &[T],
) -> Result<Buffer, String> {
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
    let (buffer, submission) = renderer
        .composite_buffers(&[(source, input)], size.0, size.1, 0)?
        .into_parts();
    submissions.push(submission);
    Ok((baked, buffer))
}

pub(super) fn apply_layer(
    renderer: &mut Renderer,
    layer: &Layer,
    (parameters, mut buffer): (Nv12LayerParams, Buffer),
    resources: LayerResources<'_>,
    submissions: &mut Vec<Submission>,
) -> Result<(Nv12LayerParams, Buffer), String> {
    let mut state = SpatialState {
        parameters,
        transform: layer.transform,
        texture_edges: [0.0; 4],
        modifier_crop: [0.0; 4],
        modifier_crop_pixels: [0.0; 4],
    };
    if let Some(stabilization) = &layer.stabilization {
        (state, buffer) = apply_stabilization(
            renderer,
            buffer,
            state,
            stabilization,
            layer.render_size,
            submissions,
        )?;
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
        params.rgba_pitch = params.source_width as usize * size_of::<u32>();
        params.inverse = shrimply_render_core::math::Mat3::IDENTITY;
        params.sample_method = mask.sampling;
        let (mask_buffer, submission) = renderer
            .composite_buffers(&[(params, mask_buffer)], mask.size.0, mask.size.1, 0)?
            .into_parts();
        submissions.push(submission);
        buffer = super::alpha_mask::video(
            renderer,
            buffer,
            (
                state.parameters.source_width,
                state.parameters.source_height,
            ),
            mask_buffer,
            mask.size,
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
        let (blurred, submission) = renderer
            .composite_buffers_with_transforms(
                &[(motion.source, buffer)],
                layer.render_size.0,
                layer.render_size.1,
                0,
                &motion.inverses,
            )?
            .into_parts();
        submissions.push(submission);
        (state, buffer) = (motion.baked, blurred);
    }
    for transition in &layer.transitions {
        state.transform = transition.transform * state.transform;
        if let Some(effect) = transition.effect {
            use shrimply_visual_core::transition::RasterTransition;
            (state, buffer) = match effect {
                RasterTransition::Pixel(effect) => apply(
                    renderer,
                    buffer,
                    state,
                    std::slice::from_ref(&effect),
                    layer.render_size,
                    submissions,
                )?,
                RasterTransition::Origami(effect) => apply_origami(
                    renderer,
                    buffer,
                    state,
                    effect,
                    layer.render_size,
                    submissions,
                )?,
            };
        }
    }
    state.transform = layer.output_transform * state.transform;
    if let Some(mask) = &layer.alpha_mask {
        buffer = super::alpha_mask::apply(
            renderer,
            buffer,
            (
                state.parameters.source_width,
                state.parameters.source_height,
            ),
            mask,
            submissions,
        )?;
    }
    Ok((state.sampled(), buffer))
}

fn apply_stabilization(
    renderer: &mut Renderer,
    input: Buffer,
    state: SpatialState,
    warp: &shrimply_visual_core::stabilization::StabilizationWarp,
    size: (u32, u32),
    submissions: &mut Vec<Submission>,
) -> Result<(SpatialState, Buffer), String> {
    let (width, height) = size;
    let (source, baked) = state.materialization(size);
    let (input, submission) = renderer
        .composite_buffers(&[(source, input)], width, height, 0)?
        .into_parts();
    submissions.push(submission);
    match warp {
        shrimply_visual_core::stabilization::StabilizationWarp::Affine(source_transform) => {
            let (count, output_count, output) = alloc_rgba(renderer, size, "Stabilization")?;
            let mut args = renderer.arguments("affine_stabilization")?;
            args.set("params.input", &input.address().to_ne_bytes())?
                .set("params.width", &width.to_ne_bytes())?
                .set("params.height", &height.to_ne_bytes())?
                .set_matrix3("params.source_transform", *source_transform)?
                .set("out", &output.address().to_ne_bytes())?
                .set("out_len", &output_count.to_ne_bytes())?;
            submissions.push(unsafe {
                renderer.dispatch(args, vec![input, output.clone()], [count, 1, 1])
            }?);
            Ok((baked, output))
        }
        shrimply_visual_core::stabilization::StabilizationWarp::Mesh {
            grid_width,
            grid_height,
            source_offsets,
        } => {
            let offsets: Vec<_> = source_offsets.iter().map(|o| o.to_array()).collect();
            let (output, submission) =
                renderer.mesh_flow(input, width, height, *grid_width, *grid_height, &offsets)?;
            submissions.push(submission);
            Ok((baked, output))
        }
    }
}

fn apply_origami(
    renderer: &mut Renderer,
    input: Buffer,
    state: SpatialState,
    effect: shrimply_visual_core::transition::Origami,
    size: (u32, u32),
    submissions: &mut Vec<Submission>,
) -> Result<(SpatialState, Buffer), String> {
    let (width, height) = size;
    let (state, input) = materialize(renderer, input, state, size, submissions)?;
    let vertices = panko_media::origami_mesh_vertices(
        width,
        height,
        effect.grid,
        effect.visibility,
        effect.depth,
        effect.direction_degrees,
    );
    let vertices = unsafe { upload_pod(renderer, &vertices) }?;
    let (count, output_count, output) = alloc_rgba(renderer, size, "Origami")?;
    let mut args = renderer.arguments("origami_transition")?;
    args.set("input", &input.address().to_ne_bytes())?
        .set("width", &width.to_ne_bytes())?
        .set("height", &height.to_ne_bytes())?
        .set("output", &output.address().to_ne_bytes())?
        .set("output_count", &output_count.to_ne_bytes())?
        .set("vertices", &vertices.address().to_ne_bytes())?
        .set("grid", &effect.grid.to_ne_bytes())?
        .set("visibility", &effect.visibility.to_ne_bytes())?;
    submissions.push(unsafe {
        renderer.dispatch(args, vec![input, output.clone(), vertices], [count, 1, 1])
    }?);
    Ok((state, output))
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
        external_masks,
        canvas_size,
        sam2_target,
        sam2_proxy,
    } = resources;
    let size = layer.render_size;
    use shrimply_visual_core::raster_modifiers::Operation;
    for modifier in &layer.effects {
        let original = modifier
            .alpha_mask
            .as_ref()
            .map(|_| super::alpha_mask::Branch {
                buffer: input.clone(),
                state,
            });
        if !modifier.operation.apply_spatial(&mut state) {
            (state, input) = match &modifier.operation {
                Operation::Pixel(effect) => apply(
                    renderer,
                    input,
                    state,
                    std::slice::from_ref(effect),
                    size,
                    submissions,
                )?,
                Operation::Dithering(effect) => {
                    apply_dithering(renderer, input, state, effect, size, submissions)?
                }
                Operation::ColorGrading(effect) => {
                    apply_color_grading(renderer, sources, input, state, effect, size, submissions)?
                }
                Operation::Sam2Mask(effect) if sam2_target == Some(&effect.target) => {
                    let (state, input) = materialize(renderer, input, state, size, submissions)?;
                    if sam2_proxy.is_none() {
                        *sam2_proxy = Some(capture_sam2_proxy(
                            renderer,
                            &input,
                            size.0,
                            size.1,
                            submissions,
                        )?);
                    }
                    (state, input)
                }
                Operation::Sam2Mask(effect) => {
                    apply_sam2_mask(renderer, input, state, effect, size, submissions)?
                }
                Operation::TransparentFillMask(effect) => {
                    apply_transparent_fill_mask(renderer, input, state, effect, size, submissions)?
                }
                Operation::Mask(effect) => apply_external_mask(
                    renderer,
                    input,
                    state,
                    effect,
                    external_masks,
                    canvas_size,
                    layer.output_transform,
                    submissions,
                )?,
                Operation::Transform(_)
                | Operation::Opacity(_)
                | Operation::Sampling(_)
                | Operation::TextureBounds { .. }
                | Operation::CropPercentage(_)
                | Operation::CropPixels(_)
                | Operation::RasterBoundary => unreachable!("spatial operation was applied"),
            };
        }
        if let Some(original) = original {
            (state, input) = super::alpha_mask::combine(
                renderer,
                original,
                super::alpha_mask::Branch {
                    buffer: input,
                    state,
                },
                modifier.alpha_mask.as_ref().expect("masked modifier"),
                size,
                submissions,
            )?;
        }
    }
    Ok((state, input))
}

#[allow(clippy::too_many_arguments)]
fn apply_external_mask(
    renderer: &mut Renderer,
    input: Buffer,
    state: SpatialState,
    effect: &shrimply_visual_core::raster_modifiers::ExternalMask,
    frames: &[(
        shrimply_visual_core::raster_modifiers::ExternalDependency,
        Buffer,
    )],
    mask_size: (u32, u32),
    output_transform: shrimply_render_core::math::Mat3,
    submissions: &mut Vec<Submission>,
) -> Result<(SpatialState, Buffer), String> {
    let width = state.parameters.source_width;
    let height = state.parameters.source_height;
    let (count, output_count, output) = alloc_rgba(renderer, (width, height), "Mask")?;
    let mask = effect.source.as_ref().and_then(|source| {
        frames
            .iter()
            .find(|(dependency, _)| dependency == source)
            .map(|(_, buffer)| buffer)
    });
    let mut args = renderer.arguments("mask")?;
    args.set("input", &input.address().to_ne_bytes())?
        .set(
            "params.mask",
            &mask.map_or(0, Buffer::address).to_ne_bytes(),
        )?
        .set("params.input_width", &width.to_ne_bytes())?
        .set("params.mask_width", &mask_size.0.to_ne_bytes())?
        .set("params.mask_height", &mask_size.1.to_ne_bytes())?
        .set_matrix3("params.transform", output_transform * state.transform)?
        .set("params.luminance", &[u8::from(effect.luminance)])?
        .set("params.invert", &[u8::from(effect.invert)])?
        .set("output", &output.address().to_ne_bytes())?
        .set("output_count", &output_count.to_ne_bytes())?;
    let mut resources = vec![input, output.clone()];
    resources.extend(mask.cloned());
    submissions.push(unsafe { renderer.dispatch(args, resources, [count, 1, 1]) }?);
    Ok((state, output))
}

fn capture_sam2_proxy(
    renderer: &mut Renderer,
    input: &Buffer,
    input_width: u32,
    input_height: u32,
    submissions: &mut Vec<Submission>,
) -> Result<Buffer, String> {
    if input_width == 0 || input_height == 0 {
        return Err("SAM2 proxy source dimensions must be nonzero".into());
    }
    let side = shrimply_visual_core::sam2::MODEL_SIZE;
    let (count, _, output) = alloc_rgba(renderer, (side, side), "SAM2 proxy")?;
    let mut args = renderer.arguments("sam2_proxy")?;
    args.set("input", &input.address().to_ne_bytes())?
        .set("output", &output.address().to_ne_bytes())?
        .set("params.input_width", &input_width.to_ne_bytes())?
        .set("params.input_height", &input_height.to_ne_bytes())?
        .set("params.model_size", &side.to_ne_bytes())?;
    submissions.push(unsafe {
        renderer.dispatch(args, vec![input.clone(), output.clone()], [count, 1, 1])
    }?);
    Ok(output)
}

fn apply_sam2_mask(
    renderer: &mut Renderer,
    input: Buffer,
    state: SpatialState,
    effect: &shrimply_visual_core::sam2::ResolvedMask,
    size: (u32, u32),
    submissions: &mut Vec<Submission>,
) -> Result<(SpatialState, Buffer), String> {
    let Some(mask) = &effect.mask else {
        return Ok((state, input));
    };
    let mask_size = shrimply_visual_core::sam2::MASK_SIZE;
    let expected = usize::try_from(mask_size)
        .ok()
        .and_then(|side| side.checked_mul(side))
        .ok_or("SAM2 mask dimensions overflow")?;
    if mask.len() != expected {
        return Err(format!(
            "SAM2 mask has {} samples; expected {expected}",
            mask.len()
        ));
    }
    let (state, input) = materialize(renderer, input, state, size, submissions)?;
    let mask = unsafe { upload_pod(renderer, mask) }?;
    let (count, output_count, output) = alloc_rgba(renderer, size, "SAM2")?;
    let mut args = renderer.arguments("sam2_apply_mask")?;
    args.set("input", &input.address().to_ne_bytes())?
        .set("masks", &mask.address().to_ne_bytes())?
        .set("output", &output.address().to_ne_bytes())?
        .set("output_count", &output_count.to_ne_bytes())?
        .set("params.output_width", &size.0.to_ne_bytes())?
        .set("params.output_height", &size.1.to_ne_bytes())?
        .set("params.mask_size", &mask_size.to_ne_bytes())?
        .set("params.threshold", &effect.threshold.to_ne_bytes())?
        .set("params.softness", &effect.softness.to_ne_bytes())?
        .set(
            "params.quantization_scale",
            &shrimply_visual_core::sam2::MASK_LOGIT_QUANTIZATION_SCALE.to_ne_bytes(),
        )?
        .set("params.invert", &[u8::from(effect.invert)])?;
    submissions.push(unsafe {
        renderer.dispatch(args, vec![input, mask, output.clone()], [count, 1, 1])
    }?);
    Ok((state, output))
}

fn apply_transparent_fill_mask(
    renderer: &mut Renderer,
    input: Buffer,
    state: SpatialState,
    effect: &shrimply_visual_core::transparent_fill::ResolvedMask,
    size: (u32, u32),
    submissions: &mut Vec<Submission>,
) -> Result<(SpatialState, Buffer), String> {
    let Some(mask) = &effect.mask else {
        return Ok((state, input));
    };
    let stride = size.0.div_ceil(u8::BITS);
    let expected = usize::try_from(stride)
        .ok()
        .and_then(|s| usize::try_from(size.1).ok().and_then(|h| s.checked_mul(h)))
        .ok_or("Transparent Fill mask dimensions overflow")?;
    if mask.len() != expected {
        return Err(format!(
            "Transparent Fill mask has {} bytes; expected {expected}",
            mask.len()
        ));
    }
    let (state, input) = materialize(renderer, input, state, size, submissions)?;
    let mask = renderer.upload(mask)?;
    let (count, output_count, output) = alloc_rgba(renderer, size, "Transparent Fill")?;
    let mut args = renderer.arguments("transparent_fill_apply_mask")?;
    args.set("input", &input.address().to_ne_bytes())?
        .set("mask_bits", &mask.address().to_ne_bytes())?
        .set("output", &output.address().to_ne_bytes())?
        .set("output_count", &output_count.to_ne_bytes())?
        .set("params.width", &size.0.to_ne_bytes())?
        .set("params.height", &size.1.to_ne_bytes())?
        .set("params.stride", &stride.to_ne_bytes())?;
    submissions.push(unsafe {
        renderer.dispatch(args, vec![input, mask, output.clone()], [count, 1, 1])
    }?);
    Ok((state, output))
}

fn apply_dithering(
    renderer: &mut Renderer,
    input: Buffer,
    state: SpatialState,
    effect: &shrimply_visual_core::raster_modifiers::Dithering,
    size: (u32, u32),
    submissions: &mut Vec<Submission>,
) -> Result<(SpatialState, Buffer), String> {
    let (state, input) = materialize(renderer, input, state, size, submissions)?;
    let (count, output_count, output) = alloc_rgba(renderer, size, "Dithering")?;
    let palette = (!effect.palette.is_empty())
        .then(|| unsafe { upload_pod(renderer, &effect.palette) })
        .transpose()?;
    let palette_len =
        u32::try_from(effect.palette.len()).map_err(|_| "Dithering palette is too large")?;
    let mut args = renderer.arguments("dithering")?;
    args.set("input", &input.address().to_ne_bytes())?
        .set("width", &size.0.to_ne_bytes())?
        .set("out", &output.address().to_ne_bytes())?
        .set("out_len", &output_count.to_ne_bytes())?
        .set(
            "params.palette",
            &palette.as_ref().map_or(0, Buffer::address).to_ne_bytes(),
        )?
        .set("params.levels", &effect.levels.to_ne_bytes())?
        .set("params.amount", &effect.amount.to_ne_bytes())?
        .set("params.palette_len", &palette_len.to_ne_bytes())?
        .set("params.pattern", &(effect.pattern as u32).to_ne_bytes())?
        .set(
            "params.color_mode",
            &(effect.color_mode as u32).to_ne_bytes(),
        )?;
    let mut resources = vec![input, output.clone()];
    resources.extend(palette);
    submissions.push(unsafe { renderer.dispatch(args, resources, [count, 1, 1]) }?);
    Ok((state, output))
}

fn apply_color_grading(
    renderer: &mut Renderer,
    sources: &mut crate::sources::Sources,
    input: Buffer,
    state: SpatialState,
    effect: &shrimply_render_core::ColorGradingSpec,
    size: (u32, u32),
    submissions: &mut Vec<Submission>,
) -> Result<(SpatialState, Buffer), String> {
    let (state, input) = materialize(renderer, input, state, size, submissions)?;
    let (_, _, output) = alloc_rgba(renderer, size, "Color grading")?;
    let lut_buf = effect
        .lut
        .as_ref()
        .map(|lut| sources.lut(renderer, lut))
        .transpose()?;
    let wb = effect.wb_gains();
    let (lut_size, lut_is_3d, dmin, dinv) = effect.lut_layout();
    let mut args = renderer.arguments("color_grading")?;
    args.set("input", &input.address().to_ne_bytes())?
        .set("out", &output.address().to_ne_bytes())?
        .set("width", &size.0.to_ne_bytes())?
        .set("height", &size.1.to_ne_bytes())?
        .set(
            "lut_data",
            &lut_buf.as_ref().map_or(0, Buffer::address).to_ne_bytes(),
        )?;
    for (field, value) in [
        ("settings.exposure", effect.exposure),
        ("settings.highlight_recovery", effect.highlight_recovery),
        ("settings.contrast", effect.contrast),
        ("settings.midpoint", effect.midpoint),
        ("settings.highlights", effect.highlights),
        ("settings.shadows", effect.shadows),
        ("settings.saturation", effect.saturation),
        ("settings.lut_intensity", effect.lut_intensity),
        ("settings.wb_r", wb[0]),
        ("settings.wb_g", wb[1]),
        ("settings.wb_b", wb[2]),
        ("settings.lut_domain_min_r", dmin[0]),
        ("settings.lut_domain_min_g", dmin[1]),
        ("settings.lut_domain_min_b", dmin[2]),
        ("settings.lut_domain_inv_r", dinv[0]),
        ("settings.lut_domain_inv_g", dinv[1]),
        ("settings.lut_domain_inv_b", dinv[2]),
        ("settings.hue_shift", effect.hue_shift),
        ("settings.vibrance", effect.vibrance),
        ("settings.mix", effect.mix),
        ("settings.hue_center", effect.hue_center),
        ("settings.hue_range", effect.hue_range),
        ("settings.luma_min", effect.luma_min),
        ("settings.luma_max", effect.luma_max),
    ] {
        args.set(field, &value.to_ne_bytes())?;
    }
    for (field, value) in [
        ("settings.input_transfer", effect.input_transfer as u32),
        ("settings.output_transfer", effect.output_transfer as u32),
        ("settings.lut_size", lut_size),
        ("settings.lut_is_3d", lut_is_3d),
        ("settings.input_gamut", effect.input_gamut as u32),
        ("settings.output_gamut", effect.output_gamut as u32),
        (
            "settings.lut_before_grade",
            u32::from(effect.lut_before_grade),
        ),
    ] {
        args.set(field, &value.to_ne_bytes())?;
    }
    for (field, [r, g, b]) in [
        ("settings.lift", effect.lift),
        ("settings.gamma", effect.gamma),
        ("settings.gain", effect.gain),
        ("settings.offset", effect.offset),
    ] {
        args.set(field, [r, g, b, 0.0].map(f32::to_ne_bytes).as_flattened())?;
    }
    let mut resources = vec![input, output.clone()];
    resources.extend(lut_buf);
    submissions.push(unsafe {
        renderer.dispatch(args, resources, [size.0 as usize, size.1 as usize, 1])
    }?);
    Ok((state, output))
}

fn subfield<'a>(buf: &'a mut String, prefix: &str, field: &str) -> &'a str {
    buf.clear();
    buf.push_str(prefix);
    buf.push('.');
    buf.push_str(field);
    buf.as_str()
}

fn apply(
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
    let mut resources = vec![input.clone()];
    let mut name_buf = String::new();
    for effect in effects {
        let output = renderer.allocate(bytes)?;
        let scratch_bytes = bytes
            .checked_mul(effect.scratch_words_per_pixel())
            .ok_or("Effect scratch size overflow")?;
        let scratch = (scratch_bytes != 0)
            .then(|| renderer.allocate(scratch_bytes))
            .transpose()?;
        resources.push(output.clone());
        resources.extend(scratch.iter().cloned());
        for pass in effect.passes(width, height) {
            let extent = pass.dispatch_extent(width, height);
            let mut args = renderer.arguments(pass.kernel)?;
            for (name, value) in pass.arguments {
                match value {
                    shrimply_render_core::effects::Value::ChannelMixer(matrix) => {
                        args.set_matrix3(subfield(&mut name_buf, name, "matrix"), matrix)?;
                    }
                    shrimply_render_core::effects::Value::CornerPin {
                        parameters,
                        width,
                        height,
                    } => {
                        let corners = parameters.corners.map(|c| c.to_array());
                        let corners = corners.as_flattened();
                        let mut corner_bytes = [0u8; 32];
                        for (dst, &val) in
                            corner_bytes.as_chunks_mut::<4>().0.iter_mut().zip(corners)
                        {
                            *dst = val.to_ne_bytes();
                        }
                        args.set(subfield(&mut name_buf, name, "corners"), &corner_bytes)?
                            .set(
                                subfield(&mut name_buf, name, "input"),
                                &input.address().to_ne_bytes(),
                            )?
                            .set(subfield(&mut name_buf, name, "width"), &width.to_ne_bytes())?
                            .set(
                                subfield(&mut name_buf, name, "height"),
                                &height.to_ne_bytes(),
                            )?
                            .set_matrix3(
                                subfield(&mut name_buf, name, "inverse_homography"),
                                parameters.inverse_homography,
                            )?
                            .set(
                                subfield(&mut name_buf, name, "perspective"),
                                &parameters.perspective.to_ne_bytes(),
                            )?;
                    }
                    other => {
                        let bytes = other.bytes(|slot| match slot {
                            BufferSlot::Input => input.address(),
                            BufferSlot::Output => output.address(),
                            BufferSlot::Scratch => {
                                scratch.as_ref().expect("effect requires scratch").address()
                            }
                        });
                        args.set(name, &bytes)?;
                    }
                }
            }
            stages.push((args, extent));
        }
        input = output;
    }
    if !stages.is_empty() {
        submissions.push(unsafe {
            renderer.dispatch_batch_extents(
                stages.iter().map(|(args, extent)| (args, *extent)),
                resources,
            )
        }?);
    }
    Ok((baked, input))
}
