use super::*;

pub fn draw_natural_end_marker(
    painter: &TimelinePainter,
    marker: NaturalEndMarker,
    x: f64,
    y: f64,
    view: TimelineViewState,
    color: Color,
) {
    let Some(first_position) = marker.position else {
        return;
    };
    let scale = crate::geometry::ruler_scale(view);
    let mut position = first_position;
    if let Some(interval) = marker.repeat_interval {
        if interval <= Time::ZERO {
            return;
        }
        let visible_left = Time::from_seconds(
            (view.scroll_seconds - 2.0 * view.seconds_per_pixel).floor() as i64,
        );
        let threshold = marker.start.max(visible_left);
        let approx_steps =
            panko_core::time_ratio_f64(threshold.signed_sub(first_position), interval).floor();
        if approx_steps.is_finite() {
            let steps = approx_steps as i64;
            position =
                first_position.saturating_add(interval.scaled(panko_core::Fraction::from(steps)));
        }
        while position > threshold {
            let previous = position.signed_sub(interval);
            if previous <= threshold {
                break;
            }
            position = previous;
        }
        while position <= threshold {
            position = position.saturating_add(interval);
        }
    } else if position <= marker.start {
        return;
    }
    let marker_color = color.alpha_multiply(0.9);
    let marker_height = (TRACK_HEIGHT - 6.0).max(1.0);
    while position < marker.end {
        let marker_x = scale.time_to_x(position, x);
        painter.rect_filled(rect(marker_x - 1.0, y + 3.0, 2.0, marker_height), 0, marker_color);
        let Some(interval) = marker.repeat_interval else {
            break;
        };
        position = position.saturating_add(interval);
    }
}

pub fn draw_timed_item_box(painter: &TimelinePainter, item: TimedItemBox) {
    if item.bounds.width() <= 0.0 || item.bounds.height() <= 0.0 {
        return;
    }

    let real_span = marker_real_span(item.marker);
    let highlight = item.selected.then_some(item.selected_border_color);
    painter.rect_filled(
        item.bounds,
        0,
        if real_span.is_some() {
            item.fill.alpha_multiply(0.45)
        } else {
            item.fill
        },
    );
    if let Some((real_start, real_end)) = real_span {
        let (real_x, real_width) = item_rect(real_start, real_end, item.timeline_x, item.view);
        painter.rect_filled(
            rect(
                real_x,
                f64::from(item.bounds.min.y),
                real_width,
                f64::from(item.bounds.height()),
            ),
            0,
            item.fill,
        );
    }
    decoration::draw_item_border(painter, item.bounds, highlight);
}

pub fn marker_real_span(marker: NaturalEndMarker) -> Option<(Time, Time)> {
    let real_start = marker.real_start?;
    let real_end = marker.real_end?;
    let start = real_start.min(real_end).max(marker.start);
    let end = real_start.max(real_end).min(marker.end);
    (start < end).then_some((start, end))
}
