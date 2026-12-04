//! Translate parsed SVG into the same WebGPU draws as Ebi paths.
use crate::{
    Hit,
    draw::{Brush, Context, Drawing},
    geometry::{Rect, rect},
};
use ebi_data::media::svg;
use ika::draw::svg::{paints, path as lyon, transform as affine};
use panko::{Affine2, Vec2};
use std::sync::Arc;

pub(crate) fn draw(
    drawing: &mut Drawing<'_>,
    context: &Context,
    tree: &svg::Tree,
    bounds: Rect,
    opacity: f32,
    hit: Arc<Hit>,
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
    drawing.layer(&context, opacity, |drawing| {
        group(drawing, &context, tree.root(), &hit)
    })
}

fn group(
    drawing: &mut Drawing<'_>,
    context: &Context,
    group: &svg::Group,
    hit: &Arc<Hit>,
) -> Result<(), String> {
    if group.clip_path().is_some()
        || group.mask().is_some()
        || !group.filters().is_empty()
        || group.blend_mode() != svg::BlendMode::Normal
    {
        return Err("SVG clip paths, masks, filters and blend modes require a WebGPU effect that Ebi does not support".into());
    }
    drawing.layer(context, group.opacity().get(), |drawing| {
        for node in group.children() {
            match node {
                svg::Node::Group(child) => self::group(drawing, context, child, hit)?,
                svg::Node::Path(path) if path.is_visible() => {
                    draw_path(drawing, context, path, hit)?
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
) -> Result<(), String> {
    let mut context = context.clone();
    context.transform *= affine(path.abs_transform());
    if !context.transform.inverse().is_finite() {
        return Err("SVG path transform exceeds rendering range".into());
    }
    let bounds = path.data().bounds();
    let bounds = rect([bounds.left(), bounds.top(), bounds.right(), bounds.bottom()]);
    for paint in paints(path) {
        let draw = drawing.path_primitive(
            &context,
            bounds,
            brush(paint.paint)?,
            paint.opacity,
            Some(hit.clone()),
        );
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

fn brush(paint: &svg::Paint) -> Result<Brush, String> {
    let color = |color: svg::Color, a, offset| {
        [
            f32::from(color.red) / 255.,
            f32::from(color.green) / 255.,
            f32::from(color.blue) / 255.,
            a,
            offset,
        ]
    };
    match paint {
        svg::Paint::Color(solid) => Ok(Brush {
            axis: [0.; 3],
            stops: vec![color(*solid, 1., 0.)],
        }),
        svg::Paint::LinearGradient(gradient)
            if gradient.spread_method() == svg::SpreadMethod::Pad =>
        {
            let inverse = affine(gradient.transform()).inverse();
            if !inverse.is_finite() {
                return Err("SVG gradient transform exceeds rendering range".into());
            }
            Ok(Brush {
                axis: Brush::linear_axis(
                    Vec2::new(gradient.x1(), gradient.y1()),
                    Vec2::new(gradient.x2(), gradient.y2()),
                    inverse,
                ),
                stops: gradient
                    .stops()
                    .iter()
                    .map(|stop| color(stop.color(), stop.opacity().get(), stop.offset().get()))
                    .collect(),
            })
        }
        _ => {
            Err("SVG paint requires a WebGPU gradient or pattern that Ebi does not support".into())
        }
    }
}
