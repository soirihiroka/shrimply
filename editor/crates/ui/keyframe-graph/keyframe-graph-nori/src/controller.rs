mod input;
pub use input::FrameGraphInputResult;

use std::ops::{Deref, DerefMut};
use web_time::Instant;

pub use nori::slider::ScrollInput as FrameGraphScrollInput;
use nori::{
    scrollbar::{Axis, Scrollbar},
    slider,
};
use panko::Color;
use panko_core::Time;
use panko_interpolation::Interpolation;
use shrimply_components_nori::{
    Edge,
    canvas::{Rect, TimelinePainter, vec2},
};
use uuid::Uuid;

use crate::{
    CURSOR_LANE_HEIGHT, GRAPH_PAD, GraphDomain, KeyframeGraph, KeyframeGraphDraw, KeyframePoint,
    RawSegment, draw_keyframes, fill_curve_progresses, graph_plot_width, graph_value_at,
    math::{for_each_graph_point, for_each_keyframe_position, graph_range, value_at_y, value_y},
    raw_range, segment_speed_at, segment_time, sort_dedup_times, speed_range, time_x,
};

const GRAPH_SLIDER_HEIGHT: f64 = 20.0;
const FRAME_GRAPH_HEIGHT: i32 = 132;
const HIT_RADIUS: f64 = 7.0;
const SNAP_RADIUS_PX: f64 = 8.0;
const MINIMUM_VISIBLE_PIXELS: f64 = 10_000.0;
const MINIMUM_SECONDS_PER_PIXEL: f64 = 0.000_001;
const WHEEL_UNITS_PER_STEP: f64 = 120.0;
const SCROLLBAR_PAGE_FRACTION_PER_STEP: f64 = 0.25;

#[derive(Clone, Copy, Default)]
pub struct FrameGraphModifiers {
    pub control: bool,
    pub shift: bool,
}

#[derive(Clone, Copy)]
pub struct FrameGraphPointerPosition {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub enum FrameGraphPointerButton {
    Primary,
    Middle,
    Secondary,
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

pub const FRAME_GRAPH_CONTEXT_ACTIONS: [FrameGraphContextAction; 5] = [
    FrameGraphContextAction {
        id: "copy",
        label: "Copy keyframes",
        icon: "edit-copy-symbolic",
        key: FrameGraphKey::Copy,
    },
    FrameGraphContextAction {
        id: "paste",
        label: "Paste keyframes",
        icon: "edit-paste-symbolic",
        key: FrameGraphKey::Paste,
    },
    FrameGraphContextAction {
        id: "delete",
        label: "Delete keyframes",
        icon: "user-trash-symbolic",
        key: FrameGraphKey::Delete,
    },
    FrameGraphContextAction {
        id: "zoom-in",
        label: "Zoom In",
        icon: "zoom-in-symbolic",
        key: FrameGraphKey::ZoomIn,
    },
    FrameGraphContextAction {
        id: "zoom-out",
        label: "Zoom Out",
        icon: "zoom-out-symbolic",
        key: FrameGraphKey::ZoomOut,
    },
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

impl Default for GraphViewState {
    fn default() -> Self {
        Self {
            scroll_seconds: 0.0,
            seconds_per_pixel: 1.0 / 60.0,
            minimum_seconds_per_pixel: None,
            initialized: false,
        }
    }
}

impl GraphViewState {
    fn minimum_scale(&self, duration: f64) -> f64 {
        self.minimum_seconds_per_pixel
            .unwrap_or_else(|| (duration / MINIMUM_VISIBLE_PIXELS).max(MINIMUM_SECONDS_PER_PIXEL))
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
        let duration = graph_duration_seconds(range);
        let plot_width = graph_plot_width(width);
        let minimum = self.minimum_scale(duration);
        let maximum = (duration / plot_width).max(minimum);
        self.seconds_per_pixel = self.seconds_per_pixel.clamp(minimum, maximum);
        let visible = (plot_width * self.seconds_per_pixel).clamp(0.0, duration);
        if visible >= duration || width <= 0.0 {
            self.scroll_seconds = range.0.as_secs_f64();
            self.seconds_per_pixel = maximum;
            return;
        }
        let min_scroll = range.0.as_secs_f64();
        let max_scroll = (range.1.as_secs_f64() - visible).max(min_scroll);
        self.scroll_seconds = self.scroll_seconds.clamp(min_scroll, max_scroll);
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
enum DragTarget {
    Point(Time),
    Cursor,
    SelectBox,
    Scrollbar,
    Pan,
}

#[derive(Clone, Copy)]
struct ActiveDrag {
    target: DragTarget,
    start_x: f64,
    start_scroll_seconds: f64,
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
    graph: KeyframeGraph,
    item_range: GraphDomain,
    frame_step: Time,
    playhead: Time,
    selected_keys: Vec<Time>,
    focused_key: Option<Time>,
    view: GraphViewState,
    pointer: Option<(f64, f64)>,
    selection_box: Option<GraphSelectionBox>,
    active_drag: Option<ActiveDrag>,
    overscroll: Option<GraphOverscroll>,
    scrollbar: slider::Lifecycle,
    clipboard: Vec<KeyframePoint>,
    external_clipboard: bool,
    text_interpolation: bool,
    snap_enabled: bool,
    snap_radius_px: f64,
    accent_color: Color,
    viewport_width: f64,
    pending_move: Option<PendingMove>,
}

pub struct FrameGraphComponents {
    states: Vec<FrameGraphState>,
    active_component: usize,
    touch: nori::input::TouchInput,
    touch_playhead: Option<Time>,
}

impl FrameGraphComponents {
    pub fn single(state: FrameGraphState) -> Self {
        Self {
            states: vec![state],
            active_component: 0,
            touch: Default::default(),
            touch_playhead: None,
        }
    }

    pub fn active_component(&self) -> usize {
        self.active_component
    }

    pub fn playhead(&self) -> Time {
        self.states[self.active_component].playhead
    }

    fn state_mut(&mut self, component: usize) -> &mut FrameGraphState {
        self.states
            .get_mut(component)
            .expect("frame graph component is out of bounds")
    }

    fn for_each(&mut self, mut f: impl FnMut(&mut FrameGraphState)) {
        for state in &mut self.states {
            f(state);
        }
    }

    pub fn replace_component_graph(&mut self, component: usize, graph: KeyframeGraph) {
        self.state_mut(component).replace_graph(graph);
    }

    pub fn set_item_range(&mut self, item_range: GraphDomain) {
        self.for_each(|s| s.set_item_range(item_range));
    }

    pub fn set_frame_step(&mut self, frame_step: Time) {
        self.for_each(|s| s.set_frame_step(frame_step));
    }

    pub fn set_playhead(&mut self, playhead: Time) {
        self.for_each(|s| s.set_playhead(playhead));
    }

    pub fn set_snapping(&mut self, enabled: bool, radius_px: f64) {
        self.for_each(|s| s.set_snapping(enabled, radius_px));
    }

    pub fn set_external_clipboard(&mut self, enabled: bool) {
        self.for_each(|s| s.set_external_clipboard(enabled));
    }

    pub fn set_text_interpolation(&mut self, enabled: bool) {
        self.for_each(|s| s.set_text_interpolation(enabled));
    }

    pub fn active_actions(
        &mut self,
        action: impl FnOnce(&mut FrameGraphState) -> Vec<FrameGraphAction>,
    ) -> Vec<FrameGraphComponentAction> {
        let component = self.active_component;
        action(&mut self.states[component])
            .into_iter()
            .map(|action| FrameGraphComponentAction { component, action })
            .collect()
    }

    pub fn reconcile_component_moves(&mut self, component: usize, moves: &[(Time, Time, Time)]) {
        self.state_mut(component).reconcile_moves(moves);
    }

    pub fn rollback_component_moves(&mut self, component: usize, moves: &[(Time, Time)]) {
        self.state_mut(component).rollback_moves(moves);
    }
}

impl Deref for FrameGraphComponents {
    type Target = FrameGraphState;
    fn deref(&self) -> &Self::Target {
        &self.states[self.active_component]
    }
}

impl DerefMut for FrameGraphComponents {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.states[self.active_component]
    }
}

impl FrameGraphState {
    pub fn new(
        graph: KeyframeGraph,
        item_range: GraphDomain,
        frame_step: Time,
        playhead: Time,
    ) -> Self {
        assert!(item_range.1 >= item_range.0, "frame graph range is reversed");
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
                minimum_seconds_per_pixel,
                ..GraphViewState::default()
            },
            pointer: None,
            selection_box: None,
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
        }
    }

    pub fn draw(&mut self, painter: &TimelinePainter, width: f64, height: f64) {
        self.viewport_width = width.max(1.0);
        self.apply_scroll_callback(width, |scrollbar, set| scrollbar.apply_scroll(set));
        let content_height = graph_content_height(height);
        let domain = self.domain(width);
        let base_scrollbar = self.scrollbar(width, height);
        let pointer = self.pointer.map(|(x, y)| vec2(x as f32, y as f32));
        let scrollbar = self.scrollbar.frame(base_scrollbar, pointer).scrollbar;
        let overscroll = self.overscroll.and_then(|overscroll| {
            let distance = shrimply_components_nori::overshoot_distance(
                overscroll.distance,
                overscroll.started_at.elapsed(),
            );
            (distance > shrimply_components_nori::OVERSHOOT_VISIBLE_DISTANCE)
                .then_some((overscroll.edge, distance))
        });
        if overscroll.is_none() {
            self.overscroll = None;
        }
        draw_keyframes(KeyframeGraphDraw {
            painter,
            width,
            height,
            content_height,
            graph: &self.graph,
            domain,
            frame_step: self.frame_step,
            scrollbar,
            overscroll,
            playhead: self.playhead,
            selected_keys: &self.selected_keys,
            focused_key: self.focused_key,
            accent_color: self.accent_color,
        });
        if let Some(selection_box) = self.selection_box {
            draw_selection_box(painter, selection_box, content_height);
        }
    }

    pub fn status(&self) -> FrameGraphStatus {
        let times = self.graph.key_times();
        FrameGraphStatus {
            can_previous: adjacent_key(&times, self.playhead, false).is_some(),
            can_next: adjacent_key(&times, self.playhead, true).is_some(),
            key_at_playhead: key_at(&times, self.playhead).is_some(),
            value: graph_value_at(&self.graph, self.playhead),
        }
    }

    pub fn preferred_height(&self) -> i32 {
        if matches!(self.graph, KeyframeGraph::Step { .. }) {
            shrimply_discrete_keyframe_graph_nori::CONTENT_HEIGHT + GRAPH_SLIDER_HEIGHT as i32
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
        assert!(item_range.1 >= item_range.0, "frame graph range is reversed");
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

    fn reconcile_moves(&mut self, moves: &[(Time, Time, Time)]) {
        let canonical = |source: Time| {
            moves
                .iter()
                .find_map(|(_, raw_time, time)| raw_time.approx_eq(source).then_some(*time))
                .unwrap_or(source)
        };
        if let Some(PendingMove::Optimistic(mut graph)) = self.pending_move.take() {
            if matches!(graph, KeyframeGraph::Step { .. }) {
                Self::move_step_points(&mut graph, moves);
                self.graph = graph;
            } else {
                remap_graph_times(&mut self.graph, canonical);
            }
        }
        self.remap_drag_times(canonical);
    }

    fn move_step_points(graph: &mut KeyframeGraph, moves: &[(Time, Time, Time)]) {
        let KeyframeGraph::Step { points } = graph else {
            panic!("only step graphs can reconcile canonical step keyframe times");
        };
        let mut moved = Vec::with_capacity(moves.len());
        for (index, &(old_time, _, _)) in moves.iter().enumerate() {
            assert!(
                !moves[..index]
                    .iter()
                    .any(|(previous, _, _)| previous.approx_eq(old_time)),
                "reconciled step keyframe move is duplicated"
            );
            moved.push(
                points
                    .iter()
                    .find(|point| point.time.approx_eq(old_time))
                    .copied()
                    .expect("reconciled step keyframe is missing"),
            );
        }
        points.retain(|point| !moves.iter().any(|(old, _, _)| point.time.approx_eq(*old)));
        let mut destinations: Vec<KeyframePoint> = Vec::with_capacity(moved.len());
        for (mut point, &(_, _, time)) in moved.into_iter().zip(moves) {
            points.retain(|other| !other.time.approx_eq(time));
            destinations.retain(|other| !other.time.approx_eq(time));
            point.time = time;
            destinations.push(point);
        }
        points.extend(destinations);
        points.sort_by_key(|point| point.time);
    }

    fn rollback_moves(&mut self, moves: &[(Time, Time)]) {
        if let Some(PendingMove::Optimistic(graph)) = self.pending_move.take() {
            self.graph = graph;
        }
        self.remap_drag_times(|source| {
            moves
                .iter()
                .find_map(|(time, raw_time)| raw_time.approx_eq(source).then_some(*time))
                .unwrap_or(source)
        });
    }

    fn remap_drag_times(&mut self, remap: impl Fn(Time) -> Time) {
        for selected in &mut self.selected_keys {
            *selected = remap(*selected);
        }
        self.focused_key = self.focused_key.map(&remap);
        if let Some(ActiveDrag {
            target: DragTarget::Point(active),
            ..
        }) = &mut self.active_drag
        {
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
        let start_scroll_seconds = self.view.scroll_seconds;
        if button == FrameGraphPointerButton::Middle {
            self.scrollbar.cancel_scroll();
            self.active_drag = Some(ActiveDrag {
                target: DragTarget::Pan,
                start_x: x,
                start_scroll_seconds,
            });
            return Vec::new();
        }
        let content_height = graph_content_height(height);
        let domain = self.domain(width);
        if button == FrameGraphPointerButton::Secondary {
            if let Some(time) =
                hit_graph_point(&self.graph, domain, width, content_height, self.frame_step, x, y)
            {
                if !key_is_selected(&self.selected_keys, time) {
                    self.set_selection(vec![time], Some(time));
                }
            } else if let Some((owner_id, interpolation)) =
                self.hit_segment(width, content_height, x, y)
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
                && let Some(owner_id) = self.segment_owner_at_x(width, x)
            {
                return vec![FrameGraphAction::TextInterpolationRequested {
                    owner_id,
                    x,
                    y,
                    touch: false,
                }];
            }
            return vec![FrameGraphAction::ContextMenuRequested {
                x,
                y,
                touch: false,
            }];
        }

        if let Some(scrollbar) = self.scrollbar(width, height) {
            let mut scroll_seconds = self.view.scroll_seconds;
            if self
                .scrollbar
                .begin(scrollbar, vec2(x as f32, y as f32), |value| {
                    scroll_seconds = self.item_range.0.as_secs_f64() + value;
                })
                == slider::Begin::Drag
            {
                self.view.scroll_seconds = scroll_seconds;
                self.active_drag = Some(ActiveDrag {
                    target: DragTarget::Scrollbar,
                    start_x: x,
                    start_scroll_seconds,
                });
                return Vec::new();
            }
        }

        let target = if y <= CURSOR_LANE_HEIGHT {
            Some(DragTarget::Cursor)
        } else {
            hit_graph_point(&self.graph, domain, width, content_height, self.frame_step, x, y)
                .map(DragTarget::Point)
        };
        let mut actions = Vec::new();
        match target {
            Some(DragTarget::Cursor) => actions.extend(self.seek_pointer(x, width)),
            Some(DragTarget::Point(time)) => {
                if modifiers.control || modifiers.shift {
                    if !key_is_selected(&self.selected_keys, time) {
                        self.selected_keys.push(time);
                        self.selected_keys.sort();
                    }
                    self.focused_key = Some(time);
                } else if !key_is_selected(&self.selected_keys, time) {
                    self.set_selection(vec![time], Some(time));
                } else {
                    self.focused_key = Some(time);
                }
            }
            None if y > CURSOR_LANE_HEIGHT && y < content_height => {
                if !modifiers.control {
                    self.selected_keys.clear();
                    self.focused_key = None;
                }
                self.selection_box = Some(GraphSelectionBox {
                    start_x: x,
                    start_y: y,
                    end_x: x,
                    end_y: y,
                    add_to_selection: modifiers.control,
                });
            }
            _ => {}
        }
        self.active_drag = Some(ActiveDrag {
            target: target.unwrap_or(DragTarget::SelectBox),
            start_x: x,
            start_scroll_seconds,
        });
        actions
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
        match drag.target {
            DragTarget::Scrollbar => {
                if self.scrollbar(width, height).is_some() {
                    self.apply_scroll_callback(width, |sb, set| sb.drag_by(x - drag.start_x, set));
                }
                Vec::new()
            }
            DragTarget::Pan => {
                let target =
                    drag.start_scroll_seconds - self.view.seconds_per_pixel * (x - drag.start_x);
                self.set_scroll(width, target);
                Vec::new()
            }
            DragTarget::Cursor => self.drag_cursor(x, width),
            DragTarget::SelectBox => {
                let Some(mut selection_box) = self.selection_box else {
                    return Vec::new();
                };
                selection_box.end_x = x;
                selection_box.end_y = y;
                let domain = self.domain(width);
                let selected = select_keys_in_box(
                    &self.graph,
                    domain,
                    width,
                    graph_content_height(height),
                    self.frame_step,
                    selection_box,
                    &self.selected_keys,
                );
                let focused = selected.last().copied();
                self.set_selection(selected, focused);
                self.selection_box = Some(selection_box);
                Vec::new()
            }
            DragTarget::Point(focus_time) => {
                let domain = self.domain(width);
                let range = graph_range(&self.graph);
                let point_x = if matches!(self.graph, KeyframeGraph::Step { .. }) {
                    x - shrimply_discrete_keyframe_graph_nori::frame_width(
                        width,
                        domain,
                        self.frame_step,
                    ) * 0.5
                } else {
                    x
                };
                let requested_time = snap_keyframe_time(
                    time_at_x(point_x, width, domain),
                    self.item_range,
                    self.snap_enabled,
                    self.snap_radius_px,
                    graph_duration_seconds(domain) / graph_plot_width(width),
                    self.playhead,
                )
                .clamp(self.item_range.0, self.item_range.1);
                let raw_val = value_at_y(y, graph_content_height(height), range);
                let requested_value = if matches!(self.graph, KeyframeGraph::Step { .. }) {
                    raw_val.clamp(0.0, 1.0)
                } else {
                    raw_val
                };
                let before = self.graph.clone();
                let (updates, selected, focused) = move_selected_graph_points(
                    &mut self.graph,
                    &self.selected_keys,
                    focus_time,
                    requested_time,
                    requested_value,
                    self.item_range,
                );
                if updates.is_empty() {
                    return Vec::new();
                }
                self.pending_move = Some(PendingMove::Optimistic(before));
                self.selected_keys = selected;
                self.focused_key = Some(focused);
                if let Some(active) = self.active_drag.as_mut() {
                    active.target = DragTarget::Point(focused);
                }
                vec![FrameGraphAction::KeysMoved(
                    updates
                        .into_iter()
                        .map(|(old_time, time, value)| FrameGraphKeyMove {
                            old_time,
                            time,
                            value,
                        })
                        .collect(),
                )]
            }
        }
    }

    pub fn end_pointer(&mut self) -> Vec<FrameGraphAction> {
        let edited = matches!(
            self.active_drag,
            Some(ActiveDrag {
                target: DragTarget::Point(_),
                ..
            })
        );
        self.scrollbar.end_drag();
        self.selection_box = None;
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
            x: pointer_x,
            y: pointer_y,
            width,
            height,
        } = pointer;
        self.pointer_moved(pointer_x, pointer_y);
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
        if !control && let Some(scrollbar) = self.scrollbar(width, height) {
            let pages = match input {
                FrameGraphScrollInput::Wheel => delta * SCROLLBAR_PAGE_FRACTION_PER_STEP,
                FrameGraphScrollInput::Surface => {
                    delta / WHEEL_UNITS_PER_STEP * SCROLLBAR_PAGE_FRACTION_PER_STEP
                }
            };
            let handled = self.apply_scroll_callback(width, |sb, set| {
                sb.scroll_pages_at(scrollbar, Some(vec2(pointer_x as f32, pointer_y as f32)), pages, set)
                    .handled
            });
            if handled {
                return true;
            }
        }
        if control {
            self.zoom_by(if delta < 0.0 { 0.8 } else { 1.25 }, pointer_x, width);
        } else {
            let units = match input {
                FrameGraphScrollInput::Wheel => delta * WHEEL_UNITS_PER_STEP,
                FrameGraphScrollInput::Surface => delta,
            };
            let target = self.view.scroll_seconds + self.view.seconds_per_pixel * units;
            self.set_scroll(width, target);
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
        let pointer_plot_x = (pointer_x - GRAPH_PAD).clamp(0.0, graph_plot_width(width));
        self.view.seconds_per_pixel *= factor;
        self.view.clamp(self.item_range, width);
        self.view.scroll_seconds =
            pointer_time.as_secs_f64() - pointer_plot_x * self.view.seconds_per_pixel;
        self.view.clamp(self.item_range, width);
        self.overscroll = None;
    }

    pub fn key(&mut self, key: FrameGraphKey) -> Vec<FrameGraphAction> {
        match key {
            FrameGraphKey::PreviousFrame => self.seek(self.playhead.saturating_sub(self.frame_step)),
            FrameGraphKey::NextFrame => self.seek(self.playhead.saturating_add(self.frame_step)),
            FrameGraphKey::Start => self.seek(self.item_range.0),
            FrameGraphKey::End => self.seek(self.item_range.1),
            FrameGraphKey::ZoomIn => {
                self.zoom_by(0.8, self.viewport_width * 0.5, self.viewport_width);
                Vec::new()
            }
            FrameGraphKey::ZoomOut => {
                self.zoom_by(1.25, self.viewport_width * 0.5, self.viewport_width);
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
        adjacent_key(&self.graph.key_times(), self.playhead, false)
            .map_or_else(Vec::new, |time| self.seek(time))
    }

    pub fn next_key(&mut self) -> Vec<FrameGraphAction> {
        adjacent_key(&self.graph.key_times(), self.playhead, true)
            .map_or_else(Vec::new, |time| self.seek(time))
    }

    pub fn toggle_key(&mut self) -> Vec<FrameGraphAction> {
        if let Some(time) = key_at(&self.graph.key_times(), self.playhead) {
            delete_graph_key(&mut self.graph, time);
            self.selected_keys
                .retain(|selected| !selected.approx_eq(time));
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
            && let Some(time) = key_at(&self.graph.key_times(), self.playhead)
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
        match &mut self.graph {
            KeyframeGraph::RawValue { segments, .. } => {
                if let Some(s) = segments.iter_mut().find(|s| s.owner_id == owner_id) {
                    s.interpolation = interpolation;
                }
            }
            KeyframeGraph::Speed { segments, .. } => {
                if let Some(s) = segments.iter_mut().find(|s| s.owner_id == owner_id) {
                    s.interpolation = interpolation;
                }
            }
            KeyframeGraph::Step { .. } => {}
        }
    }

    pub fn is_animating(&self) -> bool {
        self.overscroll.is_some() || self.scrollbar.visual_animating()
    }

    fn set_selection(&mut self, mut selected: Vec<Time>, focused: Option<Time>) {
        sort_dedup_times(&mut selected);
        self.focused_key = focused.filter(|t| key_is_selected(&selected, *t));
        self.selected_keys = selected;
    }

    fn domain(&mut self, width: f64) -> GraphDomain {
        self.view.initialize(self.item_range, width);
        self.view.clamp(self.item_range, width);
        self.view.domain(self.item_range, width)
    }

    fn seek_pointer(&mut self, x: f64, width: f64) -> Vec<FrameGraphAction> {
        let time = time_at_x(x, width, self.domain(width))
            .clamp(self.item_range.0, self.item_range.1)
            .snapped(self.frame_step);
        self.seek(time)
    }

    fn drag_cursor(&mut self, x: f64, width: f64) -> Vec<FrameGraphAction> {
        let left = GRAPH_PAD;
        let right = (width - GRAPH_PAD).max(left);
        let target = if x < left {
            self.view.scroll_seconds - self.view.seconds_per_pixel * (left - x)
        } else if x > right {
            self.view.scroll_seconds + self.view.seconds_per_pixel * (x - right)
        } else {
            self.view.scroll_seconds
        };
        self.set_scroll(width, target);
        self.seek_pointer(x.clamp(left, right), width)
    }

    fn set_scroll(&mut self, width: f64, target: f64) {
        self.view.initialize(self.item_range, width);
        if !self.can_scroll(width) {
            self.view.clamp(self.item_range, width);
            self.overscroll = None;
            return;
        }
        let visible = graph_plot_width(width) * self.view.seconds_per_pixel;
        let minimum = self.item_range.0.as_secs_f64();
        let maximum = (self.item_range.1.as_secs_f64() - visible).max(minimum);
        let edge = if target < minimum {
            Some((Edge::Left, minimum - target))
        } else if target > maximum {
            Some((Edge::Right, target - maximum))
        } else {
            None
        };
        self.view.scroll_seconds = target.clamp(minimum, maximum);
        self.overscroll = edge.map(|(edge, distance)| GraphOverscroll {
            edge,
            started_at: Instant::now(),
            distance: (distance / self.view.seconds_per_pixel)
                .clamp(1.0, shrimply_components_nori::OVERSHOOT_MAX_DISTANCE),
        });
    }

    fn can_scroll(&self, width: f64) -> bool {
        graph_plot_width(width) * self.view.seconds_per_pixel
            < graph_duration_seconds(self.item_range)
    }

    fn scroll_should_propagate(&self, width: f64, delta: f64) -> bool {
        if !self.can_scroll(width) {
            return true;
        }
        let visible = graph_plot_width(width) * self.view.seconds_per_pixel;
        let maximum = self.item_range.1.as_secs_f64() - visible;
        let tolerance = self.view.seconds_per_pixel * 0.5;
        (delta < 0.0 && self.view.scroll_seconds <= self.item_range.0.as_secs_f64() + tolerance)
            || (delta > 0.0 && self.view.scroll_seconds >= maximum - tolerance)
    }

    fn scrollbar(&self, width: f64, height: f64) -> Option<Scrollbar> {
        if !self.can_scroll(width) {
            return None;
        }
        let visible = graph_plot_width(width) * self.view.seconds_per_pixel;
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
            value: (self.view.scroll_seconds - self.item_range.0.as_secs_f64()).max(0.0),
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
        let mut set = |value: f64| scroll_seconds = base + value;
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
        for_each_graph_point(&self.graph, |point| {
            if key_is_selected(&self.selected_keys, point.time) {
                copied.push(point);
            }
        });
        copied.sort_by_key(|point| point.time);
        copied.dedup_by(|left, right| left.time.approx_eq(right.time));
        let Some(origin) = copied.first().map(|point| point.time) else {
            self.clipboard.clear();
            return;
        };
        for point in &mut copied {
            point.time = Time {
                seconds: point.time.seconds - origin.seconds,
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
        self.selected_keys = added.iter().map(|point| point.time).collect();
        self.focused_key = self.selected_keys.first().copied();
        vec![FrameGraphAction::KeysPasted(added)]
    }

    fn retain_valid_selection(&mut self) {
        let times = self.graph.key_times();
        self.selected_keys.retain(|selected| key_is_selected(&times, *selected));
        self.focused_key = self
            .focused_key
            .filter(|focused| key_is_selected(&self.selected_keys, *focused));
    }

    fn hit_segment(
        &mut self,
        width: f64,
        height: f64,
        x: f64,
        y: f64,
    ) -> Option<(Uuid, Interpolation)> {
        let domain = self.domain(width);
        let cursor = panko::DVec2::new(x, y);
        let mut closest: Option<(f64, Uuid, Interpolation)> = None;
        let mut progresses = Vec::new();
        let mut check_segment = |owner_id,
                                 interpolation,
                                 start: Time,
                                 end: Time,
                                 range: (f64, f64),
                                 sample_value: &mut dyn FnMut(f64) -> Option<f64>| {
            fill_curve_progresses(interpolation, &mut progresses);
            let mut previous = None;
            for &progress in &progresses {
                let Some(value) = sample_value(progress) else {
                    previous = None;
                    continue;
                };
                let pt = panko::DVec2::new(
                    time_x(segment_time(start, end, progress), width, domain),
                    value_y(value, height, range),
                );
                if let Some(prev) = previous {
                    let distance = panko_geometry::distance_to_dsegment(cursor, prev, pt);
                    if closest.is_none_or(|(best, _, _)| distance < best) {
                        closest = Some((distance, owner_id, interpolation));
                    }
                }
                previous = Some(pt);
            }
        };
        match &self.graph {
            KeyframeGraph::Step { .. } => return None,
            KeyframeGraph::RawValue {
                points, segments, ..
            } => {
                let range = raw_range(points, segments);
                for s in segments {
                    let mut f = |p| Some(s.start_value + (s.end_value - s.start_value) * s.interpolation.value(p));
                    check_segment(s.owner_id, s.interpolation, s.start, s.end, range, &mut f);
                }
            }
            KeyframeGraph::Speed { segments, .. } => {
                let range = speed_range(segments);
                for s in segments {
                    let mut f = |p| segment_speed_at(s, p);
                    check_segment(s.owner_id, s.interpolation, s.start, s.end, range, &mut f);
                }
            }
        }
        closest
            .filter(|(distance, _, _)| *distance <= HIT_RADIUS)
            .map(|(_, owner_id, interpolation)| (owner_id, interpolation))
    }

    fn segment_owner_at_x(&mut self, width: f64, x: f64) -> Option<Uuid> {
        let domain = self.domain(width);
        let contains = |start: Time, end: Time| {
            let (s, e) = (time_x(start, width, domain), time_x(end, width, domain));
            x > s.min(e) && x < s.max(e)
        };
        match &self.graph {
            KeyframeGraph::Step { .. } => None,
            KeyframeGraph::RawValue { segments, .. } => segments
                .iter()
                .find(|s| contains(s.start, s.end))
                .map(|s| s.owner_id),
            KeyframeGraph::Speed { segments, .. } => segments
                .iter()
                .find(|s| contains(s.start, s.end))
                .map(|s| s.owner_id),
        }
    }
}

fn step_min_scale(graph: &KeyframeGraph, frame_step: Time) -> Option<f64> {
    matches!(graph, KeyframeGraph::Step { .. }).then(|| {
        frame_step.as_secs_f64() / shrimply_discrete_keyframe_graph_nori::MAX_FRAME_WIDTH
    })
}

fn graph_content_height(height: f64) -> f64 {
    (height - GRAPH_SLIDER_HEIGHT).max(1.0)
}

fn graph_duration_seconds((start, end): GraphDomain) -> f64 {
    (end.as_secs_f64() - start.as_secs_f64()).max(0.001)
}

fn time_at_x(x: f64, width: f64, domain: GraphDomain) -> Time {
    let progress = ((x - GRAPH_PAD) / graph_plot_width(width)).clamp(0.0, 1.0);
    segment_time(domain.0, domain.1, progress)
}

fn key_at(times: &[Time], playhead: Time) -> Option<Time> {
    times.iter().copied().find(|time| time.approx_eq(playhead))
}

fn adjacent_key(times: &[Time], playhead: Time, forward: bool) -> Option<Time> {
    if forward {
        times
            .iter()
            .copied()
            .find(|time| *time > playhead && !time.approx_eq(playhead))
    } else {
        times
            .iter()
            .copied()
            .rev()
            .find(|time| *time < playhead && !time.approx_eq(playhead))
    }
}

fn hit_graph_point(
    graph: &KeyframeGraph,
    domain: GraphDomain,
    width: f64,
    height: f64,
    frame_step: Time,
    x: f64,
    y: f64,
) -> Option<Time> {
    let cursor = panko::DVec2::new(x, y);
    let mut best: Option<(f64, Time)> = None;
    for_each_keyframe_position(graph, domain, width, height, frame_step, |time, pos| {
        let distance = pos.distance(cursor);
        if distance <= HIT_RADIUS && best.is_none_or(|(d, _)| distance < d) {
            best = Some((distance, time));
        }
    });
    best.map(|(_, time)| time)
}

fn key_is_selected(selected_keys: &[Time], time: Time) -> bool {
    selected_keys.iter().any(|item| item.approx_eq(time))
}

fn select_keys_in_box(
    graph: &KeyframeGraph,
    domain: GraphDomain,
    width: f64,
    height: f64,
    frame_step: Time,
    selection_box: GraphSelectionBox,
    previous_selection: &[Time],
) -> Vec<Time> {
    let (left, right, top, bottom) = selection_box.bounds();
    let mut selected = if selection_box.add_to_selection {
        previous_selection.to_vec()
    } else {
        Vec::new()
    };
    for_each_keyframe_position(graph, domain, width, height, frame_step, |time, pos| {
        if (left..=right).contains(&pos.x)
            && (top..=bottom).contains(&pos.y)
            && !key_is_selected(&selected, time)
        {
            selected.push(time);
        }
    });
    sort_dedup_times(&mut selected);
    selected
}

fn move_selected_graph_points(
    graph: &mut KeyframeGraph,
    selected_times: &[Time],
    focus_time: Time,
    requested_time: Time,
    requested_value: f64,
    item_range: GraphDomain,
) -> (Vec<(Time, Time, f64)>, Vec<Time>, Time) {
    let mut points = Vec::new();
    for_each_graph_point(graph, |p| points.push(p));
    let Some(focus_point) = points.iter().find(|point| point.time.approx_eq(focus_time)) else {
        return (Vec::new(), selected_times.to_vec(), focus_time);
    };
    let selected_times = if key_is_selected(selected_times, focus_time) {
        selected_times.to_vec()
    } else {
        vec![focus_time]
    };
    let requested_delta = requested_time.as_secs_f64() - focus_time.as_secs_f64();
    let minimum = selected_times.iter().min().copied().unwrap_or(focus_time);
    let maximum = selected_times.iter().max().copied().unwrap_or(focus_time);
    let delta = requested_delta.clamp(
        item_range.0.as_secs_f64() - minimum.as_secs_f64(),
        item_range.1.as_secs_f64() - maximum.as_secs_f64(),
    );
    let delta_value = if matches!(graph, KeyframeGraph::RawValue { .. }) {
        requested_value - focus_point.value
    } else {
        0.0
    };
    let mut updates: Vec<_> = selected_times
        .iter()
        .filter_map(|&old_time| {
            let point = points.iter().find(|p| p.time.approx_eq(old_time))?;
            Some((
                point.time,
                Time::from_seconds_f64(point.time.as_secs_f64() + delta),
                point.value + delta_value,
            ))
        })
        .collect();
    if delta > 0.0 {
        updates.sort_by_key(|(old_time, _, _)| std::cmp::Reverse(*old_time));
    } else {
        updates.sort_by_key(|(old_time, _, _)| *old_time);
    }
    for &(old_time, time, value) in &updates {
        update_graph_point(graph, old_time, time, value);
    }
    let mut selected: Vec<_> = updates.iter().map(|(_, time, _)| *time).collect();
    sort_dedup_times(&mut selected);
    let focused = Time::from_seconds_f64(focus_time.as_secs_f64() + delta);
    (updates, selected, focused)
}

fn remap_graph_times(graph: &mut KeyframeGraph, remap: impl Fn(Time) -> Time) {
    match graph {
        KeyframeGraph::Step { points } => points.iter_mut().for_each(|p| p.time = remap(p.time)),
        KeyframeGraph::RawValue {
            points, segments, ..
        } => {
            points.iter_mut().for_each(|p| p.time = remap(p.time));
            for s in segments {
                s.start = remap(s.start);
                s.end = remap(s.end);
            }
        }
        KeyframeGraph::Speed { segments, keys, .. } => {
            keys.iter_mut().for_each(|k| *k = remap(*k));
            for s in segments {
                s.start = remap(s.start);
                s.end = remap(s.end);
            }
        }
    }
}

fn update_graph_point(graph: &mut KeyframeGraph, old_time: Time, time: Time, value: f64) {
    match graph {
        KeyframeGraph::Step { points } => {
            if let Some(index) = points.iter().position(|p| p.time.approx_eq(old_time)) {
                let mut point = points.remove(index);
                points.retain(|other| !other.time.approx_eq(time));
                point.time = time;
                point.value = value;
                points.push(point);
            }
            points.sort_by_key(|p| p.time);
        }
        KeyframeGraph::RawValue {
            points, segments, ..
        } => {
            for p in &mut *points {
                if p.time.approx_eq(old_time) {
                    p.time = time;
                    p.value = value;
                }
            }
            for s in &mut *segments {
                if s.start.approx_eq(old_time) {
                    s.start = time;
                    s.start_value = value;
                }
                if s.end.approx_eq(old_time) {
                    s.end = time;
                    s.end_value = value;
                }
            }
            points.sort_by_key(|p| p.time);
            segments.sort_by_key(|s| s.start);
        }
        KeyframeGraph::Speed { segments, keys, .. } => {
            for k in &mut *keys {
                if k.approx_eq(old_time) {
                    *k = time;
                }
            }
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
    match graph {
        KeyframeGraph::Step { points } => {
            points.retain(|existing| !existing.time.approx_eq(point.time));
            points.push(point);
            points.sort_by_key(|p| p.time);
        }
        KeyframeGraph::RawValue {
            points, segments, ..
        } => {
            points.retain(|existing| !existing.time.approx_eq(point.time));
            points.push(point);
            points.sort_by_key(|p| p.time);
            *segments = raw_segments_preserving(points, segments);
        }
        KeyframeGraph::Speed { keys, .. } => {
            keys.retain(|time| !time.approx_eq(point.time));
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

fn raw_segments_preserving(points: &[KeyframePoint], previous: &[RawSegment]) -> Vec<RawSegment> {
    points
        .windows(2)
        .map(|pair| {
            let owner = previous
                .iter()
                .find(|s| s.start.approx_eq(pair[0].time));
            let interpolation = owner
                .or_else(|| {
                    previous
                        .iter()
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

fn snap_keyframe_time(
    time: Time,
    item_range: GraphDomain,
    enabled: bool,
    radius_px: f64,
    seconds_per_pixel: f64,
    cursor: Time,
) -> Time {
    let time = time.clamp(item_range.0, item_range.1);
    if enabled
        && cursor >= item_range.0
        && cursor <= item_range.1
        && (cursor.as_secs_f64() - time.as_secs_f64()).abs() <= seconds_per_pixel * radius_px
    {
        cursor
    } else {
        time
    }
}

fn draw_selection_box(
    painter: &TimelinePainter,
    selection_box: GraphSelectionBox,
    content_height: f64,
) {
    let (left, right, top, bottom) = selection_box.bounds();
    let top = top.clamp(CURSOR_LANE_HEIGHT, content_height);
    let bottom = bottom.clamp(CURSOR_LANE_HEIGHT, content_height);
    if right <= left || bottom <= top {
        return;
    }
    painter.rect_bordered(
        Rect::from_xywh(left as f32, top as f32, (right - left) as f32, (bottom - top) as f32),
        0,
        Color::<f32>::from_rgb8_alpha(0x61, 0xa7, 0xff, 0.18),
        Color::<f32>::from_rgb8_alpha(0x8c, 0xc3, 0xff, 0.78),
    );
}
