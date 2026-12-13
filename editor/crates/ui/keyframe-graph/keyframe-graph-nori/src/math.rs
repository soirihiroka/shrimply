use panko::DVec2;
use panko_core::Time;

use crate::{
    CURSOR_LANE_HEIGHT, GRAPH_PAD, GraphDomain, KeyframeGraph, KeyframePoint, STEP_GRAPH_RANGE,
    raw_point, raw_range, segment_speed_at, speed_range,
};

fn value_axis(height: f64) -> (f64, f64) {
    let bottom = (height - GRAPH_PAD).max(CURSOR_LANE_HEIGHT);
    (bottom, (bottom - CURSOR_LANE_HEIGHT - GRAPH_PAD).max(1.0))
}

pub(crate) fn value_y(value: f64, height: f64, (minimum, maximum): (f64, f64)) -> f64 {
    let (bottom, plot_height) = value_axis(height);
    bottom - (value - minimum) / (maximum - minimum).max(1.0) * plot_height
}

pub(crate) fn value_at_y(y: f64, height: f64, (minimum, maximum): (f64, f64)) -> f64 {
    let (bottom, plot_height) = value_axis(height);
    minimum + (bottom - y) / plot_height * (maximum - minimum).max(1.0)
}

pub(crate) fn graph_range(graph: &KeyframeGraph, progresses: &mut Vec<f64>) -> (f64, f64) {
    match graph {
        KeyframeGraph::Step { .. } => STEP_GRAPH_RANGE,
        KeyframeGraph::RawValue {
            points, segments, ..
        } => raw_range(points, segments, progresses),
        KeyframeGraph::Speed {
            segments,
            static_value,
            ..
        } if segments.is_empty() => (0.0, static_value.max(1.0)),
        KeyframeGraph::Speed { segments, .. } => speed_range(segments, progresses),
    }
}

pub(crate) fn for_each_key_time(graph: &KeyframeGraph, mut visit: impl FnMut(Time)) {
    match graph {
        KeyframeGraph::Step { points } | KeyframeGraph::RawValue { points, .. } => {
            for point in points {
                visit(point.time);
            }
        }
        KeyframeGraph::Speed { keys, .. } => {
            for &time in keys {
                visit(time);
            }
        }
    }
}

pub(crate) fn key_neighbors(
    graph: &KeyframeGraph,
    playhead: Time,
) -> (Option<Time>, Option<Time>, Option<Time>) {
    let (mut prev, mut exact, mut next): (Option<Time>, Option<Time>, Option<Time>) =
        (None, None, None);
    for_each_key_time(graph, |time| {
        if time.approx_eq(playhead) {
            exact = Some(exact.map_or(time, |cur| cur.min(time)));
        } else if time < playhead {
            prev = Some(prev.map_or(time, |cur| cur.max(time)));
        } else {
            next = Some(next.map_or(time, |cur| cur.min(time)));
        }
    });
    (prev, exact, next)
}

pub(crate) fn for_each_graph_point(graph: &KeyframeGraph, mut visit: impl FnMut(KeyframePoint)) {
    match graph {
        KeyframeGraph::Step { points } | KeyframeGraph::RawValue { points, .. } => {
            for &point in points {
                visit(point);
            }
        }
        KeyframeGraph::Speed {
            segments,
            keys,
            static_value,
        } if segments.is_empty() => {
            for &time in keys {
                visit(KeyframePoint {
                    time,
                    value: *static_value,
                });
            }
        }
        KeyframeGraph::Speed { segments, .. } => {
            for segment in segments {
                visit(KeyframePoint {
                    time: segment.start,
                    value: segment_speed_at(segment, 0.0).unwrap_or(0.0),
                });
                visit(KeyframePoint {
                    time: segment.end,
                    value: segment_speed_at(segment, 1.0).unwrap_or(0.0),
                });
            }
        }
    }
}

pub(crate) fn for_each_keyframe_position(
    graph: &KeyframeGraph,
    domain: GraphDomain,
    width: f64,
    height: f64,
    frame_step: Time,
    visit: impl FnMut(Time, DVec2),
) {
    let mut progresses = Vec::new();
    let range = graph_range(graph, &mut progresses);
    for_each_keyframe_position_in_range(graph, domain, range, width, height, frame_step, visit);
}

pub(crate) fn for_each_keyframe_position_in_range(
    graph: &KeyframeGraph,
    domain: GraphDomain,
    range: (f64, f64),
    width: f64,
    height: f64,
    frame_step: Time,
    mut visit: impl FnMut(Time, DVec2),
) {
    let is_step = matches!(graph, KeyframeGraph::Step { .. });
    for_each_graph_point(graph, |point| {
        let (x, y) = if is_step {
            let x =
                shrimply_discrete_keyframe_graph_nori::key_x(point.time, width, domain, frame_step);
            if !(GRAPH_PAD..=width - GRAPH_PAD).contains(&x) {
                return;
            }
            (
                x,
                shrimply_discrete_keyframe_graph_nori::key_y(height, CURSOR_LANE_HEIGHT),
            )
        } else {
            raw_point(point, width, height, domain, range)
        };
        visit(point.time, DVec2::new(x, y));
    });
}
