//! Convert portable SVG path and transform data to Ika geometry.

use lyon_path::{FillRule, Path, math::point};
use panko::Affine2;
use std::borrow::Cow;
use usvg::tiny_skia_path as path;

pub fn rect(r: usvg::Rect) -> crate::Rect {
    crate::rect([r.left(), r.top(), r.right(), r.bottom()])
}

pub fn fill_rule(rule: usvg::FillRule) -> FillRule {
    match rule {
        usvg::FillRule::NonZero => FillRule::NonZero,
        usvg::FillRule::EvenOdd => FillRule::EvenOdd,
    }
}

pub fn path_paints(node: &usvg::Path) -> impl Iterator<Item = &usvg::Paint> {
    node.fill()
        .map(usvg::Fill::paint)
        .into_iter()
        .chain(node.stroke().map(usvg::Stroke::paint))
}

pub fn transform(transform: usvg::Transform) -> Affine2 {
    Affine2::from_cols_array(&[
        transform.sx,
        transform.ky,
        transform.kx,
        transform.sy,
        transform.tx,
        transform.ty,
    ])
}

pub fn path(source: &path::Path) -> Path {
    use path::PathSegment::*;
    let mut path = Path::builder().with_svg();
    let p = |p: path::Point| point(p.x, p.y);
    for segment in source.segments() {
        match segment {
            MoveTo(at) => _ = path.move_to(p(at)),
            LineTo(to) => _ = path.line_to(p(to)),
            QuadTo(control, to) => _ = path.quadratic_bezier_to(p(control), p(to)),
            CubicTo(a, b, to) => _ = path.cubic_bezier_to(p(a), p(b), p(to)),
            Close => path.close(),
        }
    }
    path.build()
}

/// The ordered fills and expanded strokes of a normalized SVG path.
pub struct Paint<'a> {
    pub path: Cow<'a, path::Path>,
    pub fill_rule: FillRule,
    pub paint: &'a usvg::Paint,
    pub opacity: f32,
}

pub fn paints(node: &usvg::Path) -> impl Iterator<Item = Paint<'_>> {
    let order = match node.paint_order() {
        usvg::PaintOrder::FillAndStroke => [true, false],
        usvg::PaintOrder::StrokeAndFill => [false, true],
    };
    order.into_iter().filter_map(move |fill| {
        if fill {
            let fill = node.fill()?;
            Some(Paint {
                path: Cow::Borrowed(node.data()),
                fill_rule: fill_rule(fill.rule()),
                paint: fill.paint(),
                opacity: fill.opacity().get(),
            })
        } else {
            let stroke = node.stroke()?;
            let style = stroke.to_tiny_skia();
            // The stroker only expands geometry. Split the centerline before
            // expansion so each dash receives its own caps and joins.
            let dashed;
            let centerline = if let Some(dash) = &style.dash {
                dashed = node.data().dash(dash, 4.)?;
                &dashed
            } else {
                node.data()
            };
            let path = centerline.stroke(&style, 4.)?;
            Some(Paint {
                path: Cow::Owned(path),
                fill_rule: FillRule::NonZero,
                paint: stroke.paint(),
                opacity: stroke.opacity().get(),
            })
        }
    })
}
