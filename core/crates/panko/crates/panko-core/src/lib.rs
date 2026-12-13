pub mod events;
pub mod motion_noise;
mod statistics;

use std::str::FromStr;
use std::time::Duration;

use fraction::ToPrimitive;
pub use fraction::{BigFraction, Fraction, GenericFraction, Ratio, Sign};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error as _};
pub use statistics::{nearest_rank_index, percentile};

pub const FRACTION_ZERO: Fraction =
    GenericFraction::Rational(Sign::Plus, fraction::Ratio::new_raw(0, 1));
const FRAME_RATE_DECIMAL_SCALE: f64 = 1_000.0;
const TIME_NANOSECONDS_PER_SECOND: i64 = 1_000_000_000;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct Time {
    #[serde(
        deserialize_with = "deserialize_fraction",
        serialize_with = "serialize_fraction"
    )]
    pub seconds: Fraction,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SmpteTimecode {
    pub hours: i64,
    pub minutes: i64,
    pub seconds: i64,
    pub frames: i64,
    pub frame_separator: char,
    pub frame_width: usize,
}

pub fn smpte_timecode(frame: i64, frame_rate: Fraction, drop_frame: bool) -> Option<SmpteTimecode> {
    if frame < 0 {
        return None;
    }
    let rate_num = i128::from(fraction_numerator(frame_rate));
    let rate_den = i128::from(fraction_denominator(frame_rate));
    if rate_num <= 0 || rate_den <= 0 {
        return None;
    }

    let mut frame = i128::from(frame);
    let (rate_num, rate_den, frame_separator) = if let Some((_, nominal, dropped)) =
        [(30_000, 30, 2), (60_000, 60, 4)]
            .into_iter()
            .find(|&(scaled, _, _)| rate_num * 1_001 == rate_den * scaled)
    {
        if drop_frame {
            frame = drop_frame_number(frame, nominal, dropped)?;
        }
        (nominal, 1, if drop_frame { ';' } else { ':' })
    } else if drop_frame {
        (
            rate_num,
            rate_den,
            if rate_num % rate_den == 0 { ':' } else { ';' },
        )
    } else {
        (round_ratio_ties_even(rate_num, rate_den)?, 1, ':')
    };
    if rate_num <= 0 {
        return None;
    }

    let mut take_unit = |unit_seconds: i128, ceil: bool| -> Option<i128> {
        let unit = frame
            .checked_mul(rate_den)?
            .checked_div(rate_num.checked_mul(unit_seconds)?)?;
        let unit_frames = unit.checked_mul(unit_seconds)?.checked_mul(rate_num)?;
        let unit_frames = if ceil {
            unit_frames.checked_add(rate_den - 1)?
        } else {
            unit_frames
        }
        .checked_div(rate_den)?;
        frame = frame.checked_sub(unit_frames)?;
        Some(unit)
    };
    let hours = take_unit(3_600, false)?;
    let minutes = take_unit(60, false)?;
    let seconds = take_unit(1, true)?;

    Some(SmpteTimecode {
        hours: i64::try_from(hours).ok()?,
        minutes: i64::try_from(minutes).ok()?,
        seconds: i64::try_from(seconds).ok()?,
        frames: i64::try_from(frame).ok()?,
        frame_separator,
        frame_width: if rate_num > rate_den * 999 {
            4
        } else if rate_num > rate_den * 99 {
            3
        } else {
            2
        },
    })
}

pub fn format_smpte_timecode(timecode: SmpteTimecode) -> String {
    format!(
        "{:02}:{:02}:{:02}{}{:0width$}",
        timecode.hours,
        timecode.minutes,
        timecode.seconds,
        timecode.frame_separator,
        timecode.frames,
        width = timecode.frame_width,
    )
}

fn drop_frame_number(frame: i128, nominal_rate: i128, dropped_frames: i128) -> Option<i128> {
    let frames_per_minute = nominal_rate.checked_mul(60)?.checked_sub(dropped_frames)?;
    let frames_per_ten_minutes = nominal_rate
        .checked_mul(600)?
        .checked_sub(dropped_frames.checked_mul(9)?)?;
    let ten_minute_blocks = frame.checked_div(frames_per_ten_minutes)?;
    let remaining = frame.checked_rem(frames_per_ten_minutes)?;
    let extra_minutes = remaining
        .checked_sub(dropped_frames)
        .map_or(0, |remaining| remaining / frames_per_minute);
    frame
        .checked_add(ten_minute_blocks.checked_mul(dropped_frames.checked_mul(9)?)?)?
        .checked_add(extra_minutes.checked_mul(dropped_frames)?)
}

fn round_ratio_ties_even(numerator: i128, denominator: i128) -> Option<i128> {
    let (quotient, remainder) = (
        numerator.checked_div(denominator)?,
        numerator.checked_rem(denominator)?,
    );
    match remainder.checked_mul(2)?.cmp(&denominator) {
        std::cmp::Ordering::Less => Some(quotient),
        std::cmp::Ordering::Equal if quotient % 2 == 0 => Some(quotient),
        std::cmp::Ordering::Equal | std::cmp::Ordering::Greater => quotient.checked_add(1),
    }
}

#[derive(Serialize, Deserialize)]
struct RawFraction {
    numerator: i64,
    denominator: i64,
}

pub fn deserialize_fraction<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Fraction, D::Error> {
    let raw = RawFraction::deserialize(deserializer)?;
    if raw.denominator <= 0 {
        return Err(D::Error::custom("fraction denominator must be positive"));
    }
    Ok(fraction_new(raw.numerator, raw.denominator))
}

pub fn serialize_fraction<S: Serializer>(
    value: &Fraction,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    RawFraction {
        numerator: fraction_numerator(*value),
        denominator: fraction_denominator(*value),
    }
    .serialize(serializer)
}

pub fn fraction_new(numerator: i64, denominator: i64) -> Fraction {
    if denominator == 0 {
        return FRACTION_ZERO;
    }
    let sign = if numerator < 0 {
        Sign::Minus
    } else {
        Sign::Plus
    };
    GenericFraction::Rational(
        sign,
        fraction::Ratio::new(numerator.unsigned_abs(), denominator.unsigned_abs()),
    )
}

pub fn fraction_from_integer(value: i64) -> Fraction {
    fraction_new(value, 1)
}

pub fn fraction_from_f64(value: f64) -> Fraction {
    if !value.is_finite() {
        return FRACTION_ZERO;
    }
    let mut text = format!("{value:.12}");
    while text.contains('.') && text.ends_with('0') {
        text.pop();
    }
    if text.ends_with('.') {
        text.pop();
    }
    Fraction::from_str(&text).unwrap_or(FRACTION_ZERO)
}

pub fn frame_rate_from_f64(value: f64) -> Option<Fraction> {
    if !value.is_finite() || value <= 0.0 {
        return None;
    }
    let numerator = (value * FRAME_RATE_DECIMAL_SCALE).round();
    (1.0..=f64::from(u32::MAX))
        .contains(&numerator)
        .then(|| fraction_new(numerator as i64, FRAME_RATE_DECIMAL_SCALE as i64))
}

pub fn fraction_as_u32_ratio(value: Fraction) -> Option<(u32, u32)> {
    let GenericFraction::Rational(Sign::Plus, ratio) = value else {
        return None;
    };
    Some((
        u32::try_from(*ratio.numer()).ok()?,
        u32::try_from(*ratio.denom()).ok()?,
    ))
}

pub fn fraction_snapped(value: f64, minimum: Fraction, step: Fraction) -> Fraction {
    let step_value = fraction_as_f64(step);
    assert!(step_value > 0.0, "fraction snap step must be positive");
    let ticks = ((value - fraction_as_f64(minimum)) / step_value)
        .round()
        .to_i64()
        .expect("fraction snap exceeds i64");
    minimum + step * fraction_from_integer(ticks)
}

pub fn fraction_is_finite(value: Fraction) -> bool {
    value.to_f64().is_some_and(f64::is_finite)
}

pub fn fraction_as_f64(value: Fraction) -> f64 {
    value.to_f64().unwrap_or(0.0)
}

pub fn fraction_as_label(value: Fraction) -> String {
    value.to_string()
}

pub fn fraction_numerator(value: Fraction) -> i64 {
    match value {
        GenericFraction::Rational(sign, ratio) => {
            let numerator = i64::try_from(*ratio.numer()).unwrap_or(i64::MAX);
            if sign == Sign::Minus {
                -numerator
            } else {
                numerator
            }
        }
        _ => 0,
    }
}

pub fn fraction_denominator(value: Fraction) -> i64 {
    value
        .denom()
        .and_then(|value| i64::try_from(*value).ok())
        .unwrap_or(1)
}

pub fn fraction_scaled_integer(value: Fraction, scale: i64) -> i64 {
    assert!(scale > 0, "fraction integer scale must be positive");
    let scaled = value * fraction_from_integer(scale);
    fraction_numerator(scaled) / fraction_denominator(scaled).max(1)
}

pub fn fraction_round_nonnegative_u64(value: Fraction) -> u64 {
    let GenericFraction::Rational(Sign::Plus, ratio) = value else {
        return 0;
    };
    let (num, den) = (
        u128::from(*ratio.numer()),
        u128::from(*ratio.denom()).max(1),
    );
    num.saturating_add(den / 2)
        .checked_div(den)
        .unwrap_or(0)
        .min(u128::from(u64::MAX)) as u64
}

pub fn fraction_floor_i64(value: Fraction) -> Option<i64> {
    let (numerator, denominator) = fraction_ratio_i128(value)?;
    i64::try_from(numerator.div_euclid(denominator)).ok()
}

/// Truncates a finite, nonnegative time to whole ticks without floating point.
pub fn time_ticks(time: Time, ticks_per_second: u32) -> Option<u64> {
    if ticks_per_second == 0 {
        return None;
    }
    let (numerator, denominator) = fraction_ratio_i128(time.seconds)?;
    let (numerator, denominator) = (
        u128::try_from(numerator).ok()?,
        u128::try_from(denominator).ok()?,
    );
    u64::try_from(numerator.checked_mul(u128::from(ticks_per_second))? / denominator).ok()
}

pub fn fraction_ceil_i64(value: Fraction) -> Option<i64> {
    let (numerator, denominator) = fraction_ratio_i128(value)?;
    i64::try_from((-numerator).div_euclid(denominator).checked_neg()?).ok()
}

pub fn fraction_rem_euclid(value: Fraction, modulus: Fraction) -> Option<Fraction> {
    if modulus <= FRACTION_ZERO {
        return None;
    }
    let quotient = fraction_floor_i64(value / modulus)?;
    Some(value - modulus * fraction_from_integer(quotient))
}

pub fn frame_rate_from_duration(duration: Duration) -> Option<Fraction> {
    let nanoseconds = duration.as_nanos();
    (nanoseconds > 0).then(|| {
        fraction_new(
            TIME_NANOSECONDS_PER_SECOND,
            nanoseconds.min(i64::MAX as u128) as i64,
        )
    })
}

/// Converts a zero-based frame to an exact time using checked rational math.
pub fn time_from_frame(frame: u64, frame_rate: Fraction) -> Option<Time> {
    time_from_signed_frame(i64::try_from(frame).ok()?, frame_rate)
}

/// Converts a signed frame index to an exact time using checked rational math.
pub fn time_from_signed_frame(frame: i64, frame_rate: Fraction) -> Option<Time> {
    let GenericFraction::Rational(Sign::Plus, rate) = frame_rate else {
        return None;
    };
    if *rate.numer() == 0 {
        return None;
    }
    let numerator = i128::from(frame).checked_mul(i128::from(*rate.denom()))?;
    let denominator = i128::from(*rate.numer());
    let divisor = gcd_u128(numerator.unsigned_abs(), denominator as u128) as i128;
    Some(Time::from_fraction(
        i64::try_from(numerator / divisor).ok()?,
        i64::try_from(denominator / divisor).ok()?,
    ))
}

/// Returns the signed index of the frame whose half-open interval contains `time`.
pub fn frame_index(time: Time, frame_rate: Fraction) -> Option<i64> {
    let (time_num, time_den) = fraction_ratio_i128(time.seconds)?;
    let (rate_num, rate_den) = fraction_ratio_i128(frame_rate)?;
    if rate_num <= 0 {
        return None;
    }
    let num = time_num.checked_mul(rate_num)?;
    let den = time_den.checked_mul(rate_den)?;
    i64::try_from(num.div_euclid(den)).ok()
}

/// Returns the zero-based containing frame, clamping negative time to frame zero.
pub fn nonnegative_frame_index(time: Time, frame_rate: Fraction) -> Option<u64> {
    u64::try_from(frame_index(time, frame_rate)?.max(0)).ok()
}

/// Returns the number of half-open frames needed to cover a nonnegative duration.
pub fn frame_count(duration: Time, frame_rate: Fraction) -> Option<u64> {
    if duration <= Time::ZERO {
        return Some(0);
    }
    let (time_num, time_den) = fraction_ratio_i128(duration.seconds)?;
    let (rate_num, rate_den) = fraction_ratio_i128(frame_rate)?;
    if time_num <= 0 || rate_num <= 0 {
        return None;
    }
    let num = time_num.checked_mul(rate_num)?;
    let den = time_den.checked_mul(rate_den)?;
    u64::try_from(num.checked_add(den.checked_sub(1)?)? / den).ok()
}

pub fn frame_range(start: Time, end: Time, frame_rate: Fraction) -> Option<std::ops::Range<u64>> {
    let start = nonnegative_frame_index(start, frame_rate)?;
    let end = frame_count(end, frame_rate)?.max(start);
    Some(start..end)
}

pub fn time_from_sample_frame(frame: u64, sample_rate: u32) -> Time {
    assert!(sample_rate > 0, "sample rate must be positive");
    Time::from_fraction(
        i64::try_from(frame).expect("sample frame exceeds the exact time range"),
        i64::from(sample_rate),
    )
}

pub fn fit_nonnegative_fraction_pair(
    available: Fraction,
    first: Fraction,
    second: Fraction,
) -> (Fraction, Fraction) {
    let sum = first + second;
    if sum <= available || sum == FRACTION_ZERO {
        return (first, second);
    }
    let fitted_first = available * first / sum;
    (fitted_first, available - fitted_first)
}

fn gcd_u128(mut left: u128, mut right: u128) -> u128 {
    while right != 0 {
        (left, right) = (right, left % right);
    }
    left.max(1)
}

/// Returns the exact signed numerator and positive denominator of a finite fraction.
pub fn fraction_ratio_i128(value: Fraction) -> Option<(i128, i128)> {
    let GenericFraction::Rational(sign, ratio) = value else {
        return None;
    };
    let numerator = i128::from(*ratio.numer());
    Some((
        if sign == Sign::Minus {
            -numerator
        } else {
            numerator
        },
        i128::from(*ratio.denom()),
    ))
}

fn fraction_abs(value: Fraction) -> Fraction {
    match value {
        GenericFraction::Rational(_, ratio) => GenericFraction::Rational(Sign::Plus, ratio),
        _ => FRACTION_ZERO,
    }
}

/// Returns the timeline advancement rate (timeline seconds per wall-clock second)
/// for a warped recording clock over a set of active live clip playback speeds.
/// Falls back to `1x` when no speeds are active, all speeds are zero, or overlapping
/// live clips have conflicting speed magnitudes.
pub fn warped_recording_rate(speeds: &[Fraction]) -> Fraction {
    let mut magnitude: Option<Fraction> = None;
    for &speed in speeds {
        let abs = fraction_abs(speed);
        if abs <= FRACTION_ZERO {
            continue;
        }
        match magnitude {
            None => magnitude = Some(abs),
            Some(existing) if existing == abs => {}
            Some(_) => return fraction_from_integer(1),
        }
    }
    magnitude.map_or(fraction_from_integer(1), |abs| {
        fraction_from_integer(1) / abs
    })
}

/// Normalized recording progress in `[0.0, 1.0]` for a live clip under warped speed recording.
pub fn live_recording_progress(
    recorded_source: Time,
    timeline_duration: Time,
    playback_speed: Fraction,
    frame_rate: Fraction,
) -> f64 {
    let required = if timeline_duration <= Time::ZERO {
        Time::ZERO
    } else {
        let abs = fraction_abs(playback_speed);
        if abs <= FRACTION_ZERO {
            time_from_frame(1, frame_rate).unwrap_or(Time::ZERO)
        } else {
            timeline_duration.scaled(abs)
        }
    };
    if required <= Time::ZERO {
        0.0
    } else {
        time_ratio_f64(recorded_source, required).clamp(0.0, 1.0)
    }
}

/// Converts an exact time ratio to floating point at the native UI boundary.
pub fn time_ratio_f64(time: Time, duration: Time) -> f64 {
    if duration == Time::ZERO {
        return 0.0;
    }
    if let (Some((t_num, t_den)), Some((d_num, d_den))) = (
        fraction_ratio_i128(time.seconds),
        fraction_ratio_i128(duration.seconds),
    ) && let (Some(numerator), Some(denominator)) =
        (t_num.checked_mul(d_den), t_den.checked_mul(d_num))
        && denominator != 0
    {
        // Stay in exact integer arithmetic until this existing UI conversion.
        let value = numerator as f64 / denominator as f64;
        if value.is_finite() {
            return value;
        }
    }
    let ratio =
        BigFraction::from_fraction(time.seconds) / BigFraction::from_fraction(duration.seconds);
    let value = ratio
        .to_f64()
        .expect("time ratio must be representable as f64");
    assert!(value.is_finite(), "time ratio must be finite");
    value
}

impl Time {
    pub const ZERO: Self = Self {
        seconds: FRACTION_ZERO,
    };

    /// Rounds exact wide arithmetic once to nanoseconds, clamping to the Time domain.
    pub fn from_big_fraction(seconds: BigFraction) -> Self {
        let nanos = (seconds * BigFraction::from(TIME_NANOSECONDS_PER_SECOND)).round();
        let GenericFraction::Rational(sign, ratio) = nanos else {
            panic!("time must be a finite fraction");
        };
        // Read the unsigned magnitude before applying the sign: the fraction
        // crate's signed conversion cannot represent i64::MIN directly.
        let magnitude = ratio.numer().to_i128().unwrap_or(i128::MAX);
        Self::from_nanos_i128(if sign == Sign::Minus {
            -magnitude
        } else {
            magnitude
        })
    }

    pub fn scaled(self, factor: Fraction) -> Self {
        Self::from_big_fraction(
            BigFraction::from_fraction(self.seconds) * BigFraction::from_fraction(factor),
        )
    }

    pub fn from_seconds_f64(seconds: f64) -> Self {
        if !seconds.is_finite() {
            return Self::ZERO;
        }
        let nanos = (seconds * TIME_NANOSECONDS_PER_SECOND as f64).round();
        Self::from_nanos_i128(nanos.clamp(i128::MIN as f64, i128::MAX as f64) as i128)
    }

    pub fn from_seconds(value: i64) -> Self {
        Self {
            seconds: fraction_from_integer(value),
        }
    }

    pub fn from_seconds_u64(value: u64) -> Self {
        Self {
            seconds: Fraction::from(value),
        }
    }

    pub fn from_fraction(numerator: i64, denominator: i64) -> Self {
        Self {
            seconds: fraction_new(numerator, denominator),
        }
    }

    pub fn from_nanos(nanos: u64) -> Self {
        Self::from_fraction(
            nanos.min(i64::MAX as u64) as i64,
            TIME_NANOSECONDS_PER_SECOND,
        )
    }

    pub fn from_nanos_i128(nanos: i128) -> Self {
        Self::from_fraction(
            nanos.clamp(i64::MIN as i128, i64::MAX as i128) as i64,
            TIME_NANOSECONDS_PER_SECOND,
        )
    }

    pub fn from_duration(duration: Duration) -> Self {
        Self::from_nanos_i128(duration.as_nanos().min(i128::MAX as u128) as i128)
    }

    pub fn as_secs_f64(self) -> f64 {
        fraction_as_f64(self.seconds)
    }

    fn scale_nonnegative(self, scale: u128, ceil: bool) -> u64 {
        let GenericFraction::Rational(Sign::Plus, ratio) = self.seconds else {
            return 0;
        };
        let (num, den) = (
            u128::from(*ratio.numer()) * scale,
            u128::from(*ratio.denom()),
        );
        let scaled = if ceil { num.div_ceil(den) } else { num / den };
        scaled.min(u128::from(u64::MAX)) as u64
    }

    pub fn as_nonnegative_nanos(self) -> u64 {
        self.scale_nonnegative(TIME_NANOSECONDS_PER_SECOND as u128, false)
    }

    /// Round deadlines up so a timer never wakes before the rational time.
    pub fn as_nonnegative_duration_ceil(self) -> Duration {
        Duration::from_nanos(self.scale_nonnegative(TIME_NANOSECONDS_PER_SECOND as u128, true))
    }

    pub fn as_nanos_i128(self) -> i128 {
        match self.seconds {
            GenericFraction::Rational(sign, ratio) => {
                let nanos = i128::from(*ratio.numer()) * i128::from(TIME_NANOSECONDS_PER_SECOND)
                    / i128::from(*ratio.denom());
                if sign == Sign::Minus { -nanos } else { nanos }
            }
            _ => 0,
        }
    }

    pub fn as_sample_frame(self, sample_rate: u32) -> u64 {
        self.scale_nonnegative(u128::from(sample_rate), false)
    }

    pub fn as_frame(self, frame_rate: Fraction) -> u64 {
        nonnegative_frame_index(self, frame_rate).unwrap_or(0)
    }

    pub fn as_frame_ceil(self, frame_rate: Fraction) -> u64 {
        frame_count(self, frame_rate).unwrap_or(0)
    }

    pub fn saturating_add(self, other: Self) -> Self {
        Self {
            seconds: self.seconds + other.seconds,
        }
    }

    pub fn saturating_sub(self, other: Self) -> Self {
        if self <= other {
            Self::ZERO
        } else {
            self.signed_sub(other)
        }
    }

    pub fn signed_sub(self, other: Self) -> Self {
        Self {
            seconds: self.seconds - other.seconds,
        }
    }

    pub fn abs_diff(self, other: Self) -> Self {
        if self >= other {
            self.saturating_sub(other)
        } else {
            other.saturating_sub(self)
        }
    }

    pub fn snapped(self, step: Self) -> Self {
        let Some((step_num, step_den)) = fraction_ratio_i128(step.seconds) else {
            return self;
        };
        if step_num <= 0 {
            return self;
        }
        let Some((time_num, time_den)) = fraction_ratio_i128(self.seconds) else {
            return self;
        };
        let numerator = time_num
            .checked_mul(step_den)
            .expect("time snap numerator overflow");
        let denominator = time_den
            .checked_mul(step_num)
            .expect("time snap denominator overflow");
        let ticks = numerator
            .checked_add(denominator / 2)
            .expect("time snap rounding overflow")
            .div_euclid(denominator);
        Self {
            seconds: step.seconds
                * fraction_from_integer(i64::try_from(ticks).expect("time snap exceeds i64")),
        }
    }

    pub fn approx_eq(self, other: Self) -> bool {
        self.abs_diff(other).seconds <= fraction_new(1, TIME_NANOSECONDS_PER_SECOND)
    }

    pub fn clamp(self, min: Self, max: Self) -> Self {
        self.max(min).min(max)
    }

    pub fn as_label(self) -> String {
        format!("{}s", fraction_as_label(self.seconds))
    }
}

impl Default for Time {
    fn default() -> Self {
        Self::ZERO
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_rate_is_the_reciprocal_of_the_latest_render_cost() {
        assert_eq!(
            frame_rate_from_duration(Duration::from_millis(8)),
            Some(Fraction::from(125)),
        );
        assert_eq!(
            fraction_round_nonnegative_u64(
                frame_rate_from_duration(Duration::from_nanos(16_666_667))
                    .expect("nonzero render cost must have a frame rate"),
            ),
            60,
        );
        assert_eq!(frame_rate_from_duration(Duration::ZERO), None);
    }
}
