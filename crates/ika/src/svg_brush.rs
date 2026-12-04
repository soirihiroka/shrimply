//! Share normalized SVG paints between Ika geometry and scene adapters.

use crate::{
    draw::svg::transform,
    gpu::scene::{Brush, Spread},
};
use panko::{Affine2, Color, Vec2};

/// Prepare an SVG paint with gradient coordinates in the path's local space.
pub fn brush(paint: &usvg::Paint) -> Result<Brush, String> {
    let (base, radial): (&usvg::BaseGradient, _) = match paint {
        usvg::Paint::Color(color) => {
            return Ok(Brush::solid(Color::from_rgb8(
                color.red,
                color.green,
                color.blue,
            )));
        }
        usvg::Paint::LinearGradient(gradient) => (&**gradient, None),
        usvg::Paint::RadialGradient(gradient) => (&**gradient, Some(&**gradient)),
        usvg::Paint::Pattern(_) => {
            return Err("SVG patterns require an available Ika image brush".into());
        }
    };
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
            let color = stop.color();
            let [r, g, b, _] = Color::from_rgb8(color.red, color.green, color.blue).to_array();
            [r, g, b, stop.opacity().get(), stop.offset().get()]
        })
        .collect();
    if let Some(gradient) = radial {
        let center = Vec2::new(gradient.cx(), gradient.cy());
        let radius = gradient.r().get();
        let inverse = Affine2::from_scale(Vec2::splat(radius.recip()))
            * Affine2::from_translation(-center)
            * inverse;
        let focus = (Vec2::new(gradient.fx(), gradient.fy()) - center) / radius;
        if !inverse.is_finite() || !focus.is_finite() {
            return Err("SVG radial gradient exceeds rendering range".into());
        }
        return Ok(Brush::radial(stops, inverse, focus, spread));
    }
    let usvg::Paint::LinearGradient(gradient) = paint else {
        unreachable!("remaining SVG gradients are linear");
    };
    Ok(Brush::linear(
        stops,
        Brush::linear_axis(
            Vec2::new(gradient.x1(), gradient.y1()),
            Vec2::new(gradient.x2(), gradient.y2()),
            inverse,
        ),
        spread,
    ))
}
