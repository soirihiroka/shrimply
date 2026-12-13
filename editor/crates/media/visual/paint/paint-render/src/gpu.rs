use ika::draw::FillRule;
use ika::gpu::{canvas::Canvas, scene::Brush};
use lyon_path::Path;
use panko::Color;

use super::{
    PaintCache, PreparedPaintFrame, PreparedTexture, ResolvedPaintAppearance, ResolvedShakyPath,
    outline_path, prepare_fill_paths, prepare_stroke_paths, prepare_texture,
};

const MAX_DRAW_WORK: usize = 2 * 1024 * 1024;
const PATH_TOLERANCE: f32 = 0.25;

pub fn draw(
    cache: &mut PaintCache,
    canvas: &Canvas,
    frame: &PreparedPaintFrame,
    appearance: ResolvedPaintAppearance<'_>,
    effects: &[ResolvedShakyPath],
) -> Result<(), String> {
    let brushes = appearance
        .palette
        .iter()
        .map(|entry| {
            Ok((
                entry.color,
                entry
                    .texture
                    .as_ref()
                    .map(|texture| prepare_texture(cache, texture))
                    .transpose()?,
            ))
        })
        .collect::<Result<Vec<_>, String>>()?;
    let fills = prepare_fill_paths(cache, &frame.geometry);
    let strokes = prepare_stroke_paths(cache, &frame.outlines);
    if appearance.reveal.is_some_and(|reveal| {
        reveal.stroke_progress.len() != frame.geometry.centerlines.len()
            || reveal.fill_opacity.len() != frame.geometry.fills.len()
    }) {
        return Err("paint reveal does not match its frame".into());
    }

    let mut work = MAX_DRAW_WORK;
    let mut draw = |path: &Path, rule, color_index: usize, opacity| -> Result<(), String> {
        let (color, texture) = brushes
            .get(color_index)
            .ok_or("invalid paint palette index")?;
        let opacity = f32::clamp(opacity, 0., 1.);
        if opacity == 0. || color.a == 0 {
            return Ok(());
        }
        let path = ika::draw::shake(path, effects, &mut work)?;
        let mesh = ika::draw::tessellate(&path, None, rule, PATH_TOLERANCE, &mut work)?;
        if !mesh.indices.is_empty() {
            canvas.mesh(
                mesh,
                Brush::solid(Color::<f32>::from(color.alpha_multiply(opacity))),
                texture.as_ref().map(PreparedTexture::pattern),
            );
        }
        Ok(())
    };
    for (index, (fill, path)) in frame.geometry.fills.iter().zip(fills.iter()).enumerate() {
        let opacity = appearance
            .reveal
            .map_or(1., |reveal| reveal.fill_opacity[index]);
        draw(path, FillRule::EvenOdd, fill.color_index, opacity)?;
    }
    for (index, (centerline, (outline, path))) in frame
        .geometry
        .centerlines
        .iter()
        .zip(frame.outlines.outlines.iter().zip(strokes.iter()))
        .enumerate()
    {
        let progress = appearance
            .reveal
            .map_or(1., |reveal| reveal.stroke_progress[index]);
        if progress >= 1. {
            draw(path, FillRule::NonZero, outline.color_index, 1.)?;
        } else if progress > 0. {
            let partial = shrimply_paint_geometry::PreparedCenterline {
                stroke_id: centerline.stroke_id,
                width: centerline.width,
                color_index: centerline.color_index,
                stroke_points: shrimply_paint_geometry::partial_stroke_points(
                    &centerline.stroke_points,
                    progress,
                ),
                simulate_pressure: centerline.simulate_pressure,
                completed: false,
            };
            let outline = shrimply_paint_geometry::prepare_outline(&partial, &frame.stroke_options);
            draw(
                &outline_path(&outline.points),
                FillRule::NonZero,
                outline.color_index,
                1.,
            )?;
        }
    }
    Ok(())
}
