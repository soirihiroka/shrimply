use std::ops::Range;

use panko_core::{
    Fraction, Time, fraction_new, fraction_ratio_i128, frame_index, time_from_signed_frame,
};
use serde_json::Value;

pub(super) fn number(value: &Value) -> Result<Fraction, String> {
    let value = value
        .as_number()
        .ok_or("OTIO time component is not a number")?;
    value
        .to_string()
        .parse()
        .map_err(|error| format!("invalid OTIO number {value}: {error}"))
}

pub(super) fn rational_rate(value: &Value) -> Result<Fraction, String> {
    let rate = value.to_string();
    // Exporters write both these nominal NTSC rates and their floating-point equivalents.
    let rate = match rate.as_str() {
        "23.976" | "23.976023976023978" => fraction_new(24_000, 1_001),
        "29.97" | "29.97002997002997" => fraction_new(30_000, 1_001),
        "59.94" | "59.94005994005994" => fraction_new(60_000, 1_001),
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

pub(super) fn duration(range: &Range<Time>) -> Time {
    range.end.saturating_sub(range.start)
}

pub(super) fn frame_time(time: Time, fps: Fraction) -> Result<Time, String> {
    let frame = frame_index(time, fps).ok_or("OTIO time is outside the frame grid")?;
    let snapped =
        time_from_signed_frame(frame, fps).ok_or("OTIO time is outside the frame grid")?;
    let next = time_from_signed_frame(
        frame
            .checked_add(1)
            .ok_or("OTIO time is outside the frame grid")?,
        fps,
    )
    .ok_or("OTIO time is outside the frame grid")?;
    Ok(if time.abs_diff(snapped) < next.abs_diff(time) {
        snapped
    } else {
        next
    })
}
