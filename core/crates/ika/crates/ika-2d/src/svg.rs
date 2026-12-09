//! Convert portable SVG path and transform data to Ika geometry.

use lyon_path::{FillRule, Path, math::point};
use panko::Affine2;
use std::borrow::Cow;
use usvg::tiny_skia_path as path;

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
            MoveTo(at) => {
                path.move_to(p(at));
            }
            LineTo(to) => {
                path.line_to(p(to));
            }
            QuadTo(control, to) => {
                path.quadratic_bezier_to(p(control), p(to));
            }
            CubicTo(a, b, to) => {
                path.cubic_bezier_to(p(a), p(b), p(to));
            }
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
                fill_rule: match fill.rule() {
                    usvg::FillRule::NonZero => FillRule::NonZero,
                    usvg::FillRule::EvenOdd => FillRule::EvenOdd,
                },
                paint: fill.paint(),
                opacity: fill.opacity().get(),
            })
        } else {
            let stroke = node.stroke()?;
            let path = node.data().stroke(&stroke.to_tiny_skia(), 1.)?;
            Some(Paint {
                path: Cow::Owned(path),
                fill_rule: FillRule::NonZero,
                paint: stroke.paint(),
                opacity: stroke.opacity().get(),
            })
        }
    })
}
