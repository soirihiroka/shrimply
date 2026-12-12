use panko_core::{BigFraction, fraction_from_f64};
pub use panko_media::*;

pub fn clip_speed_fraction(percentage: f64) -> panko_core::Fraction {
    panko_core::fraction_snapped(
        percentage / 100.0,
        panko_core::FRACTION_ZERO,
        panko_core::Fraction::new(1_u64, 100_u64),
    )
}

pub fn clip_speed_percentage(speed: panko_core::Fraction) -> f64 {
    (panko_core::fraction_as_f64(speed) * 100.0).round()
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
    let padding = crate::paint::MIN_ITEM_PIXEL_WIDTH;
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

/// Keep the time under the pointer fixed as the scale changes.
pub fn zoom_at_x(
    view: &mut crate::view::TimelineViewState,
    x: f64,
    factor: f64,
    minimum_seconds_per_pixel: f64,
) {
    if !factor.is_finite() || factor <= 0.0 {
        return;
    }
    let x = x.max(crate::geometry::timeline_x(*view));
    let anchor = time_at_x(*view, x);
    view.seconds_per_pixel = (view.seconds_per_pixel / factor).clamp(
        minimum_seconds_per_pixel,
        crate::metrics::MAX_SECONDS_PER_PIXEL,
    );
    view.scroll_seconds = Time::from_big_fraction(
        BigFraction::from_fraction(anchor.seconds)
            - BigFraction::from_fraction(fraction_from_f64(x - crate::geometry::timeline_x(*view)))
                * BigFraction::from_fraction(fraction_from_f64(view.seconds_per_pixel)),
    )
    .max(Time::ZERO)
    .as_secs_f64();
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

// Drawing coordinates retain the desktop's existing arithmetic and cost.
pub fn time_to_x(time_seconds: f64, x: f64, view: crate::TimelineViewState) -> f64 {
    x + (time_seconds - view.scroll_seconds) / view.seconds_per_pixel
}

pub fn frame_width(view: crate::TimelineViewState, frame_step_seconds: f64) -> f64 {
    if view.seconds_per_pixel <= 0.0 {
        1.0
    } else {
        frame_step_seconds / view.seconds_per_pixel
    }
}

/// Pan and zoom in one operation, preserving the time under the moving centroid.
pub fn touch_transform(
    view: &mut crate::TimelineViewState,
    previous: crate::Vec2,
    center: crate::Vec2,
    scale: f32,
    minimum: f64,
) {
    if !scale.is_finite() || scale <= 0.0 {
        return;
    }
    zoom_at_x(view, previous.x.into(), scale.into(), minimum);
    let delta = center - previous;
    view.scroll_seconds = panko_core::Time::from_seconds_f64(view.scroll_seconds)
        .signed_sub(
            panko_core::Time::from_seconds_f64(view.seconds_per_pixel)
                .scaled(panko_core::Fraction::from(delta.x)),
        )
        .max(panko_core::Time::ZERO)
        .as_secs_f64();
    view.scroll_y = (view.scroll_y - f64::from(delta.y)).max(0.0);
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
