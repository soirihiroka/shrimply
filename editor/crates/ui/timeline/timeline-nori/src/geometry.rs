use super::*;
use nori::scrollbar::{Axis, Scrollbar};

pub fn timeline_track_content_height(
    project: &Project,
    virtual_tracks: &[(TrackKind, usize)],
) -> f64 {
    (crate::rows::rows(project).len() + virtual_tracks.len() + 1).max(1) as f64 * TRACK_HEIGHT
}

pub(crate) fn track_content_height_for_rows(row_count: usize, virtual_count: usize) -> f64 {
    (row_count + virtual_count + 1).max(1) as f64 * TRACK_HEIGHT
}

pub fn visible_track_height(height: f64) -> f64 {
    (height - RULER_HEIGHT).max(0.0)
}

pub fn max_scroll_y(track_content_height: f64, height: f64) -> f64 {
    (track_content_height - visible_track_height(height)).max(0.0)
}

pub fn timeline_x(view: TimelineViewState) -> f64 {
    view.timeline_x()
}

pub fn timeline_width(width: f64, view: TimelineViewState) -> f64 {
    (width - timeline_x(view) - TIMELINE_PADDING_RIGHT).max(0.0)
}

#[derive(Clone, Copy)]
pub(crate) struct TrackViewport {
    pub timeline_width: f64,
    pub height: f64,
    pub track_content_height: f64,
    pub duration_seconds: f64,
}

impl TrackViewport {
    pub fn clamp(self, view: &mut TimelineViewState, min_seconds_per_pixel: f64) {
        view.clamp(
            self.duration_seconds,
            self.timeline_width,
            min_seconds_per_pixel,
            self.track_content_height,
            self.height,
        );
    }

    pub fn can_scroll_y(self) -> bool {
        let visible = visible_track_height(self.height);
        visible > 0. && self.track_content_height > visible
    }

    pub fn scrollbars(
        self,
        view: TimelineViewState,
        layout: nori::scrollbar::ScrollbarLayout,
    ) -> (Scrollbar, Option<Scrollbar>) {
        let visible = self.timeline_width * view.seconds_per_pixel;
        let theme = crate::theme::current();
        let horizontal = Scrollbar {
            axis: Axis::Horizontal,
            layout,
            bounds: scrollbar_bounds(self.timeline_width, self.height, view),
            content_length: crate::math::max_horizontal_scroll_seconds(
                self.duration_seconds,
                self.timeline_width,
                view.seconds_per_pixel,
            ) + visible,
            viewport_length: visible,
            value: view.scroll_seconds,
            color: theme.view_fg,
            outline_color: theme.scrollbar_outline,
            state: nori::slider::idle_state(),
        };
        let vertical = self.can_scroll_y().then(|| Scrollbar {
            axis: Axis::Vertical,
            content_length: self.track_content_height,
            viewport_length: visible_track_height(self.height),
            value: view.scroll_y,
            ..horizontal
        });
        (horizontal, vertical)
    }
}

pub fn ruler_scale(view: TimelineViewState) -> ruler::TimelineScale {
    ruler::TimelineScale::new(
        Time::from_seconds_f64(view.scroll_seconds),
        Fraction::from(view.seconds_per_pixel),
    )
}

pub fn scrollbar_bounds(
    timeline_width: f64,
    height: f64,
    view: TimelineViewState,
) -> shrimply_components_nori::Rect {
    rect(
        timeline_x(view),
        RULER_HEIGHT,
        timeline_width,
        visible_track_height(height),
    )
}

pub fn x_to_time(x: f64, view: TimelineViewState) -> f64 {
    view.scroll_seconds + (x - timeline_x(view)) * view.seconds_per_pixel
}

pub use crate::math::{frame_width, time_to_x};

pub fn frame_step_seconds(project: &Project) -> f64 {
    project.frame_step().as_secs_f64()
}

pub fn frame_step(project: &Project) -> Time {
    project.frame_step()
}

pub fn min_seconds_per_pixel(frame_step_seconds: f64) -> f64 {
    (frame_step_seconds / MAX_FRAME_PIXEL_WIDTH).clamp(MIN_SECONDS_PER_PIXEL, MAX_SECONDS_PER_PIXEL)
}

pub fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
    Rect::from_min_size(
        vec2(x as f32, y as f32),
        vec2(width.max(0.0) as f32, height.max(0.0) as f32),
    )
}
