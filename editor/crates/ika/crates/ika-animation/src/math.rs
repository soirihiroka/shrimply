//! Easing and scheduling limits for Ika scenes.

use fraction::Fraction;
use num_traits::{CheckedAdd, Zero};

pub use panko_interpolation::rational::*;

/// Motion can overshoot; visibility stays bounded and fades smoothly with springs.
pub fn eased_progress(
    easing: crate::Easing,
    raw: Fraction,
) -> Result<(Fraction, Fraction), String> {
    let motion = easing.apply(raw)?;
    let appearance = if matches!(easing, crate::Easing::Spring | crate::Easing::SpringBouncy) {
        crate::Easing::CubicOut.apply(raw)?
    } else {
        motion.max(0.into()).min(1.into())
    };
    Ok((motion, appearance))
}

/// Finite scheduling calculations share a hard maximum of two hours.
pub const MAX_TIMELINE_SECONDS: u64 = 2 * 60 * 60;
pub fn timeline_end(start: Fraction, duration: Fraction) -> Result<Fraction, String> {
    if !finite(&start)
        || !finite(&duration)
        || start < Fraction::zero()
        || duration < Fraction::zero()
    {
        return Err("timeline time and duration must be finite and nonnegative".into());
    }
    let end = start
        .checked_add(&duration)
        .ok_or("timeline duration overflow")?;
    if end > Fraction::from(MAX_TIMELINE_SECONDS) {
        return Err(format!(
            "duration overflow: resolved end {end}s exceeds the two-hour limit ({MAX_TIMELINE_SECONDS}s)"
        ));
    }
    Ok(end)
}

pub(crate) fn add(a: Fraction, b: Fraction) -> Result<Fraction, String> {
    arithmetic("+", a, b)
}

pub(crate) fn sub(a: Fraction, b: Fraction) -> Result<Fraction, String> {
    arithmetic("-", a, b)
}

pub(crate) fn mul(a: Fraction, b: Fraction) -> Result<Fraction, String> {
    arithmetic("*", a, b)
}

pub(crate) fn div(a: Fraction, b: Fraction) -> Result<Fraction, String> {
    arithmetic("/", a, b)
}

pub(crate) fn rem(a: Fraction, b: Fraction) -> Result<Fraction, String> {
    arithmetic("%", a, b)
}
