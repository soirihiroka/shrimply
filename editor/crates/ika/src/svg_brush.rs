//! Share normalized SVG paints between Ika geometry and scene adapters.

use crate::{
    draw::svg::transform,
    gpu::scene::{Brush, Spread},
};
use panko::{Affine2, Color, Vec2};

pub(crate) fn svg_color(color: usvg::Color) -> Color {
    Color::from_rgb8(color.red, color.green, color.blue)
}

/// Prepare an SVG paint with gradient coordinates in the path's local space.
pub fn brush(paint: &usvg::Paint) -> Result<Brush, String> {
    let gradient = |base: &usvg::BaseGradient| -> Result<(_, _, _), String> {
        let inverse = transform(base.transform()).inverse();
        if !inverse.is_finite() {
            return Err("SVG gradient transform exceeds rendering range".into());
        }
        let spread = match base.spread_method() {
            usvg::SpreadMethod::Pad => Spread::Pad,
            usvg::SpreadMethod::Reflect => Spread::Reflect,
            usvg::SpreadMethod::Repeat => Spread::Repeat,
        };
        let stops = base
            .stops()
            .iter()
            .map(|stop| {
                let [r, g, b, _] = svg_color(stop.color()).to_array();
                [r, g, b, stop.opacity().get(), stop.offset().get()]
            })
            .collect();
        Ok((stops, inverse, spread))
    };
    match paint {
        usvg::Paint::Color(color) => Ok(Brush::solid(svg_color(*color))),
        usvg::Paint::LinearGradient(g) => {
            let (stops, inverse, spread) = gradient(&**g)?;
            Ok(Brush::linear(
                stops,
                Brush::linear_axis(
                    Vec2::new(g.x1(), g.y1()),
                    Vec2::new(g.x2(), g.y2()),
                    inverse,
                ),
                spread,
            ))
        }
        usvg::Paint::RadialGradient(g) => {
            let (stops, inverse, spread) = gradient(&**g)?;
            let center = Vec2::new(g.cx(), g.cy());
            let radius = g.r().get();
            let inverse = Affine2::from_scale(Vec2::splat(radius.recip()))
                * Affine2::from_translation(-center)
                * inverse;
            let focus = (Vec2::new(g.fx(), g.fy()) - center) / radius;
            if !inverse.is_finite() || !focus.is_finite() {
                return Err("SVG radial gradient exceeds rendering range".into());
            }
            Ok(Brush::radial(stops, inverse, focus, spread))
        }
        usvg::Paint::Pattern(_) => Err("SVG patterns require an available Ika image brush".into()),
    }
}
