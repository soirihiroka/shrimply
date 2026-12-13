use crate::effects::{composite_into, rgba_counts};
use crate::gpu::{Buffer, Renderer, Submission};
use crate::sources::FrameCache;
use shrimply_project_document::project::CanvasSize;
use shrimply_visual_core::{
    generated::GeneratedFrame,
    layered_image::{self, LayerContent, Prepared},
};
use std::collections::HashMap;

pub(crate) type SourceCache = FrameCache<String, HashMap<usize, (Buffer, u64)>>;

pub(crate) fn composite(
    renderer: &mut Renderer,
    plan: &Prepared,
    sources: &mut SourceCache,
    submissions: &mut Vec<Submission>,
    mut render_svg: impl FnMut(
        &mut Renderer,
        &GeneratedFrame,
        &mut Vec<Submission>,
    ) -> Result<(Buffer, usize), String>,
) -> Result<Buffer, String> {
    let width = plan.document.width.max(1);
    let height = plan.document.height.max(1);
    let (pixel_count, output_count, byte_count) = rgba_counts((width, height), "Layered image")?;
    let pitch = u64::from(width) * size_of::<u32>() as u64;

    let cache = sources.get_or_try_insert(plan.source_key.clone(), || Ok(HashMap::new()))?;
    for index in plan
        .layers
        .iter()
        .flat_map(|layer| std::iter::once(layer.source).chain(layer.clipping_base.map(|(i, _)| i)))
    {
        if let std::collections::hash_map::Entry::Vacant(entry) = cache.entry(index) {
            let layer = plan
                .document
                .layers
                .get(index)
                .ok_or("Layered image plan references a missing source")?;
            let source = match &layer.content {
                LayerContent::Rgba(rgba) => {
                    if rgba.len() != byte_count {
                        return Err(format!(
                            "Layered image layer {} has {} RGBA bytes, expected {byte_count}",
                            layer.name,
                            rgba.len()
                        ));
                    }
                    (renderer.upload(rgba)?, pitch)
                }
                LayerContent::Svg(svg) => {
                    let frame = layered_image::svg_layer(svg.clone(), CanvasSize { width, height });
                    let (buffer, pitch) = render_svg(renderer, &frame, submissions)?;
                    (buffer, pitch as u64)
                }
            };
            entry.insert(source);
        }
    }

    let output = composite_into(renderer, &[], (width, height), 0, submissions)?;
    for layer in &plan.layers {
        let (source, source_pitch) = cache
            .get(&layer.source)
            .ok_or("Shared LayeredImage plan references a missing source layer")?;
        let clipping = layer
            .clipping_base
            .map(|(index, opacity)| {
                cache
                    .get(&index)
                    .map(|(buffer, pitch)| (buffer, *pitch, opacity))
                    .ok_or("Shared LayeredImage plan references a missing clipping base")
            })
            .transpose()?;
        let mut args = renderer.arguments("composite_layered_image_layer")?;
        args.set_buffer("source_buf", source)?
            .set_opt_buffer("clipping_base_buf", clipping.map(|(b, _, _)| b))?
            .set_val("params.source_pitch", *source_pitch as u32)?
            .set_val(
                "params.clipping_base_pitch",
                clipping.map_or(0u32, |(_, p, _)| p as u32),
            )?
            .set_val("params.width", width)?
            .set_val("params.opacity", layer.opacity)?
            .set_val(
                "params.clipping_base_opacity",
                clipping.map_or(1.0f32, |(_, _, o)| o),
            )?
            .set_val("params.noise_seed", layer.noise_seed)?
            .set_val("params.mode", layer.mode as u32)?
            .set_val("params.has_clipping_base", u32::from(clipping.is_some()))?
            .set_buffer("output", &output)?
            .set_val("output_count", output_count)?;
        submissions.push(renderer.dispatch(args, [pixel_count, 1, 1])?);
    }
    Ok(output)
}
