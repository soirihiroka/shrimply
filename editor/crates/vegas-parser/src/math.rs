use panko_core::{Fraction, Time, fraction_new};
use shrimply_media_import::interchange::snapped_range;
use std::ops::Range;

use crate::riff::bytes;

pub fn ticks(data: &[u8], offset: usize) -> Result<Time, String> {
    time(i64::from_le_bytes(bytes(data, offset)?))
}

pub fn time(ticks: i64) -> Result<Time, String> {
    if ticks < 0 {
        return Err("Negative VEGAS time".into());
    }
    Ok(Time::from_fraction(ticks, 10_000_000))
}

pub fn range(data: &[u8], offset: usize, step: Time) -> Result<Range<Time>, String> {
    let start = ticks(data, offset)?;
    let end = start.saturating_add(ticks(data, offset + 8)?);
    Ok(snapped_range(&(start..end), step))
}

pub fn speed(event: &[u8]) -> Result<Fraction, String> {
    let rate = f64::from_le_bytes(bytes(event, 40)?);
    // Preserve small retimes on long events without carrying the double's full denominator.
    const SCALE: i64 = 1_000_000;
    let units = (rate * SCALE as f64).round();
    if !(1.0..=f64::from(u32::MAX)).contains(&units) {
        return Err("Invalid VEGAS playback speed".into());
    }
    Ok(fraction_new(units as i64, SCALE))
}
