mod input;
pub use input::FrameGraphInputResult;

use crate::discrete;
use nori::{
    input::{PointerButton, PointerInput, PointerTool, ScrollUnit, TouchInput},
    scrollbar::{Axis, Scrollbar},
    slider,
};
use nori_signals::Memo;
use panko::DVec2;
use panko_core::Time;
use panko_interpolation::Interpolation;
use shrimply_components_nori::{
    Edge,
    canvas::{Painter, Rect, Vec2},
};
use uuid::Uuid;

use crate::{
    CURSOR_LANE_HEIGHT, GRAPH_PAD, GraphDomain, GraphScratch, KeyframeGraph, KeyframePoint,
    RawSegment, draw_state, fill_curve_progresses, graph_plot_width, graph_value_at,
    math::{Plot, contains_time, for_each_graph_point, key_neighbors, time_at_x},
    segment_time, sort_dedup_times,
};

const GRAPH_SLIDER_HEIGHT: f64 = 20.0;
const FRAME_GRAPH_HEIGHT: i32 = 132;
const HIT_RADIUS: f64 = 7.0;
const MINIMUM_VISIBLE_PIXELS: f64 = 10_000.0;
const MINIMUM_SECONDS_PER_PIXEL: f64 = 0.000_001;
const WHEEL_UNITS_PER_STEP: f64 = 120.0;
const SCROLLBAR_PAGE_FRACTION_PER_STEP: f64 = 0.25;

#[derive(Clone, Copy)]
pub enum FrameGraphKey {
    PreviousFrame,
    NextFrame,
    Start,
    End,
    ZoomIn,
    ZoomOut,
    Delete,
    Copy,
    Paste,
    TogglePlayback,
    ToggleKey,
    SetInterpolation(Interpolation),
}

#[derive(Clone)]
pub enum FrameGraphAction {
    PlayheadChanged(Time),
    KeysMoved(Vec<FrameGraphKeyMove>),
    KeysDeleted(Vec<Time>),
    KeyAdded(KeyframePoint),
    CopyRequested(Vec<Time>),
    PasteRequested(Time),
    TogglePlayback,
    EditStarted,
    EditFinished,
    EditCancelled,
    HistoryRequested {
        redo: bool,
    },
    ContextMenuRequested {
        point: Vec2,
        touch: bool,
    },
    InterpolationRequested {
        owner_id: Uuid,
        interpolation: Interpolation,
        point: Vec2,
        touch: bool,
    },
    InterpolationChanged {
        owners: Vec<Uuid>,
        interpolation: Interpolation,
    },
    TextInterpolationRequested {
        owner_id: Uuid,
        point: Vec2,
        touch: bool,
    },
}

#[derive(Clone, Copy)]
pub struct FrameGraphKeyMove {
    pub old_time: Time,
    pub time: Time,
    pub value: f64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum FrameGraphCommand {
    PreviousKey,
    ToggleKey,
    NextKey,
}

#[derive(Clone, Copy)]
pub struct FrameGraphStatus {
    pub can_previous: bool,
    pub can_next: bool,
    pub key_at_playhead: bool,
}

impl FrameGraphStatus {
    pub fn command_icon(self, command: FrameGraphCommand) -> &'static str {
        match command {
            FrameGraphCommand::PreviousKey => "go-previous-symbolic",
            FrameGraphCommand::ToggleKey if self.key_at_playhead => "list-remove-symbolic",
            FrameGraphCommand::ToggleKey => "list-add-symbolic",
            FrameGraphCommand::NextKey => "go-next-symbolic",
        }
    }

    pub fn command_label(self, command: FrameGraphCommand) -> std::borrow::Cow<'static, str> {
        shrimply_i18n::text(match command {
            FrameGraphCommand::PreviousKey => "Previous keyframe",
            FrameGraphCommand::ToggleKey if self.key_at_playhead => "Delete keyframe at playhead",
            FrameGraphCommand::ToggleKey => "Add keyframe at playhead",
            FrameGraphCommand::NextKey => "Next keyframe",
        })
    }
}

#[derive(Clone, Copy)]
struct GraphViewState {
    scroll_seconds: f64,
    seconds_per_pixel: f64,
    minimum_seconds_per_pixel: Option<f64>,
    initialized: bool,
}

impl GraphViewState {
    fn minimum_scale(&self, duration: f64) -> f64 {
        self.minimum_seconds_per_pixel
            .unwrap_or_else(|| (duration / MINIMUM_VISIBLE_PIXELS).max(MINIMUM_SECONDS_PER_PIXEL))
    }

    fn limits(&self, range: GraphDomain, width: f64) -> (f64, f64, f64) {
        let visible = graph_plot_width(width) * self.seconds_per_pixel;
        let min = range.0.as_secs_f64();
        (min, (range.1.as_secs_f64() - visible).max(min), visible)
    }

    fn can_scroll(&self, range: GraphDomain, width: f64) -> bool {
        graph_plot_width(width) * self.seconds_per_pixel < graph_duration_seconds(range)
    }

    fn initialize(&mut self, range: GraphDomain, width: f64) {
        if self.initialized || width <= 0.0 {
            return;
        }
        let duration = graph_duration_seconds(range);
        self.scroll_seconds = range.0.as_secs_f64();
        self.seconds_per_pixel =
            (duration / graph_plot_width(width)).max(self.minimum_scale(duration));
        self.initialized = true;
    }

    fn clamp(&mut self, range: GraphDomain, width: f64) {
        let (duration, plot_w) = (graph_duration_seconds(range), graph_plot_width(width));
        let min_spp = self.minimum_scale(duration);
        let max_spp = (duration / plot_w).max(min_spp);
        self.seconds_per_pixel = self.seconds_per_pixel.clamp(min_spp, max_spp);
        if (plot_w * self.seconds_per_pixel).clamp(0.0, duration) >= duration || width <= 0.0 {
            self.scroll_seconds = range.0.as_secs_f64();
            self.seconds_per_pixel = max_spp;
            return;
        }
        let (min, max, _) = self.limits(range, width);
        self.scroll_seconds = self.scroll_seconds.clamp(min, max);
    }

    fn domain(&self, range: GraphDomain, width: f64) -> GraphDomain {
        let end = (self.scroll_seconds + graph_plot_width(width) * self.seconds_per_pixel)
            .min(range.1.as_secs_f64());
        (
            Time::from_seconds_f64(self.scroll_seconds),
            Time::from_seconds_f64(end.max(self.scroll_seconds)),
        )
    }
}

enum ActiveDrag {
    Point(Time),
    Cursor,
    SelectBox {
        origin: Vec2,
        bounds: Rect,
        initial: Box<[Time]>,
    },
    Scrollbar {
        start_x: f64,
    },
    Pan {
        start_x: f64,
        start_scroll: f64,
    },
}

use shrimply_components_nori::EdgeOverscroll as GraphOverscroll;

enum PendingMove {
    Optimistic(KeyframeGraph),
    Refreshed,
}

pub struct FrameGraphState {
    pub(super) graph: KeyframeGraph,
    item_range: GraphDomain,
    frame_step: Time,
    pub(super) playhead: Time,
    pub(super) selected_keys: Vec<Time>,
    pub(super) focused_key: Option<Time>,
    view: GraphViewState,
    pointer: Option<Vec2>,
    active_drag: Option<ActiveDrag>,
    overscroll: Option<GraphOverscroll>,
    scrollbar: slider::Lifecycle,
    touch: TouchInput,
    touch_playhead: Option<Time>,
    text_interpolation: bool,
    snap_radius_px: Memo<Option<u32>>,
    scrollbar_layout: nori_theme::ScrollbarLayout,
    bounds: Rect,
    pending_move: Option<PendingMove>,
    pub(super) scratch: GraphScratch,
}

impl FrameGraphState {
    pub fn new(
        graph: KeyframeGraph,
        item_range: GraphDomain,
        frame_step: Time,
        playhead: Time,
        snap_radius_px: Memo<Option<u32>>,
    ) -> Self {
        assert!(
            item_range.1 >= item_range.0,
            "frame graph range is reversed"
        );
        assert!(frame_step > Time::ZERO, "frame graph step must be positive");
        let minimum_seconds_per_pixel = step_min_scale(&graph, frame_step);
        Self {
            graph,
            item_range,
            frame_step,
            playhead: playhead.clamp(item_range.0, item_range.1),
            selected_keys: Vec::new(),
            focused_key: None,
            view: GraphViewState {
                scroll_seconds: 0.0,
                seconds_per_pixel: 1.0 / 60.0,
                minimum_seconds_per_pixel,
                initialized: false,
            },
            pointer: None,
            active_drag: None,
            overscroll: None,
            scrollbar: slider::Lifecycle::default(),
            touch: TouchInput::default(),
            touch_playhead: None,
            text_interpolation: false,
            snap_radius_px,
            scrollbar_layout: Default::default(),
            bounds: Rect::from_xywh(0., 0., 1., 1.),
            pending_move: None,
            scratch: GraphScratch::default(),
        }
    }

    pub fn draw(
        &mut self,
        painter: &Painter,
        bounds: Rect,
        theme: &nori_theme::ResolvedTheme,
    ) -> Option<nori::animation::Instant> {
        self.bounds = bounds;
        let [width, height] = bounds.size().to_array().map(f64::from);
        self.scrollbar_layout = nori_theme::Theme::scrollbar_layout(theme);
        self.apply_scroll_callback(width, |sb, set| sb.apply_scroll(set));
        let content_height = graph_content_height(height);
        let plot = self.plot(width, content_height);
        let base_sb = self.scrollbar(width, height);
        let frame = self.scrollbar.frame(base_sb, self.pointer);
        let overscroll = if theme.style.scroll_behavior().overscroll_mode()
            == nori_theme::OverscrollMode::Edge
        {
            GraphOverscroll::sample(&mut self.overscroll)
        } else {
            self.overscroll = None;
            None
        };
        draw_state(self, painter, plot, height, frame, overscroll, theme);
        if let Some(ActiveDrag::SelectBox { bounds, .. }) = &self.active_drag {
            let mut bounds = *bounds;
            bounds.min.y = bounds.min.y.max(CURSOR_LANE_HEIGHT as f32);
            bounds.max.y = bounds.max.y.min(content_height as f32);
            if bounds.max.cmpgt(bounds.min).all() {
                shrimply_components_nori::theme::draw_selection_rect(
                    painter,
                    bounds,
                    theme.colors.accent_bg,
                );
            }
        }
        self.scrollbar.fade_deadline()
    }

    pub fn status(&self) -> FrameGraphStatus {
        let (prev, exact, next) = key_neighbors(&self.graph, self.playhead);
        FrameGraphStatus {
            can_previous: prev.is_some(),
            can_next: next.is_some(),
            key_at_playhead: exact.is_some(),
        }
    }

    pub fn preferred_height(&self) -> i32 {
        if matches!(self.graph, KeyframeGraph::Step { .. }) {
            discrete::CONTENT_HEIGHT + GRAPH_SLIDER_HEIGHT as i32
        } else {
            FRAME_GRAPH_HEIGHT
        }
    }

    pub fn replace_graph(
        &mut self,
        graph: KeyframeGraph,
        item_range: GraphDomain,
        frame_step: Time,
        playhead: Time,
    ) {
        assert!(
            item_range.1 >= item_range.0,
            "frame graph range is reversed"
        );
        assert!(frame_step > Time::ZERO, "frame graph step must be positive");
        self.item_range = item_range;
        self.frame_step = frame_step;
        self.set_playhead(playhead);
        self.view.minimum_seconds_per_pixel = step_min_scale(&graph, frame_step);
        self.view
            .clamp(item_range, f64::from(self.bounds.width().max(1.)));
        self.graph = graph;
        if self.pending_move.is_some() {
            self.pending_move = Some(PendingMove::Refreshed);
        } else {
            self.retain_valid_selection();
        }
    }

    pub fn set_playhead(&mut self, value: Time) {
        self.playhead = value.clamp(self.item_range.0, self.item_range.1);
    }

    pub fn set_text_interpolation(&mut self, enabled: bool) {
        self.text_interpolation = enabled;
    }

    pub fn settle_key_moves(&mut self, moves: &[FrameGraphKeyMove], times: Option<&[Time]>) {
        if let Some(times) = times {
            assert_eq!(moves.len(), times.len(), "incomplete keyframe move reply");
        }
        let canonical = |src: Time| {
            moves
                .iter()
                .enumerate()
                .find_map(|(i, m)| {
                    m.time
                        .approx_eq(src)
                        .then(|| times.map_or(m.old_time, |times| times[i]))
                })
                .unwrap_or(src)
        };
        if let Some(PendingMove::Optimistic(mut graph)) = self.pending_move.take() {
            if let Some(times) = times {
                if let KeyframeGraph::Step { points } = &mut graph {
                    move_step_points(points, moves, times);
                    self.graph = graph;
                } else {
                    remap_graph_times(&mut self.graph, canonical);
                }
            } else {
                self.graph = graph;
            }
        }
        self.remap_drag_times(canonical);
    }

    fn remap_drag_times(&mut self, remap: impl Fn(Time) -> Time) {
        self.selected_keys.iter_mut().for_each(|k| *k = remap(*k));
        self.focused_key = self.focused_key.map(&remap);
        if let Some(ActiveDrag::Point(active)) = &mut self.active_drag {
            *active = remap(*active);
        }
        sort_dedup_times(&mut self.selected_keys);
        self.retain_valid_selection();
    }

    fn begin_pointer(&mut self, input: PointerInput) -> Vec<FrameGraphAction> {
        let point = input.sample.position;
        let local = point - self.bounds.min;
        let [x, y] = local.to_array().map(f64::from);
        let [width, height] = self.bounds.size().to_array().map(f64::from);
        self.pointer = Some(local);
        let modifiers = input.modifiers;
        if input.button == PointerButton::Middle {
            self.scrollbar.cancel_scroll();
            self.active_drag = Some(ActiveDrag::Pan {
                start_x: x,
                start_scroll: self.view.scroll_seconds,
            });
            return Vec::new();
        }
        let content_height = graph_content_height(height);
        let plot = self.plot(width, content_height);
        let cursor = DVec2::new(x, y);
        if input.button == PointerButton::Secondary {
            let touch = input.tool == PointerTool::Touch;
            if let Some(time) = hit_graph_point(plot, &self.graph, cursor) {
                if !contains_time(&self.selected_keys, time) {
                    self.set_selection(vec![time], Some(time));
                }
            } else if let Some((owner_id, interpolation)) =
                hit_segment(plot, &self.graph, cursor, &mut self.scratch.progresses)
            {
                return vec![FrameGraphAction::InterpolationRequested {
                    owner_id,
                    interpolation,
                    point,
                    touch,
                }];
            } else if self.text_interpolation
                && y > CURSOR_LANE_HEIGHT
                && y < content_height
                && let Some(owner_id) = segment_owner_at_x(plot, &self.graph, x)
            {
                return vec![FrameGraphAction::TextInterpolationRequested {
                    owner_id,
                    point,
                    touch,
                }];
            }
            return vec![FrameGraphAction::ContextMenuRequested { point, touch }];
        }

        if let Some(sb) = self.scrollbar(width, height) {
            let (mut scroll_seconds, base) =
                (self.view.scroll_seconds, self.item_range.0.as_secs_f64());
            if self
                .scrollbar
                .begin(sb, local, |v| scroll_seconds = base + v)
                == slider::Begin::Drag
            {
                self.view.scroll_seconds = scroll_seconds;
                self.active_drag = Some(ActiveDrag::Scrollbar { start_x: x });
                return Vec::new();
            }
        }

        if y <= CURSOR_LANE_HEIGHT {
            self.active_drag = Some(ActiveDrag::Cursor);
            return self.seek_pointer(x, width);
        }
        if let Some(time) = hit_graph_point(plot, &self.graph, cursor) {
            if modifiers.primary() || modifiers.shift {
                if !contains_time(&self.selected_keys, time) {
                    self.selected_keys.push(time);
                    self.selected_keys.sort();
                }
                self.focused_key = Some(time);
            } else if !contains_time(&self.selected_keys, time) {
                self.set_selection(vec![time], Some(time));
            } else {
                self.focused_key = Some(time);
            }
            self.active_drag = Some(ActiveDrag::Point(time));
            return Vec::new();
        }
        self.active_drag = (y < content_height).then(|| {
            if !modifiers.primary() {
                self.selected_keys.clear();
                self.focused_key = None;
            }
            ActiveDrag::SelectBox {
                origin: local,
                bounds: Rect::from_min_max(local, local),
                initial: self.selected_keys.as_slice().into(),
            }
        });
        Vec::new()
    }

    fn update_pointer(&mut self, point: Vec2) -> Vec<FrameGraphAction> {
        let local = point - self.bounds.min;
        self.pointer = Some(local);
        let [x, y] = local.to_array().map(f64::from);
        let [width, height] = self.bounds.size().to_array().map(f64::from);
        let Some(drag) = &mut self.active_drag else {
            return Vec::new();
        };
        match drag {
            ActiveDrag::Scrollbar { start_x } => {
                let delta = x - *start_x;
                if self.scrollbar(width, height).is_some() {
                    self.apply_scroll_callback(width, |sb, set| sb.drag_by(delta, set));
                }
                Vec::new()
            }
            ActiveDrag::Pan {
                start_x,
                start_scroll,
            } => {
                let scroll = *start_scroll - self.view.seconds_per_pixel * (x - *start_x);
                self.set_scroll(width, scroll);
                Vec::new()
            }
            ActiveDrag::Cursor => self.drag_cursor(x, width),
            ActiveDrag::SelectBox {
                origin,
                bounds,
                initial,
            } => {
                *bounds = Rect::from_min_max(origin.min(local), origin.max(local));
                let area = *bounds;
                self.selected_keys.clear();
                self.selected_keys.extend_from_slice(initial);
                let plot = self.plot(width, graph_content_height(height));
                plot.for_each_keyframe(&self.graph, |time, pos| {
                    if area.contains(pos.as_vec2()) {
                        self.selected_keys.push(time);
                    }
                });
                sort_dedup_times(&mut self.selected_keys);
                self.focused_key = self.selected_keys.last().copied();
                Vec::new()
            }
            ActiveDrag::Point(focus_time) => {
                let focus_time = *focus_time;
                let plot = self.plot(width, graph_content_height(height));
                let is_step = matches!(self.graph, KeyframeGraph::Step { .. });
                let px = if is_step {
                    x - discrete::frame_width(width, plot.domain, self.frame_step) * 0.5
                } else {
                    x
                };
                let spp = graph_duration_seconds(plot.domain) / graph_plot_width(width);
                let raw_time =
                    time_at_x(px, width, plot.domain).clamp(self.item_range.0, self.item_range.1);
                let req_time = if let Some(radius) = self.snap_radius_px.get()
                    && (self.item_range.0..=self.item_range.1).contains(&self.playhead)
                    && (self.playhead.as_secs_f64() - raw_time.as_secs_f64()).abs()
                        <= spp * f64::from(radius)
                {
                    self.playhead
                } else {
                    raw_time
                };
                let raw_val = plot.value_at_y(y);
                let req_val = if is_step {
                    raw_val.clamp(0.0, 1.0)
                } else {
                    raw_val
                };
                let Some((moves, selected, focused)) = plan_point_moves(
                    &self.graph,
                    &self.selected_keys,
                    focus_time,
                    req_time,
                    req_val,
                    self.item_range,
                ) else {
                    return Vec::new();
                };
                self.pending_move = Some(PendingMove::Optimistic(self.graph.clone()));
                for m in &moves {
                    update_graph_point(&mut self.graph, m.old_time, m.time, m.value);
                }
                self.selected_keys = selected;
                self.focused_key = Some(focused);
                self.active_drag = Some(ActiveDrag::Point(focused));
                vec![
                    FrameGraphAction::EditStarted,
                    FrameGraphAction::KeysMoved(moves),
                ]
            }
        }
    }

    fn end_pointer(&mut self, cancelled: bool) -> Vec<FrameGraphAction> {
        let edited = matches!(self.active_drag, Some(ActiveDrag::Point(_)));
        self.scrollbar.end_drag();
        self.active_drag = None;
        // A release may itself emit KeysMoved. Keep its snapshot until the model replies.
        if cancelled {
            self.pending_move = None;
        }
        if self.pending_move.is_none() {
            self.retain_valid_selection();
        }
        if cancelled {
            let mut actions = vec![FrameGraphAction::EditCancelled];
            if let Some(time) = self.touch_playhead.take() {
                actions.push(FrameGraphAction::PlayheadChanged(time));
            }
            actions
        } else if edited {
            vec![FrameGraphAction::EditFinished]
        } else {
            Vec::new()
        }
    }

    fn scroll(&mut self, point: Vec2, delta: f64, control: bool, input: ScrollUnit) -> bool {
        let local = point - self.bounds.min;
        let [width, height] = self.bounds.size().to_array().map(f64::from);
        self.pointer = Some(local);
        if delta.abs() <= f64::EPSILON {
            return false;
        }
        self.view.initialize(self.item_range, width);
        self.view.clamp(self.item_range, width);
        if !control && self.scroll_should_propagate(width, delta) {
            self.overscroll = None;
            return false;
        }
        let (pages, units) = match input {
            ScrollUnit::Line => (
                delta * SCROLLBAR_PAGE_FRACTION_PER_STEP,
                delta * WHEEL_UNITS_PER_STEP,
            ),
            ScrollUnit::Pixel => (
                delta / WHEEL_UNITS_PER_STEP * SCROLLBAR_PAGE_FRACTION_PER_STEP,
                delta,
            ),
        };
        if !control
            && let Some(sb) = self.scrollbar(width, height)
            && self.apply_scroll_callback(width, |bar, set| {
                bar.scroll_pages_at(sb, Some(local), pages, set).handled
            })
        {
            return true;
        }
        if control {
            self.zoom_by(
                if delta < 0.0 { 0.8 } else { 1.25 },
                f64::from(local.x),
                width,
            );
        } else {
            self.set_scroll(
                width,
                self.view.scroll_seconds + self.view.seconds_per_pixel * units,
            );
        }
        true
    }

    fn zoom_by(&mut self, factor: f64, pointer_x: f64, width: f64) {
        self.scrollbar.cancel_scroll();
        let domain = self.domain(width);
        let pointer_time = time_at_x(pointer_x, width, domain);
        let plot_x = (pointer_x - GRAPH_PAD).clamp(0.0, graph_plot_width(width));
        self.view.seconds_per_pixel *= factor;
        self.view.clamp(self.item_range, width);
        self.view.scroll_seconds =
            pointer_time.as_secs_f64() - plot_x * self.view.seconds_per_pixel;
        self.view.clamp(self.item_range, width);
        self.overscroll = None;
    }

    pub fn key(&mut self, key: FrameGraphKey) -> FrameGraphInputResult {
        let actions = match key {
            FrameGraphKey::PreviousFrame => {
                self.seek(self.playhead.saturating_sub(self.frame_step))
            }
            FrameGraphKey::NextFrame => self.seek(self.playhead.saturating_add(self.frame_step)),
            FrameGraphKey::Start => self.seek(self.item_range.0),
            FrameGraphKey::End => self.seek(self.item_range.1),
            FrameGraphKey::ZoomIn | FrameGraphKey::ZoomOut => {
                let width = f64::from(self.bounds.width().max(1.));
                self.zoom_by(
                    if matches!(key, FrameGraphKey::ZoomIn) {
                        0.8
                    } else {
                        1.25
                    },
                    width * 0.5,
                    width,
                );
                Vec::new()
            }
            FrameGraphKey::Delete => self.delete_selected(),
            FrameGraphKey::Copy => {
                vec![FrameGraphAction::CopyRequested(self.selected_keys.clone())]
            }
            FrameGraphKey::Paste => vec![FrameGraphAction::PasteRequested(self.playhead)],
            FrameGraphKey::TogglePlayback => vec![FrameGraphAction::TogglePlayback],
            FrameGraphKey::ToggleKey => {
                let current = key_neighbors(&self.graph, self.playhead).1;
                self.toggle_key(current)
            }
            FrameGraphKey::SetInterpolation(interpolation) => {
                self.apply_interpolation(interpolation)
            }
        };
        FrameGraphInputResult::handled(actions, false)
    }

    pub fn command(&mut self, command: FrameGraphCommand) -> FrameGraphInputResult {
        let (previous, current, next) = key_neighbors(&self.graph, self.playhead);
        let actions = match command {
            FrameGraphCommand::PreviousKey => previous.map_or_else(Vec::new, |t| self.seek(t)),
            FrameGraphCommand::NextKey => next.map_or_else(Vec::new, |t| self.seek(t)),
            FrameGraphCommand::ToggleKey => self.toggle_key(current),
        };
        FrameGraphInputResult::handled(actions, true)
    }

    fn seek(&mut self, time: Time) -> Vec<FrameGraphAction> {
        self.set_playhead(time);
        vec![FrameGraphAction::PlayheadChanged(self.playhead)]
    }

    fn toggle_key(&mut self, current: Option<Time>) -> Vec<FrameGraphAction> {
        if let Some(time) = current {
            delete_graph_key(&mut self.graph, time);
            self.selected_keys.retain(|s| !s.approx_eq(time));
            self.focused_key = None;
            return vec![FrameGraphAction::KeysDeleted(vec![time])];
        }
        let point = KeyframePoint {
            time: self.playhead,
            value: graph_value_at(&self.graph, self.playhead),
        };
        insert_graph_key(&mut self.graph, point);
        self.selected_keys = vec![point.time];
        self.focused_key = Some(point.time);
        vec![FrameGraphAction::KeyAdded(point)]
    }

    fn delete_selected(&mut self) -> Vec<FrameGraphAction> {
        let mut times = std::mem::take(&mut self.selected_keys);
        if times.is_empty()
            && let Some(time) = key_neighbors(&self.graph, self.playhead).1
        {
            times.push(time);
        }
        for &time in &times {
            delete_graph_key(&mut self.graph, time);
        }
        self.focused_key = None;
        (!times.is_empty())
            .then_some(FrameGraphAction::KeysDeleted(times))
            .into_iter()
            .collect()
    }

    pub fn set_interpolation(&mut self, owner_id: Uuid, interpolation: Interpolation) {
        self.graph.for_each_segment_mut(|id, _, _, interp| {
            if id == owner_id {
                *interp = interpolation;
            }
        });
    }

    fn apply_interpolation(&mut self, interpolation: Interpolation) -> Vec<FrameGraphAction> {
        let mut owners = Vec::new();
        if !self.selected_keys.is_empty() {
            self.graph.for_each_segment(|owner_id, _, start, _, _| {
                if self.selected_keys.iter().any(|&t| start.approx_eq(t))
                    && !owners.contains(&owner_id)
                {
                    owners.push(owner_id);
                }
            });
            if owners.is_empty() {
                self.graph.for_each_segment(|owner_id, _, _, end, _| {
                    if self.selected_keys.iter().any(|&t| end.approx_eq(t))
                        && !owners.contains(&owner_id)
                    {
                        owners.push(owner_id);
                    }
                });
            }
        } else {
            let playhead = self.playhead;
            self.graph.for_each_segment(|owner_id, _, start, end, _| {
                if owners.is_empty() && playhead >= start && playhead < end {
                    owners.push(owner_id);
                }
            });
            if owners.is_empty() {
                self.graph.for_each_segment(|owner_id, _, start, end, _| {
                    if owners.is_empty() && playhead >= start && playhead <= end {
                        owners.push(owner_id);
                    }
                });
            }
        }
        if owners.is_empty() {
            return Vec::new();
        }
        for &owner_id in &owners {
            self.set_interpolation(owner_id, interpolation);
        }
        vec![FrameGraphAction::InterpolationChanged {
            owners,
            interpolation,
        }]
    }

    pub fn is_animating(&self) -> bool {
        self.touch.waiting_long_press()
            || self.overscroll.is_some()
            || self.scrollbar.visual_animating()
    }

    fn set_selection(&mut self, mut selected: Vec<Time>, focused: Option<Time>) {
        sort_dedup_times(&mut selected);
        self.focused_key = focused.filter(|t| contains_time(&selected, *t));
        self.selected_keys = selected;
    }

    fn domain(&mut self, width: f64) -> GraphDomain {
        self.view.initialize(self.item_range, width);
        self.view.clamp(self.item_range, width);
        self.view.domain(self.item_range, width)
    }

    fn plot(&mut self, width: f64, height: f64) -> Plot {
        let domain = self.domain(width);
        Plot::new(
            &self.graph,
            domain,
            width,
            height,
            self.frame_step,
            &mut self.scratch.progresses,
        )
    }

    fn seek_pointer(&mut self, x: f64, width: f64) -> Vec<FrameGraphAction> {
        let time = time_at_x(x, width, self.domain(width))
            .clamp(self.item_range.0, self.item_range.1)
            .snapped(self.frame_step);
        self.seek(time)
    }

    fn drag_cursor(&mut self, x: f64, width: f64) -> Vec<FrameGraphAction> {
        let (left, right) = (GRAPH_PAD, (width - GRAPH_PAD).max(GRAPH_PAD));
        let delta = if x < left {
            x - left
        } else if x > right {
            x - right
        } else {
            0.0
        };
        self.set_scroll(
            width,
            self.view.scroll_seconds + self.view.seconds_per_pixel * delta,
        );
        self.seek_pointer(x.clamp(left, right), width)
    }

    fn set_scroll(&mut self, width: f64, target: f64) {
        self.view.initialize(self.item_range, width);
        if !self.view.can_scroll(self.item_range, width) {
            self.view.clamp(self.item_range, width);
            self.overscroll = None;
            return;
        }
        let (min, max, _) = self.view.limits(self.item_range, width);
        let edge = if target < min {
            Some((Edge::Left, min - target))
        } else if target > max {
            Some((Edge::Right, target - max))
        } else {
            None
        };
        self.view.scroll_seconds = target.clamp(min, max);
        GraphOverscroll::update(
            &mut self.overscroll,
            edge.map(|(edge, dist)| {
                (
                    edge,
                    (dist / self.view.seconds_per_pixel)
                        .clamp(1.0, shrimply_components_nori::OVERSHOOT_MAX_DISTANCE),
                )
            }),
        );
    }

    fn scroll_should_propagate(&self, width: f64, delta: f64) -> bool {
        if !self.view.can_scroll(self.item_range, width) {
            return true;
        }
        let (min, max, _) = self.view.limits(self.item_range, width);
        let tol = self.view.seconds_per_pixel * 0.5;
        (delta < 0.0 && self.view.scroll_seconds <= min + tol)
            || (delta > 0.0 && self.view.scroll_seconds >= max - tol)
    }

    fn scrollbar(&self, width: f64, height: f64) -> Option<Scrollbar> {
        if !self.view.can_scroll(self.item_range, width) {
            return None;
        }
        let (min, _, visible) = self.view.limits(self.item_range, width);
        let duration = graph_duration_seconds(self.item_range);
        Some(Scrollbar {
            axis: Axis::Horizontal,
            layout: self.scrollbar_layout,
            bounds: Rect::from_xywh(
                0.0,
                graph_content_height(height) as f32,
                width.max(0.0) as f32,
                GRAPH_SLIDER_HEIGHT as f32,
            ),
            content_length: duration.max(visible),
            viewport_length: visible,
            value: (self.view.scroll_seconds - min).max(0.0),
            state: slider::idle_state(),
        })
    }

    fn apply_scroll_callback(
        &mut self,
        width: f64,
        run: impl FnOnce(&mut slider::Lifecycle, &mut dyn FnMut(f64)) -> bool,
    ) -> bool {
        let base = self.item_range.0.as_secs_f64();
        let mut scroll_seconds = self.view.scroll_seconds;
        let mut set = |v: f64| scroll_seconds = base + v;
        if run(&mut self.scrollbar, &mut set) {
            self.view.scroll_seconds = scroll_seconds;
            self.view.clamp(self.item_range, width);
            true
        } else {
            false
        }
    }

    fn retain_valid_selection(&mut self) {
        let times = self.graph.key_times();
        self.selected_keys.retain(|s| contains_time(&times, *s));
        self.focused_key = self
            .focused_key
            .filter(|f| contains_time(&self.selected_keys, *f));
    }
}

fn step_min_scale(graph: &KeyframeGraph, frame_step: Time) -> Option<f64> {
    matches!(graph, KeyframeGraph::Step { .. })
        .then(|| frame_step.as_secs_f64() / discrete::MAX_FRAME_WIDTH)
}

fn graph_content_height(height: f64) -> f64 {
    (height - GRAPH_SLIDER_HEIGHT).max(1.0)
}

fn graph_duration_seconds((start, end): GraphDomain) -> f64 {
    (end.as_secs_f64() - start.as_secs_f64()).max(0.001)
}

fn hit_graph_point(plot: Plot, graph: &KeyframeGraph, cursor: DVec2) -> Option<Time> {
    let mut best: Option<(f64, Time)> = None;
    plot.for_each_keyframe(graph, |time, pos| {
        let d = pos.distance(cursor);
        if d <= HIT_RADIUS && best.is_none_or(|(b, _)| d < b) {
            best = Some((d, time));
        }
    });
    best.map(|(_, t)| t)
}

fn hit_segment(
    plot: Plot,
    graph: &KeyframeGraph,
    cursor: DVec2,
    progresses: &mut Vec<f64>,
) -> Option<(Uuid, Interpolation)> {
    let mut closest: Option<(f64, Uuid, Interpolation)> = None;
    graph.for_each_segment(|owner_id, interp, start, end, sample| {
        fill_curve_progresses(interp, progresses);
        let mut prev = None;
        for &p in progresses.iter() {
            let Some(v) = sample(p) else {
                prev = None;
                continue;
            };
            let pt = DVec2::new(plot.x(segment_time(start, end, p)), plot.y(v));
            if let Some(a) = prev {
                let d = panko_geometry::distance_to_dsegment(cursor, a, pt);
                if closest.is_none_or(|(b, _, _)| d < b) {
                    closest = Some((d, owner_id, interp));
                }
            }
            prev = Some(pt);
        }
    });
    closest
        .filter(|(d, _, _)| *d <= HIT_RADIUS)
        .map(|(_, id, i)| (id, i))
}

fn segment_owner_at_x(plot: Plot, graph: &KeyframeGraph, x: f64) -> Option<Uuid> {
    let mut found = None;
    graph.for_each_segment(|owner_id, _, start, end, _| {
        if found.is_none() {
            let (s, e) = (plot.x(start), plot.x(end));
            if x > s.min(e) && x < s.max(e) {
                found = Some(owner_id);
            }
        }
    });
    found
}

fn move_step_points(points: &mut Vec<KeyframePoint>, moves: &[FrameGraphKeyMove], times: &[Time]) {
    let mut moved = Vec::with_capacity(moves.len());
    for (index, key) in moves.iter().enumerate() {
        let old_time = key.old_time;
        assert!(
            !moves[..index]
                .iter()
                .any(|prev| prev.old_time.approx_eq(old_time)),
            "reconciled step keyframe move is duplicated"
        );
        moved.push(
            points
                .iter()
                .find(|p| p.time.approx_eq(old_time))
                .copied()
                .expect("reconciled step keyframe is missing"),
        );
    }
    points.retain(|p| !moves.iter().any(|m| p.time.approx_eq(m.old_time)));
    let mut dest: Vec<KeyframePoint> = Vec::with_capacity(moved.len());
    for (mut point, &time) in moved.into_iter().zip(times) {
        points.retain(|o| !o.time.approx_eq(time));
        dest.retain(|o| !o.time.approx_eq(time));
        point.time = time;
        dest.push(point);
    }
    points.extend(dest);
    points.sort_by_key(|p| p.time);
}

fn plan_point_moves(
    graph: &KeyframeGraph,
    selected_times: &[Time],
    focus_time: Time,
    requested_time: Time,
    requested_value: f64,
    item_range: GraphDomain,
) -> Option<(Vec<FrameGraphKeyMove>, Vec<Time>, Time)> {
    let mut points = Vec::new();
    for_each_graph_point(graph, |p| points.push(p));
    let focus_point = points.iter().find(|p| p.time.approx_eq(focus_time))?;
    let active: &[Time] = if contains_time(selected_times, focus_time) {
        selected_times
    } else {
        std::slice::from_ref(&focus_time)
    };
    let min_t = active.iter().min().copied().unwrap_or(focus_time);
    let max_t = active.iter().max().copied().unwrap_or(focus_time);
    let delta = requested_time.signed_sub(focus_time).clamp(
        item_range.0.signed_sub(min_t),
        item_range.1.signed_sub(max_t),
    );
    let delta_val = if matches!(graph, KeyframeGraph::RawValue { .. }) {
        requested_value - focus_point.value
    } else {
        0.0
    };
    let mut moves: Vec<_> = active
        .iter()
        .filter_map(|&old| {
            let p = points.iter().find(|p| p.time.approx_eq(old))?;
            Some(FrameGraphKeyMove {
                old_time: p.time,
                time: p.time.saturating_add(delta),
                value: p.value + delta_val,
            })
        })
        .collect();
    if moves.is_empty() {
        return None;
    }
    if delta > Time::ZERO {
        moves.sort_by_key(|m| std::cmp::Reverse(m.old_time));
    } else {
        moves.sort_by_key(|m| m.old_time);
    }
    let mut selected: Vec<_> = moves.iter().map(|m| m.time).collect();
    sort_dedup_times(&mut selected);
    Some((moves, selected, focus_time.saturating_add(delta)))
}

fn remap_graph_times(graph: &mut KeyframeGraph, remap: impl Fn(Time) -> Time) {
    match graph {
        KeyframeGraph::Step { points } | KeyframeGraph::RawValue { points, .. } => {
            points.iter_mut().for_each(|p| p.time = remap(p.time));
        }
        KeyframeGraph::Speed { keys, .. } => keys.iter_mut().for_each(|k| *k = remap(*k)),
    }
    graph.for_each_segment_mut(|_, start, end, _| {
        *start = remap(*start);
        *end = remap(*end);
    });
}

fn update_graph_point(graph: &mut KeyframeGraph, old_time: Time, time: Time, value: f64) {
    match graph {
        KeyframeGraph::Step { points } => {
            if let Some(i) = points.iter().position(|p| p.time.approx_eq(old_time)) {
                let mut p = points.remove(i);
                points.retain(|o| !o.time.approx_eq(time));
                (p.time, p.value) = (time, value);
                points.push(p);
            }
            points.sort_by_key(|p| p.time);
        }
        KeyframeGraph::RawValue {
            points, segments, ..
        } => {
            for p in points.iter_mut().filter(|p| p.time.approx_eq(old_time)) {
                (p.time, p.value) = (time, value);
            }
            for s in &mut *segments {
                if s.start.approx_eq(old_time) {
                    (s.start, s.start_value) = (time, value);
                }
                if s.end.approx_eq(old_time) {
                    (s.end, s.end_value) = (time, value);
                }
            }
            points.sort_by_key(|p| p.time);
            segments.sort_by_key(|s| s.start);
        }
        KeyframeGraph::Speed { segments, keys, .. } => {
            keys.iter_mut()
                .filter(|k| k.approx_eq(old_time))
                .for_each(|k| *k = time);
            for s in &mut *segments {
                if s.start.approx_eq(old_time) {
                    s.start = time;
                }
                if s.end.approx_eq(old_time) {
                    s.end = time;
                }
            }
            keys.sort();
            segments.sort_by_key(|s| s.start);
        }
    }
}

fn insert_graph_key(graph: &mut KeyframeGraph, point: KeyframePoint) {
    let upsert = |points: &mut Vec<KeyframePoint>| {
        points.retain(|e| !e.time.approx_eq(point.time));
        points.push(point);
        points.sort_by_key(|p| p.time);
    };
    match graph {
        KeyframeGraph::Step { points } => upsert(points),
        KeyframeGraph::RawValue {
            points, segments, ..
        } => {
            upsert(points);
            *segments = raw_segments_preserving(points, segments);
        }
        KeyframeGraph::Speed { keys, .. } => {
            keys.retain(|t| !t.approx_eq(point.time));
            keys.push(point.time);
            keys.sort();
        }
    }
}

fn delete_graph_key(graph: &mut KeyframeGraph, time: Time) {
    match graph {
        KeyframeGraph::Step { points } => points.retain(|p| !p.time.approx_eq(time)),
        KeyframeGraph::RawValue {
            points, segments, ..
        } => {
            points.retain(|p| !p.time.approx_eq(time));
            *segments = raw_segments_preserving(points, segments);
        }
        KeyframeGraph::Speed { segments, keys, .. } => {
            keys.retain(|k| !k.approx_eq(time));
            segments.retain(|s| !s.start.approx_eq(time) && !s.end.approx_eq(time));
        }
    }
}

fn raw_segments_preserving(points: &[KeyframePoint], prev: &[RawSegment]) -> Vec<RawSegment> {
    points
        .windows(2)
        .map(|pair| {
            let owner = prev.iter().find(|s| s.start.approx_eq(pair[0].time));
            let interpolation = owner
                .or_else(|| {
                    prev.iter()
                        .find(|s| s.start < pair[0].time && s.end > pair[0].time)
                })
                .map_or_else(Interpolation::default, |s| s.interpolation);
            RawSegment {
                owner_id: owner.map_or_else(Uuid::new_v4, |s| s.owner_id),
                start: pair[0].time,
                end: pair[1].time,
                start_value: pair[0].value,
                end_value: pair[1].value,
                interpolation,
            }
        })
        .collect()
}
