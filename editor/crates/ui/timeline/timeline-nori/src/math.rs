use panko_core::{BigFraction, Fraction, Time, fraction_as_f64, fraction_from_f64};
pub use panko_media::*;

const TARGET_TICK_PIXELS: f64 = 120.0;

pub fn clip_speed_fraction(percentage: f64) -> Fraction {
    panko_core::fraction_snapped(
        percentage / 100.0,
        panko_core::FRACTION_ZERO,
        Fraction::new(1_u64, 100_u64),
    )
}

pub fn clip_speed_percentage(speed: Fraction) -> f64 {
    (fraction_as_f64(speed) * 100.0).round()
}

pub fn toggle_timeline_zoom(
    view: &mut crate::TimelineViewState,
    duration: Time,
    position: Time,
    width: f64,
    minimum: f64,
) {
    const DETAIL_SCALE: f64 = 0.05;
    const MAX_DETAIL_SECONDS: i64 = 10;
    const GLOBAL_THRESHOLD: f64 = 0.8;
    if width <= 0.0 {
        return;
    }
    let global = (duration.as_secs_f64() / width).clamp(minimum, crate::MAX_SECONDS_PER_PIXEL);
    let detail = (global * DETAIL_SCALE)
        .min(Time::from_seconds(MAX_DETAIL_SECONDS).as_secs_f64() / width)
        .max(minimum);
    let zoomed_in = view.seconds_per_pixel < global * GLOBAL_THRESHOLD;
    view.seconds_per_pixel = if zoomed_in { global } else { detail };
    view.scroll_seconds = if zoomed_in {
        0.0
    } else {
        (position.as_secs_f64() - width * detail / 2.0).max(0.0)
    };
}

pub fn time_at_x(view: crate::view::TimelineViewState, x: f64) -> Time {
    Time::from_big_fraction(
        BigFraction::from_fraction(fraction_from_f64(view.scroll_seconds))
            + BigFraction::from_fraction(fraction_from_f64(x - crate::geometry::timeline_x(view)))
                * BigFraction::from_fraction(fraction_from_f64(view.seconds_per_pixel)),
    )
    .max(Time::ZERO)
}

/// Conservative bounds include the minimum-width pixel used for subpixel clips.
pub fn visible_item_times(view: crate::view::TimelineViewState, width: f64) -> (Time, Time) {
    let origin = crate::geometry::timeline_x(view);
    let padding = crate::metrics::MIN_ITEM_PIXEL_WIDTH;
    (
        time_at_x(view, origin - padding),
        time_at_x(view, origin + width + padding),
    )
}

/// Both collector series are sorted and disjoint. Include the preceding
/// pixel because even a subpixel sample paints a one-pixel marker.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn visible_markers<T>(
    ranges: &[T],
    view: crate::view::TimelineViewState,
    width: f64,
    times: impl Fn(&T) -> (Time, Time),
) -> &[T] {
    let left = view.scroll_seconds - view.seconds_per_pixel;
    let right = view.scroll_seconds + width * view.seconds_per_pixel;
    let start = ranges.partition_point(|r| times(r).1.as_secs_f64() <= left);
    let end = ranges.partition_point(|r| times(r).0.as_secs_f64() < right);
    &ranges[start..end]
}

pub fn snap_distance(view: crate::view::TimelineViewState, radius_pixels: f64) -> Time {
    Time::from_big_fraction(
        BigFraction::from_fraction(fraction_from_f64(view.seconds_per_pixel))
            * BigFraction::from_fraction(fraction_from_f64(radius_pixels)),
    )
}

fn zoom_and_pan_x(
    view: &mut crate::view::TimelineViewState,
    anchor_x: f64,
    target_x: f64,
    factor: f64,
    minimum_seconds_per_pixel: f64,
) {
    if !factor.is_finite() || factor <= 0.0 || !anchor_x.is_finite() || !target_x.is_finite() {
        return;
    }
    let origin = crate::geometry::timeline_x(*view);
    let anchor = time_at_x(*view, anchor_x.max(origin));
    view.seconds_per_pixel = (view.seconds_per_pixel / factor).clamp(
        minimum_seconds_per_pixel,
        crate::metrics::MAX_SECONDS_PER_PIXEL,
    );
    view.scroll_seconds = Time::from_big_fraction(
        BigFraction::from_fraction(anchor.seconds)
            - BigFraction::from_fraction(fraction_from_f64(target_x.max(origin) - origin))
                * BigFraction::from_fraction(fraction_from_f64(view.seconds_per_pixel)),
    )
    .max(Time::ZERO)
    .as_secs_f64();
}

/// Keep the time under the pointer fixed as the scale changes.
pub fn zoom_at_x(
    view: &mut crate::view::TimelineViewState,
    x: f64,
    factor: f64,
    minimum_seconds_per_pixel: f64,
) {
    zoom_and_pan_x(view, x, x, factor, minimum_seconds_per_pixel);
}

pub fn scroll_zoom_factor(delta: f64) -> f64 {
    (delta / crate::metrics::SCROLL_PIXELS_PER_STEP).exp()
}

pub fn pinch_zoom_factor(magnification: f64) -> f64 {
    magnification.exp()
}

pub(crate) fn max_horizontal_scroll_seconds(
    duration_seconds: f64,
    timeline_width: f64,
    seconds_per_pixel: f64,
) -> f64 {
    let visible_seconds = timeline_width * seconds_per_pixel;
    duration_seconds.max(visible_seconds) + visible_seconds
}

pub fn scrollbar_wheel_pages(delta: f64) -> f64 {
    const PAGE_FRACTION_PER_STEP: f64 = 0.25;
    delta / crate::metrics::SCROLL_PIXELS_PER_STEP * PAGE_FRACTION_PER_STEP
}

pub(crate) fn track_row_at_y(y: f64) -> Option<usize> {
    (y.is_finite() && y >= crate::metrics::RULER_HEIGHT).then(|| {
        ((y - crate::metrics::RULER_HEIGHT) / crate::metrics::TRACK_HEIGHT).floor() as usize
    })
}

pub fn row_y(row: usize) -> f64 {
    crate::metrics::RULER_HEIGHT + row as f64 * crate::metrics::TRACK_HEIGHT
}

pub fn row_screen_y(row: usize, view: crate::TimelineViewState) -> f64 {
    row_y(row) - view.scroll_y
}

pub fn time_to_x(time_seconds: f64, x: f64, view: crate::TimelineViewState) -> f64 {
    x + (time_seconds - view.scroll_seconds) / view.seconds_per_pixel
}

pub fn item_rect(start: Time, end: Time, x: f64, view: crate::TimelineViewState) -> (f64, f64) {
    let left = time_to_x(start.as_secs_f64(), x, view);
    let width = end.signed_sub(start).as_secs_f64() / view.seconds_per_pixel;
    (left, width.max(crate::metrics::MIN_ITEM_PIXEL_WIDTH))
}

pub fn preview_media_time_offset(
    offset: Time,
    old_start: Time,
    new_start: Time,
    playback_speed: Fraction,
) -> Time {
    offset.saturating_add(crate::project::scaled_time_delta(
        new_start.signed_sub(old_start),
        playback_speed,
    ))
}

pub fn frame_width(view: crate::TimelineViewState, frame_step_seconds: f64) -> f64 {
    if view.seconds_per_pixel <= 0.0 {
        1.0
    } else {
        frame_step_seconds / view.seconds_per_pixel
    }
}

pub fn nice_tick_step(seconds_per_pixel: Fraction) -> Fraction {
    let raw = (fraction_as_f64(seconds_per_pixel) * TARGET_TICK_PIXELS).max(0.001);
    let magnitude = 10_f64.powf(raw.log10().floor());
    for multiplier in [1.0, 2.0, 5.0, 10.0] {
        let step = magnitude * multiplier;
        if step >= raw {
            return Fraction::from(step);
        }
    }
    Fraction::from(magnitude * 10.0)
}

pub fn track_index_width(project: &crate::project::Project) -> f64 {
    use crate::items::TrackKind::{Audio, Caption, Comment, Video};
    let font = crate::renderer::FontId::proportional(crate::metrics::LABEL_FONT_SIZE);
    let glyph_width = |character: char| font.width(character.encode_utf8(&mut [0; 4]));
    let digit_width = "0123456789"
        .chars()
        .map(glyph_width)
        .fold(0.0_f32, f32::max);
    [
        (Video, project.video_tracks.len()),
        (Audio, project.audio_tracks.len()),
        (Caption, project.caption_tracks.len()),
        (Comment, project.comment_tracks.len()),
    ]
    .into_iter()
    .filter_map(|(kind, count)| {
        let index = count.checked_sub(1)?;
        let digits = index.checked_ilog10().unwrap_or(0) + 1;
        let prefix_width = glyph_width(crate::track_controls::track_index_prefix(kind));
        Some(
            2.0 * crate::metrics::TRACK_INDEX_PADDING
                + f64::from((prefix_width + digits as f32 * digit_width).ceil()),
        )
    })
    .fold(crate::metrics::MIN_TRACK_INDEX_WIDTH, f64::max)
}

pub fn track_label_width(index_width: f64, controls_progress: f64) -> f64 {
    index_width
        + crate::metrics::TRACK_LABEL_BUTTON_GAP
        + crate::metrics::TRACK_LABEL_BUTTON_STRIDE * (1.0 + 2.0 * controls_progress)
}

pub fn track_button_bounds_for_row(
    view: crate::TimelineViewState,
    row: usize,
    action: crate::draw_state::TrackLabelAction,
) -> Option<crate::renderer::Rect> {
    use crate::draw_state::TrackLabelAction;
    let progress = view.track_controls_progress;
    let slot = match action {
        TrackLabelAction::Toggle if progress >= 1.0 => 0.0,
        TrackLabelAction::Add if progress >= 1.0 => 1.0,
        TrackLabelAction::AudioRecord | TrackLabelAction::VideoRecord => 2.0 * progress,
        _ => return None,
    };
    let y = row_screen_y(row, view)
        + ((crate::metrics::TRACK_HEIGHT - crate::metrics::TRACK_LABEL_BUTTON_SIZE) / 2.0).max(0.0);
    Some(crate::geometry::rect(
        view.track_index_width
            + crate::metrics::TRACK_LABEL_BUTTON_GAP
            + slot * crate::metrics::TRACK_LABEL_BUTTON_STRIDE,
        y,
        crate::metrics::TRACK_LABEL_BUTTON_SIZE,
        crate::metrics::TRACK_LABEL_BUTTON_SIZE,
    ))
}

/// Pan and zoom in one operation, preserving the time under the moving centroid.
pub fn touch_transform(
    view: &mut crate::TimelineViewState,
    previous: crate::Vec2,
    center: crate::Vec2,
    scale: f32,
    minimum: f64,
) {
    if !scale.is_finite()
        || scale <= 0.0
        || !previous.x.is_finite()
        || !previous.y.is_finite()
        || !center.x.is_finite()
        || !center.y.is_finite()
    {
        return;
    }
    zoom_and_pan_x(
        view,
        previous.x.into(),
        center.x.into(),
        scale.into(),
        minimum,
    );
    view.scroll_y = (view.scroll_y - f64::from(center.y - previous.y)).max(0.0);
}

/// Match the shared painted playhead handle, including its triangular tip.
pub fn playhead_handle_contains(
    view: crate::TimelineViewState,
    time: Time,
    x: f64,
    y: f64,
) -> bool {
    use crate::metrics::{
        PLAYHEAD_HANDLE_HEIGHT, PLAYHEAD_HANDLE_TOP, PLAYHEAD_HANDLE_TRIANGLE_HEIGHT,
        PLAYHEAD_HANDLE_WIDTH,
    };
    if x < view.timeline_x() || y < PLAYHEAD_HANDLE_TOP {
        return false;
    }
    let handle_x = time_to_x(time.as_secs_f64(), view.timeline_x(), view);
    let bottom = PLAYHEAD_HANDLE_TOP + PLAYHEAD_HANDLE_HEIGHT;
    let half_width = PLAYHEAD_HANDLE_WIDTH * 0.5;
    if y <= bottom {
        (x - handle_x).abs() <= half_width
    } else {
        let tip = (y - bottom) / PLAYHEAD_HANDLE_TRIANGLE_HEIGHT;
        tip <= 1.0 && (x - handle_x).abs() <= half_width * (1.0 - tip)
    }
}

/// Emit each repeating (or single) natural-end position in `(threshold.max(start), end)`.
pub(crate) fn for_each_natural_end(
    start: Time,
    end: Time,
    threshold: Time,
    first: Option<Time>,
    interval: Option<Time>,
    mut emit: impl FnMut(Time),
) {
    let Some(mut position) = first else {
        return;
    };
    let lower = start.max(threshold);
    if let Some(interval) = interval {
        if interval <= Time::ZERO {
            return;
        }
        let approx_steps = panko_core::time_ratio_f64(lower.signed_sub(position), interval).floor();
        if approx_steps.is_finite() {
            position =
                position.saturating_add(interval.scaled(Fraction::from(approx_steps as i64)));
        }
        while position > lower {
            let previous = position.signed_sub(interval);
            if previous <= lower {
                break;
            }
            position = previous;
        }
        while position <= lower {
            position = position.saturating_add(interval);
        }
    } else if position <= lower {
        return;
    }
    while position < end {
        emit(position);
        let Some(interval) = interval else {
            break;
        };
        position = position.saturating_add(interval);
    }
}

/// Sort and coalesce time intervals separated by at most `tolerance` (strict `<` when `inclusive` is false).
pub(crate) fn merge_intervals(
    mut ranges: Vec<(Time, Time)>,
    tolerance: Time,
    inclusive: bool,
) -> Vec<(Time, Time)> {
    ranges.retain(|(start, end)| end > start);
    ranges.sort_by_key(|&(start, end)| (start, end));
    let mut merged: Vec<(Time, Time)> = Vec::with_capacity(ranges.len());
    for (start, end) in ranges {
        if let Some((_, last_end)) = merged.last_mut() {
            let limit = last_end.saturating_add(tolerance);
            let touches = if inclusive {
                start <= limit
            } else {
                start < limit
            };
            if touches {
                *last_end = (*last_end).max(end);
                continue;
            }
        }
        merged.push((start, end));
    }
    merged
}
