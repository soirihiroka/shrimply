use fraction::{Fraction, Sign};
use num_traits::{CheckedMul, ToPrimitive, Zero};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
pub mod cast;
pub mod chart;
pub mod color;
pub mod curve;
pub use ika::animation::cycle;
pub mod domain;
pub mod format;
pub mod functions;
pub mod latex;
pub mod linear;
pub mod media;
pub mod mesh_shader;
mod noise;
pub mod operations;
pub mod paint;
pub mod path;
pub mod projection;
pub mod scroll;
pub mod slice;
pub mod spatial;
pub mod string;
pub mod temporal;
pub mod texture;
pub mod transform;

pub use ika::animation::math::{MAX_TIMELINE_SECONDS, eased_progress, timeline_end};
pub(crate) use panko_interpolation::rational::signal_lerp;
pub use panko_interpolation::rational::{
    finite, float_arithmetic, float_lerp, frame_count, from_f64, from_visual_f64, lerp,
    motion_lerp, motion_vector_lerp, overshoot, progress, smootherstep, spring, spring_bouncy,
    to_f64, visual_lerp, visual_polynomial, visual_product,
};

// Android's RippleAnimationSession enters over 450ms and releases over 375ms.
const RIPPLE_PRESS_MS: u64 = 450;
const RIPPLE_RELEASE_MS: u64 = 375;
pub const RIPPLE_DURATION_MS: u64 = RIPPLE_PRESS_MS + RIPPLE_RELEASE_MS;

pub(crate) fn ripple_phase(p: Fraction) -> Result<Fraction, String> {
    let half = Fraction::new(1u64, 2u64);
    let press_end = Fraction::new(RIPPLE_PRESS_MS, RIPPLE_DURATION_MS);
    if p < press_end {
        let press = panko_interpolation::Interpolation::FastOutSlowIn.fraction_value(progress(
            p,
            0.into(),
            press_end,
        )?)?;
        visual_product(half, press)
    } else {
        visual_lerp(half, 1.into(), progress(p, press_end, 1.into())?)
    }
}

pub fn range_count(start: usize, end: usize, step: usize) -> Result<usize, String> {
    if step == 0 {
        return Err("range step must be positive".into());
    }
    Ok(end.saturating_sub(start).div_ceil(step))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Unit {
    Number,
    Length,
    Duration,
    Angle,
    Rate,
    Percent,
}

impl Unit {
    pub(crate) fn suffix_list(self) -> String {
        UNIT_SPELLINGS
            .iter()
            .filter_map(|&(suffix, unit, ..)| (unit == self).then_some(suffix))
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn mixes_seconds(self, other: Self) -> bool {
        matches!(
            (self, other),
            (Self::Duration, Self::Number) | (Self::Number, Self::Duration)
        )
    }

    fn comparable(self, other: Self) -> bool {
        self == other || self.mixes_seconds(other)
    }
}

// Parsing aliases and canonical display spellings share one unit definition.
// Duration entries follow compound-literal order.
const UNIT_SPELLINGS: &[(&str, Unit, u64, u64, bool)] = &[
    ("", Unit::Number, 1, 1, true),
    ("pt", Unit::Length, 1, 1, true),
    ("px", Unit::Length, 3, 4, false),
    ("m", Unit::Duration, 60, 1, false),
    ("s", Unit::Duration, 1, 1, true),
    ("ms", Unit::Duration, 1, 1000, false),
    ("deg", Unit::Angle, 1, 1, true),
    ("fps", Unit::Rate, 1, 1, true),
    ("%", Unit::Percent, 1, 100, true),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Number {
    pub value: Fraction,
    pub unit: Unit,
}

impl Number {
    pub fn scalar(value: i64) -> Self {
        Self {
            value: Fraction::from(value),
            unit: Unit::Number,
        }
    }
    pub fn parse(text: &str) -> Result<Self, String> {
        let (negative, unsigned) = text
            .strip_prefix('-')
            .map_or((false, text), |text| (true, text));
        // Fraction spellings are used by serialized values and inspector controls.
        if unsigned.contains('/') {
            return Self::parse_single(text);
        }
        let mut remaining = unsigned;
        let mut result: Option<Self> = None;
        let mut previous_scale = None;
        while !remaining.is_empty() {
            let length = component_len(remaining);
            if length == 0 {
                return Err("expected a number followed by a unit, such as 0.5s or 4m1s".into());
            }
            let component = &remaining[..length];
            let value = Self::parse_single(component)?;
            if result.is_none() && length == remaining.len() {
                result = Some(value);
                break;
            }
            let suffix =
                component.trim_start_matches(|c: char| c.is_ascii_digit() || c == '_' || c == '.');
            let scale = UNIT_SPELLINGS
                .iter()
                .find(|(name, ..)| *name == suffix)
                .map(|(_, _, numerator, denominator, _)| Fraction::new(*numerator, *denominator))
                .expect("parsed numeric unit");
            if let Some(total) = result {
                if value.unit != Unit::Duration || total.unit != Unit::Duration {
                    return Err("only durations can combine units; write 4m1s, or separate other values with an operator".into());
                }
                if previous_scale.is_some_and(|previous| scale >= previous) {
                    return Err(format!(
                        "compound duration units must occur once in decreasing order: {}",
                        Unit::Duration.suffix_list()
                    ));
                }
                result = Some(total.binary("+", value)?);
            } else {
                result = Some(value);
            }
            previous_scale = Some(scale);
            remaining = &remaining[length..];
        }
        let mut result = result.ok_or("empty numeric literal")?;
        if negative {
            result.value = -result.value;
        }
        Ok(result)
    }
    fn parse_single(text: &str) -> Result<Self, String> {
        let split = text
            .find(|c: char| c.is_ascii_alphabetic() || c == '%')
            .unwrap_or(text.len());
        let (digits, suffix) = text.split_at(split);
        let &(_, unit, numerator, denominator, _) = UNIT_SPELLINGS
            .iter()
            .find(|(name, ..)| *name == suffix)
            .ok_or_else(|| format!("unknown numeric unit '{suffix}'"))?;
        let value = if let Some((numerator, denominator)) = digits.split_once('/') {
            arithmetic("/", decimal(numerator)?, decimal(denominator)?)?
        } else {
            decimal(digits)?
        };
        let value = if numerator == denominator {
            value
        } else {
            value
                .checked_mul(&Fraction::new(numerator, denominator))
                .ok_or("numeric overflow")?
        };
        Ok(Self { value, unit })
    }
    /// Exact visible magnitude and suffix, shared by serialization and editor controls.
    pub fn display_parts(self) -> Result<(Fraction, &'static str), String> {
        if !finite(&self.value) {
            return Err("non-finite values cannot be displayed as numbers".into());
        }
        let &(suffix, _, numerator, denominator, _) = UNIT_SPELLINGS
            .iter()
            .find(|(_, unit, _, _, canonical)| *unit == self.unit && *canonical)
            .expect("every Unit has a canonical spelling");
        Ok((
            arithmetic("/", self.value, Fraction::new(numerator, denominator))?,
            suffix,
        ))
    }
    fn binary_unit(op: &str, left: Unit, right: Unit) -> Result<Unit, String> {
        Ok(match op {
            "+" | "-" | "%" if left == right => left,
            "**" if left == Unit::Number && right == Unit::Number => Unit::Number,
            "*" if left == Unit::Number => right,
            "*" | "/" if right == Unit::Number => left,
            "/" if left == right => Unit::Number,
            "+" | "-" | "%" | "**" | "/" if left.mixes_seconds(right) => Unit::Number,
            "*" if matches!(
                (left, right),
                (Unit::Duration, Unit::Rate) | (Unit::Rate, Unit::Duration)
            ) =>
            {
                Unit::Number
            }
            _ => {
                return Err(format!("incompatible units {left:?} {op} {right:?}"));
            }
        })
    }
    pub fn binary(self, op: &str, rhs: Self) -> Result<Self, String> {
        let unit = Self::binary_unit(op, self.unit, rhs.unit)?;
        let value = if op == "**" {
            functions::power(self.value, rhs.value)?
        } else {
            panko_interpolation::rational::arithmetic(op, self.value, rhs.value)?
        };
        Ok(Self { value, unit })
    }
    pub fn usize(self) -> Result<usize, String> {
        usize::try_from(self.u64()?).map_err(|_| "integer out of range".into())
    }
    /// Platform-independent indices for seeded procedural values.
    pub fn u64(self) -> Result<u64, String> {
        if self.unit != Unit::Number
            || self.value < Fraction::zero()
            || self.value.fract() != Fraction::zero()
        {
            return Err("expected a nonnegative integer".into());
        }
        self.value.to_u64().ok_or("integer out of range".into())
    }
}

fn component_len(text: &str) -> usize {
    let bytes = text.as_bytes();
    let mut count = bytes
        .iter()
        .take_while(|c| c.is_ascii_digit() || **c == b'_')
        .count();
    if count == 0 {
        return 0;
    }
    if bytes.get(count) == Some(&b'.') && bytes.get(count + 1).is_some_and(u8::is_ascii_digit) {
        count += 1;
        while bytes
            .get(count)
            .is_some_and(|c| c.is_ascii_digit() || *c == b'_')
        {
            count += 1;
        }
    }
    while bytes.get(count).is_some_and(u8::is_ascii_alphabetic) {
        count += 1;
    }
    if bytes.get(count) == Some(&b'%') && !bytes.get(count + 1).is_some_and(u8::is_ascii_digit) {
        count += 1;
    }
    count
}

/// Extent of one source numeric literal, including adjacent duration components.
pub fn number_literal_len(text: &str) -> usize {
    let mut count = component_len(text);
    while text.as_bytes().get(count).is_some_and(u8::is_ascii_digit) {
        let next = component_len(&text[count..]);
        if next == 0 {
            break;
        }
        count += next;
    }
    count
}

pub fn decimal(text: &str) -> Result<Fraction, String> {
    let text = if text.contains('_') {
        Cow::Owned(text.replace('_', ""))
    } else {
        Cow::Borrowed(text)
    };
    let (sign, text) = if let Some(v) = text.strip_prefix('-') {
        (Sign::Minus, v)
    } else {
        (Sign::Plus, text.as_ref())
    };
    if !text.contains('.') && !text.is_empty() {
        let digits = text.parse().map_err(|_| "numeric literal out of range")?;
        return Ok(Fraction::new_raw_signed(sign, digits, 1));
    }
    let mut parts = text.split('.');
    let whole = parts.next().unwrap_or("");
    let fraction = parts.next().unwrap_or("");
    if parts.next().is_some() || (whole.is_empty() && fraction.is_empty()) {
        return Err("invalid decimal".into());
    }
    let denominator = 10u64
        .checked_pow(fraction.len().try_into().map_err(|_| "decimal too long")?)
        .ok_or("decimal precision overflow")?;
    let digits = format!("{whole}{fraction}")
        .parse::<u64>()
        .map_err(|_| "numeric literal out of range")?;
    Ok(Fraction::new_generic(sign, digits, denominator).ok_or("invalid fraction")?)
}

pub fn ratio(numerator: u64, denominator: u64) -> Fraction {
    Fraction::new(numerator, denominator)
}

/// Checked scalar arithmetic shared by layout, geometry and easing.
pub fn arithmetic(op: &str, a: Fraction, b: Fraction) -> Result<Fraction, String> {
    Number {
        value: a,
        unit: Unit::Number,
    }
    .binary(
        op,
        Number {
            value: b,
            unit: Unit::Number,
        },
    )
    .map(|v| v.value)
}

pub fn integer_i64(value: Fraction) -> Option<i64> {
    integer_i128(value).and_then(|value| i64::try_from(value).ok())
}

fn integer_i128(value: Fraction) -> Option<i128> {
    let (numerator, denominator) = panko_core::fraction_ratio_i128(value)?;
    if numerator.checked_rem(denominator)? != 0 {
        return None;
    }
    Some(numerator / denominator)
}
