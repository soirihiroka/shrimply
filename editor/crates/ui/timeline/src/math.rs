use panko_core::{BigFraction, fraction_as_f64, fraction_from_f64};
pub use panko_media::*;
use std::io::Write;

const TARGET_TICK_PIXELS: f64 = 120.0;

fn bf(value: f64) -> BigFraction {
    BigFraction::from_fraction(fraction_from_f64(value))
}

pub(crate) fn fmt_stack<'a, const N: usize>(
    buf: &'a mut [u8; N],
    args: std::fmt::Arguments<'_>,
) -> &'a str {
    let mut cursor = &mut buf[..];
    let _ = cursor.write_fmt(args);
    let len = N - cursor.len();
    std::str::from_utf8(&buf[..len]).unwrap_or("")
}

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

/// Fit the full timeline, or toggle between fit and detail around a playhead.
pub(crate) fn zoom_timeline(
    view: &mut crate::TimelineViewState,
    duration: Time,
    toggle_at: Option<Time>,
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
    if let Some(position) = toggle_at
        && view.seconds_per_pixel >= global * GLOBAL_THRESHOLD
    {
        let detail = (global * DETAIL_SCALE)
            .min(Time::from_seconds(MAX_DETAIL_SECONDS).as_secs_f64() / width)
            .max(minimum);
        view.seconds_per_pixel = detail;
        view.scroll_seconds = (position.as_secs_f64() - width * detail / 2.0).max(0.0);
    } else {
        view.seconds_per_pixel = global;
        view.scroll_seconds = 0.0;
    }
}

/// Envelope lengths stay independent of tempo. Only the pointer uses viewport units.
pub(crate) fn envelope_ms_after_drag(initial: u16, pixels: f32, ms_per_pixel: f32) -> u16 {
    (f32::from(initial) + pixels * ms_per_pixel).round() as u16
}

pub fn time_at_x(view: crate::view::TimelineViewState, x: f64) -> Time {
    Time::from_big_fraction(
        bf(view.scroll_seconds) + bf(x - view.timeline_x()) * bf(view.seconds_per_pixel),
    )
    .max(Time::ZERO)
}

/// Move the paint origin and visible time together so clips keep their screen
/// coordinates while extending behind frozen labels. Never draw before time zero.
pub(crate) fn track_paint_view(
    mut view: crate::view::TimelineViewState,
    width: f64,
    underlap: bool,
) -> (crate::view::TimelineViewState, f64, f64) {
    let origin = view.timeline_x();
    if !underlap || view.scroll_seconds <= 0. {
        return (view, origin, width);
    }
    let extension = (view.scroll_seconds / view.seconds_per_pixel).min(origin);
    view.scroll_seconds = (view.scroll_seconds - extension * view.seconds_per_pixel).max(0.);
    (view, origin - extension, width + extension)
}

/// Conservative bounds include the minimum-width pixel used for subpixel clips.
pub fn visible_item_times(view: crate::view::TimelineViewState, width: f64) -> (Time, Time) {
    let origin = view.timeline_x();
    let padding = crate::metrics::MIN_ITEM_PIXEL_WIDTH;
    (
        time_at_x(view, origin - padding),
        time_at_x(view, origin + width + padding),
    )
}

/// Both collector series are sorted and disjoint. Include the preceding
/// pixel because even a subpixel sample paints a one-pixel marker.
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
    Time::from_big_fraction(bf(view.seconds_per_pixel) * bf(radius_pixels))
}

pub(crate) fn step_timeline_zoom(
    view: &mut crate::TimelineViewState,
    position: Time,
    width: f64,
    minimum: f64,
    zoom_in: bool,
) {
    let origin = view.timeline_x();
    let playhead = time_to_x(position.as_secs_f64(), origin, *view);
    let anchor = if (origin..=origin + width).contains(&playhead) {
        playhead
    } else {
        origin + width / 2.
    };
    zoom_and_pan_x(
        view,
        anchor,
        anchor,
        if zoom_in { 2. } else { 0.5 },
        minimum,
    );
}

pub(crate) fn wheel_zoom_scale(delta: crate::Vec2, unit: nori::input::ScrollUnit) -> Option<f64> {
    let d = if delta.x.abs() > delta.y.abs() {
        delta.x
    } else {
        delta.y
    };
    if !d.is_finite() || d.abs() <= f32::EPSILON {
        return None;
    }
    let steps = match unit {
        nori::input::ScrollUnit::Line => f64::from(d.signum()),
        nori::input::ScrollUnit::Pixel => f64::from(d) / crate::SCROLL_PIXELS_PER_STEP,
    };
    Some(1.25_f64.powf(-steps))
}

pub(crate) fn zoom_and_pan_x(
    view: &mut crate::view::TimelineViewState,
    anchor_x: f64,
    target_x: f64,
    factor: f64,
    minimum_seconds_per_pixel: f64,
) {
    if !factor.is_finite() || factor <= 0.0 || !anchor_x.is_finite() || !target_x.is_finite() {
        return;
    }
    let origin = view.timeline_x();
    let anchor_px = (anchor_x - origin).max(0.0);
    let pan_x = target_x - anchor_x;
    let anchor = time_at_x(*view, origin + anchor_px);
    view.seconds_per_pixel = (view.seconds_per_pixel / factor).clamp(
        minimum_seconds_per_pixel,
        crate::metrics::MAX_SECONDS_PER_PIXEL,
    );
    view.scroll_seconds = Time::from_big_fraction(
        BigFraction::from_fraction(anchor.seconds)
            - bf(anchor_px + pan_x) * bf(view.seconds_per_pixel),
    )
    .max(Time::ZERO)
    .as_secs_f64();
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

/// Keep the same fractional row under the pointer or moving pinch center.
pub(crate) fn set_track_height(
    view: &mut crate::TimelineViewState,
    height: f64,
    anchor_y: f64,
    pan_y: f64,
) {
    let offset = (anchor_y - crate::RULER_HEIGHT).max(0.);
    let row = (view.scroll_y + offset) / view.track_height;
    view.track_height = height.clamp(crate::MIN_TRACK_HEIGHT, crate::MAX_TRACK_HEIGHT);
    view.scroll_y = row * view.track_height - offset - pan_y;
}

pub(crate) fn track_row_at_y(view: crate::TimelineViewState, y: f64) -> Option<usize> {
    let offset = y - crate::RULER_HEIGHT + view.scroll_y;
    (offset.is_finite() && offset >= 0.).then_some((offset / view.track_height) as usize)
}

pub fn row_y(row: usize, track_height: f64) -> f64 {
    crate::RULER_HEIGHT + row as f64 * track_height
}

pub fn row_screen_y(row: usize, view: crate::TimelineViewState) -> f64 {
    row_y(row, view.track_height) - view.scroll_y
}

pub fn time_to_x(time_seconds: f64, x: f64, view: crate::TimelineViewState) -> f64 {
    x + (time_seconds - view.scroll_seconds) / view.seconds_per_pixel
}

pub fn item_rect(start: Time, end: Time, x: f64, view: crate::TimelineViewState) -> (f64, f64) {
    let left = time_to_x(start.as_secs_f64(), x, view);
    let width = end.signed_sub(start).as_secs_f64() / view.seconds_per_pixel;
    (left, width.max(crate::metrics::MIN_ITEM_PIXEL_WIDTH))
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
    let mult = [1.0, 2.0, 5.0]
        .into_iter()
        .find(|&m| magnitude * m >= raw)
        .unwrap_or(10.0);
    Fraction::from(magnitude * mult)
}

pub fn track_index_width(project: &crate::project::Project) -> f64 {
    let font = crate::renderer::FontId::proportional(crate::metrics::LABEL_FONT_SIZE);
    let glyph_width = |c: char| font.width(c.encode_utf8(&mut [0; 4]));
    let digit_width = "0123456789"
        .chars()
        .map(glyph_width)
        .fold(0.0_f32, f32::max);
    crate::items::ALL_TRACK_KINDS
        .into_iter()
        .filter_map(|kind| {
            let digits = crate::rows::track_count(project, kind)
                .checked_sub(1)?
                .checked_ilog10()
                .unwrap_or(0)
                + 1;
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
        + ((view.track_height - crate::metrics::TRACK_LABEL_BUTTON_SIZE) / 2.0).max(0.0);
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
pub fn transform_view(
    view: &mut crate::TimelineViewState,
    gesture: nori::input::TransformGesture,
    minimum: f64,
) {
    zoom_and_pan_x(
        view,
        gesture.anchor.x.into(),
        (gesture.anchor.x + gesture.pan.x).into(),
        gesture.scale,
        minimum,
    );
    view.scroll_y = (view.scroll_y - f64::from(gesture.pan.y)).max(0.0);
}

/// Match the shared painted playhead handle, including its triangular tip.
pub fn playhead_handle_contains(
    view: crate::TimelineViewState,
    time: Time,
    x: f64,
    y: f64,
) -> bool {
    use crate::metrics::*;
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

/// The glass underlay extends past the usable track area in both axes.
pub(crate) fn waveform_spinner_bounds(
    body: crate::Rect,
    tracks: crate::Rect,
) -> Option<crate::Rect> {
    use crate::metrics::{
        ITEM_BORDER_STROKE_WIDTH, ITEM_ICON_PADDING, ITEM_ICON_SIZE, MIN_DETAILED_ITEM_WIDTH,
    };
    let visible = crate::Rect::from_min_max(body.min.max(tracks.min), body.max.min(tracks.max));
    let size = visible
        .expand(-ITEM_BORDER_STROKE_WIDTH)
        .size()
        .min_element()
        .min(ITEM_ICON_SIZE);
    (size >= MIN_DETAILED_ITEM_WIDTH as f32).then(|| {
        let padding = ITEM_ICON_PADDING.min((visible.width() - size) * 0.5);
        crate::Rect::from_xywh(
            visible.left() + padding,
            visible.center().y - size * 0.5,
            size,
            size,
        )
    })
}
