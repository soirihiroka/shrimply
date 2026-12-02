//! Color interpolation and gradient geometry.
use super::{float_arithmetic as calc, to_f64};
use crate::Fraction;
/// Interpolate bounded native color channels without changing glyph identity.
pub fn color_lerp(
    from: &crate::Color,
    to: &crate::Color,
    progress: Fraction,
) -> Result<crate::Color, String> {
    let mut color = to.clone();
    for (channel, (from, to)) in color.0.iter_mut().zip(from.0.iter().zip(&to.0)) {
        *channel = super::visual_lerp(*from, *to, progress)?;
    }
    Ok(color)
}

/// Remove the old changed span before revealing its replacement. Stable code
/// continues moving throughout, so newly inserted glyphs do not cover a suffix
/// before its interpolated layout has opened the required space.
pub fn edit_opacities(progress: Fraction) -> Result<[Fraction; 2], String> {
    let doubled = super::visual_product(progress, Fraction::from(2))?;
    Ok([
        super::arithmetic("-", Fraction::from(1), doubled)?.max(Fraction::from(0)),
        super::arithmetic("-", doubled, Fraction::from(1))?
            .min(Fraction::from(1))
            .max(Fraction::from(0)),
    ])
}

pub fn gradient_endpoints(bounds: [f64; 4], angle: Fraction) -> Result<[[f64; 2]; 2], String> {
    if bounds.iter().any(|value| !value.is_finite()) {
        return Err("gradient path bounds must be finite".into());
    }
    let angle = to_f64(angle)?.to_radians();
    let (dy, dx) = angle.sin_cos();
    let width = calc("-", bounds[2], bounds[0])?;
    let height = calc("-", bounds[3], bounds[1])?;
    let reach = calc(
        "+",
        calc("*", width, dx.abs())?,
        calc("*", height, dy.abs())?,
    )? / 2.;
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
