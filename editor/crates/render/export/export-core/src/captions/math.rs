use panko_core::time_ticks;
use shrimply_project_document::caption::{CaptionItem, HorizontalAlign, VerticalAlign};

pub const DEFAULT_FONT_SIZE: u32 = 32;
pub const MILLIS_PER_CENTISECOND: u64 = 10;

pub fn reveal_intervals(offsets: impl Iterator<Item = u32>, duration: u64) -> Vec<(u64, u64)> {
    let mut bounds: Vec<_> = offsets
        .map(|ms| u64::from(ms) / MILLIS_PER_CENTISECOND)
        .filter(|&o| o < duration)
        .collect();
    bounds.sort_unstable();
    bounds.dedup();
    bounds.push(duration);
    bounds.windows(2).map(|w| (w[0], w[1])).collect()
}

pub fn cue_ticks(item: &CaptionItem, scale: u32) -> Result<(u64, u64), String> {
    let start =
        time_ticks(item.start, scale).ok_or("Caption start exceeds the timestamp range.")?;
    let min_end = start
        .checked_add(1)
        .ok_or("Caption end exceeds the timestamp range.")?;
    let end = time_ticks(item.end, scale).ok_or("Caption end exceeds the timestamp range.")?;
    Ok((start, end.max(min_end)))
}

pub fn timestamp(ticks: u64, scale: u32, sep: char) -> String {
    let scale = u64::from(scale);
    let secs = ticks / scale;
    let (h, m, s, f) = (secs / 3600, secs / 60 % 60, secs % 60, ticks % scale);
    if scale == u64::from(super::CENTIS_PER_SECOND) {
        format!("{h}:{m:02}:{s:02}{sep}{f:02}")
    } else {
        format!("{h:02}:{m:02}:{s:02}{sep}{f:03}")
    }
}

pub fn font_size(scale: u16) -> u32 {
    (DEFAULT_FONT_SIZE * u32::from(scale) / 100).max(1)
}

pub fn coordinate(percent: u8, dimension: u32) -> u32 {
    (u64::from(percent.min(100)) * u64::from(dimension) / 100) as u32
}

pub fn youtube_coordinate(value: u8) -> u8 {
    (((f32::from(value) - 2.0) / 0.96).round() as i32).clamp(0, 100) as u8
}

pub fn ytt_span_ms(item: &CaptionItem) -> (i128, i128) {
    let start = (item.start.as_nanos_i128() / 1_000_000).max(1);
    let end = (item.end.as_nanos_i128() / 1_000_000).max(start + 1);
    (start, end - start)
}

/// 3x3 alignment grid: `(row_from_top, col_from_left)` in `0..3`.
pub fn align_grid(item: &CaptionItem) -> (u8, u8) {
    let row = match item.v_align {
        VerticalAlign::Top => 0,
        VerticalAlign::Middle => 1,
        VerticalAlign::Bottom => 2,
    };
    let col = match item.h_align {
        HorizontalAlign::Left => 0,
        HorizontalAlign::Center => 1,
        HorizontalAlign::Right => 2,
    };
    (row, col)
}

pub fn ass_alignment(item: &CaptionItem) -> u8 {
    let (row, col) = align_grid(item);
    (2 - row) * 3 + col + 1
}

pub fn ytt_anchor(item: &CaptionItem) -> u8 {
    let (row, col) = align_grid(item);
    row * 3 + col
}

pub fn opacity(alpha: u8) -> String {
    let t = u32::from(alpha) * super::MILLIS_PER_SECOND / u32::from(u8::MAX);
    format!(
        "{}.{:03}",
        t / super::MILLIS_PER_SECOND,
        t % super::MILLIS_PER_SECOND
    )
}
