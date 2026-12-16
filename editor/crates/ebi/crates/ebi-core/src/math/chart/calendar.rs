//! UTC dates are measured relative to the domain start. This keeps nanosecond
//! differences intact until the numeric plot converts its coordinates to pixels.
use crate::Fraction;
use chrono::{DateTime, NaiveDate, TimeDelta, Utc};
use panko_core::{fraction_new, fraction_ratio_i128};
use std::fmt::Write;

const SECOND: i64 = 1_000_000_000;
const MINUTE: i64 = 60 * SECOND;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

fn parse(text: &str) -> Result<DateTime<Utc>, String> {
    if text.len() == 10
        && let Ok(date) = text.parse::<NaiveDate>()
    {
        return Ok(date.and_time(chrono::NaiveTime::MIN).and_utc());
    }
    if text.len() <= 35
        && text
            .split_once('.')
            .is_none_or(|(_, tail)| tail.bytes().take_while(u8::is_ascii_digit).count() <= 9)
        && let Ok(timestamp) = DateTime::parse_from_rfc3339(text)
        && timestamp.timestamp_subsec_nanos() < SECOND as u32
    {
        return Ok(timestamp.to_utc());
    }
    Err("expected YYYY-MM-DD or an RFC 3339 timestamp with at most nine fractional digits and no leap second".into())
}

pub fn elapsed(origin: &str, text: &str) -> Result<Fraction, String> {
    let nanos = (parse(text)? - parse(origin)?)
        .num_nanoseconds()
        .ok_or("DateTimeScale supports intervals up to about 292 years")?;
    Ok(fraction_new(nanos, SECOND))
}

fn nanos(seconds: Fraction) -> Result<i64, String> {
    let (n, d) = fraction_ratio_i128(seconds).ok_or("expected finite seconds")?;
    let ns = n * i128::from(SECOND);
    if ns % d != 0 {
        return Err("DateTimeScale ticks require whole nanoseconds".into());
    }
    i64::try_from(ns / d).map_err(|_| "date tick outside the supported interval".into())
}

// Prefer whole clock units for short ranges, whole days for longer ranges.
// Start at the domain's first instant, even when the UTC date changes mid-plot.
pub fn ticks(span: Fraction, count: usize) -> Result<Vec<Fraction>, String> {
    let end = nanos(span)?;
    if end <= 0 || !(2..=100).contains(&count) {
        return Err("DateTimeScale needs an increasing domain and 2 to 100 ticks".into());
    }
    let step = (end as u64).div_ceil((count - 1) as u64) as i64;
    let (unit, steps): (_, &[i64]) = match step {
        n if n < SECOND => (10_i64.pow(n.ilog10()), &[1, 2, 5, 10]),
        n if n < MINUTE => (SECOND, &[1, 2, 5, 10, 15, 30, 60]),
        n if n < HOUR => (MINUTE, &[1, 2, 5, 10, 15, 30, 60]),
        n if n < DAY => (HOUR, &[1, 2, 3, 6, 12, 24]),
        _ => (DAY, &[]),
    };
    let step = steps
        .iter()
        .map(|n| n * unit)
        .find(|&n| n >= step)
        .unwrap_or_else(|| step.saturating_add((DAY - step % DAY) % DAY))
        .min(end);
    Ok((0..=end / step)
        .map(|i| fraction_new(i * step, SECOND))
        .collect())
}

pub fn labels(
    origin: &str,
    ticks: &[Fraction],
    format: Option<&str>,
) -> Result<Vec<String>, String> {
    let start = parse(origin)?;
    let times = ticks
        .iter()
        .map(|&t| {
            start
                .checked_add_signed(TimeDelta::nanoseconds(nanos(t)?))
                .ok_or_else(|| "date tick is out of range".to_owned())
        })
        .collect::<Result<Vec<_>, String>>()?;
    let format = format.unwrap_or_else(|| {
        if times.iter().all(|t| t.time() == chrono::NaiveTime::MIN) {
            "%Y-%m-%d"
        } else if times.iter().any(|t| t.date_naive() != start.date_naive()) {
            "%Y-%m-%d %H:%M:%S%.f"
        } else {
            "%H:%M:%S%.f"
        }
    });
    if format.is_empty() || format.len() > 128 {
        return Err("date tick format requires 1 to 128 bytes".into());
    }
    times
        .into_iter()
        .map(|time| {
            let mut label = String::new();
            write!(label, "{}", time.format(format)).map_err(|_| "invalid UTC tick format")?;
            Ok(label)
        })
        .collect()
}
