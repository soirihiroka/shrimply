use panko::DVec2;
use panko_core::{Time, time_ratio_f64};
use shrimply_discrete_keyframe_graph_nori as discrete;

use crate::{
    CURSOR_LANE_HEIGHT, GRAPH_PAD, GraphDomain, KeyframeGraph, KeyframePoint, STEP_GRAPH_RANGE,
    fill_curve_progresses, graph_plot_width, segment_time, time_x,
};

#[derive(Clone, Copy)]
pub(crate) struct Plot {
    pub width: f64,
    pub height: f64,
    pub domain: GraphDomain,
    pub range: (f64, f64),
    pub frame_step: Time,
}

impl Plot {
    pub fn new(
        graph: &KeyframeGraph,
        domain: GraphDomain,
        width: f64,
        height: f64,
        frame_step: Time,
        progresses: &mut Vec<f64>,
    ) -> Self {
        Self {
            width,
            height,
            domain,
            range: graph_range(graph, progresses),
            frame_step,
        }
    }

    fn value_axis(self) -> (f64, f64) {
        let bottom = (self.height - GRAPH_PAD).max(CURSOR_LANE_HEIGHT);
        (bottom, (bottom - CURSOR_LANE_HEIGHT - GRAPH_PAD).max(1.0))
    }

    pub fn x(self, time: Time) -> f64 {
        time_x(time, self.width, self.domain)
    }

    pub fn y(self, value: f64) -> f64 {
        let (bottom, plot_h) = self.value_axis();
        bottom - (value - self.range.0) / (self.range.1 - self.range.0).max(1.0) * plot_h
    }

    pub fn y_in(self, value: f64, range: (f64, f64)) -> f64 {
        Self { range, ..self }.y(value)
    }

    pub fn value_at_y(self, y: f64) -> f64 {
        let (bottom, plot_h) = self.value_axis();
        self.range.0 + (bottom - y) / plot_h * (self.range.1 - self.range.0).max(1.0)
    }

    pub fn point(self, point: KeyframePoint) -> DVec2 {
        DVec2::new(self.x(point.time), self.y(point.value))
    }

    pub fn in_x(self, x: f64) -> bool {
        (GRAPH_PAD..=self.width - GRAPH_PAD).contains(&x)
    }

    pub fn for_each_keyframe(self, graph: &KeyframeGraph, mut visit: impl FnMut(Time, DVec2)) {
        let is_step = matches!(graph, KeyframeGraph::Step { .. });
        let step_y = discrete::key_y(self.height, CURSOR_LANE_HEIGHT);
        for_each_graph_point(graph, |point| {
            let pos = if is_step {
                let x = discrete::key_x(point.time, self.width, self.domain, self.frame_step);
                if !self.in_x(x) {
                    return;
                }
                DVec2::new(x, step_y)
            } else {
                self.point(point)
            };
            visit(point.time, pos);
        });
    }
}

pub(crate) fn time_at_x(x: f64, width: f64, domain: GraphDomain) -> Time {
    segment_time(
        domain.0,
        domain.1,
        ((x - GRAPH_PAD) / graph_plot_width(width)).clamp(0.0, 1.0),
    )
}

pub(crate) fn segment_progress(start: Time, end: Time, time: Time) -> f64 {
    time_ratio_f64(time.signed_sub(start), end.signed_sub(start)).clamp(0.0, 1.0)
}

pub(crate) fn graph_range(graph: &KeyframeGraph, progresses: &mut Vec<f64>) -> (f64, f64) {
    let (mut min, mut max, flat_pad) = match graph {
        KeyframeGraph::Step { .. } => return STEP_GRAPH_RANGE,
        KeyframeGraph::Speed {
            segments,
            static_value,
            ..
        } if segments.is_empty() => {
            return (0.0, static_value.max(1.0));
        }
        KeyframeGraph::RawValue { points, .. } => {
            let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
            for p in points {
                lo = lo.min(p.value);
                hi = hi.max(p.value);
            }
            (lo, hi, true)
        }
        KeyframeGraph::Speed { .. } => (0.0, 0.0, false),
    };
    graph.for_each_segment(|_, interp, _, _, sample| {
        fill_curve_progresses(interp, progresses);
        for &p in progresses.iter() {
            if let Some(v) = sample(p) {
                min = min.min(v);
                max = max.max(v);
            }
        }
    });
    if !min.is_finite() || !max.is_finite() {
        return (-1.0, 1.0);
    }
    let span = max - min;
    let pad = if span.abs() <= f64::EPSILON {
        if flat_pad {
            min.abs().max(1.0) * 0.5
        } else {
            return (-1.0, 1.0);
        }
    } else {
        span * 0.08
    };
    (min - pad, max + pad)
}

pub(crate) fn contains_time(sorted: &[Time], time: Time) -> bool {
    let i = sorted.partition_point(|s| *s < time);
    sorted.get(i).is_some_and(|s| s.approx_eq(time))
        || i.checked_sub(1)
            .and_then(|j| sorted.get(j))
            .is_some_and(|s| s.approx_eq(time))
}

pub(crate) fn key_neighbors(
    graph: &KeyframeGraph,
    playhead: Time,
) -> (Option<Time>, Option<Time>, Option<Time>) {
    let (mut prev, mut exact, mut next) = (None::<Time>, None::<Time>, None::<Time>);
    let mut visit = |t: Time| {
        if t.approx_eq(playhead) {
            exact = Some(exact.map_or(t, |c| c.min(t)));
        } else if t < playhead {
            prev = Some(prev.map_or(t, |c| c.max(t)));
        } else {
            next = Some(next.map_or(t, |c| c.min(t)));
        }
    };
    match graph {
        KeyframeGraph::Step { points } | KeyframeGraph::RawValue { points, .. } => {
            points.iter().for_each(|p| visit(p.time));
        }
        KeyframeGraph::Speed { keys, .. } => keys.iter().copied().for_each(visit),
    }
    (prev, exact, next)
}

pub(crate) fn for_each_graph_point(graph: &KeyframeGraph, mut visit: impl FnMut(KeyframePoint)) {
    match graph {
        KeyframeGraph::Step { points } | KeyframeGraph::RawValue { points, .. } => {
            points.iter().copied().for_each(visit);
        }
        KeyframeGraph::Speed {
            segments,
            keys,
            static_value,
        } if segments.is_empty() => {
            keys.iter().for_each(|&time| {
                visit(KeyframePoint {
                    time,
                    value: *static_value,
                })
            });
        }
        KeyframeGraph::Speed { segments, .. } => {
            for s in segments {
                visit(KeyframePoint {
                    time: s.start,
                    value: s.speed_at(0.0).unwrap_or(0.0),
                });
                visit(KeyframePoint {
                    time: s.end,
                    value: s.speed_at(1.0).unwrap_or(0.0),
                });
            }
        }
    }
}
