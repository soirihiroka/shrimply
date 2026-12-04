//! Translate parsed SVG into the same WebGPU draws as Ebi paths.
use crate::{
    Hit,
    draw::{Brush, Context, Drawing, brush_for_paint},
    geometry::{Rect, rect},
};
use ebi_core::Paint;
use ebi_data::media::svg;
use ika::{
    draw::svg::{paints, path as lyon, transform as affine},
    svg_brush::brush,
};
use panko::{Affine2, Vec2};
use std::sync::Arc;

pub(crate) fn draw(
    drawing: &mut Drawing<'_>,
    context: &Context,
    tree: &svg::Tree,
    bounds: Rect,
    mut opacity: f32,
    hit: Arc<Hit>,
    fill: Option<&Paint>,
) -> Result<(), String> {
    let mut context = context.clone();
    let size = tree.size();
    context.transform *= Affine2::from_scale_angle_translation(
        Vec2::new(
            bounds.width() / size.width(),
            bounds.height() / size.height(),
        ),
        0.,
        Vec2::new(bounds.min.x, bounds.min.y),
    );
    let fill = match fill {
        Some(Paint::Solid(color)) => {
            let [r, g, b, a] = color.srgba()?;
            opacity *= a;
            Some(IconFill::Solid(panko::Color::from_rgb(r, g, b)))
        }
        Some(paint) => Some(IconFill::Gradient(
            paint,
            rect([0., 0., size.width(), size.height()]),
        )),
        None => None,
    };
    if opacity <= 0. {
        return Ok(());
    }
    drawing.layer(&context, opacity, |drawing| {
        group(drawing, &context, tree.root(), &hit, fill)
    })
}

#[derive(Clone, Copy)]
enum IconFill<'a> {
    Solid(panko::Color),
    Gradient(&'a Paint, Rect),
}

fn group(
    drawing: &mut Drawing<'_>,
    context: &Context,
    group: &svg::Group,
    hit: &Arc<Hit>,
    fill: Option<IconFill<'_>>,
) -> Result<(), String> {
    if ebi_core::media::svg_group_has_effects(group) {
        return Err("SVG clip paths, masks, filters and blend modes require a WebGPU effect that Ebi does not support".into());
    }
    drawing.layer(context, group.opacity().get(), |drawing| {
        for node in group.children() {
            match node {
                svg::Node::Group(child) => self::group(drawing, context, child, hit, fill)?,
                svg::Node::Path(path) if path.is_visible() => {
                    draw_path(drawing, context, path, hit, fill)?
                }
                svg::Node::Image(image) if image.is_visible() => {
                    let mut context = context.clone();
                    context.transform *= affine(image.abs_transform());
                    let size = image.size();
                    let bounds = rect([0., 0., size.width(), size.height()]);
                    match image.kind() {
                        svg::ImageKind::SVG(tree) => self::draw(
                            drawing,
                            &context.clipped(bounds),
                            tree,
                            bounds,
                            1.,
                            hit.clone(),
                            None,
                        )?,
                        svg::ImageKind::PNG(bytes) | svg::ImageKind::JPEG(bytes) => {
                            let image =
                                ebi_data::texture::decode(bytes, ebi_data::Limits::default())?;
                            drawing.image(
                                &context,
                                crate::draw::Image::Bitmap(image),
                                bounds,
                                1.,
                                hit.clone(),
                            )?;
                        }
                        svg::ImageKind::GIF(_) | svg::ImageKind::WEBP(_) => {
                            return Err("SVG embedded still images require PNG or JPEG".into());
                        }
                    }
                }
                svg::Node::Text(_) => {
                    return Err("SVG text must be converted to paths before loading".into());
                }
                _ => (),
            }
        }
        Ok(())
    })
}

fn draw_path(
    drawing: &mut Drawing<'_>,
    context: &Context,
    path: &svg::Path,
    hit: &Arc<Hit>,
    fill: Option<IconFill<'_>>,
) -> Result<(), String> {
    let mut context = context.clone();
    let transform = affine(path.abs_transform());
    context.transform *= transform;
    if !context.transform.inverse().is_finite() {
        return Err("SVG path transform exceeds rendering range".into());
    }
    let bounds = path.data().bounds();
    let bounds = rect([bounds.left(), bounds.top(), bounds.right(), bounds.bottom()]);
    for paint in paints(path) {
        let brush = match fill {
            Some(IconFill::Solid(color)) => Brush::solid(color),
            Some(IconFill::Gradient(paint, frame)) => brush_for_paint(paint, frame, transform)?,
            None => brush(paint.paint)?,
        };
        let draw =
            drawing.path_primitive(&context, bounds, brush, paint.opacity, Some(hit.clone()));
        drawing.paint_path(
            &context,
            &lyon(&paint.path),
            None,
            paint.fill_rule,
            draw,
            None,
        )?;
    }
    Ok(())
}
