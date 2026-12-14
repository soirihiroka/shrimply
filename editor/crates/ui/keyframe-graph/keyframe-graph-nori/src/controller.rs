mod input;
pub use input::FrameGraphInputResult;

use std::ops::{Deref, DerefMut};
use web_time::Instant;

pub use nori::slider::ScrollInput as FrameGraphScrollInput;
use nori::{
    scrollbar::{Axis, Scrollbar},
    slider,
};
use panko::{Color, DVec2};
use panko_core::Time;
use panko_interpolation::Interpolation;
use shrimply_components_nori::{
    Edge,
    canvas::{Rect, TimelinePainter, vec2},
};
use shrimply_discrete_keyframe_graph_nori as discrete;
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
const SNAP_RADIUS_PX: f64 = 8.0;
const MINIMUM_VISIBLE_PIXELS: f64 = 10_000.0;
const MINIMUM_SECONDS_PER_PIXEL: f64 = 0.000_001;
const WHEEL_UNITS_PER_STEP: f64 = 120.0;
const SCROLLBAR_PAGE_FRACTION_PER_STEP: f64 = 0.25;

pub use nori::input::{Modifiers as FrameGraphModifiers, PointerButton as FrameGraphPointerButton};

#[derive(Clone, Copy)]
pub struct FrameGraphPointerPosition {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Copy)]
pub enum FrameGraphKey {
    PreviousFrame,
    NextFrame,
    Start,
    End,
    ZoomIn,
    ZoomOut,
    PreviousKey,
    NextKey,
    Delete,
    Copy,
    Paste,
    TogglePlayback,
}

/// Commands exposed by every native graph context menu. Labels remain translation keys.
#[derive(Clone, Copy)]
pub struct FrameGraphContextAction {
    pub id: &'static str,
    pub label: &'static str,
    pub icon: &'static str,
    pub key: FrameGraphKey,
}

const fn ctx_action(
    id: &'static str,
    label: &'static str,
    icon: &'static str,
    key: FrameGraphKey,
) -> FrameGraphContextAction {
    FrameGraphContextAction {
        id,
        label,
        icon,
        key,
    }
}

pub const FRAME_GRAPH_CONTEXT_ACTIONS: [FrameGraphContextAction; 5] = [
    ctx_action(
        "copy",
        "Copy keyframes",
        "edit-copy-symbolic",
        FrameGraphKey::Copy,
    ),
    ctx_action(
        "paste",
        "Paste keyframes",
        "edit-paste-symbolic",
        FrameGraphKey::Paste,
    ),
    ctx_action(
        "delete",
        "Delete keyframes",
        "user-trash-symbolic",
        FrameGraphKey::Delete,
    ),
    ctx_action(
        "zoom-in",
        "Zoom In",
        "zoom-in-symbolic",
        FrameGraphKey::ZoomIn,
    ),
    ctx_action(
        "zoom-out",
        "Zoom Out",
        "zoom-out-symbolic",
        FrameGraphKey::ZoomOut,
    ),
];

#[derive(Clone)]
pub enum FrameGraphAction {
    PlayheadChanged(Time),
    KeysChanged(Vec<KeyframePoint>),
    KeysMoved(Vec<FrameGraphKeyMove>),
    KeysDeleted(Vec<Time>),
    KeyAdded(KeyframePoint),
    KeysPasted(Vec<KeyframePoint>),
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
        x: f64,
        y: f64,
        touch: bool,
    },
    InterpolationRequested {
        owner_id: Uuid,
        interpolation: Interpolation,
        x: f64,
        y: f64,
        touch: bool,
    },
    TextInterpolationRequested {
        owner_id: Uuid,
        x: f64,
        y: f64,
        touch: bool,
    },
}

#[derive(Clone, Copy)]
pub struct FrameGraphKeyMove {
    pub old_time: Time,
    pub time: Time,
    pub value: f64,
}

#[derive(Clone)]
pub struct FrameGraphComponentAction {
    pub component: usize,
    pub action: FrameGraphAction,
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
    pub value: f64,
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

#[derive(Clone, Copy)]
struct GraphSelectionBox {
    start_x: f64,
    start_y: f64,
    end_x: f64,
    end_y: f64,
    add_to_selection: bool,
}

impl GraphSelectionBox {
    fn bounds(self) -> (f64, f64, f64, f64) {
        (
            self.start_x.min(self.end_x),
            self.start_x.max(self.end_x),
            self.start_y.min(self.end_y),
            self.start_y.max(self.end_y),
        )
    }
}

#[derive(Clone, Copy)]
enum ActiveDrag {
    Point(Time),
    Cursor,
    SelectBox(Option<GraphSelectionBox>),
    Scrollbar { start_x: f64 },
    Pan { start_x: f64, start_scroll: f64 },
}

#[derive(Clone, Copy)]
struct GraphOverscroll {
    edge: Edge,
    started_at: Instant,
    distance: f64,
}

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
    pointer: Option<(f64, f64)>,
    active_drag: Option<ActiveDrag>,
    overscroll: Option<GraphOverscroll>,
    scrollbar: slider::Lifecycle,
    clipboard: Vec<KeyframePoint>,
    external_clipboard: bool,
    text_interpolation: bool,
    snap_enabled: bool,
    snap_radius_px: f64,
    pub(super) accent_color: Color,
    viewport_width: f64,
    pending_move: Option<PendingMove>,
    pub(super) scratch: GraphScratch,
}

pub struct FrameGraphComponents {
    state: FrameGraphState,
    touch: nori::input::TouchInput,
    touch_playhead: Option<Time>,
}

impl FrameGraphComponents {
    pub fn single(state: FrameGraphState) -> Self {
        Self {
            state,
            touch: Default::default(),
            touch_playhead: None,
        }
    }

    pub fn active_component(&self) -> usize {
        0
    }

    pub fn playhead(&self) -> Time {
        self.state.playhead
    }

    pub fn active_actions(
        &mut self,
        action: impl FnOnce(&mut FrameGraphState) -> Vec<FrameGraphAction>,
    ) -> Vec<FrameGraphComponentAction> {
        action(&mut self.state)
            .into_iter()
            .map(|action| FrameGraphComponentAction {
                component: 0,
                action,
            })
            .collect()
    }
}

impl Deref for FrameGraphComponents {
    type Target = FrameGraphState;
    fn deref(&self) -> &Self::Target {
        &self.state
    }
}

impl DerefMut for FrameGraphComponents {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.state
    }
}

impl FrameGraphState {
    pub fn new(
        graph: KeyframeGraph,
        item_range: GraphDomain,
        frame_step: Time,
        playhead: Time,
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
            clipboard: Vec::new(),
            external_clipboard: false,
            text_interpolation: false,
            snap_enabled: true,
            snap_radius_px: SNAP_RADIUS_PX,
            accent_color: Color::<u8>::new(0x35, 0x84, 0xe4, 0xff).into(),
            viewport_width: 1.0,
            pending_move: None,
            scratch: GraphScratch::default(),
        }
    }

    pub fn draw(&mut self, painter: &TimelinePainter, width: f64, height: f64) {
        self.viewport_width = width.max(1.0);
        self.apply_scroll_callback(width, |sb, set| sb.apply_scroll(set));
        let content_height = graph_content_height(height);
        let plot = self.plot(width, content_height);
        let base_sb = self.scrollbar(width, height);
        let pointer = self.pointer.map(|(x, y)| vec2(x as f32, y as f32));
        let frame = self.scrollbar.frame(base_sb, pointer);
        let scrollbar = frame
            .scrollbar
            .filter(|_| frame.opacity > 0.0)
            .map(|mut bar| {
                bar.color = bar.color.alpha_multiply(frame.opacity);
                bar.outline_color = bar.outline_color.alpha_multiply(frame.opacity);
                bar
            });
        let overscroll = self.overscroll.and_then(|o| {
            let d =
                shrimply_components_nori::overshoot_distance(o.distance, o.started_at.elapsed());
            (d > shrimply_components_nori::OVERSHOOT_VISIBLE_DISTANCE).then_some((o.edge, d))
        });
        if overscroll.is_none() {
            self.overscroll = None;
        }
        draw_state(self, painter, plot, height, scrollbar, overscroll);
        if let Some(ActiveDrag::SelectBox(Some(sb))) = self.active_drag {
            let (l, r, t, b) = sb.bounds();
            let (t, b) = (
                t.clamp(CURSOR_LANE_HEIGHT, content_height),
                b.clamp(CURSOR_LANE_HEIGHT, content_height),
            );
            if r > l && b > t {
                painter.rect_bordered(
                    Rect::from_xywh(l as f32, t as f32, (r - l) as f32, (b - t) as f32),
                    0,
                    Color::<f32>::from_rgb8_alpha(0x61, 0xa7, 0xff, 0.18),
                    Color::<f32>::from_rgb8_alpha(0x8c, 0xc3, 0xff, 0.78),
                );
            }
        }
    }

    pub fn status(&self) -> FrameGraphStatus {
        let (prev, exact, next) = key_neighbors(&self.graph, self.playhead);
        FrameGraphStatus {
            can_previous: prev.is_some(),
            can_next: next.is_some(),
            key_at_playhead: exact.is_some(),
            value: graph_value_at(&self.graph, self.playhead),
        }
    }

    pub fn preferred_height(&self) -> i32 {
        if matches!(self.graph, KeyframeGraph::Step { .. }) {
            discrete::CONTENT_HEIGHT + GRAPH_SLIDER_HEIGHT as i32
        } else {
            FRAME_GRAPH_HEIGHT
        }
    }

    pub fn replace_graph(&mut self, graph: KeyframeGraph) {
        self.view.minimum_seconds_per_pixel = step_min_scale(&graph, self.frame_step);
        self.graph = graph;
        if self.pending_move.is_some() {
            self.pending_move = Some(PendingMove::Refreshed);
        } else {
            self.retain_valid_selection();
        }
    }

    pub fn set_item_range(&mut self, item_range: GraphDomain) {
        assert!(
            item_range.1 >= item_range.0,
            "frame graph range is reversed"
        );
        self.item_range = item_range;
        self.playhead = self.playhead.clamp(item_range.0, item_range.1);
        self.view.clamp(item_range, self.viewport_width);
    }

    pub fn set_frame_step(&mut self, frame_step: Time) {
        assert!(frame_step > Time::ZERO, "frame graph step must be positive");
        self.frame_step = frame_step;
        if matches!(self.graph, KeyframeGraph::Step { .. }) {
            self.view.minimum_seconds_per_pixel = step_min_scale(&self.graph, frame_step);
        }
    }

    pub fn set_playhead(&mut self, value: Time) {
        self.playhead = value.clamp(self.item_range.0, self.item_range.1);
    }

    pub fn set_snapping(&mut self, enabled: bool, radius_px: f64) {
        assert!(radius_px >= 0.0, "frame graph snap radius is negative");
        self.snap_enabled = enabled;
        self.snap_radius_px = radius_px;
    }

    pub fn set_external_clipboard(&mut self, enabled: bool) {
        self.external_clipboard = enabled;
    }

    pub fn set_text_interpolation(&mut self, enabled: bool) {
        self.text_interpolation = enabled;
    }

    pub fn reconcile_moves(&mut self, moves: &[(Time, Time, Time)]) {
        let canonical = |src: Time| {
            moves
                .iter()
                .find_map(|(_, raw, time)| raw.approx_eq(src).then_some(*time))
                .unwrap_or(src)
        };
        if let Some(PendingMove::Optimistic(mut graph)) = self.pending_move.take() {
            if let KeyframeGraph::Step { points } = &mut graph {
                move_step_points(points, moves);
                self.graph = graph;
            } else {
                remap_graph_times(&mut self.graph, canonical);
            }
        }
        self.remap_drag_times(canonical);
    }

    pub fn rollback_moves(&mut self, moves: &[(Time, Time)]) {
        if let Some(PendingMove::Optimistic(graph)) = self.pending_move.take() {
            self.graph = graph;
        }
        self.remap_drag_times(|src| {
            moves
                .iter()
                .find_map(|(time, raw)| raw.approx_eq(src).then_some(*time))
                .unwrap_or(src)
        });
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

    pub fn pointer_moved(&mut self, x: f64, y: f64) {
        self.pointer = Some((x, y));
    }

    pub fn pointer_left(&mut self) {
        self.pointer = None;
    }

    pub fn begin_pointer(
        &mut self,
        button: FrameGraphPointerButton,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        modifiers: FrameGraphModifiers,
    ) -> Vec<FrameGraphAction> {
        self.pointer_moved(x, y);
        if button == FrameGraphPointerButton::Middle {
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
        if button == FrameGraphPointerButton::Secondary {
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
                    x,
                    y,
                    touch: false,
                }];
            } else if self.text_interpolation
                && y > CURSOR_LANE_HEIGHT
                && y < content_height
                && let Some(owner_id) = segment_owner_at_x(plot, &self.graph, x)
            {
                return vec![FrameGraphAction::TextInterpolationRequested {
                    owner_id,
                    x,
                    y,
                    touch: false,
                }];
            }
            return vec![FrameGraphAction::ContextMenuRequested { x, y, touch: false }];
        }

        if let Some(sb) = self.scrollbar(width, height) {
            let (mut scroll_seconds, base) =
                (self.view.scroll_seconds, self.item_range.0.as_secs_f64());
            if self
                .scrollbar
                .begin(sb, vec2(x as f32, y as f32), |v| scroll_seconds = base + v)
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
            if modifiers.ctrl || modifiers.shift {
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
        let sb = (y < content_height).then(|| {
            if !modifiers.ctrl {
                self.selected_keys.clear();
                self.focused_key = None;
            }
            GraphSelectionBox {
                start_x: x,
                start_y: y,
                end_x: x,
                end_y: y,
                add_to_selection: modifiers.ctrl,
            }
        });
        self.active_drag = Some(ActiveDrag::SelectBox(sb));
        Vec::new()
    }

    pub fn update_pointer(
        &mut self,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
    ) -> Vec<FrameGraphAction> {
        self.pointer_moved(x, y);
        let Some(drag) = self.active_drag else {
            return Vec::new();
        };
        match drag {
            ActiveDrag::Scrollbar { start_x } => {
                if self.scrollbar(width, height).is_some() {
                    self.apply_scroll_callback(width, |sb, set| sb.drag_by(x - start_x, set));
                }
                Vec::new()
            }
            ActiveDrag::Pan {
                start_x,
                start_scroll,
            } => {
                self.set_scroll(
                    width,
                    start_scroll - self.view.seconds_per_pixel * (x - start_x),
                );
                Vec::new()
            }
            ActiveDrag::Cursor => self.drag_cursor(x, width),
            ActiveDrag::SelectBox(Some(mut sb)) => {
                (sb.end_x, sb.end_y) = (x, y);
                let plot = self.plot(width, graph_content_height(height));
                let (l, r, t, b) = sb.bounds();
                let mut selected = if sb.add_to_selection {
                    self.selected_keys.clone()
                } else {
                    Vec::new()
                };
                plot.for_each_keyframe(&self.graph, |time, pos| {
                    if (l..=r).contains(&pos.x) && (t..=b).contains(&pos.y) {
                        selected.push(time);
                    }
                });
                sort_dedup_times(&mut selected);
                let focused = selected.last().copied();
                self.set_selection(selected, focused);
                self.active_drag = Some(ActiveDrag::SelectBox(Some(sb)));
                Vec::new()
            }
            ActiveDrag::SelectBox(None) => Vec::new(),
            ActiveDrag::Point(focus_time) => {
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
                let req_time = if self.snap_enabled
                    && (self.item_range.0..=self.item_range.1).contains(&self.playhead)
                    && (self.playhead.as_secs_f64() - raw_time.as_secs_f64()).abs()
                        <= spp * self.snap_radius_px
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
                vec![FrameGraphAction::KeysMoved(moves)]
            }
        }
    }

    pub fn end_pointer(&mut self) -> Vec<FrameGraphAction> {
        let edited = matches!(self.active_drag, Some(ActiveDrag::Point(_)));
        self.scrollbar.end_drag();
        self.active_drag = None;
        self.pending_move = None;
        self.retain_valid_selection();
        edited
            .then_some(FrameGraphAction::EditFinished)
            .into_iter()
            .collect()
    }

    pub fn scroll(
        &mut self,
        dx: f64,
        dy: f64,
        pointer: FrameGraphPointerPosition,
        control: bool,
        input: FrameGraphScrollInput,
    ) -> bool {
        let FrameGraphPointerPosition {
            x: px,
            y: py,
            width,
            height,
        } = pointer;
        self.pointer_moved(px, py);
        let delta = if dx.abs() > f64::EPSILON { dx } else { dy };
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
            FrameGraphScrollInput::Wheel => (
                delta * SCROLLBAR_PAGE_FRACTION_PER_STEP,
                delta * WHEEL_UNITS_PER_STEP,
            ),
            FrameGraphScrollInput::Surface => (
                delta / WHEEL_UNITS_PER_STEP * SCROLLBAR_PAGE_FRACTION_PER_STEP,
                delta,
            ),
        };
        if !control
            && let Some(sb) = self.scrollbar(width, height)
            && self.apply_scroll_callback(width, |bar, set| {
                bar.scroll_pages_at(sb, Some(vec2(px as f32, py as f32)), pages, set)
                    .handled
            })
        {
            return true;
        }
        if control {
            self.zoom_by(if delta < 0.0 { 0.8 } else { 1.25 }, px, width);
        } else {
            self.set_scroll(
                width,
                self.view.scroll_seconds + self.view.seconds_per_pixel * units,
            );
        }
        true
    }

    pub fn magnify(&mut self, magnification: f64, pointer_x: f64, width: f64) {
        if magnification.is_finite() {
            self.zoom_by((-magnification).exp(), pointer_x, width);
        }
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

    pub fn key(&mut self, key: FrameGraphKey) -> Vec<FrameGraphAction> {
        match key {
            FrameGraphKey::PreviousFrame => {
                self.seek(self.playhead.saturating_sub(self.frame_step))
            }
            FrameGraphKey::NextFrame => self.seek(self.playhead.saturating_add(self.frame_step)),
            FrameGraphKey::Start => self.seek(self.item_range.0),
            FrameGraphKey::End => self.seek(self.item_range.1),
            FrameGraphKey::ZoomIn | FrameGraphKey::ZoomOut => {
                self.zoom_by(
                    if matches!(key, FrameGraphKey::ZoomIn) {
                        0.8
                    } else {
                        1.25
                    },
                    self.viewport_width * 0.5,
                    self.viewport_width,
                );
                Vec::new()
            }
            FrameGraphKey::PreviousKey => self.previous_key(),
            FrameGraphKey::NextKey => self.next_key(),
            FrameGraphKey::Delete => self.delete_selected(),
            FrameGraphKey::Copy => {
                let selected = self.selected_keys.clone();
                if !self.external_clipboard {
                    self.copy_selected();
                }
                vec![FrameGraphAction::CopyRequested(selected)]
            }
            FrameGraphKey::Paste if self.external_clipboard => {
                vec![FrameGraphAction::PasteRequested(self.playhead)]
            }
            FrameGraphKey::Paste => self.paste(),
            FrameGraphKey::TogglePlayback => vec![FrameGraphAction::TogglePlayback],
        }
    }

    fn seek(&mut self, time: Time) -> Vec<FrameGraphAction> {
        self.set_playhead(time);
        vec![FrameGraphAction::PlayheadChanged(self.playhead)]
    }

    pub fn previous_key(&mut self) -> Vec<FrameGraphAction> {
        key_neighbors(&self.graph, self.playhead)
            .0
            .map_or_else(Vec::new, |t| self.seek(t))
    }

    pub fn next_key(&mut self) -> Vec<FrameGraphAction> {
        key_neighbors(&self.graph, self.playhead)
            .2
            .map_or_else(Vec::new, |t| self.seek(t))
    }

    pub fn toggle_key(&mut self) -> Vec<FrameGraphAction> {
        if let Some(time) = key_neighbors(&self.graph, self.playhead).1 {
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

    pub fn delete_selected(&mut self) -> Vec<FrameGraphAction> {
        let mut times = self.selected_keys.clone();
        if times.is_empty()
            && let Some(time) = key_neighbors(&self.graph, self.playhead).1
        {
            times.push(time);
        }
        for &time in &times {
            delete_graph_key(&mut self.graph, time);
        }
        self.selected_keys.clear();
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

    pub fn is_animating(&self) -> bool {
        self.overscroll.is_some() || self.scrollbar.visual_animating()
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
        self.overscroll = edge.map(|(edge, dist)| GraphOverscroll {
            edge,
            started_at: Instant::now(),
            distance: (dist / self.view.seconds_per_pixel)
                .clamp(1.0, shrimply_components_nori::OVERSHOOT_MAX_DISTANCE),
        });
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
            layout: Default::default(),
            bounds: Rect::from_xywh(
                0.0,
                graph_content_height(height) as f32,
                width.max(0.0) as f32,
                GRAPH_SLIDER_HEIGHT as f32,
            ),
            content_length: duration.max(visible),
            viewport_length: visible,
            value: (self.view.scroll_seconds - min).max(0.0),
            color: Color::LIGHT1,
            outline_color: Color::<f32>::from_rgb8_alpha(0x00, 0x00, 0x0c, 0.95),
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

    fn copy_selected(&mut self) {
        let mut copied = Vec::new();
        for_each_graph_point(&self.graph, |p| {
            if contains_time(&self.selected_keys, p.time) {
                copied.push(p);
            }
        });
        copied.sort_by_key(|p| p.time);
        copied.dedup_by(|a, b| a.time.approx_eq(b.time));
        let Some(origin) = copied.first().map(|p| p.time) else {
            self.clipboard.clear();
            return;
        };
        for p in &mut copied {
            p.time = Time {
                seconds: p.time.seconds - origin.seconds,
            };
        }
        self.clipboard = copied;
    }

    fn paste(&mut self) -> Vec<FrameGraphAction> {
        if self.clipboard.is_empty() {
            return Vec::new();
        }
        let mut added = Vec::with_capacity(self.clipboard.len());
        for copied in self.clipboard.clone() {
            let point = KeyframePoint {
                time: Time {
                    seconds: self.playhead.seconds + copied.time.seconds,
                }
                .clamp(self.item_range.0, self.item_range.1),
                value: copied.value,
            };
            insert_graph_key(&mut self.graph, point);
            added.push(point);
        }
        let times: Vec<_> = added.iter().map(|p| p.time).collect();
        let first = times.first().copied();
        self.set_selection(times, first);
        vec![FrameGraphAction::KeysPasted(added)]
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

fn move_step_points(points: &mut Vec<KeyframePoint>, moves: &[(Time, Time, Time)]) {
    let mut moved = Vec::with_capacity(moves.len());
    for (index, &(old_time, _, _)) in moves.iter().enumerate() {
        assert!(
            !moves[..index]
                .iter()
                .any(|(prev, _, _)| prev.approx_eq(old_time)),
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
    points.retain(|p| !moves.iter().any(|(old, _, _)| p.time.approx_eq(*old)));
    let mut dest: Vec<KeyframePoint> = Vec::with_capacity(moved.len());
    for (mut point, &(_, _, time)) in moved.into_iter().zip(moves) {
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
    let delta = (requested_time.as_secs_f64() - focus_time.as_secs_f64()).clamp(
        item_range.0.as_secs_f64() - min_t.as_secs_f64(),
        item_range.1.as_secs_f64() - max_t.as_secs_f64(),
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
                time: Time::from_seconds_f64(p.time.as_secs_f64() + delta),
                value: p.value + delta_val,
            })
        })
        .collect();
    if moves.is_empty() {
        return None;
    }
    if delta > 0.0 {
        moves.sort_by_key(|m| std::cmp::Reverse(m.old_time));
    } else {
        moves.sort_by_key(|m| m.old_time);
    }
    let mut selected: Vec<_> = moves.iter().map(|m| m.time).collect();
    sort_dedup_times(&mut selected);
    Some((
        moves,
        selected,
        Time::from_seconds_f64(focus_time.as_secs_f64() + delta),
    ))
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
