use panko::Vec2;
use shrimply_paint_model::PaintPoint;
use shrimply_perfect_freehand::{InputPoint, StrokePoint};

const CAPSULE_BOUNDARY_ITERATIONS: usize = 32;
const DISTANCE_EPSILON: f32 = 1.0e-6;
const PATH_OFFSET_MINIMUM_SPACING: f32 = 0.1;
const HASH_MIX_A: u64 = 0xbf58_476d_1ce4_e5b9;
const HASH_MIX_B: u64 = 0x94d0_49bb_1331_11eb;

pub fn partial_stroke_points(points: &[StrokePoint], progress: f32) -> Vec<StrokePoint> {
    if points.is_empty() || progress <= 0.0 {
        return Vec::new();
    }
    if progress >= 1.0 || points.len() == 1 {
        return points.to_vec();
    }
    let total_length = points
        .last()
        .expect("stroke points are not empty")
        .running_length;
    if total_length <= f32::EPSILON {
        return points.to_vec();
    }
    let target_length = total_length * progress;
    let end = points.partition_point(|point| point.running_length < target_length);
    if end == 0 || end == points.len() {
        return points[..end].to_vec();
    }
    let (previous, next) = (points[end - 1], points[end]);
    let segment_length = next.running_length - previous.running_length;
    let amount = if segment_length > f32::EPSILON {
        (target_length - previous.running_length) / segment_length
    } else {
        0.0
    };
    let position = previous.point.lerp(next.point, amount);
    let mut partial = Vec::with_capacity(end + 1);
    partial.extend_from_slice(&points[..end]);
    partial.push(StrokePoint {
        point: position,
        pressure: previous.pressure + (next.pressure - previous.pressure) * amount,
        distance: position.distance(previous.point),
        vector: (previous.point - position).normalize_or_zero(),
        running_length: target_length,
    });
    partial
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResolvedPathOffset {
    pub amplitude: f32,
    pub spacing: f32,
    pub seed: f32,
    pub evolution: f32,
}

pub fn pressure_diameter_scale(thinning: f32, pressure: Option<f32>) -> f32 {
    pressure.map_or(1.0, |p| {
        (1.0 - thinning + 2.0 * thinning * p.clamp(0.0, 1.0)).max(0.0)
    })
}

pub fn point_in_even_odd_loops(point: Vec2, loops: &[Vec<Vec2>]) -> bool {
    point.is_finite()
        && loops
            .iter()
            .filter(|boundary| point_in_polygon(point, boundary))
            .count()
            % 2
            == 1
}

pub fn polyline_intersects_even_odd_loops(points: &[Vec2], loops: &[Vec<Vec2>]) -> bool {
    points
        .iter()
        .any(|point| point_in_even_odd_loops(*point, loops))
        || points.windows(2).any(|path| {
            loops.iter().any(|boundary| {
                boundary
                    .iter()
                    .zip(boundary.iter().cycle().skip(1))
                    .take(boundary.len())
                    .any(|(&start, &end)| segments_intersect(path[0], path[1], start, end))
            })
        })
}

fn point_in_polygon(point: Vec2, polygon: &[Vec2]) -> bool {
    if polygon.len() < 3 || polygon.iter().any(|p| !p.is_finite()) {
        return false;
    }
    let mut inside = false;
    let mut previous = polygon[polygon.len() - 1];
    for &current in polygon {
        if (current.y > point.y) != (previous.y > point.y) {
            let crossing = (previous.x - current.x) * (point.y - current.y)
                / (previous.y - current.y)
                + current.x;
            if point.x < crossing {
                inside = !inside;
            }
        }
        previous = current;
    }
    inside
}

/// Applies deterministic smooth normal displacement to a prepared polyline.
pub(crate) fn apply_path_offsets(points: &mut [Vec2], offsets: &[ResolvedPathOffset]) {
    if points.len() < 2 || offsets.is_empty() || points.iter().any(|p| !p.is_finite()) {
        return;
    }
    let mut source = Vec::with_capacity(points.len());
    for &options in offsets {
        let amplitude = options.amplitude.max(0.0);
        if !amplitude.is_finite()
            || amplitude <= f32::EPSILON
            || !options.spacing.is_finite()
            || !options.seed.is_finite()
            || !options.evolution.is_finite()
        {
            continue;
        }
        let spacing = options.spacing.max(PATH_OFFSET_MINIMUM_SPACING);
        source.clear();
        source.extend_from_slice(points);
        let mut distance = 0.0;
        for index in 0..points.len() {
            if index > 0 {
                distance += source[index - 1].distance(source[index]);
            }
            let tangent = (source[(index + 1).min(source.len() - 1)]
                - source[index.saturating_sub(1)])
            .normalize_or_zero();
            if tangent == Vec2::ZERO {
                continue;
            }
            let coordinate = distance / spacing + options.evolution;
            let lattice = coordinate.floor();
            let amount = coordinate - lattice;
            let start = path_offset_noise(lattice as i64, options.seed);
            let end = path_offset_noise(lattice as i64 + 1, options.seed);
            let smooth = amount * amount * (3.0 - 2.0 * amount);
            points[index] += tangent.perp() * (start + (end - start) * smooth) * amplitude;
        }
    }
}

fn path_offset_noise(lattice: i64, seed: f32) -> f32 {
    let mut value = (lattice as u64) ^ u64::from(seed.to_bits());
    value = (value ^ (value >> 30)).wrapping_mul(HASH_MIX_A);
    value = (value ^ (value >> 27)).wrapping_mul(HASH_MIX_B);
    value ^= value >> 31;
    (value as u32) as f32 / u32::MAX as f32 * 2.0 - 1.0
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EraserInterval {
    pub segment_index: usize,
    pub start: f32,
    pub end: f32,
}

/// Ramer-Douglas-Peucker simplification over finite raw samples.
pub(crate) fn simplify_points(points: &[PaintPoint], tolerance: f32) -> Vec<PaintPoint> {
    if points.len() < 3 || !tolerance.is_finite() || tolerance <= 0.0 {
        return points.to_vec();
    }
    let mut retained = vec![false; points.len()];
    retained[0] = true;
    retained[points.len() - 1] = true;
    let mut ranges = vec![(0, points.len() - 1)];
    let tolerance_squared = tolerance * tolerance;

    while let Some((start, end)) = ranges.pop() {
        let mut farthest = None;
        let mut farthest_distance = tolerance_squared;
        for index in start + 1..end {
            let distance = point_to_segment_distance_squared(
                points[index].position,
                points[start].position,
                points[end].position,
            );
            if distance > farthest_distance {
                farthest = Some(index);
                farthest_distance = distance;
            }
        }
        if let Some(index) = farthest {
            retained[index] = true;
            ranges.push((start, index));
            ranges.push((index, end));
        }
    }

    points
        .iter()
        .zip(retained)
        .filter_map(|(&point, keep)| keep.then_some(point))
        .collect()
}

pub(crate) fn interpolate_missing_pressures(points: &mut [PaintPoint]) {
    let Some(first) = points.iter().position(|point| point.pressure.is_some()) else {
        return;
    };
    let first_pressure = points[first].pressure;
    for point in &mut points[..first] {
        point.pressure = first_pressure;
    }

    let mut left = first;
    while let Some(offset) = points[left + 1..]
        .iter()
        .position(|point| point.pressure.is_some())
    {
        let right = left + offset + 1;
        let start_pressure = points[left].pressure.expect("pressure endpoint is present");
        let end_pressure = points[right]
            .pressure
            .expect("pressure endpoint is present");
        let total_distance: f32 = points[left..=right]
            .windows(2)
            .map(|pair| pair[0].position.distance(pair[1].position))
            .sum();
        let mut distance = 0.0;
        for index in left + 1..right {
            distance += points[index - 1].position.distance(points[index].position);
            let amount = if total_distance > 0.0 {
                distance / total_distance
            } else {
                (index - left) as f32 / (right - left) as f32
            };
            points[index].pressure =
                Some(start_pressure + (end_pressure - start_pressure) * amount);
        }
        left = right;
    }

    let last_pressure = points[left].pressure;
    for point in &mut points[left + 1..] {
        point.pressure = last_pressure;
    }
}

/// Inserts linearly interpolated samples directly into `InputPoint`s so no segment exceeds `spacing`.
pub(crate) fn subdivide_input_points(points: &[PaintPoint], spacing: f32) -> Vec<InputPoint> {
    if points.len() < 2 || !spacing.is_finite() || spacing <= 0.0 {
        return points
            .iter()
            .map(|p| InputPoint {
                point: p.position,
                pressure: p.pressure,
            })
            .collect();
    }

    let mut subdivided = Vec::with_capacity(points.len());
    subdivided.push(InputPoint {
        point: points[0].position,
        pressure: points[0].pressure,
    });
    for pair in points.windows(2) {
        let distance = pair[0].position.distance(pair[1].position);
        let segments = (distance / spacing).ceil().max(1.0) as usize;
        for index in 1..=segments {
            let amount = index as f32 / segments as f32;
            subdivided.push(InputPoint {
                point: pair[0].position.lerp(pair[1].position, amount),
                pressure: pair[0]
                    .pressure
                    .zip(pair[1].pressure)
                    .map(|(a, b)| a + (b - a) * amount),
            });
        }
    }
    subdivided
}

pub fn point_hits_eraser_sweep(
    point: Vec2,
    sweep_start: Vec2,
    sweep_end: Vec2,
    radius: f32,
) -> bool {
    radius.is_finite()
        && radius >= 0.0
        && point_to_segment_distance_squared(point, sweep_start, sweep_end) <= radius * radius
}

pub(crate) fn segment_hits_capsule(
    start: Vec2,
    end: Vec2,
    sweep_start: Vec2,
    sweep_end: Vec2,
    radius: f32,
) -> bool {
    if !start.is_finite() || !end.is_finite() {
        return false;
    }
    let t = closest_parameter_between_segments(start, end, sweep_start, sweep_end);
    point_to_segment_distance_squared(start.lerp(end, t), sweep_start, sweep_end) <= radius * radius
}

/// Finds the portions of each polyline segment covered by a swept circular eraser.
///
/// `start` and `end` are local parameters in the segment identified by
/// `segment_index`. The returned intervals are ordered and inclusive.
pub fn eraser_sweep_intervals(
    polyline: &[Vec2],
    sweep_start: Vec2,
    sweep_end: Vec2,
    radius: f32,
) -> Vec<EraserInterval> {
    if radius < 0.0 || !radius.is_finite() || !sweep_start.is_finite() || !sweep_end.is_finite() {
        return Vec::new();
    }

    polyline
        .windows(2)
        .enumerate()
        .filter_map(|(segment_index, pair)| {
            capsule_interval(pair[0], pair[1], sweep_start, sweep_end, radius).map(
                |(start, end)| EraserInterval {
                    segment_index,
                    start,
                    end,
                },
            )
        })
        .collect()
}

pub(crate) fn point_to_segment_distance_squared(point: Vec2, start: Vec2, end: Vec2) -> f32 {
    let segment = end - start;
    let length_squared = segment.length_squared();
    let amount = if length_squared <= DISTANCE_EPSILON * DISTANCE_EPSILON {
        0.0
    } else {
        ((point - start).dot(segment) / length_squared).clamp(0.0, 1.0)
    };
    point.distance_squared(start + segment * amount)
}

fn segments_intersect(start: Vec2, end: Vec2, other_start: Vec2, other_end: Vec2) -> bool {
    if !start.is_finite()
        || !end.is_finite()
        || !other_start.is_finite()
        || !other_end.is_finite()
        || start.x.max(end.x) < other_start.x.min(other_end.x)
        || other_start.x.max(other_end.x) < start.x.min(end.x)
        || start.y.max(end.y) < other_start.y.min(other_end.y)
        || other_start.y.max(other_end.y) < start.y.min(end.y)
    {
        return false;
    }
    let direction = (end - start).as_dvec2();
    let other_direction = (other_end - other_start).as_dvec2();
    let offset = (other_start - start).as_dvec2();
    let denominator = direction.perp_dot(other_direction);
    let parallel_epsilon = f64::EPSILON.sqrt() * direction.length() * other_direction.length();
    if denominator.abs() <= parallel_epsilon {
        if offset.perp_dot(direction).abs() > parallel_epsilon {
            return false;
        }
        let length_squared = direction.length_squared();
        if length_squared == 0.0 {
            return start == other_start || start == other_end;
        }
        let first = offset.dot(direction) / length_squared;
        let second = (offset + other_direction).dot(direction) / length_squared;
        return first.max(second) >= 0.0 && first.min(second) <= 1.0;
    }
    let amount = offset.perp_dot(other_direction) / denominator;
    let other_amount = offset.perp_dot(direction) / denominator;
    (0.0..=1.0).contains(&amount) && (0.0..=1.0).contains(&other_amount)
}

fn capsule_interval(
    start: Vec2,
    end: Vec2,
    sweep_start: Vec2,
    sweep_end: Vec2,
    radius: f32,
) -> Option<(f32, f32)> {
    if !start.is_finite() || !end.is_finite() {
        return None;
    }

    let radius_squared = radius * radius;
    let minimum = closest_parameter_between_segments(start, end, sweep_start, sweep_end);
    let inside = |amount: f32| {
        point_to_segment_distance_squared(start.lerp(end, amount), sweep_start, sweep_end)
            <= radius_squared
    };
    if !inside(minimum) {
        return None;
    }

    let interval_start = if inside(0.0) {
        0.0
    } else {
        boundary(0.0, minimum, &inside, false)
    };
    let interval_end = if inside(1.0) {
        1.0
    } else {
        boundary(minimum, 1.0, &inside, true)
    };
    Some((interval_start, interval_end))
}

fn boundary(first: f32, second: f32, inside: &impl Fn(f32) -> bool, first_is_inside: bool) -> f32 {
    let (mut inside_amount, mut outside_amount) = if first_is_inside {
        (first, second)
    } else {
        (second, first)
    };
    for _ in 0..CAPSULE_BOUNDARY_ITERATIONS {
        let middle = (inside_amount + outside_amount) * 0.5;
        if inside(middle) {
            inside_amount = middle;
        } else {
            outside_amount = middle;
        }
    }
    (inside_amount + outside_amount) * 0.5
}

fn closest_parameter_between_segments(
    start: Vec2,
    end: Vec2,
    other_start: Vec2,
    other_end: Vec2,
) -> f32 {
    let direction = end - start;
    let other_direction = other_end - other_start;
    let offset = start - other_start;
    let length_squared = direction.length_squared();
    let other_length_squared = other_direction.length_squared();

    if length_squared <= DISTANCE_EPSILON * DISTANCE_EPSILON {
        return 0.0;
    }
    if other_length_squared <= DISTANCE_EPSILON * DISTANCE_EPSILON {
        return ((other_start - start).dot(direction) / length_squared).clamp(0.0, 1.0);
    }

    let product = direction.dot(other_direction);
    let first_offset = direction.dot(offset);
    let second_offset = other_direction.dot(offset);
    let denominator = length_squared * other_length_squared - product * product;
    let mut amount = if denominator.abs() <= DISTANCE_EPSILON {
        0.0
    } else {
        ((product * second_offset - first_offset * other_length_squared) / denominator)
            .clamp(0.0, 1.0)
    };
    let other_amount = (product * amount + second_offset) / other_length_squared;

    if other_amount < 0.0 {
        amount = (-first_offset / length_squared).clamp(0.0, 1.0);
    } else if other_amount > 1.0 {
        amount = ((product - first_offset) / length_squared).clamp(0.0, 1.0);
    }
    amount
}
