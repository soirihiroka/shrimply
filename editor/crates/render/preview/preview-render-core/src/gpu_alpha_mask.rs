use crate::gpu::{Buffer, Renderer, Submission};
use shrimply_render_core::math::{Mat3, Vec2};
use shrimply_visual_core::alpha_mask::ResolvedShapeAlphaMask;

pub(super) fn video(
    renderer: &mut Renderer,
    input: Buffer,
    input_size: (u32, u32),
    mask: Buffer,
    mask_size: (u32, u32),
    submissions: &mut Vec<Submission>,
) -> Result<Buffer, String> {
    let (count, output_count, output) =
        super::effects::alloc_rgba(renderer, input_size, "Video mask")?;
    let mut args = renderer.arguments("alpha_mask")?;
    args.set("input", &input.address().to_ne_bytes())?
        .set("output", &output.address().to_ne_bytes())?
        .set("output_count", &output_count.to_ne_bytes())?
        .set("params.mask", &mask.address().to_ne_bytes())?
        .set("params.input_width", &input_size.0.to_ne_bytes())?
        .set("params.input_height", &input_size.1.to_ne_bytes())?
        .set("params.mask_width", &mask_size.0.to_ne_bytes())?
        .set("params.mask_height", &mask_size.1.to_ne_bytes())?;
    submissions.push(unsafe {
        renderer.dispatch(args, vec![input, mask, output.clone()], [count, 1, 1])
    }?);
    Ok(output)
}

/// Preserves current raster dimensions and caller's spatial state; remaining transforms sample afterward.
pub(super) fn apply(
    renderer: &mut Renderer,
    input: Buffer,
    size: (u32, u32),
    mask: &ResolvedShapeAlphaMask,
    submissions: &mut Vec<Submission>,
) -> Result<Buffer, String> {
    dispatch(
        renderer,
        input,
        None,
        size,
        Mat3::IDENTITY,
        Vec2::new(size.0 as f32, size.1 as f32),
        mask,
        submissions,
    )
}

pub(super) struct Branch {
    pub buffer: Buffer,
    pub state: shrimply_render_core::effects::SpatialState,
}

pub(super) fn combine(
    renderer: &mut Renderer,
    original: Branch,
    affected: Branch,
    mask: &ResolvedShapeAlphaMask,
    size: (u32, u32),
    submissions: &mut Vec<Submission>,
) -> Result<(shrimply_render_core::effects::SpatialState, Buffer), String> {
    let local_size = Vec2::new(
        original.state.parameters.source_width as f32,
        original.state.parameters.source_height as f32,
    );
    let opacity = original.state.parameters.opacity;
    let plan = shrimply_visual_core::alpha_mask::branch(
        original.state.transform,
        opacity,
        affected.state.parameters.opacity,
    )?;
    let (_, mut parameters) =
        shrimply_render_core::effects::materialization(affected.state.parameters, size.0, size.1);
    parameters.opacity = opacity;
    let mut render = |branch: Branch, opacity| -> Result<Buffer, String> {
        let mut state = branch.state;
        state.parameters.opacity = opacity;
        state.parameters.blend_mode = shrimply_render_core::LayerBlendMode::Normal;
        let (buffer, submission) = renderer
            .composite_buffers(&[(state.sampled(), branch.buffer)], size.0, size.1, 0)?
            .into_parts();
        submissions.push(submission);
        Ok(buffer)
    };
    let base = render(original, 1.0)?;
    let input = render(affected, plan.affected_opacity)?;
    let output = dispatch(
        renderer,
        input,
        Some(base),
        size,
        plan.canvas_to_local,
        local_size,
        mask,
        submissions,
    )?;
    Ok((
        shrimply_render_core::effects::SpatialState {
            parameters,
            transform: Mat3::IDENTITY,
            texture_edges: [0.0; 4],
            modifier_crop: [0.0; 4],
            modifier_crop_pixels: [0.0; 4],
        },
        output,
    ))
}

#[allow(clippy::too_many_arguments)]
fn dispatch(
    renderer: &mut Renderer,
    input: Buffer,
    base: Option<Buffer>,
    size: (u32, u32),
    canvas_to_local: Mat3,
    local_size: Vec2,
    mask: &ResolvedShapeAlphaMask,
    submissions: &mut Vec<Submission>,
) -> Result<Buffer, String> {
    let (count, output_count, output) = super::effects::alloc_rgba(renderer, size, "Shape mask")?;
    let vertices = (!mask.vertices.is_empty())
        .then(|| {
            let coords: Vec<[f32; 2]> = mask.vertices.iter().map(|p| p.to_array()).collect();
            unsafe { super::effects::upload_pod(renderer, coords.as_flattened()) }
        })
        .transpose()?;
    let vertex_count = u32::try_from(mask.vertices.len())
        .map_err(|_| "Shape mask has too many polygon vertices")?;
    let mut args = renderer.arguments("shape_alpha_mask")?;
    args.set("input", &input.address().to_ne_bytes())?
        .set("output", &output.address().to_ne_bytes())?
        .set("output_count", &output_count.to_ne_bytes())?
        .set(
            "params.base",
            &base.as_ref().map_or(0, Buffer::address).to_ne_bytes(),
        )?
        .set("params.input_width", &size.0.to_ne_bytes())?
        .set_matrix3("params.canvas_to_local", canvas_to_local)?
        .set("params.local_width", &local_size.x.to_ne_bytes())?
        .set("params.local_height", &local_size.y.to_ne_bytes())?
        .set(
            "params.center",
            mask.center.to_array().map(f32::to_ne_bytes).as_flattened(),
        )?
        .set(
            "params.size",
            mask.size.to_array().map(f32::to_ne_bytes).as_flattened(),
        )?
        .set(
            "params.rotation_degrees",
            &mask.rotation_degrees.to_ne_bytes(),
        )?
        .set("params.feather", &mask.feather.to_ne_bytes())?
        .set("params.rounding", &mask.rounding.to_ne_bytes())?
        .set("params.shape", &(mask.shape as u32).to_ne_bytes())?
        .set(
            "params.vertices",
            &vertices.as_ref().map_or(0, Buffer::address).to_ne_bytes(),
        )?
        .set("params.vertex_count", &vertex_count.to_ne_bytes())?
        .set("params.invert", &[u8::from(mask.invert)])?;
    let mut resources = vec![input, output.clone()];
    resources.extend(base);
    resources.extend(vertices);
    submissions.push(unsafe { renderer.dispatch(args, resources, [count, 1, 1]) }?);
    Ok(output)
}
