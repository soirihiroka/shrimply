use super::*;

pub(super) fn handle_scroll(
    view: &mut TimelineViewState,
    event: TimelineScrollEvent,
    viewport: TrackViewport,
    frame_step_seconds: f64,
) -> Option<(TimelineOverscrollEdge, f64)> {
    let TimelineScrollEvent {
        delta,
        ctrl,
        input,
        pointer,
    } = event;
    if delta.x.abs().max(delta.y.abs()) <= f32::EPSILON {
        return None;
    }
    let min_spp = min_seconds_per_pixel(frame_step_seconds);
    viewport.clamp(view, min_spp);
    let tx = view.timeline_x();
    let pointer_x = pointer
        .map(|p| f64::from(p.x))
        .unwrap_or_else(|| tx + viewport.timeline_width / 2.0);
    if ctrl && input == TimelineScrollInput::Wheel {
        if pointer_x < tx {
            return None;
        }
        let pointer_seconds = x_to_time(pointer_x, *view);
        let d = if delta.x.abs() > delta.y.abs() {
            delta.x
        } else {
            delta.y
        };
        let zoom = if d < 0.0 { 0.8 } else { 1.25 };
        view.seconds_per_pixel =
            (view.seconds_per_pixel * zoom).clamp(min_spp, MAX_SECONDS_PER_PIXEL);
        view.scroll_seconds = pointer_seconds - (pointer_x - tx) * view.seconds_per_pixel;
        viewport.clamp(view, min_spp);
        return None;
    }
    let (dx, dy) = match input {
        TimelineScrollInput::Wheel => (super::primary_delta(delta.x, delta.y), 0.0),
        TimelineScrollInput::Surface => (f64::from(delta.x), f64::from(delta.y)),
    };
    let target = view.scroll_seconds + dx * view.seconds_per_pixel;
    let max_scroll = crate::math::max_horizontal_scroll_seconds(
        viewport.duration_seconds,
        viewport.timeline_width,
        view.seconds_per_pixel,
    );
    let overscroll = (dx.abs() > f64::EPSILON).then_some(()).and_then(|()| {
        let (edge, excess) = if target < 0.0 {
            (TimelineOverscrollEdge::Left, -target)
        } else if target > max_scroll {
            (TimelineOverscrollEdge::Right, target - max_scroll)
        } else {
            return None;
        };
        Some((
            edge,
            (excess / view.seconds_per_pixel)
                .clamp(1.0, shrimply_components_nori::OVERSHOOT_MAX_DISTANCE),
        ))
    });
    view.scroll_seconds = target;
    view.scroll_y += dy;
    viewport.clamp(view, min_spp);
    overscroll
}
