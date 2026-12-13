use ika::draw::Path;
use lyon_path::math::point;
use shrimply_components_nori::canvas::{Rect, Stroke, StrokeKind, Vec2, vec2};

use ika::layout::graph::Axis;
use panko::{Color, math::graph::tick_step};
use panko_core::{Fraction, Time, fraction_floor_i64, time_ratio_f64};
use panko_interpolation::Interpolation;
use shrimply_components_nori::{canvas::TimelinePainter, cursor};
use uuid::Uuid;

mod controller;
mod math;
pub use controller::{
    FRAME_GRAPH_CONTEXT_ACTIONS, FrameGraphAction, FrameGraphCommand, FrameGraphComponentAction,
    FrameGraphComponents, FrameGraphContextAction, FrameGraphInputResult, FrameGraphKey,
    FrameGraphKeyMove, FrameGraphModifiers, FrameGraphPointerButton, FrameGraphPointerPosition,
    FrameGraphScrollInput, FrameGraphState, FrameGraphStatus,
};

pub(crate) const GRAPH_PAD: f64 = 12.0;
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

#[derive(Clone, Copy)]
pub struct KeyframePoint {
    pub time: Time,
    pub value: f64,
}

#[derive(Clone, Copy)]
pub struct RawSegment {
    pub owner_id: Uuid,
    pub start: Time,
    pub end: Time,
    pub start_value: f64,
    pub end_value: f64,
    pub interpolation: Interpolation,
}

#[derive(Clone, Copy)]
pub struct SpeedSegment {
    pub owner_id: Uuid,
    pub start: Time,
    pub end: Time,
    pub value: f64,
    pub interpolation: Interpolation,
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
                points.iter().map(|point| point.time).collect()
            }
            Self::Speed { keys, .. } => keys.clone(),
        };
        sort_dedup_times(&mut times);
        times
    }
}

pub(crate) fn sort_dedup_times(times: &mut Vec<Time>) {
    times.sort();
    times.dedup_by(|left, right| left.approx_eq(*right));
}

pub(crate) fn graph_plot_width(width: f64) -> f64 {
    (width - GRAPH_PAD * 2.0).max(1.0)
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
    for &breakpoint in breakpoints {
        out.extend([
            (breakpoint - CURVE_BREAK_OFFSET).max(0.0),
            breakpoint,
            (breakpoint + CURVE_BREAK_OFFSET).min(1.0),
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

pub(crate) struct KeyframeGraphDraw<'a> {
    pub painter: &'a TimelinePainter<'a>,
    pub width: f64,
    pub height: f64,
    pub content_height: f64,
    pub graph: &'a KeyframeGraph,
    pub domain: GraphDomain,
    pub frame_step: Time,
    pub scrollbar: Option<nori::scrollbar::Scrollbar>,
    pub overscroll: Option<(shrimply_components_nori::Edge, f64)>,
    pub playhead: Time,
    pub selected_keys: &'a [Time],
    pub focused_key: Option<Time>,
    pub accent_color: Color,
    pub scratch: &'a mut GraphScratch,
}

pub(crate) fn draw_keyframes(draw: KeyframeGraphDraw<'_>) {
    let KeyframeGraphDraw {
        painter,
        width,
        height,
        content_height,
        graph,
        domain,
        frame_step,
        scrollbar,
        overscroll,
        playhead,
        selected_keys,
        focused_key,
        accent_color,
        scratch,
    } = draw;
    let theme = shrimply_cross_ui_theme::current();

    painter.rect_filled(rect(0.0, 0.0, width, height), 0, theme.view_bg);

    fill_screen_ticks(width, domain, frame_step, &mut scratch.ticks);
    draw_cursor_lane(painter, width, &scratch.ticks, accent_color, &theme);
    let is_step = matches!(graph, KeyframeGraph::Step { .. });
    if is_step {
        shrimply_discrete_keyframe_graph_nori::draw(shrimply_discrete_keyframe_graph_nori::Draw {
            painter,
            width,
            content_height,
            ruler_height: CURSOR_LANE_HEIGHT,
            domain,
            frame_step,
            border_color: theme.sidebar_border,
            foreground_color: theme.view_fg,
            shade_color: theme.sidebar_shade,
        });
    }
    {
        let graph_painter = painter.with_clip_rect(rect(
            0.0,
            CURSOR_LANE_HEIGHT,
            width,
            (content_height - CURSOR_LANE_HEIGHT).max(0.0),
        ));
        if !is_step {
            draw_grid(
                &graph_painter,
                width,
                content_height,
                &scratch.ticks,
                theme.sidebar_shade,
            );
        }
        let range = math::graph_range(graph, &mut scratch.progresses);
        match graph {
            KeyframeGraph::Step { .. } => {}
            KeyframeGraph::RawValue {
                points,
                segments,
                static_value,
            } => {
                if points.is_empty() {
                    let y = math::value_y(
                        *static_value,
                        content_height,
                        (*static_value - 1.0, *static_value + 1.0),
                    );
                    draw_hline(&graph_painter, width, y, Stroke::new(2.0, accent_color));
                } else {
                    draw_raw_values(
                        &graph_painter,
                        width,
                        content_height,
                        domain,
                        points,
                        segments,
                        range,
                        accent_color,
                        &mut scratch.progresses,
                    );
                }
            }
            KeyframeGraph::Speed {
                segments,
                keys,
                static_value,
            } => {
                if segments.is_empty() {
                    let y = math::value_y(*static_value, content_height, range);
                    draw_hline(&graph_painter, width, y, Stroke::new(2.0, accent_color));
                } else {
                    draw_speed_segments(
                        &graph_painter,
                        width,
                        content_height,
                        domain,
                        segments,
                        keys,
                        range,
                        accent_color,
                        theme.sidebar_border,
                        &mut scratch.progresses,
                        &mut scratch.curve_points,
                    );
                }
            }
        }
        draw_graph_markers(
            &graph_painter,
            graph,
            domain,
            range,
            width,
            content_height,
            frame_step,
            playhead,
            selected_keys,
            focused_key,
            accent_color,
        );
    }
    painter.rect_stroke(
        rect(0.5, 0.5, width - 1.0, content_height - 1.0),
        0,
        Stroke::new(1.0, theme.sidebar_border),
        StrokeKind::Inside,
    );
    if domain.1 > domain.0 {
        let x = time_x(playhead, width, domain);
        if (GRAPH_PAD..=width - GRAPH_PAD).contains(&x) {
            let frame_width =
                (frame_step.as_secs_f64() / graph_seconds_per_pixel(width, domain)).max(1.0);
            cursor::draw_playhead(
                painter,
                x,
                frame_width,
                content_height,
                accent_color,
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
        && width > 0.0
        && content_height > CURSOR_LANE_HEIGHT
    {
        shrimply_components_nori::draw_overshoot(
            painter.canvas(),
            Rect::from_xywh(
                0.0,
                CURSOR_LANE_HEIGHT as f32,
                width as f32,
                (content_height - CURSOR_LANE_HEIGHT) as f32,
            ),
            edge,
            distance,
            theme.view_fg,
        );
    }
    if let Some(scrollbar) = scrollbar {
        shrimply_components_nori::draw_scrollbar(painter.canvas(), scrollbar);
    }
}

fn draw_cursor_lane(
    painter: &TimelinePainter,
    width: f64,
    ticks: &[(f64, bool)],
    accent_color: Color,
    theme: &shrimply_cross_ui_theme::Theme,
) {
    painter.rect_filled(
        rect(0.0, 0.0, width, CURSOR_LANE_HEIGHT),
        0,
        theme.sidebar_bg,
    );
    let tick_color = theme.view_fg.alpha_multiply(RULER_TICK_ALPHA);
    painter.stroke_segments(
        ticks.iter().map(|&(x, frame)| {
            let tick_height = if frame { 5.0 } else { 7.0 };
            let x = x as f32 + 0.5;
            [
                vec2(x, (CURSOR_LANE_HEIGHT - tick_height) as f32),
                vec2(x, CURSOR_LANE_HEIGHT as f32),
            ]
        }),
        Stroke::new(1.0, tick_color),
    );
    painter.rect_filled(
        rect(0.0, CURSOR_LANE_HEIGHT - 1.0, width, 1.0),
        0,
        accent_color.alpha_multiply(0.55),
    );
}

fn draw_grid(
    painter: &TimelinePainter,
    width: f64,
    height: f64,
    ticks: &[(f64, bool)],
    color: Color,
) {
    let graph_top = CURSOR_LANE_HEIGHT;
    let graph_bottom = (height - GRAPH_PAD).max(graph_top);
    let horizontal = (1..4).map(|step| {
        let y = graph_top + (graph_bottom - graph_top) * step as f64 / 4.0;
        Axis::Horizontal.line([GRAPH_PAD, width - GRAPH_PAD], y)
    });
    let vertical = ticks
        .iter()
        .map(|&(x, _)| Axis::Horizontal.mark(x, [graph_top, graph_bottom]));
    painter.stroke_segments(
        horizontal
            .chain(vertical)
            .map(|line| line.map(|[x, y]| vec2(x as f32, y as f32))),
        Stroke::new(1.0, color),
    );
}

fn fill_screen_ticks(
    width: f64,
    domain: GraphDomain,
    frame_step: Time,
    ticks: &mut Vec<(f64, bool)>,
) {
    ticks.clear();
    let start_time = domain.0.max(Time::ZERO);
    let end_time = domain.1.max(start_time);
    let seconds_per_pixel = graph_seconds_per_pixel(width, domain);
    let frame_step_seconds = frame_step.as_secs_f64();
    let in_bounds = |x: f64| (GRAPH_PAD..=width - GRAPH_PAD).contains(&x);
    if frame_step_seconds.is_finite()
        && frame_step_seconds > 0.0
        && frame_step_seconds / seconds_per_pixel >= FRAME_TICK_MIN_WIDTH
    {
        let start_frame = fraction_floor_i64(start_time.seconds / frame_step.seconds)
            .expect("visible frame index must fit i64")
            .max(0) as u64;
        let end_frame = (-fraction_floor_i64(-(end_time.seconds / frame_step.seconds))
            .expect("visible frame index must fit i64"))
        .max(0) as u64;
        ticks.extend((start_frame..=end_frame).filter_map(|frame| {
            let x = time_x(
                Time {
                    seconds: frame_step.seconds * Fraction::from(frame),
                },
                width,
                domain,
            );
            in_bounds(x).then_some((x, true))
        }));
        return;
    }
    let Some(step) = tick_step(
        (seconds_per_pixel * GRAPH_GRID_TARGET_PX).max(0.001),
        &[1., 2., 5., 10.],
    ) else {
        return;
    };
    let (start, end) = (start_time.as_secs_f64(), end_time.as_secs_f64());
    let mut tick = (start / step).floor() * step;
    while tick <= end {
        if tick >= 0.0 {
            let x = time_x(Time::from_seconds_f64(tick), width, domain);
            if in_bounds(x) {
                ticks.push((x, false));
            }
        }
        tick += step;
    }
}

fn graph_seconds_per_pixel(width: f64, domain: GraphDomain) -> f64 {
    domain
        .1
        .saturating_sub(domain.0)
        .as_secs_f64()
        .max(f64::EPSILON)
        / graph_plot_width(width)
}

#[allow(clippy::too_many_arguments)]
fn draw_raw_values(
    painter: &TimelinePainter,
    width: f64,
    height: f64,
    domain: GraphDomain,
    points: &[KeyframePoint],
    segments: &[RawSegment],
    range: (f64, f64),
    accent_color: Color,
    progresses: &mut Vec<f64>,
) {
    let mut path = Path::builder().with_svg();
    if let Some(first) = points.first() {
        let (first_x, first_y) = raw_point(*first, width, height, domain, range);
        path.move_to(point(GRAPH_PAD as f32, first_y as f32));
        path.line_to(point(first_x as f32, first_y as f32));
        for segment in segments {
            fill_curve_progresses(segment.interpolation, progresses);
            for &progress in progresses.iter().skip(1) {
                let time = segment_time(segment.start, segment.end, progress);
                let value = segment.start_value
                    + (segment.end_value - segment.start_value)
                        * segment.interpolation.value(progress);
                path.line_to(point(
                    time_x(time, width, domain) as f32,
                    math::value_y(value, height, range) as f32,
                ));
            }
        }
    }
    if let Some(last) = points.last() {
        let (last_x, last_y) = raw_point(*last, width, height, domain, range);
        path.move_to(point(last_x as f32, last_y as f32));
        path.line_to(point((width - GRAPH_PAD) as f32, last_y as f32));
    }
    painter.path_stroke(&path.build(), Stroke::new(2.0, accent_color));
}

#[allow(clippy::too_many_arguments)]
fn draw_speed_segments(
    painter: &TimelinePainter,
    width: f64,
    height: f64,
    domain: GraphDomain,
    segments: &[SpeedSegment],
    keys: &[Time],
    range: (f64, f64),
    accent_color: Color,
    border_color: Color,
    progresses: &mut Vec<f64>,
    curve_points: &mut Vec<Vec2>,
) {
    let y0 = math::value_y(0.0, height, range);
    draw_hline(painter, width, y0, Stroke::new(1.0, border_color));
    if let (Some(&first), Some(&last)) = (keys.iter().min(), keys.iter().max()) {
        let y = y0 as f32;
        painter.stroke_segments(
            [
                [
                    vec2(GRAPH_PAD as f32, y),
                    vec2(time_x(first, width, domain) as f32, y),
                ],
                [
                    vec2(time_x(last, width, domain) as f32, y),
                    vec2((width - GRAPH_PAD) as f32, y),
                ],
            ],
            Stroke::new(2.0, accent_color),
        );
    }
    let baseline = y0 as f32;
    for segment in segments {
        curve_points.clear();
        fill_curve_progresses(segment.interpolation, progresses);
        for &progress in progresses.iter() {
            let time = segment_time(segment.start, segment.end, progress);
            if let Some(speed) = segment_speed_at(segment, progress) {
                curve_points.push(Vec2::new(
                    time_x(time, width, domain) as f32,
                    math::value_y(speed, height, range) as f32,
                ));
            } else {
                draw_speed_curve_section(painter, curve_points, baseline, accent_color);
                curve_points.clear();
            }
        }
        draw_speed_curve_section(painter, curve_points, baseline, accent_color);
    }
}

fn draw_speed_curve_section(
    painter: &TimelinePainter,
    points: &[Vec2],
    baseline: f32,
    color: Color,
) {
    let (Some(first), Some(last)) = (points.first(), points.last()) else {
        return;
    };
    let mut fill = Path::builder().with_svg();
    fill.move_to(point(first.x, baseline));
    let mut line = Path::builder().with_svg();
    line.move_to(point(first.x, first.y));
    for (index, sample) in points.iter().enumerate() {
        fill.line_to(point(sample.x, sample.y));
        if index > 0 {
            line.line_to(point(sample.x, sample.y));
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

#[allow(clippy::too_many_arguments)]
fn draw_graph_markers(
    painter: &TimelinePainter,
    graph: &KeyframeGraph,
    domain: GraphDomain,
    range: (f64, f64),
    width: f64,
    height: f64,
    frame_step: Time,
    playhead: Time,
    selected_keys: &[Time],
    focused_key: Option<Time>,
    accent_color: Color,
) {
    let is_step = matches!(graph, KeyframeGraph::Step { .. });
    let playhead_snapped = playhead.snapped(frame_step);
    let mut unselected_diamonds = Path::builder();
    let mut selected_diamonds = Path::builder();
    let mut has_unselected = false;
    let mut has_selected = false;
    math::for_each_keyframe_position_in_range(
        graph,
        domain,
        range,
        width,
        height,
        frame_step,
        |time, pos| {
            let selected = time.snapped(frame_step) == playhead_snapped
                || focused_key.is_some_and(|focused| focused.approx_eq(time))
                || selected_keys.iter().any(|s| s.approx_eq(time));
            if is_step {
                let radius = if selected {
                    STEP_SELECTED_KEY_RADIUS
                } else {
                    STEP_KEY_RADIUS
                };
                let center = vec2(pos.x as f32, pos.y as f32);
                painter.circle_filled(center, radius, accent_color);
                if selected {
                    painter.circle_stroke(
                        center,
                        radius + STEP_SELECTION_OUTLINE_WIDTH,
                        Stroke::new(
                            STEP_SELECTION_OUTLINE_WIDTH,
                            accent_color.alpha_multiply(STEP_SELECTION_OUTLINE_ALPHA),
                        ),
                    );
                }
            } else {
                let (size, builder) = if selected {
                    has_selected = true;
                    (5.5_f32, &mut selected_diamonds)
                } else {
                    has_unselected = true;
                    (4.2_f32, &mut unselected_diamonds)
                };
                let (x, y) = (pos.x as f32, pos.y as f32);
                builder.begin(point(x, y - size));
                builder.line_to(point(x + size, y));
                builder.line_to(point(x, y + size));
                builder.line_to(point(x - size, y));
                builder.end(true);
            }
        },
    );
    if has_unselected {
        painter.path_filled(&unselected_diamonds.build(), accent_color);
    }
    if has_selected {
        painter.path_filled(&selected_diamonds.build(), Color::YELLOW2);
    }
}

fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
    Rect::from_min_size(
        vec2(x as f32, y as f32),
        vec2(width.max(0.0) as f32, height.max(0.0) as f32),
    )
}

pub(crate) fn raw_point(
    point: KeyframePoint,
    width: f64,
    height: f64,
    domain: GraphDomain,
    range: (f64, f64),
) -> (f64, f64) {
    (
        time_x(point.time, width, domain),
        math::value_y(point.value, height, range),
    )
}

pub(crate) fn time_x(time: Time, width: f64, domain: GraphDomain) -> f64 {
    let duration = domain
        .1
        .saturating_sub(domain.0)
        .as_secs_f64()
        .max(f64::EPSILON);
    GRAPH_PAD + (time.as_secs_f64() - domain.0.as_secs_f64()) / duration * (width - GRAPH_PAD * 2.0)
}

pub(crate) fn raw_range(
    points: &[KeyframePoint],
    segments: &[RawSegment],
    progresses: &mut Vec<f64>,
) -> (f64, f64) {
    let mut min_value = f64::INFINITY;
    let mut max_value = f64::NEG_INFINITY;
    for point in points {
        min_value = min_value.min(point.value);
        max_value = max_value.max(point.value);
    }
    for segment in segments {
        fill_curve_progresses(segment.interpolation, progresses);
        for &progress in progresses.iter() {
            let value = segment.start_value
                + (segment.end_value - segment.start_value) * segment.interpolation.value(progress);
            min_value = min_value.min(value);
            max_value = max_value.max(value);
        }
    }
    if !min_value.is_finite() || !max_value.is_finite() {
        return (-1.0, 1.0);
    }
    let span = max_value - min_value;
    let padding = if span.abs() <= f64::EPSILON {
        min_value.abs().max(1.0) * 0.5
    } else {
        span * 0.08
    };
    (min_value - padding, max_value + padding)
}

pub(crate) fn speed_range(segments: &[SpeedSegment], progresses: &mut Vec<f64>) -> (f64, f64) {
    let (mut minimum, mut maximum) = (0.0_f64, 0.0_f64);
    for segment in segments {
        fill_curve_progresses(segment.interpolation, progresses);
        for &progress in progresses.iter() {
            if let Some(speed) = segment_speed_at(segment, progress) {
                minimum = minimum.min(speed);
                maximum = maximum.max(speed);
            }
        }
    }
    if (maximum - minimum).abs() <= f64::EPSILON {
        return (-1.0, 1.0);
    }
    let padding = (maximum - minimum) * 0.08;
    (minimum - padding, maximum + padding)
}

pub(crate) fn segment_speed_at(segment: &SpeedSegment, progress: f64) -> Option<f64> {
    if segment.interpolation == Interpolation::Jump {
        return Some(0.0);
    }
    segment
        .interpolation
        .derivative(progress)
        .map(|derivative| segment.value * derivative)
}

pub(crate) fn graph_value_at(graph: &KeyframeGraph, playhead: Time) -> f64 {
    match graph {
        KeyframeGraph::Step { points } => points
            .iter()
            .rev()
            .find(|point| point.time <= playhead)
            .or_else(|| points.first())
            .map_or(0.0, |point| point.value),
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
            let segment = segments
                .iter()
                .find(|segment| segment.start <= playhead && playhead <= segment.end)
                .expect("raw graph playhead between keys must have a segment");
            let progress = time_ratio_f64(
                playhead.signed_sub(segment.start),
                segment.end.signed_sub(segment.start),
            )
            .clamp(0.0, 1.0);
            segment.start_value
                + (segment.end_value - segment.start_value) * segment.interpolation.value(progress)
        }
        KeyframeGraph::Speed {
            segments,
            static_value,
            ..
        } => segments
            .iter()
            .find(|segment| segment.start <= playhead && playhead <= segment.end)
            .and_then(|segment| {
                let progress = time_ratio_f64(
                    playhead.signed_sub(segment.start),
                    segment.end.signed_sub(segment.start),
                )
                .clamp(0.0, 1.0);
                segment_speed_at(segment, progress)
            })
            .unwrap_or(if segments.is_empty() {
                *static_value
            } else {
                0.0
            }),
    }
}
