//! Color interpolation and gradient geometry.
use super::{float_arithmetic as calc, to_f64};
use crate::Fraction;

/// Interpolate bounded native color channels without changing glyph identity.
pub fn color_lerp(
    from: &crate::Color,
    to: &crate::Color,
    progress: Fraction,
) -> Result<crate::Color, String> {
    let mut channels = to.0.to_array();
    for (to, from) in channels.iter_mut().zip(from.0.to_array()) {
        *to = super::visual_lerp(from, *to, progress)?;
    }
    Ok(channels.into())
}

/// Remove the old changed span before revealing its replacement.
pub fn edit_opacities(progress: Fraction) -> Result<[Fraction; 2], String> {
    let doubled = super::visual_product(progress, 2.into())?;
    Ok([
        super::arithmetic("-", 1.into(), doubled)?.max(0.into()),
        super::arithmetic("-", doubled, 1.into())?.clamp(0.into(), 1.into()),
    ])
}

pub fn gradient_endpoints(bounds: [f64; 4], angle: Fraction) -> Result<[[f64; 2]; 2], String> {
    if bounds.iter().any(|v| !v.is_finite()) {
        return Err("gradient path bounds must be finite".into());
    }
    let (dy, dx) = to_f64(angle)?.to_radians().sin_cos();
    let (w, h) = (
        calc("-", bounds[2], bounds[0])?,
        calc("-", bounds[3], bounds[1])?,
    );
    let reach = calc("+", calc("*", w, dx.abs())?, calc("*", h, dy.abs())?)? / 2.;
    let center = [
        calc("+", bounds[0] / 2., bounds[2] / 2.)?,
        calc("+", bounds[1] / 2., bounds[3] / 2.)?,
    ];
    Ok([
        [
            calc("-", center[0], dx * reach)?,
            calc("-", center[1], dy * reach)?,
        ],
        [
            calc("+", center[0], dx * reach)?,
            calc("+", center[1], dy * reach)?,
        ],
    ])
}
