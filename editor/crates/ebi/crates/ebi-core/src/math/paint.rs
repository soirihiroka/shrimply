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

fn same_stop_offsets(a: &[crate::GradientStop], b: &[crate::GradientStop]) -> bool {
    a.iter().map(|s| s.offset).eq(b.iter().map(|s| s.offset))
}

fn merged_gradient_samples(
    a_stops: &[crate::GradientStop],
    b_stops: &[crate::GradientStop],
) -> Result<Vec<(Fraction, bool)>, String> {
    let mut offsets = Vec::with_capacity(a_stops.len() + b_stops.len());
    offsets.extend(a_stops.iter().map(|s| s.offset));
    offsets.extend(b_stops.iter().map(|s| s.offset));
    offsets.sort();
    offsets.dedup();
    let mut samples = Vec::with_capacity(offsets.len());
    for offset in offsets {
        let hard = a_stops.iter().filter(|s| s.offset == offset).count() > 1
            || b_stops.iter().filter(|s| s.offset == offset).count() > 1;
        samples.push((offset, false));
        if hard {
            samples.push((offset, true));
        }
    }
    if samples.len() > crate::paint::MAX_GRADIENT_STOPS {
        return Err(format!(
            "interpolated LinearGradient exceeds {} stops",
            crate::paint::MAX_GRADIENT_STOPS
        ));
    }
    Ok(samples)
}

fn sample_gradient_stops(
    stops: &[crate::GradientStop],
    offset: Fraction,
    right_limit: bool,
) -> Result<crate::Color, String> {
    if let Some(exact) = if right_limit {
        stops.iter().rfind(|s| s.offset == offset)
    } else {
        stops.iter().find(|s| s.offset == offset)
    } {
        return Ok(exact.color.clone());
    }
    if offset <= stops[0].offset {
        return Ok(stops[0].color.clone());
    }
    for pair in stops.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        if a.offset < offset && offset < b.offset {
            let local = match super::progress(offset, a.offset, b.offset) {
                Ok(p) => p,
                Err(_) => {
                    let frac = calc(
                        "/",
                        calc("-", to_f64(offset)?, to_f64(a.offset)?)?,
                        calc("-", to_f64(b.offset)?, to_f64(a.offset)?)?,
                    )?;
                    super::from_visual_f64(frac.clamp(0., 1.))?
                }
            };
            return color_lerp(&a.color, &b.color, local);
        }
    }
    Ok(stops
        .last()
        .expect("validated gradient stops")
        .color
        .clone())
}

pub fn validate_paint_lerp(from: &crate::Paint, to: &crate::Paint) -> Result<(), String> {
    if let (
        crate::Paint::LinearGradient { stops: a, .. },
        crate::Paint::LinearGradient { stops: b, .. },
    ) = (from, to)
        && !same_stop_offsets(a, b)
    {
        merged_gradient_samples(a, b)?;
    }
    Ok(())
}

/// Interpolate solid colors and multi-stop linear gradients without losing stop alignment.
pub fn paint_lerp(
    from: &crate::Paint,
    to: &crate::Paint,
    progress: Fraction,
) -> Result<crate::Paint, String> {
    if !super::finite(&progress) {
        return Err("paint interpolation progress must be finite".into());
    }
    if progress <= 0.into() || from == to {
        return Ok(from.clone());
    }
    if progress >= 1.into() {
        return Ok(to.clone());
    }
    match (from, to) {
        (crate::Paint::Solid(a), crate::Paint::Solid(b)) => {
            Ok(crate::Paint::Solid(color_lerp(a, b, progress)?))
        }
        (
            crate::Paint::LinearGradient {
                angle: a_angle,
                stops: a_stops,
            },
            crate::Paint::LinearGradient {
                angle: b_angle,
                stops: b_stops,
            },
        ) => {
            let angle = super::visual_lerp(*a_angle, *b_angle, progress)?;
            let stops = if same_stop_offsets(a_stops, b_stops) {
                a_stops
                    .iter()
                    .zip(b_stops.iter())
                    .map(|(a, b)| {
                        Ok(crate::GradientStop {
                            offset: a.offset,
                            color: color_lerp(&a.color, &b.color, progress)?,
                        })
                    })
                    .collect::<Result<Vec<_>, String>>()?
            } else {
                merged_gradient_samples(a_stops, b_stops)?
                    .into_iter()
                    .map(|(offset, right_limit)| {
                        let a = sample_gradient_stops(a_stops, offset, right_limit)?;
                        let b = sample_gradient_stops(b_stops, offset, right_limit)?;
                        Ok(crate::GradientStop {
                            offset,
                            color: color_lerp(&a, &b, progress)?,
                        })
                    })
                    .collect::<Result<Vec<_>, String>>()?
            };
            Ok(crate::Paint::LinearGradient {
                angle,
                stops: stops.into(),
            })
        }
        (crate::Paint::Solid(solid), crate::Paint::LinearGradient { angle, stops })
        | (crate::Paint::LinearGradient { angle, stops }, crate::Paint::Solid(solid)) => {
            let solid_first = matches!(from, crate::Paint::Solid(_));
            let stops = stops
                .iter()
                .map(|stop| {
                    let (a, b) = if solid_first {
                        (solid, &stop.color)
                    } else {
                        (&stop.color, solid)
                    };
                    Ok(crate::GradientStop {
                        offset: stop.offset,
                        color: color_lerp(a, b, progress)?,
                    })
                })
                .collect::<Result<Vec<_>, String>>()?;
            Ok(crate::Paint::LinearGradient {
                angle: *angle,
                stops: stops.into(),
            })
        }
    }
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
