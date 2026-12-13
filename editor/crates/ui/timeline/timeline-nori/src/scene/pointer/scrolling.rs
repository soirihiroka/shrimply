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
    let pointer_x = pointer
        .map(|p| f64::from(p.x))
        .unwrap_or_else(|| timeline_x(*view) + viewport.timeline_width / 2.0);
    if ctrl {
        if pointer_x < timeline_x(*view) {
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
        view.scroll_seconds =
            pointer_seconds - (pointer_x - timeline_x(*view)) * view.seconds_per_pixel;
        viewport.clamp(view, min_spp);
        return None;
    }
    let (dx, dy) = match input {
        TimelineScrollInput::Wheel => (
            if delta.x.abs() > f32::EPSILON {
                delta.x as f64
            } else {
                delta.y as f64
            },
            0.0,
        ),
        TimelineScrollInput::Surface => (delta.x as f64, delta.y as f64),
    };
    let target = view.scroll_seconds + dx * view.seconds_per_pixel;
    let max_scroll = crate::math::max_horizontal_scroll_seconds(
        viewport.duration_seconds,
        viewport.timeline_width,
        view.seconds_per_pixel,
    );
    let overscroll = if dx.abs() <= f64::EPSILON {
        None
    } else if target < 0.0 {
        Some((
            TimelineOverscrollEdge::Left,
            (-target / view.seconds_per_pixel)
                .clamp(1.0, shrimply_components_nori::OVERSHOOT_MAX_DISTANCE),
        ))
    } else if target > max_scroll {
        Some((
            TimelineOverscrollEdge::Right,
            ((target - max_scroll) / view.seconds_per_pixel)
                .clamp(1.0, shrimply_components_nori::OVERSHOOT_MAX_DISTANCE),
        ))
    } else {
        None
    };
    view.scroll_seconds = target;
    view.scroll_y += dy;
    viewport.clamp(view, min_spp);
    overscroll
}
