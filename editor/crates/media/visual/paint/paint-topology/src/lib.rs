use std::cmp::Ordering;
use std::collections::{BTreeSet, HashMap};

use panko::{DVec2, Vec2};
use panko_geometry::Rect;
use rayon::prelude::*;

const RELATIVE_VERTEX_EPSILON: f64 = 1.0e-7;
const MINIMUM_VERTEX_EPSILON: f64 = 1.0e-7;
const PARALLEL_EPSILON: f64 = 1.0e-12;
const PARAMETER_EPSILON: f64 = 1.0e-12;

#[derive(Clone, Debug)]
pub struct Face {
    loops: Vec<Vec<Vec2>>,
    bounds: Rect,
    area: f32,
}

impl Face {
    /// The first loop is the outer boundary. Remaining loops are holes.
    /// Consumers should use an even-odd fill rule.
    pub fn loops(&self) -> &[Vec<Vec2>] {
        &self.loops
    }

    fn contains(&self, point: Vec2, epsilon: f64) -> bool {
        if !self.bounds.contains(point) {
            return false;
        }
        let point = point.as_dvec2();
        self.loops
            .iter()
            .filter(|boundary| point_in_polygon(point, boundary, epsilon))
            .count()
            % 2
            == 1
    }
}

#[derive(Clone, Debug)]
pub struct Topology {
    faces: Vec<Face>,
    epsilon: f64,
}

impl Topology {
    pub fn empty(_canvas_size: Vec2) -> Self {
        Self {
            faces: Vec::new(),
            epsilon: MINIMUM_VERTEX_EPSILON,
        }
    }

    pub fn face_at(&self, point: Vec2) -> Option<&Face> {
        if !point.is_finite() {
            return None;
        }
        self.faces
            .iter()
            .filter(|face| face.contains(point, self.epsilon))
            .min_by(|left, right| left.area.total_cmp(&right.area))
    }
}

/// Builds the planar subdivision made by `centerlines` inside the canvas.
///
/// Non-finite points split a polyline into separate runs. Duplicate and
/// zero-length segments are ignored. A non-finite or non-positive canvas
/// produces an empty topology.
pub fn build(centerlines: &[Vec<Vec2>], canvas_size: Vec2, closure_tolerance: f32) -> Topology {
    if !canvas_size.is_finite() || canvas_size.cmple(Vec2::ZERO).any() {
        return Topology::empty(canvas_size);
    }

    let canvas = canvas_size.as_dvec2();
    let epsilon = (canvas.max_element() * RELATIVE_VERTEX_EPSILON).max(MINIMUM_VERTEX_EPSILON);
    let tolerance = if closure_tolerance.is_finite() {
        f64::from(closure_tolerance.max(0.0))
    } else {
        0.0
    };

    let polylines = finite_runs(centerlines, epsilon);
    let mut segments = clipped_segments(&polylines, canvas, epsilon);
    segments.extend(closure_segments(&polylines, canvas, tolerance, epsilon));
    segments.extend(canvas_segments(canvas));
    let (vertices, edges) = split_segments(&segments, epsilon);
    let cycles = walk_cycles(&vertices, &edges, epsilon);
    let faces = assemble_faces(cycles, epsilon);

    Topology { faces, epsilon }
}

type Segment = (DVec2, DVec2);

#[derive(Clone, Debug)]
struct Cycle {
    points: Vec<Vec2>,
    signed_area: f64,
}

fn finite_runs(centerlines: &[Vec<Vec2>], epsilon: f64) -> Vec<Vec<DVec2>> {
    let mut runs = Vec::new();
    for centerline in centerlines {
        let mut points = Vec::new();
        for &point in centerline {
            if point.is_finite() {
                let point = point.as_dvec2();
                if points
                    .last()
                    .is_none_or(|previous: &DVec2| previous.distance(point) > epsilon)
                {
                    points.push(point);
                }
            } else if points.len() > 1 {
                runs.push(std::mem::take(&mut points));
            } else {
                points.clear();
            }
        }
        if points.len() > 1 {
            runs.push(points);
        }
    }
    runs
}

fn closure_segments(
    polylines: &[Vec<DVec2>],
    canvas: DVec2,
    tolerance: f64,
    epsilon: f64,
) -> Vec<Segment> {
    if tolerance <= epsilon {
        return Vec::new();
    }
    let prefix_lengths: Vec<Vec<f64>> = polylines
        .iter()
        .map(|line| {
            let mut prefix = Vec::with_capacity(line.len());
            let mut sum = 0.0;
            prefix.push(0.0);
            for pair in line.windows(2) {
                sum += pair[0].distance(pair[1]);
                prefix.push(sum);
            }
            prefix
        })
        .collect();
    let endpoints: Vec<(usize, usize)> = polylines
        .iter()
        .enumerate()
        .flat_map(|(polyline, line)| [(polyline, 0), (polyline, line.len() - 1)])
        .collect();
    let eps_sq = epsilon * epsilon;
    endpoints
        .iter()
        .enumerate()
        .filter_map(|(index, &(polyline, pt))| {
            let point = polylines[polyline][pt];
            let target = nearest_snap_target(
                point,
                index,
                &endpoints,
                polylines,
                &prefix_lengths,
                canvas,
                tolerance,
                epsilon,
            )?;
            (point.distance_squared(target) > eps_sq)
                .then(|| clip_to_canvas(point, target, canvas))
                .flatten()
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn nearest_snap_target(
    point: DVec2,
    endpoint_index: usize,
    endpoints: &[(usize, usize)],
    polylines: &[Vec<DVec2>],
    prefix_lengths: &[Vec<f64>],
    canvas: DVec2,
    tolerance: f64,
    epsilon: f64,
) -> Option<DVec2> {
    let mut best: Option<(f64, usize, DVec2)> = None;
    let mut consider = |target: DVec2, order: usize| {
        let distance = point.distance(target);
        if distance <= tolerance
            && best.is_none_or(|current| {
                distance < current.0 - epsilon
                    || ((distance - current.0).abs() <= epsilon && order < current.1)
            })
        {
            best = Some((distance, order, target));
        }
    };

    let clamped = point.clamp(DVec2::ZERO, canvas);
    consider(DVec2::new(0.0, clamped.y), 0);
    consider(DVec2::new(canvas.x, clamped.y), 1);
    consider(DVec2::new(clamped.x, 0.0), 2);
    consider(DVec2::new(clamped.x, canvas.y), 3);

    for (index, &(polyline, pt)) in endpoints.iter().enumerate() {
        if index != endpoint_index {
            consider(polylines[polyline][pt], 4 + index);
        }
    }

    let (self_polyline, self_point) = endpoints[endpoint_index];
    let mut order = 4 + endpoints.len();
    for (polyline, line) in polylines.iter().enumerate() {
        let prefix = &prefix_lengths[polyline];
        let total = *prefix.last().unwrap_or(&0.0);
        for (segment, pair) in line.windows(2).enumerate() {
            let local = self_polyline == polyline && {
                let arclength = if self_point == 0 {
                    prefix[segment]
                } else {
                    total - prefix[segment + 1]
                };
                arclength <= tolerance + epsilon
            };
            if !local {
                consider(closest_point_on_segment(point, pair[0], pair[1]), order);
            }
            order += 1;
        }
    }

    best.map(|(_, _, target)| target)
}

fn closest_point_on_segment(point: DVec2, start: DVec2, end: DVec2) -> DVec2 {
    let segment = end - start;
    let length_squared = segment.length_squared();
    if length_squared == 0.0 {
        start
    } else {
        start + segment * ((point - start).dot(segment) / length_squared).clamp(0.0, 1.0)
    }
}

fn clipped_segments(polylines: &[Vec<DVec2>], canvas: DVec2, epsilon: f64) -> Vec<Segment> {
    let eps_sq = epsilon * epsilon;
    polylines
        .iter()
        .flat_map(|line| line.windows(2))
        .filter_map(|pair| clip_to_canvas(pair[0], pair[1], canvas))
        .filter(|(start, end)| start.distance_squared(*end) > eps_sq)
        .collect()
}

fn clip_to_canvas(start: DVec2, end: DVec2, canvas: DVec2) -> Option<Segment> {
    let direction = end - start;
    let (mut minimum, mut maximum) = (0.0_f64, 1.0_f64);
    for (origin, delta, limit) in [
        (start.x, direction.x, canvas.x),
        (start.y, direction.y, canvas.y),
    ] {
        if delta == 0.0 {
            if origin < 0.0 || origin > limit {
                return None;
            }
            continue;
        }
        let first = -origin / delta;
        let second = (limit - origin) / delta;
        minimum = minimum.max(first.min(second));
        maximum = maximum.min(first.max(second));
        if minimum > maximum {
            return None;
        }
    }
    Some((start + direction * minimum, start + direction * maximum))
}

fn canvas_segments(canvas: DVec2) -> [Segment; 4] {
    let (tl, tr, br, bl) = (
        DVec2::ZERO,
        DVec2::new(canvas.x, 0.0),
        canvas,
        DVec2::new(0.0, canvas.y),
    );
    [(tl, tr), (tr, br), (br, bl), (bl, tl)]
}

#[derive(Clone, Copy)]
struct SegMeta {
    start: DVec2,
    end: DVec2,
    min: DVec2,
    max: DVec2,
    dir: DVec2,
    len: f64,
}

fn split_segments(segments: &[Segment], epsilon: f64) -> (Vec<DVec2>, Vec<(usize, usize)>) {
    let meta: Vec<SegMeta> = segments
        .iter()
        .map(|&(start, end)| {
            let dir = end - start;
            SegMeta {
                start,
                end,
                min: start.min(end),
                max: start.max(end),
                dir,
                len: dir.length(),
            }
        })
        .collect();
    let eps_sq = epsilon * epsilon;
    let mut parameters = vec![vec![0.0, 1.0]; segments.len()];
    let hits: Vec<_> = (0..meta.len())
        .into_par_iter()
        .map(|left| {
            let l = meta[left];
            (left + 1..meta.len())
                .filter_map(|right| {
                    let r = meta[right];
                    if l.max.x + epsilon < r.min.x
                        || r.max.x + epsilon < l.min.x
                        || l.max.y + epsilon < r.min.y
                        || r.max.y + epsilon < l.min.y
                    {
                        return None;
                    }
                    let (found, count) = intersections(l, r, epsilon, eps_sq);
                    (count > 0).then_some((right, found, count))
                })
                .collect::<Vec<_>>()
        })
        .collect();
    for (left, hits_for_left) in hits.into_iter().enumerate() {
        for (right, found, count) in hits_for_left {
            for &(left_parameter, right_parameter) in &found[..count] {
                parameters[left].push(left_parameter);
                parameters[right].push(right_parameter);
            }
        }
    }

    let mut vertices = Vec::new();
    let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    let mut edges = BTreeSet::new();
    for (&(seg_start, seg_end), mut params) in segments.iter().zip(parameters) {
        params.sort_by(f64::total_cmp);
        params.dedup_by(|left, right| (*left - *right).abs() <= PARAMETER_EPSILON);
        for pair in params.windows(2) {
            let start = seg_start.lerp(seg_end, pair[0]);
            let end = seg_start.lerp(seg_end, pair[1]);
            if start.distance_squared(end) <= eps_sq {
                continue;
            }
            let start = intern_vertex(&mut vertices, &mut grid, start, epsilon, eps_sq);
            let end = intern_vertex(&mut vertices, &mut grid, end, epsilon, eps_sq);
            if start != end {
                edges.insert((start.min(end), start.max(end)));
            }
        }
    }

    (vertices, edges.into_iter().collect())
}

fn intersections(
    left: SegMeta,
    right: SegMeta,
    epsilon: f64,
    eps_sq: f64,
) -> ([(f64, f64); 4], usize) {
    let mut out = [(0.0, 0.0); 4];
    let mut count = 0;
    let offset = right.start - left.start;
    let denominator = left.dir.perp_dot(right.dir);
    let parallel_threshold = left.len * right.len * PARALLEL_EPSILON;

    if denominator.abs() > parallel_threshold {
        let left_parameter = offset.perp_dot(right.dir) / denominator;
        let right_parameter = offset.perp_dot(left.dir) / denominator;
        if (-PARAMETER_EPSILON..=1.0 + PARAMETER_EPSILON).contains(&left_parameter)
            && (-PARAMETER_EPSILON..=1.0 + PARAMETER_EPSILON).contains(&right_parameter)
        {
            out[0] = (
                left_parameter.clamp(0.0, 1.0),
                right_parameter.clamp(0.0, 1.0),
            );
            return (out, 1);
        }
        return (out, 0);
    }

    if offset.perp_dot(left.dir).abs() > epsilon * left.len {
        return (out, 0);
    }

    for (left_parameter, point) in [(0.0, left.start), (1.0, left.end)] {
        if let Some(right_parameter) = parameter_on_segment(point, right, eps_sq) {
            out[count] = (left_parameter, right_parameter);
            count += 1;
        }
    }
    for (right_parameter, point) in [(0.0, right.start), (1.0, right.end)] {
        if let Some(left_parameter) = parameter_on_segment(point, left, eps_sq) {
            out[count] = (left_parameter, right_parameter);
            count += 1;
        }
    }
    (out, count)
}

fn parameter_on_segment(point: DVec2, segment: SegMeta, eps_sq: f64) -> Option<f64> {
    let parameter = (point - segment.start).dot(segment.dir) / segment.dir.length_squared();
    let projection = segment.start + segment.dir * parameter;
    ((-PARAMETER_EPSILON..=1.0 + PARAMETER_EPSILON).contains(&parameter)
        && projection.distance_squared(point) <= eps_sq)
        .then(|| parameter.clamp(0.0, 1.0))
}

fn intern_vertex(
    vertices: &mut Vec<DVec2>,
    grid: &mut HashMap<(i64, i64), Vec<usize>>,
    point: DVec2,
    epsilon: f64,
    eps_sq: f64,
) -> usize {
    let cell = epsilon.max(1e-12);
    let cx = (point.x / cell).floor() as i64;
    let cy = (point.y / cell).floor() as i64;
    let mut found: Option<usize> = None;
    for dx in -1..=1 {
        for dy in -1..=1 {
            if let Some(bucket) = grid.get(&(cx + dx, cy + dy)) {
                for &index in bucket {
                    if vertices[index].distance_squared(point) <= eps_sq
                        && found.is_none_or(|best| index < best)
                    {
                        found = Some(index);
                    }
                }
            }
        }
    }
    if let Some(index) = found {
        return index;
    }
    let index = vertices.len();
    vertices.push(point);
    grid.entry((cx, cy)).or_default().push(index);
    index
}

fn walk_cycles(vertices: &[DVec2], edges: &[(usize, usize)], epsilon: f64) -> Vec<Cycle> {
    let mut to = Vec::with_capacity(edges.len() * 2);
    let mut outgoing = vec![Vec::new(); vertices.len()];
    for &(left, right) in edges {
        let forward = to.len();
        to.push(right);
        to.push(left);
        outgoing[left].push(forward);
        outgoing[right].push(forward + 1);
    }

    for (vertex, edges) in outgoing.iter_mut().enumerate() {
        let origin = vertices[vertex];
        edges.sort_by(|&left, &right| {
            let ld = vertices[to[left]] - origin;
            let rd = vertices[to[right]] - origin;
            ld.y.atan2(ld.x)
                .total_cmp(&rd.y.atan2(rd.x))
                .then_with(|| to[left].cmp(&to[right]))
        });
    }

    let mut next = vec![0; to.len()];
    for (index, &target) in to.iter().enumerate() {
        let edges = &outgoing[target];
        let twin = edges
            .iter()
            .position(|&candidate| candidate == (index ^ 1))
            .unwrap();
        next[index] = edges[(twin + edges.len() - 1) % edges.len()];
    }

    let eps_sq = epsilon * epsilon;
    let mut visited = vec![false; to.len()];
    let mut cycles = Vec::new();
    for start in 0..to.len() {
        if visited[start] {
            continue;
        }
        let mut current = start;
        let mut points = Vec::new();
        while !visited[current] {
            visited[current] = true;
            points.push(vertices[to[current ^ 1]].as_vec2());
            current = next[current];
            if current == start {
                break;
            }
        }
        let signed_area = polygon_signed_area(&points);
        if current == start && signed_area.abs() > eps_sq {
            canonicalize_loop(&mut points);
            cycles.push(Cycle {
                points,
                signed_area,
            });
        }
    }
    cycles
}

fn assemble_faces(cycles: Vec<Cycle>, epsilon: f64) -> Vec<Face> {
    let (mut outers, mut holes) = (Vec::new(), Vec::new());
    for cycle in cycles {
        if cycle.signed_area > 0.0 {
            outers.push(cycle);
        } else if cycle.signed_area < 0.0 {
            holes.push(cycle);
        }
    }
    outers.sort_by(|left, right| compare_loops(&left.points, &right.points));
    let outer_bounds: Vec<Rect> = outers.iter().map(|o| polygon_bounds(&o.points)).collect();

    let eps_sq = epsilon * epsilon;
    let mut face_holes = vec![Vec::<Cycle>::new(); outers.len()];
    for hole in holes {
        let sample = hole.points[0];
        let point = sample.as_dvec2();
        let parent = outers
            .iter()
            .enumerate()
            .filter(|(index, outer)| {
                outer_bounds[*index].contains(sample)
                    && outer.signed_area > -hole.signed_area + eps_sq
                    && point_in_polygon(point, &outer.points, epsilon)
            })
            .min_by(|(_, left), (_, right)| left.signed_area.total_cmp(&right.signed_area))
            .map(|(index, _)| index);
        if let Some(parent) = parent {
            face_holes[parent].push(hole);
        }
    }

    outers
        .into_iter()
        .zip(outer_bounds)
        .zip(face_holes)
        .map(|((outer, bounds), mut holes)| {
            holes.sort_by(|left, right| compare_loops(&left.points, &right.points));
            let area = (outer.signed_area + holes.iter().map(|h| h.signed_area).sum::<f64>())
                .max(0.0) as f32;
            let mut loops = Vec::with_capacity(holes.len() + 1);
            loops.push(outer.points);
            loops.extend(holes.into_iter().map(|hole| hole.points));
            Face {
                loops,
                bounds,
                area,
            }
        })
        .collect()
}

fn polygon_signed_area(points: &[Vec2]) -> f64 {
    points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .take(points.len())
        .map(|(left, right)| {
            f64::from(left.x) * f64::from(right.y) - f64::from(left.y) * f64::from(right.x)
        })
        .sum::<f64>()
        * 0.5
}

fn cmp_vec2(left: &Vec2, right: &Vec2) -> Ordering {
    left.x
        .total_cmp(&right.x)
        .then_with(|| left.y.total_cmp(&right.y))
}

fn canonicalize_loop(points: &mut [Vec2]) {
    if let Some((index, _)) = points
        .iter()
        .enumerate()
        .min_by(|(_, l), (_, r)| cmp_vec2(l, r))
    {
        points.rotate_left(index);
    }
}

fn compare_loops(left: &[Vec2], right: &[Vec2]) -> Ordering {
    left.iter()
        .zip(right)
        .find_map(|(l, r)| {
            let ord = cmp_vec2(l, r);
            (ord != Ordering::Equal).then_some(ord)
        })
        .unwrap_or_else(|| left.len().cmp(&right.len()))
}

fn polygon_bounds(points: &[Vec2]) -> Rect {
    let (mut min, mut max) = (Vec2::splat(f32::INFINITY), Vec2::splat(f32::NEG_INFINITY));
    for &point in points {
        min = min.min(point);
        max = max.max(point);
    }
    Rect::from_min_max(min, max)
}

fn point_in_polygon(point: DVec2, polygon: &[Vec2], epsilon: f64) -> bool {
    let eps_sq = epsilon * epsilon;
    let mut inside = false;
    for (&start, &end) in polygon
        .iter()
        .zip(polygon.iter().cycle().skip(1))
        .take(polygon.len())
    {
        let (start, end) = (start.as_dvec2(), end.as_dvec2());
        let edge = end - start;
        if closest_point_on_segment(point, start, end).distance_squared(point) <= eps_sq {
            return true;
        }
        if (start.y > point.y) != (end.y > point.y)
            && point.x < start.x + edge.x * (point.y - start.y) / edge.y
        {
            inside = !inside;
        }
    }
    inside
}
