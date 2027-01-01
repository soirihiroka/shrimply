use std::ops::Range;

use panko_core::{
    Fraction, Time, fraction_new, fraction_ratio_i128, frame_index, time_from_signed_frame,
};
use serde_json::Value;

pub(super) fn number(value: &Value) -> Result<Fraction, String> {
    let n = value
        .as_number()
        .ok_or("OTIO time component is not a number")?;
    if let Some(u) = n.as_u64() {
        return Ok(Fraction::from(u));
    }
    if let Some(i) = n.as_i64() {
        return Ok(Fraction::from(i));
    }
    n.to_string()
        .parse()
        .map_err(|error| format!("invalid OTIO number {n}: {error}"))
}

pub(super) fn rational_rate(value: &Value) -> Result<Fraction, String> {
    let rate = match value.as_number() {
        Some(n) if n.is_f64() => {
            let s = n.to_string();
            // Exporters write both these nominal NTSC rates and their floating-point equivalents.
            match s.as_str() {
                "23.976" | "23.976023976023978" => fraction_new(24_000, 1_001),
                "29.97" | "29.97002997002997" => fraction_new(30_000, 1_001),
                "59.94" | "59.94005994005994" => fraction_new(60_000, 1_001),
                _ => s
                    .parse()
                    .map_err(|error| format!("invalid OTIO number {n}: {error}"))?,
            }
        }
        _ => number(value)?,
    };
    if rate <= Fraction::from(0_u8) {
        return Err("OTIO time rate must be positive".into());
    }
    Ok(rate)
}

pub(super) fn rational_time(value: &Value) -> Result<Time, String> {
    let seconds = number(&value["value"])? / rational_rate(&value["rate"])?;
    if fraction_ratio_i128(seconds).is_none() {
        return Err("OTIO time is outside the supported range".into());
    }
    Ok(Time { seconds })
}

pub(super) fn range_field(node: &Value, field: &str) -> Result<Option<Range<Time>>, String> {
    let value = &node[field];
    if value.is_null() {
        return Ok(None);
    }
    let start = rational_time(&value["start_time"])?;
    let length = rational_time(&value["duration"])?;
    let end = start.saturating_add(length);
    if length < Time::ZERO || fraction_ratio_i128(end.seconds).is_none() {
        return Err(format!("invalid OTIO {field}"));
    }
    Ok(Some(start..end))
}

pub(super) fn frame_time(time: Time, fps: Fraction) -> Result<Time, String> {
    const ERR: &str = "OTIO time is outside the frame grid";
    let frame = frame_index(time, fps).ok_or(ERR)?;
    let snapped = time_from_signed_frame(frame, fps).ok_or(ERR)?;
    let next = time_from_signed_frame(frame.checked_add(1).ok_or(ERR)?, fps).ok_or(ERR)?;
    Ok(if time.abs_diff(snapped) < next.abs_diff(time) {
        snapped
    } else {
        next
    })
}
