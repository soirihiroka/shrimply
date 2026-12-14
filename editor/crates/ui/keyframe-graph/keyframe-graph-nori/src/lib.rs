use ika::draw::Path;
use ika::layout::graph::Axis;
use lyon_path::math::point;
use panko::{Color, math::graph::tick_step};
use panko_core::{Fraction, Time, fraction_floor_i64};
use panko_interpolation::Interpolation;
use shrimply_components_nori::{
    self as ui,
    canvas::{Rect, Stroke, StrokeKind, TimelinePainter, Vec2, vec2},
    cursor,
};
use shrimply_discrete_keyframe_graph_nori as discrete;
use uuid::Uuid;

mod controller;
mod math;
pub use controller::{
    FRAME_GRAPH_CONTEXT_ACTIONS, FrameGraphAction, FrameGraphCommand, FrameGraphComponentAction,
    FrameGraphComponents, FrameGraphContextAction, FrameGraphInputResult, FrameGraphKey,
    FrameGraphKeyMove, FrameGraphModifiers, FrameGraphPointerButton, FrameGraphPointerPosition,
    FrameGraphScrollInput, FrameGraphState, FrameGraphStatus,
};

pub(crate) use discrete::{
    GRAPH_PAD, plot_width as graph_plot_width, seconds_per_pixel as graph_seconds_per_pixel, time_x,
};
pub(crate) const STEP_GRAPH_RANGE: (f64, f64) = (-0.15, 1.15);
pub(crate) const CURSOR_LANE_HEIGHT: f64 = 18.0;
const STEP_KEY_RADIUS: f32 = 4.0;
const STEP_SELECTED_KEY_RADIUS: f32 = 5.0;
const STEP_SELECTION_OUTLINE_WIDTH: f32 = 1.0;
const STEP_SELECTION_OUTLINE_ALPHA: f32 = 0.65;
const SPEED_CURVE_STEPS: usize = 48;
const CURVE_BREAK_OFFSET: f64 = 1.0 / (SPEED_CURVE_STEPS as f64 * 64.0);
const FRAME_TICK_MIN_WIDTH: f64 = 8.0;
const GRAPH_GRID_TARGET_PX: f64 = 80.0;
const RULER_TICK_ALPHA: f32 = 0.42;
const SPEED_FILL_ALPHA: f32 = 0.18;

pub type GraphDomain = (Time, Time);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KeyframePoint {
    pub time: Time,
    pub value: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RawSegment {
    pub owner_id: Uuid,
    pub start: Time,
    pub end: Time,
    pub start_value: f64,
    pub end_value: f64,
    pub interpolation: Interpolation,
}

impl RawSegment {
    pub(crate) fn value_at(&self, progress: f64) -> f64 {
        self.start_value + (self.end_value - self.start_value) * self.interpolation.value(progress)
    }
}

#[derive(Clone, Copy)]
pub struct SpeedSegment {
    pub owner_id: Uuid,
    pub start: Time,
    pub end: Time,
    pub value: f64,
    pub interpolation: Interpolation,
}

impl SpeedSegment {
    pub(crate) fn speed_at(&self, progress: f64) -> Option<f64> {
        if self.interpolation == Interpolation::Jump {
            return Some(0.0);
        }
        self.interpolation
            .derivative(progress)
            .map(|d| self.value * d)
    }
}

#[derive(Clone)]
pub enum KeyframeGraph {
    Step {
        points: Vec<KeyframePoint>,
    },
    RawValue {
        points: Vec<KeyframePoint>,
        segments: Vec<RawSegment>,
        static_value: f64,
    },
    Speed {
        segments: Vec<SpeedSegment>,
        keys: Vec<Time>,
        static_value: f64,
    },
}

impl KeyframeGraph {
    pub fn key_times(&self) -> Vec<Time> {
        let mut times: Vec<_> = match self {
            Self::Step { points } | Self::RawValue { points, .. } => {
                points.iter().map(|p| p.time).collect()
            }
            Self::Speed { keys, .. } => keys.clone(),
        };
        sort_dedup_times(&mut times);
        times
    }

    pub(crate) fn for_each_segment(
        &self,
        mut visit: impl FnMut(Uuid, Interpolation, Time, Time, &dyn Fn(f64) -> Option<f64>),
    ) {
        match self {
            Self::Step { .. } => {}
            Self::RawValue { segments, .. } => {
                for s in segments {
                    visit(s.owner_id, s.interpolation, s.start, s.end, &|p| {
                        Some(s.value_at(p))
                    });
                }
            }
            Self::Speed { segments, .. } => {
                for s in segments {
                    visit(s.owner_id, s.interpolation, s.start, s.end, &|p| {
                        s.speed_at(p)
                    });
                }
            }
        }
    }

    pub(crate) fn for_each_segment_mut(
        &mut self,
        mut visit: impl FnMut(Uuid, &mut Time, &mut Time, &mut Interpolation),
    ) {
        match self {
            Self::Step { .. } => {}
            Self::RawValue { segments, .. } => {
                for s in segments {
                    visit(s.owner_id, &mut s.start, &mut s.end, &mut s.interpolation);
                }
            }
            Self::Speed { segments, .. } => {
                for s in segments {
                    visit(s.owner_id, &mut s.start, &mut s.end, &mut s.interpolation);
                }
            }
        }
    }
}

pub(crate) fn sort_dedup_times(times: &mut Vec<Time>) {
    times.sort();
    times.dedup_by(|a, b| a.approx_eq(*b));
}

pub(crate) fn segment_time(start: Time, end: Time, progress: f64) -> Time {
    let s = start.as_secs_f64();
    Time::from_seconds_f64(s + (end.as_secs_f64() - s) * progress)
}

pub(crate) fn fill_curve_progresses(interpolation: Interpolation, out: &mut Vec<f64>) {
    out.clear();
    out.extend((0..=SPEED_CURVE_STEPS).map(|step| step as f64 / SPEED_CURVE_STEPS as f64));
    let breakpoints = interpolation.derivative_breakpoints();
    if breakpoints.is_empty() {
        return;
    }
    for &b in breakpoints {
        out.extend([
            (b - CURVE_BREAK_OFFSET).max(0.0),
            b,
            (b + CURVE_BREAK_OFFSET).min(1.0),
        ]);
    }
    out.sort_by(f64::total_cmp);
    out.dedup();
}

#[derive(Default)]
pub(crate) struct GraphScratch {
    pub ticks: Vec<(f64, bool)>,
    pub progresses: Vec<f64>,
    pub curve_points: Vec<Vec2>,
}

pub(crate) fn draw_state(
    state: &mut FrameGraphState,
    painter: &TimelinePainter<'_>,
    plot: math::Plot,
    height: f64,
    scrollbar: Option<nori::scrollbar::Scrollbar>,
    overscroll: Option<(ui::Edge, f64)>,
) {
    let theme = shrimply_cross_ui_theme::current();
    let (w, ch, domain, step) = (plot.width, plot.height, plot.domain, plot.frame_step);
    let accent = state.accent_color;
    painter.rect_filled(rect(0.0, 0.0, w, height), 0, theme.view_bg);

    fill_screen_ticks(w, domain, step, &mut state.scratch.ticks);
    painter.rect_filled(rect(0.0, 0.0, w, CURSOR_LANE_HEIGHT), 0, theme.sidebar_bg);
    painter.stroke_segments(
        state.scratch.ticks.iter().map(|&(x, frame)| {
            let h = if frame { 5.0 } else { 7.0 };
            let x = x as f32 + 0.5;
            [
                vec2(x, (CURSOR_LANE_HEIGHT - h) as f32),
                vec2(x, CURSOR_LANE_HEIGHT as f32),
            ]
        }),
        Stroke::new(1.0, theme.view_fg.alpha_multiply(RULER_TICK_ALPHA)),
    );
    painter.rect_filled(
        rect(0.0, CURSOR_LANE_HEIGHT - 1.0, w, 1.0),
        0,
        accent.alpha_multiply(0.55),
    );

    let is_step = matches!(state.graph, KeyframeGraph::Step { .. });
    if is_step {
        discrete::draw(discrete::Draw {
            painter,
            width: w,
            content_height: ch,
            ruler_height: CURSOR_LANE_HEIGHT,
            domain,
            frame_step: step,
            border_color: theme.sidebar_border,
            foreground_color: theme.view_fg,
            shade_color: theme.sidebar_shade,
        });
    }
    {
        let gp = painter.with_clip_rect(rect(
            0.0,
            CURSOR_LANE_HEIGHT,
            w,
            (ch - CURSOR_LANE_HEIGHT).max(0.0),
        ));
        if !is_step {
            let (top, bot) = (CURSOR_LANE_HEIGHT, (ch - GRAPH_PAD).max(CURSOR_LANE_HEIGHT));
            let horiz = (1..4).map(|i| {
                Axis::Horizontal.line(
                    [GRAPH_PAD, w - GRAPH_PAD],
                    top + (bot - top) * i as f64 / 4.0,
                )
            });
            let vert = state
                .scratch
                .ticks
                .iter()
                .map(|&(x, _)| Axis::Horizontal.mark(x, [top, bot]));
            gp.stroke_segments(
                horiz
                    .chain(vert)
                    .map(|l| l.map(|[x, y]| vec2(x as f32, y as f32))),
                Stroke::new(1.0, theme.sidebar_shade),
            );
        }
        match &state.graph {
            KeyframeGraph::Step { .. } => {}
            KeyframeGraph::RawValue {
                points,
                segments,
                static_value,
            } => {
                if points.is_empty() {
                    let y = plot.y_in(*static_value, (*static_value - 1.0, *static_value + 1.0));
                    draw_hline(&gp, w, y, Stroke::new(2.0, accent));
                } else {
                    draw_raw_values(
                        &gp,
                        plot,
                        points,
                        segments,
                        accent,
                        &mut state.scratch.progresses,
                    );
                }
            }
            KeyframeGraph::Speed {
                segments,
                keys,
                static_value,
            } => {
                if segments.is_empty() {
                    draw_hline(&gp, w, plot.y(*static_value), Stroke::new(2.0, accent));
                } else {
                    draw_speed_segments(
                        &gp,
                        plot,
                        segments,
                        keys,
                        accent,
                        theme.sidebar_border,
                        &mut state.scratch,
                    );
                }
            }
        }
        draw_graph_markers(
            &gp,
            plot,
            &state.graph,
            state.playhead,
            &state.selected_keys,
            state.focused_key,
            accent,
        );
    }
    painter.rect_stroke(
        rect(0.5, 0.5, w - 1.0, ch - 1.0),
        0,
        Stroke::new(1.0, theme.sidebar_border),
        StrokeKind::Inside,
    );
    if domain.1 > domain.0 {
        let x = plot.x(state.playhead);
        if plot.in_x(x) {
            cursor::draw_playhead(
                painter,
                x,
                discrete::frame_width(w, domain, step).max(1.0),
                ch,
                accent,
                cursor::PlayheadStyle {
                    ruler_height: CURSOR_LANE_HEIGHT,
                    frame_y: None,
                    handle_width: 16.0,
                    handle_height: 8.0,
                    handle_top: 0.0,
                    triangle_height: 5.0,
                },
            );
        }
    }
    if let Some((edge, distance)) = overscroll
        && w > 0.0
        && ch > CURSOR_LANE_HEIGHT
    {
        let r = Rect::from_xywh(
            0.0,
            CURSOR_LANE_HEIGHT as f32,
            w as f32,
            (ch - CURSOR_LANE_HEIGHT) as f32,
        );
        ui::draw_overshoot(painter.canvas(), r, edge, distance, theme.view_fg);
    }
    if let Some(sb) = scrollbar {
        ui::draw_scrollbar(painter.canvas(), sb);
    }
}

fn fill_screen_ticks(
    width: f64,
    domain: GraphDomain,
    frame_step: Time,
    ticks: &mut Vec<(f64, bool)>,
) {
    ticks.clear();
    let start_t = domain.0.max(Time::ZERO);
    let end_t = domain.1.max(start_t);
    let spp = graph_seconds_per_pixel(width, domain);
    let fsec = frame_step.as_secs_f64();
    let in_x = |x: f64| (GRAPH_PAD..=width - GRAPH_PAD).contains(&x);
    if fsec.is_finite() && fsec > 0.0 && fsec / spp >= FRAME_TICK_MIN_WIDTH {
        let s = fraction_floor_i64(start_t.seconds / frame_step.seconds)
            .expect("visible frame index must fit i64")
            .max(0) as u64;
        let e = (-fraction_floor_i64(-(end_t.seconds / frame_step.seconds))
            .expect("visible frame index must fit i64"))
        .max(0) as u64;
        ticks.extend((s..=e).filter_map(|f| {
            let x = time_x(
                Time {
                    seconds: frame_step.seconds * Fraction::from(f),
                },
                width,
                domain,
            );
            in_x(x).then_some((x, true))
        }));
        return;
    }
    let Some(step) = tick_step((spp * GRAPH_GRID_TARGET_PX).max(0.001), &[1., 2., 5., 10.]) else {
        return;
    };
    let (start, end) = (start_t.as_secs_f64(), end_t.as_secs_f64());
    let mut tick = (start / step).floor() * step;
    while tick <= end {
        if tick >= 0.0 {
            let x = time_x(Time::from_seconds_f64(tick), width, domain);
            if in_x(x) {
                ticks.push((x, false));
            }
        }
        tick += step;
    }
}

fn draw_raw_values(
    painter: &TimelinePainter,
    plot: math::Plot,
    points: &[KeyframePoint],
    segments: &[RawSegment],
    accent: Color,
    progresses: &mut Vec<f64>,
) {
    let mut path = Path::builder().with_svg();
    if let Some(&first) = points.first() {
        let p = plot.point(first);
        path.move_to(point(GRAPH_PAD as f32, p.y as f32));
        path.line_to(point(p.x as f32, p.y as f32));
        for s in segments {
            fill_curve_progresses(s.interpolation, progresses);
            for &progress in progresses.iter().skip(1) {
                let t = segment_time(s.start, s.end, progress);
                path.line_to(point(plot.x(t) as f32, plot.y(s.value_at(progress)) as f32));
            }
        }
    }
    if let Some(&last) = points.last() {
        let p = plot.point(last);
        path.move_to(point(p.x as f32, p.y as f32));
        path.line_to(point((plot.width - GRAPH_PAD) as f32, p.y as f32));
    }
    painter.path_stroke(&path.build(), Stroke::new(2.0, accent));
}

fn draw_speed_segments(
    painter: &TimelinePainter,
    plot: math::Plot,
    segments: &[SpeedSegment],
    keys: &[Time],
    accent: Color,
    border: Color,
    scratch: &mut GraphScratch,
) {
    let y0 = plot.y(0.0);
    draw_hline(painter, plot.width, y0, Stroke::new(1.0, border));
    let baseline = y0 as f32;
    if let (Some(&first), Some(&last)) = (keys.iter().min(), keys.iter().max()) {
        painter.stroke_segments(
            [
                [
                    vec2(GRAPH_PAD as f32, baseline),
                    vec2(plot.x(first) as f32, baseline),
                ],
                [
                    vec2(plot.x(last) as f32, baseline),
                    vec2((plot.width - GRAPH_PAD) as f32, baseline),
                ],
            ],
            Stroke::new(2.0, accent),
        );
    }
    for s in segments {
        scratch.curve_points.clear();
        fill_curve_progresses(s.interpolation, &mut scratch.progresses);
        for &p in &scratch.progresses {
            let t = segment_time(s.start, s.end, p);
            if let Some(speed) = s.speed_at(p) {
                scratch
                    .curve_points
                    .push(Vec2::new(plot.x(t) as f32, plot.y(speed) as f32));
            } else {
                draw_speed_curve_section(painter, &scratch.curve_points, baseline, accent);
                scratch.curve_points.clear();
            }
        }
        draw_speed_curve_section(painter, &scratch.curve_points, baseline, accent);
    }
}

fn draw_speed_curve_section(painter: &TimelinePainter, pts: &[Vec2], baseline: f32, color: Color) {
    let (Some(first), Some(last)) = (pts.first(), pts.last()) else {
        return;
    };
    let (mut fill, mut line) = (Path::builder().with_svg(), Path::builder().with_svg());
    fill.move_to(point(first.x, baseline));
    line.move_to(point(first.x, first.y));
    for (i, p) in pts.iter().enumerate() {
        fill.line_to(point(p.x, p.y));
        if i > 0 {
            line.line_to(point(p.x, p.y));
        }
    }
    fill.line_to(point(last.x, baseline));
    fill.close();
    painter.path_filled(&fill.build(), color.alpha_multiply(SPEED_FILL_ALPHA));
    painter.path_stroke(&line.build(), Stroke::new(2.0, color));
}

fn draw_hline(painter: &TimelinePainter, width: f64, y: f64, stroke: Stroke) {
    painter.line_segment(
        [
            vec2(GRAPH_PAD as f32, y as f32),
            vec2((width - GRAPH_PAD) as f32, y as f32),
        ],
        stroke,
    );
}

fn draw_graph_markers(
    painter: &TimelinePainter,
    plot: math::Plot,
    graph: &KeyframeGraph,
    playhead: Time,
    selected_keys: &[Time],
    focused_key: Option<Time>,
    accent: Color,
) {
    let is_step = matches!(graph, KeyframeGraph::Step { .. });
    let playhead_snapped = playhead.snapped(plot.frame_step);
    let (mut unsel, mut sel) = (Path::builder(), Path::builder());
    let (mut has_unsel, mut has_sel) = (false, false);
    plot.for_each_keyframe(graph, |time, pos| {
        let on = time.snapped(plot.frame_step) == playhead_snapped
            || focused_key.is_some_and(|f| f.approx_eq(time))
            || math::contains_time(selected_keys, time);
        if is_step {
            let r = if on {
                STEP_SELECTED_KEY_RADIUS
            } else {
                STEP_KEY_RADIUS
            };
            let c = vec2(pos.x as f32, pos.y as f32);
            painter.circle_filled(c, r, accent);
            if on {
                painter.circle_stroke(
                    c,
                    r + STEP_SELECTION_OUTLINE_WIDTH,
                    Stroke::new(
                        STEP_SELECTION_OUTLINE_WIDTH,
                        accent.alpha_multiply(STEP_SELECTION_OUTLINE_ALPHA),
                    ),
                );
            }
        } else {
            let (sz, b) = if on {
                has_sel = true;
                (5.5_f32, &mut sel)
            } else {
                has_unsel = true;
                (4.2_f32, &mut unsel)
            };
            let (x, y) = (pos.x as f32, pos.y as f32);
            b.begin(point(x, y - sz));
            b.line_to(point(x + sz, y));
            b.line_to(point(x, y + sz));
            b.line_to(point(x - sz, y));
            b.end(true);
        }
    });
    if has_unsel {
        painter.path_filled(&unsel.build(), accent);
    }
    if has_sel {
        painter.path_filled(&sel.build(), Color::YELLOW2);
    }
}

fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
    Rect::from_min_size(
        vec2(x as f32, y as f32),
        vec2(width.max(0.0) as f32, height.max(0.0) as f32),
    )
}

pub(crate) fn graph_value_at(graph: &KeyframeGraph, playhead: Time) -> f64 {
    match graph {
        KeyframeGraph::Step { points } => points
            .iter()
            .rev()
            .find(|p| p.time <= playhead)
            .or_else(|| points.first())
            .map_or(0.0, |p| p.value),
        KeyframeGraph::RawValue {
            points,
            segments,
            static_value,
        } => {
            let Some(first) = points.first() else {
                return *static_value;
            };
            if playhead <= first.time {
                return first.value;
            }
            let last = points
                .last()
                .expect("non-empty raw graph must have a last point");
            if playhead >= last.time {
                return last.value;
            }
            let s = segments
                .iter()
                .find(|s| s.start <= playhead && playhead <= s.end)
                .expect("raw graph playhead between keys must have a segment");
            s.value_at(math::segment_progress(s.start, s.end, playhead))
        }
        KeyframeGraph::Speed {
            segments,
            static_value,
            ..
        } => segments
            .iter()
            .find(|s| s.start <= playhead && playhead <= s.end)
            .and_then(|s| s.speed_at(math::segment_progress(s.start, s.end, playhead)))
            .unwrap_or(if segments.is_empty() {
                *static_value
            } else {
                0.0
            }),
    }
}
