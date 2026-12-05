//! Checked rational arithmetic and interpolation.

use fraction::{Fraction, Sign};
use num_traits::{CheckedAdd, CheckedDiv, CheckedMul, CheckedSub, ToPrimitive, Zero};

const MAX_VISUAL_DENOMINATOR: u64 = 1_000_000;

/// Arithmetic on dimensionless fractions. The host validates semantic units.
pub fn arithmetic(op: &str, a: Fraction, b: Fraction) -> Result<Fraction, String> {
    if matches!(op, "/" | "%") && b.is_zero() {
        return Err("division by zero".into());
    }
    if let (Fraction::Rational(Sign::Plus, a), Fraction::Rational(Sign::Plus, b)) = (a, b)
        && *a.denom() == 1
        && *b.denom() == 1
    {
        let (a, b) = (*a.numer(), *b.numer());
        let integer = match op {
            "+" => a.checked_add(b),
            "-" if a >= b => Some(a - b),
            "-" => return Ok(Fraction::new_raw_signed(Sign::Minus, b - a, 1)),
            "*" => a.checked_mul(b),
            "%" => Some(a % b),
            _ => None,
        };
        if let Some(value) = integer {
            return Ok(Fraction::new_raw(value, 1));
        }
    }
    let value = match op {
        "+" => a.checked_add(&b),
        "-" => a.checked_sub(&b),
        "*" => a.checked_mul(&b),
        "/" => a.checked_div(&b),
        "%" => {
            let q = a.checked_div(&b).ok_or("numeric overflow")?.trunc();
            a.checked_sub(&q.checked_mul(&b).ok_or("numeric overflow")?)
        }
        _ => return Err(format!("unsupported numeric operator {op}")),
    }
    .ok_or("numeric overflow")?;
    if !finite(&value) {
        return Err("non-finite arithmetic result".into());
    }
    Ok(value)
}

pub fn lerp(a: Fraction, b: Fraction, t: Fraction) -> Result<Fraction, String> {
    a.checked_add(
        &b.checked_sub(&a)
            .and_then(|d| d.checked_mul(&t))
            .ok_or("interpolation overflow")?,
    )
    .ok_or_else(|| "interpolation overflow".into())
}

pub fn progress(time: Fraction, start: Fraction, end: Fraction) -> Result<Fraction, String> {
    if time <= start {
        return Ok(Fraction::zero());
    }
    if time >= end {
        return Ok(Fraction::from(1));
    }
    time.checked_sub(&start)
        .and_then(|v| end.checked_sub(&start).and_then(|d| v.checked_div(&d)))
        .ok_or_else(|| "time arithmetic overflow".into())
}

/// The dependency's is_finite accepts NaN; only rational variants are valid here.
pub fn finite(value: &Fraction) -> bool {
    matches!(value, Fraction::Rational(..))
}

#[inline]
pub fn to_f64(value: Fraction) -> Result<f64, String> {
    if let Fraction::Rational(sign, ratio) = value
        && *ratio.denom() == 1
    {
        let value = *ratio.numer() as f64;
        return Ok(if sign == Sign::Minus { -value } else { value });
    }
    value
        .to_f64()
        .filter(|v| v.is_finite())
        .ok_or_else(|| "number cannot be represented as finite f64".into())
}

pub fn from_f64(value: f64) -> Result<Fraction, String> {
    let bad = || {
        "floating value cannot be represented exactly as a scalar Fraction; its magnitude or binary precision exceeds a 64-bit numerator/denominator".to_string()
    };
    if !value.is_finite() {
        return Err(bad());
    }
    if value == 0.0 {
        return Ok(Fraction::zero());
    }
    let (mut numerator, exponent, sign) = num_traits::Float::integer_decode(value);
    let denominator = if exponent < 0 {
        let power = u32::from(exponent.unsigned_abs());
        let reduction = numerator.trailing_zeros().min(power);
        numerator >>= reduction;
        1u64.checked_shl(power - reduction).ok_or_else(bad)?
    } else {
        numerator = numerator
            .checked_mul(1u64.checked_shl(exponent as u32).ok_or_else(bad)?)
            .ok_or_else(bad)?;
        1
    };
    // The power-of-two denominator has already been reduced above.
    Ok(Fraction::new_raw_signed(
        if sign < 0 { Sign::Minus } else { Sign::Plus },
        numerator,
        denominator,
    ))
}

/// Floating geometry and linear algebra reject non-finite inputs and results.
#[inline]
pub fn float_arithmetic(op: &str, a: f64, b: f64) -> Result<f64, String> {
    if !a.is_finite() || !b.is_finite() {
        return Err("non-finite vector or matrix component".into());
    }
    if op == "/" && b == 0.0 {
        return Err("division by zero".into());
    }
    let value = match op {
        "+" => a + b,
        "-" => a - b,
        "*" => a * b,
        "/" => a / b,
        _ => return Err(format!("unsupported floating operator '{op}'")),
    };
    if !value.is_finite() {
        return Err("floating arithmetic overflow".into());
    }
    Ok(value)
}

/// Quintic easing with zero first and second derivatives at both endpoints.
/// This is the `smooth` curve used by the bundled ManimGL renderer.
pub fn smootherstep(p: Fraction) -> Result<Fraction, String> {
    visual_polynomial(p, &[0, 0, 0, 10, -15, 6])
}

/// ManimGL's degree-five Bezier with controls [0, 0, 1.5, 1.5, 1, 1].
pub fn overshoot(p: Fraction) -> Result<Fraction, String> {
    visual_polynomial(p, &[0, 0, 15, -30, 20, -4])
}

/// Keep ordinary frame fractions exact, while supporting arbitrary seek
/// precision without denominator overflow in a visual-only polynomial.
pub fn visual_polynomial(progress: Fraction, coefficients: &[i64]) -> Result<Fraction, String> {
    if !finite(&progress) {
        return Err("easing progress must be finite".into());
    }
    if let Some(value) =
        coefficients
            .iter()
            .rev()
            .try_fold(Fraction::zero(), |value, coefficient| {
                value
                    .checked_mul(&progress)?
                    .checked_add(&Fraction::from(*coefficient))
            })
    {
        return Ok(value);
    }
    let p = to_f64(progress)?;
    let value = coefficients
        .iter()
        .rev()
        .fold(0., |value, coefficient| value * p + *coefficient as f64);
    approximate_to(value, MAX_VISUAL_DENOMINATOR)
}

/// Closed-form unit-mass damped spring, evaluated directly for arbitrary seeks.
/// The final fifth smoothly removes its tiny residual displacement so the
/// bounded timeline ends exactly at rest without truncating a live oscillation.
pub fn spring(progress: Fraction) -> Result<Fraction, String> {
    spring_response(progress, 1.)
}

/// A lightly underdamped alternative for unconstrained spatial motion.
pub fn spring_bouncy(progress: Fraction) -> Result<Fraction, String> {
    spring_response(progress, 0.78)
}

fn spring_response(progress: Fraction, damping_ratio: f64) -> Result<Fraction, String> {
    if !finite(&progress) {
        return Err("spring progress must be finite".into());
    }
    if progress <= Fraction::zero() {
        return Ok(Fraction::zero());
    }
    if progress >= Fraction::from(1) {
        return Ok(Fraction::from(1));
    }
    const ANGULAR_FREQUENCY: f64 = 12.;
    const SETTLE_START: f64 = 0.8;
    let time = to_f64(progress)?;
    let residual = if damping_ratio == 1. {
        (-ANGULAR_FREQUENCY * time).exp() * (1. + ANGULAR_FREQUENCY * time)
    } else {
        let oscillation = (1. - damping_ratio * damping_ratio).sqrt();
        let angle = ANGULAR_FREQUENCY * oscillation * time;
        (-damping_ratio * ANGULAR_FREQUENCY * time).exp()
            * (angle.cos() + damping_ratio / oscillation * angle.sin())
    };
    let window = if time > SETTLE_START {
        let t = (time - SETTLE_START) / (1. - SETTLE_START);
        1. - t * t * t * (10. + t * (-15. + 6. * t))
    } else {
        1.
    };
    approximate_to(1. - residual * window, MAX_VISUAL_DENOMINATOR)
}

/// Visual composition may approximate if multiplying valid rational inputs
/// would overflow their representation. Timeline and ordinary math stay exact.
pub fn visual_product(a: Fraction, b: Fraction) -> Result<Fraction, String> {
    a.checked_mul(&b).filter(finite).map_or_else(
        || {
            approximate_to(
                float_arithmetic("*", to_f64(a)?, to_f64(b)?)?,
                MAX_VISUAL_DENOMINATOR,
            )
        },
        Ok,
    )
}

pub fn visual_lerp(a: Fraction, b: Fraction, progress: Fraction) -> Result<Fraction, String> {
    if progress.is_zero() {
        return Ok(a);
    }
    if progress == Fraction::from(1) {
        return Ok(b);
    }
    lerp(a, b, progress).or_else(|_| {
        let value = approximate_to(
            motion_lerp(to_f64(a)?, to_f64(b)?, progress, true)?,
            MAX_VISUAL_DENOMINATOR,
        )?;
        Ok(
            if progress >= Fraction::zero() && progress <= Fraction::from(1) {
                value.max(a.min(b)).min(a.max(b))
            } else {
                value
            },
        )
    })
}

pub fn signal_lerp(a: Fraction, b: Fraction, progress: Fraction) -> Result<Fraction, String> {
    if a == b {
        return Ok(a);
    }
    let value = visual_lerp(a, b, progress)?;
    // Interior numeric samples feed downstream expressions. Leave headroom
    // for arithmetic with other signals while preserving authored endpoints.
    if !progress.is_zero()
        && progress != Fraction::from(1)
        && let Fraction::Rational(_, ratio) = value
        && *ratio.denom() > MAX_APPROX_DENOMINATOR
    {
        let sampled = approximate(to_f64(value)?)?;
        if !sampled.is_zero()
            && (progress < Fraction::zero()
                || progress > Fraction::from(1)
                || (a.min(b)..=a.max(b)).contains(&sampled))
        {
            return Ok(sampled);
        }
    }
    Ok(value)
}

/// Interpolate fixed-size vectors without allocating temporary component lists.
pub fn motion_vector_lerp<const N: usize>(
    a: [f64; N],
    b: [f64; N],
    progress: Fraction,
    overshooting: bool,
) -> Result<[f64; N], String> {
    let mut out = a;
    for (index, value) in out.iter_mut().enumerate() {
        *value = motion_lerp(a[index], b[index], progress, overshooting)?;
    }
    Ok(out)
}

pub fn motion_lerp(a: f64, b: f64, progress: Fraction, overshooting: bool) -> Result<f64, String> {
    if !overshooting || progress <= Fraction::from(1) {
        return float_lerp(a, b, progress);
    }
    float_arithmetic(
        "+",
        a,
        float_arithmetic("*", float_arithmetic("-", b, a)?, to_f64(progress)?)?,
    )
}

pub fn float_lerp(a: f64, b: f64, t: Fraction) -> Result<f64, String> {
    let t = to_f64(t)?;
    if !(0.0..=1.0).contains(&t) {
        return Err("interpolation progress must be between zero and one".into());
    }
    if !a.is_finite() || !b.is_finite() {
        return Err("interpolation endpoints must be finite".into());
    }
    if a == b || t == 0.0 {
        return Ok(a);
    }
    if t == 1.0 {
        return Ok(b);
    }
    // Keep rounded interpolation inside the endpoint envelope used by proofs.
    let value = float_arithmetic(
        "+",
        float_arithmetic("*", a, 1.0 - t)?,
        float_arithmetic("*", b, t)?,
    )?;
    Ok(value.clamp(a.min(b), a.max(b)))
}

/// Exact number of frame samples in the half-open animation interval [0, duration).
pub fn frame_count(duration: Fraction, rate: Fraction) -> Result<u64, String> {
    if !finite(&duration)
        || !finite(&rate)
        || duration < Fraction::zero()
        || rate <= Fraction::zero()
    {
        return Err("video duration must be nonnegative and frame rate positive and finite".into());
    }
    let frames = duration
        .checked_mul(&rate)
        .ok_or("video frame count overflow")?;
    let Fraction::Rational(_, ratio) = frames else {
        return Err("video frame count overflow".into());
    };
    let count = ratio.numer() / ratio.denom();
    count
        .checked_add(u64::from(ratio.numer() % ratio.denom() != 0))
        .ok_or_else(|| "video frame count overflow".into())
}

pub fn approximate(value: f64) -> Result<Fraction, String> {
    approximate_to(value, MAX_APPROX_DENOMINATOR)
}

/// Store a floating layout result in a rational field, using the full visual
/// precision available when the binary denominator does not fit.
pub fn from_visual_f64(value: f64) -> Result<Fraction, String> {
    approximate_to(value, u64::MAX)
}

const MAX_APPROX_DENOMINATOR: u64 = 1_000_000_000;

pub fn approximate_to(value: f64, max_denominator: u64) -> Result<Fraction, String> {
    if !value.is_finite() {
        return Err("math result is not finite (domain error or overflow)".into());
    }
    // Already-approximate results may limit the denominator for subsequent arithmetic.
    if let Ok(exact) = from_f64(value)
        && let Fraction::Rational(_, ratio) = exact
        && *ratio.denom() <= max_denominator
    {
        return Ok(exact);
    }
    // Leave headroom for float rounding.
    let magnitude = value.abs();
    let capacity = if magnitude <= 1. {
        u64::MAX
    } else {
        (u64::MAX as f64 / (magnitude * 2.)).floor() as u64
    };
    let denominator = capacity.min(max_denominator);
    if denominator == 0 {
        return Err("math result exceeds scalar numeric range".into());
    }
    let numerator = (magnitude * denominator as f64).round() as u64;
    Ok(Fraction::new_generic(
        if value < 0. { Sign::Minus } else { Sign::Plus },
        numerator,
        denominator,
    )
    .ok_or("math result overflow")?)
}
