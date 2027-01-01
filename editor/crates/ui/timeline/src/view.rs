use super::*;
use crate::items::ItemEdge;

#[derive(Clone, Copy)]
pub struct TimelineViewState {
    pub scroll_seconds: f64,
    pub scroll_y: f64,
    pub track_height: f64,
    pub fixed_label_width: Option<f64>,
    pub track_index_width: f64,
    pub track_controls_progress: f64,
    pub seconds_per_pixel: f64,
    pub drag_start_x: f64,
    pub drag_start_y: f64,
    pub drag_start_scroll_seconds: f64,
    pub drag_start_scroll_y: f64,
    pub drag_start_seconds_per_pixel: f64,
    pub drag_moved: bool,
    pub drag_mode: DragMode,
    pub selection: Option<TimelineSelection>,
    pub initialized: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum DragMode {
    #[default]
    None,
    Cut,
    Seek,
    Cue,
    Select,
    Item,
    ResizeItem,
    Transition,
    MiddlePan,
    SliderMove,
    VerticalSliderMove,
}

#[derive(Clone)]
pub struct TransitionDrag {
    pub key: crate::project::ItemAddress,
    pub side: TransitionSide,
    pub target_duration: Time,
    pub target_timeline_duration: Time,
    pub remove: bool,
}

#[derive(Clone)]
pub struct ClipTransitionDrag {
    pub outgoing: crate::project::ItemAddress,
    pub incoming: crate::project::ItemAddress,
    pub cut: Time,
    pub target_cut: Time,
    pub original_duration: Option<Time>,
    pub target_duration: Option<Time>,
    pub handle: Option<ItemEdge>,
    pub center_resize: bool,
}

pub use shrimply_nori_components::EdgeOverscroll as TimelineOverscroll;

pub use shrimply_nori_components::Edge as TimelineOverscrollEdge;

#[derive(Clone, Copy)]
pub struct TimelineSelection {
    pub start: Time,
    pub end: Time,
    pub start_y: f64,
    pub end_y: f64,
    pub add_to_selection: bool,
    pub ignore_grouping: bool,
}

impl Default for TimelineViewState {
    fn default() -> Self {
        Self {
            scroll_seconds: 0.0,
            scroll_y: 0.0,
            track_height: DEFAULT_TRACK_HEIGHT,
            fixed_label_width: None,
            track_index_width: crate::metrics::MIN_TRACK_INDEX_WIDTH,
            track_controls_progress: 1.0,
            seconds_per_pixel: 1.0 / 60.0,
            drag_start_x: 0.0,
            drag_start_y: 0.0,
            drag_start_scroll_seconds: 0.0,
            drag_start_scroll_y: 0.0,
            drag_start_seconds_per_pixel: 1.0 / 60.0,
            drag_moved: false,
            drag_mode: DragMode::None,
            selection: None,
            initialized: false,
        }
    }
}

impl TimelineViewState {
    pub fn label_width(self) -> f64 {
        self.fixed_label_width.unwrap_or_else(|| {
            crate::math::track_label_width(self.track_index_width, self.track_controls_progress)
        })
    }

    pub fn timeline_x(self) -> f64 {
        self.label_width()
    }

    pub fn restore_zoom(&mut self, zoom: Option<Time>) {
        if let Some(spp) = zoom
            .filter(|z| *z > Time::ZERO)
            .map(Time::as_secs_f64)
            .filter(|v| v.is_finite())
        {
            self.seconds_per_pixel = spp;
            self.drag_start_seconds_per_pixel = spp;
            self.initialized = true;
        }
    }

    pub(crate) fn begin_drag(&mut self, x: f64, y: f64) {
        self.drag_start_x = x;
        self.drag_start_y = y;
        self.drag_start_scroll_seconds = self.scroll_seconds;
        self.drag_start_scroll_y = self.scroll_y;
        self.drag_start_seconds_per_pixel = self.seconds_per_pixel;
        self.drag_moved = false;
    }

    pub fn begin_pan(&mut self, point: panko::DVec2) {
        self.begin_drag(point.x, point.y);
        self.drag_mode = DragMode::MiddlePan;
    }

    pub fn pan_to(&mut self, point: panko::DVec2) {
        self.scroll_seconds =
            self.drag_start_scroll_seconds - (point.x - self.drag_start_x) * self.seconds_per_pixel;
        self.scroll_y = self.drag_start_scroll_y - (point.y - self.drag_start_y);
    }

    pub fn initialize(
        &mut self,
        duration_seconds: f64,
        timeline_width: f64,
        min_seconds_per_pixel: f64,
    ) {
        if !self.initialized
            && timeline_width > 0.0
            && duration_seconds.is_finite()
            && duration_seconds > 0.0
        {
            self.seconds_per_pixel = (duration_seconds / timeline_width)
                .clamp(min_seconds_per_pixel, MAX_SECONDS_PER_PIXEL);
            self.initialized = true;
        }
    }

    pub fn clamp(
        &mut self,
        duration_seconds: f64,
        timeline_width: f64,
        min_seconds_per_pixel: f64,
        track_content_height: f64,
        height: f64,
    ) {
        self.seconds_per_pixel = self
            .seconds_per_pixel
            .clamp(min_seconds_per_pixel, MAX_SECONDS_PER_PIXEL);
        let max_scroll = crate::math::max_horizontal_scroll_seconds(
            duration_seconds,
            timeline_width,
            self.seconds_per_pixel,
        );
        self.scroll_seconds = self.scroll_seconds.clamp(0.0, max_scroll);
        self.clamp_y(track_content_height, height);
    }

    pub fn clamp_y(&mut self, track_content_height: f64, height: f64) {
        self.scroll_y = self
            .scroll_y
            .clamp(0.0, max_scroll_y(track_content_height, height));
    }

    /// The view is clamped before following. The target is within the timeline
    /// duration, so following can only overshoot the lower scroll bound.
    pub(super) fn keep_time_visible(&mut self, time: Time, timeline_width: f64) {
        let visible_seconds = timeline_width * self.seconds_per_pixel;
        if !visible_seconds.is_finite() || visible_seconds <= 0.0 {
            return;
        }
        let margin = PLAYHEAD_SCROLL_MARGIN_PX
            .max(PLAYHEAD_HANDLE_WIDTH)
            .min(timeline_width / 2.0)
            * self.seconds_per_pixel;
        let t = time.as_secs_f64().max(0.0);
        if t < self.scroll_seconds + margin {
            self.scroll_seconds = (t - margin).max(0.0);
        } else if t > self.scroll_seconds + visible_seconds - margin {
            self.scroll_seconds = t - visible_seconds + margin;
        }
    }

    pub(super) fn page_time_visible(&mut self, time: Time, timeline_width: f64) {
        let visible_seconds = timeline_width * self.seconds_per_pixel;
        if !visible_seconds.is_finite() || visible_seconds <= 0.0 {
            return;
        }
        let margin = PLAYHEAD_SCROLL_MARGIN_PX
            .max(PLAYHEAD_HANDLE_WIDTH)
            .min(timeline_width / 2.0)
            * self.seconds_per_pixel;
        let t = time.as_secs_f64().max(0.0);
        if t < self.scroll_seconds + margin || t > self.scroll_seconds + visible_seconds - margin {
            self.scroll_seconds = (t - margin).max(0.0);
        }
    }

    pub(super) fn center_time(&mut self, time: Time, timeline_width: f64) {
        let visible = timeline_width * self.seconds_per_pixel;
        if visible.is_finite() && visible > 0.0 {
            self.scroll_seconds = time.as_secs_f64() - visible / 2.0;
        }
    }
}
