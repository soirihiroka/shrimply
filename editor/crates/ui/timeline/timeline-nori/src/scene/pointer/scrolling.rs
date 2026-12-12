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
    let TrackViewport {
        timeline_width,
        height,
        track_content_height,
        duration_seconds,
    } = viewport;
    if delta.x.abs().max(delta.y.abs()) <= f32::EPSILON {
        return None;
    }

    let min_seconds_per_pixel = min_seconds_per_pixel(frame_step_seconds);
    view.clamp(
        duration_seconds,
        timeline_width,
        min_seconds_per_pixel,
        track_content_height,
        height,
    );
    let pointer_x = pointer
        .map(|pointer| f64::from(pointer.x))
        .unwrap_or_else(|| timeline_x(*view) + timeline_width / 2.0);

    if ctrl {
        if pointer_x < timeline_x(*view) {
            return None;
        }
        let pointer_seconds = x_to_time(pointer_x, *view);
        let delta = if delta.x.abs() > delta.y.abs() {
            delta.x as f64
        } else {
            delta.y as f64
        };
        let zoom = if delta < 0.0 { 0.8 } else { 1.25 };
        view.seconds_per_pixel =
            (view.seconds_per_pixel * zoom).clamp(min_seconds_per_pixel, MAX_SECONDS_PER_PIXEL);
        view.scroll_seconds =
            pointer_seconds - (pointer_x - timeline_x(*view)) * view.seconds_per_pixel;
        view.clamp(
            duration_seconds,
            timeline_width,
            min_seconds_per_pixel,
            track_content_height,
            height,
        );
        None
    } else {
        let (horizontal_delta, vertical_delta) = match input {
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
        let target = view.scroll_seconds + horizontal_delta * view.seconds_per_pixel;
        let max_scroll = crate::math::max_horizontal_scroll_seconds(
            duration_seconds,
            timeline_width,
            view.seconds_per_pixel,
        );
        let overscroll = if horizontal_delta.abs() <= f64::EPSILON {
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
        view.scroll_y += vertical_delta;
        view.clamp(
            duration_seconds,
            timeline_width,
            min_seconds_per_pixel,
            track_content_height,
            height,
        );
        overscroll
    }
}
