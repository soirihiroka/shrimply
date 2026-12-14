use panko::{Mat3, Vec2};
use shrimply_paint_geometry::{eraser_sweep_intervals, point_hits_eraser_sweep};
use shrimply_paint_model::PaintPoint;

const MINIMUM_ERASE_INTERVAL: f32 = 1.0e-6;
pub(crate) const MIN_TOOL_SIZE: f32 = 0.1;
pub(crate) const MAX_TOOL_SIZE: f32 = 99.0;
const MIN_SCALE: f32 = -10_000.0;

pub(super) fn erase_fragments(
    points: &[PaintPoint],
    start: Vec2,
    end: Vec2,
    radius: f32,
    polyline: &mut Vec<Vec2>,
) -> Option<Vec<Vec<PaintPoint>>> {
    match points {
        [] => return None,
        [point] => {
            return point_hits_eraser_sweep(point.position, start, end, radius).then(Vec::new);
        }
        _ => {}
    }

    polyline.clear();
    polyline.extend(points.iter().map(|point| point.position));
    let mut erased: Vec<_> = eraser_sweep_intervals(polyline, start, end, radius)
        .into_iter()
        .map(|i| {
            (
                i.segment_index as f32 + i.start,
                i.segment_index as f32 + i.end,
            )
        })
        .filter(|(s, e)| e - s > MINIMUM_ERASE_INTERVAL)
        .collect();
    if erased.is_empty() {
        return None;
    }

    erased.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut merged: Vec<(f32, f32)> = Vec::with_capacity(erased.len());
    for interval in erased {
        if let Some(prev) = merged.last_mut()
            && interval.0 <= prev.1 + MINIMUM_ERASE_INTERVAL
        {
            prev.1 = prev.1.max(interval.1);
        } else {
            merged.push(interval);
        }
    }

    let maximum = (points.len() - 1) as f32;
    let mut cursor = 0.0;
    let mut fragments = Vec::new();
    for (s, e) in merged {
        if s > cursor + MINIMUM_ERASE_INTERVAL {
            fragments.push(fragment(points, cursor, s));
        }
        cursor = cursor.max(e);
    }
    if maximum > cursor + MINIMUM_ERASE_INTERVAL {
        fragments.push(fragment(points, cursor, maximum));
    }
    Some(fragments)
}

fn fragment(points: &[PaintPoint], start: f32, end: f32) -> Vec<PaintPoint> {
    let first = start.floor() as usize + 1;
    let last = end.ceil() as usize;
    let mut out = Vec::with_capacity(last.saturating_sub(first) + 2);
    for point in std::iter::once(sample_at(points, start))
        .chain(points[first..last].iter().copied())
        .chain(std::iter::once(sample_at(points, end)))
    {
        if out
            .last()
            .is_none_or(|prev: &PaintPoint| prev.position != point.position)
        {
            out.push(point);
        }
    }
    out
}

fn sample_at(points: &[PaintPoint], position: f32) -> PaintPoint {
    let index = position.floor() as usize;
    let t = position - index as f32;
    if t == 0.0 || index + 1 == points.len() {
        return points[index];
    }
    PaintPoint {
        position: points[index].position.lerp(points[index + 1].position, t),
        pressure: points[index]
            .pressure
            .zip(points[index + 1].pressure)
            .map(|(a, b)| a + (b - a) * t),
    }
}

pub(crate) fn rounded_tool_size(value: f32) -> f32 {
    if value < 1.0 {
        (value * 10.0).round() / 10.0
    } else {
        value.round()
    }
}

pub(crate) fn step_tool_size(size: f32, larger: bool) -> f32 {
    match (larger, size < 1.0, size > 1.0) {
        (true, true, _) => (size * 10.0 + 1.0).round().min(10.0) / 10.0,
        (true, false, _) => (size.round() + 1.0).min(MAX_TOOL_SIZE),
        (false, _, true) => (size.round() - 1.0).max(1.0),
        (false, _, false) => (size * 10.0 - 1.0).round().max(1.0) / 10.0,
    }
    .clamp(MIN_TOOL_SIZE, MAX_TOOL_SIZE)
}

pub(crate) fn step_fill_tolerance(tolerance: f32, larger: bool) -> f32 {
    (tolerance.round() + if larger { 1.0 } else { -1.0 }).clamp(1.0, MAX_TOOL_SIZE)
}

pub(crate) fn max_axis_scale(matrix: Mat3, radius: f32) -> f32 {
    matrix
        .transform_vector2(Vec2::X * radius)
        .length()
        .max(matrix.transform_vector2(Vec2::Y * radius).length())
}

pub(crate) fn scale_component(pointer: f32, start_pointer: f32, start_scale: f32) -> f32 {
    if start_pointer.abs() <= f32::EPSILON {
        start_scale
    } else {
        (start_scale * pointer / start_pointer).clamp(MIN_SCALE, -MIN_SCALE)
    }
}
