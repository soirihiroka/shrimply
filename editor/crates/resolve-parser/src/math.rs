use panko_core::{
    Fraction, Time, fraction_from_f64, fraction_new, frame_index, frame_rate_from_f64,
    time_from_signed_frame,
};
use shrimply_project_document::project::CanvasSize;
use std::ops::Range;

fn number_bytes(hex: &str, offset: usize) -> Option<[u8; 8]> {
    let hex = hex.as_bytes().get(offset..offset + 16)?;
    let mut bytes = [0; 8];
    for (byte, pair) in bytes.iter_mut().zip(hex.as_chunks::<2>().0) {
        *byte = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(bytes)
}

fn double(bytes: [u8; 8], little_endian: bool) -> Option<f64> {
    let number = if little_endian {
        f64::from_le_bytes(bytes)
    } else {
        f64::from_be_bytes(bytes)
    };
    number.is_finite().then_some(number)
}

pub(super) fn frame_rate(hex: &str) -> Option<Fraction> {
    let rate = double(number_bytes(hex, 0)?, true)?;
    // Resolve stores nominal or fractional NTSC rates as IEEE doubles.
    for numerator in [24_000, 30_000, 48_000, 60_000, 120_000] {
        if (rate - f64::from(numerator) / 1001.0).abs() < 0.001 {
            return Some(fraction_new(i64::from(numerator), 1001));
        }
    }
    frame_rate_from_f64(rate)
}

pub(super) fn canvas_size(hex: &str) -> Option<CanvasSize> {
    Some(CanvasSize {
        width: u32::try_from(u64::from_be_bytes(number_bytes(hex, 0)?)).ok()?,
        height: u32::try_from(u64::from_be_bytes(number_bytes(hex, 16)?)).ok()?,
    })
}

pub(super) fn sequence_start(hex: &str, fps: Fraction) -> Option<i64> {
    let seconds = fraction_from_f64(double(number_bytes(hex, 0)?, true)?);
    let step = time_from_signed_frame(1, fps)?;
    frame_index(Time { seconds }.snapped(step), fps)
}

pub(super) fn source_duration(hex: &str, media_rate: Fraction) -> Option<Time> {
    // Tag 02 is a normal-speed map. Its big-endian double is the last sample time.
    let time_map = hex.strip_prefix("02")?;
    let seconds = double(number_bytes(time_map, 0)?, false)?;
    if seconds < 0.0 {
        return None;
    }
    let duration = Time {
        seconds: fraction_from_f64(seconds),
    };
    Some(duration.saturating_add(time_from_signed_frame(1, media_rate)?))
}

pub(super) fn clip_range(
    start: i64,
    duration: i64,
    origin: i64,
    fps: Fraction,
) -> Option<Range<Time>> {
    let start = start.checked_sub(origin)?;
    let end = start.checked_add(duration)?;
    if start < 0 || end <= start {
        return None;
    }
    Some(time_from_signed_frame(start, fps)?..time_from_signed_frame(end, fps)?)
}

pub(super) fn conform_range(range: Range<Time>, fps: Fraction) -> Option<Range<Time>> {
    let range = shrimply_media_import::interchange::snapped_range(
        &range,
        time_from_signed_frame(1, fps)?,
    );
    (range.start < range.end).then_some(range)
}
