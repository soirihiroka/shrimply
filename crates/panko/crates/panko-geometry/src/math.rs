use flo_curves::bezier::path::{
    BezierPath, GraphPath, GraphPathEdgeKind, SimpleBezierPath, path_to_curves,
};
use flo_curves::bezier::{BezierCurve, Curve, Tangent};
use flo_curves::{Coord2, Coordinate};
use kurbo::{BezPath, Point, Shape};
use panko::DVec2;
use std::collections::HashMap;

pub type CubicContour = (DVec2, Vec<[DVec2; 3]>);
pub type CubicPath = Vec<CubicContour>;

#[derive(Clone, Copy)]
pub enum PathBoolean {
    Union,
    Difference,
    Intersection,
    Xor,
}

const COLLISION_TOLERANCES: [f64; 3] = [1e-2, 1e-3, 1e-1];
// Keep the collision library's absolute tolerances independent of scene coordinates.
const NORMALIZED_SPAN: f64 = 4_096.;
// Probe the winding much closer to a curve than the collision search tolerance
// so the samples do not cross nearby parallel boundaries.
const WINDING_OFFSET: f64 = 1e-3;

/// Combine filled Bézier operands using their nonzero winding. `left_operands`
/// divides the operands into subject and clip sets.
pub fn path_boolean(
    paths: Vec<CubicPath>,
    left_operands: usize,
    operation: PathBoolean,
) -> Result<CubicPath, String> {
    if left_operands > paths.len() {
        return Err("invalid path Boolean operand partition".into());
    }
    let mut lower = DVec2::splat(f64::INFINITY);
    let mut upper = DVec2::splat(f64::NEG_INFINITY);
    for (start, curves) in paths.iter().flatten() {
        for &point in std::iter::once(start).chain(curves.iter().flatten()) {
            if !point.is_finite() {
                return Err("path Boolean coordinates must be finite".into());
            }
            lower = lower.min(point);
            upper = upper.max(point);
        }
    }
    let span = (upper - lower).max_element();
    if span <= 0. {
        return Ok(Vec::new());
    }
    if !span.is_finite() {
        return Err("path Boolean bounds exceed the coordinate range".into());
    }
    let map = |point: DVec2| {
        let DVec2 { x, y } = ((point - lower) / span) * NORMALIZED_SPAN;
        Coord2(x, y)
    };
    let paths: Vec<Vec<SimpleBezierPath>> = paths
        .into_iter()
        .map(|contours| {
            contours
                .into_iter()
                .filter(|(_, curves)| !curves.is_empty())
                .map(|(start, curves)| {
                    (
                        map(start),
                        curves
                            .into_iter()
                            .map(|[first, second, end]| (map(first), map(second), map(end)))
                            .collect(),
                    )
                })
                .collect()
        })
        .collect();
    let unmap =
        |Coord2(x, y)| (DVec2::new(x, y) / NORMALIZED_SPAN).mul_add(DVec2::splat(span), lower);
    let operands: Vec<_> = paths
        .iter()
        .map(|contours| {
            let path = bezier_path(contours);
            let bounds = path.bounding_box();
            (path, bounds)
        })
        .collect();
    let (left, right) = operands.split_at(left_operands);
    let inside = |side: &[(BezPath, kurbo::Rect)], point| {
        side.iter()
            .any(|(path, bounds)| bounds.contains(point) && path.winding(point) != 0)
    };
    let solve = |tolerance| {
        let graph = paths
            .iter()
            .flatten()
            .fold(GraphPath::new(), |graph, path| {
                let mut contour = GraphPath::from_path(path, ());
                contour.self_collide(tolerance);
                graph.collide(contour, tolerance)
            });
        // The graph library tracks each vertex's visited edges in a u64 bit set.
        if (0..graph.num_points())
            .any(|index| graph.edge_refs_for_point(index).count() > u64::BITS as usize)
        {
            return Err("path Boolean has too many edges meeting at one point".into());
        }
        let select = |graph, visible: fn(bool, bool) -> bool| {
            extract_contours(
                graph,
                |point| visible(inside(left, point), inside(right, point)),
                unmap,
            )
        };
        match operation {
            PathBoolean::Union => select(graph, |left, right| left || right),
            PathBoolean::Difference => select(graph, |left, right| left && !right),
            PathBoolean::Intersection => select(graph, |left, right| left && right),
            PathBoolean::Xor => {
                // The two sides meet at crossings. Extract them separately so graph
                // loop selection cannot reconnect the boundary across a crossing.
                let mut left = select(graph.clone(), |left, right| left && !right)?;
                left.extend(select(graph, |left, right| !left && right)?);
                Ok(left)
            }
        }
    };
    // Near tangencies or coincident endpoints can leave the split graph open.
    let [preferred, finer, coarser] = COLLISION_TOLERANCES;
    solve(preferred)
        .or_else(|_| solve(finer))
        .or_else(|_| solve(coarser))
}

fn extract_contours(
    mut graph: GraphPath<Coord2, ()>,
    visible: impl Fn(Point) -> bool,
    unmap: impl Fn(Coord2) -> DVec2,
) -> Result<CubicPath, String> {
    let mut boundaries = HashMap::<(usize, usize), Vec<DVec2>>::new();
    let exterior: Vec<_> = graph
        .all_edge_refs()
        .filter(|&reference| {
            let edge = graph.get_edge(reference);
            let tangent = Tangent::from(&edge);
            let Some((at, normal)) = [0.5, 0.25, 0.75].into_iter().find_map(|at| {
                let Coord2(dx, dy) = tangent.tangent(at);
                DVec2::new(-dy, dx)
                    .try_normalize()
                    .map(|normal| (at, normal))
            }) else {
                return false;
            };
            let Coord2(x, y) = edge.point_at_pos(at);
            let point = DVec2::new(x, y);
            let offset = normal * WINDING_OFFSET;
            let covered = |point: DVec2| visible(Point::new(point.x, point.y));
            if covered(point + offset) == covered(point - offset) {
                return false;
            }
            // Coincident edges from separate operands have the same endpoints
            // and midpoint. Keep a single copy of each fill boundary.
            let Coord2(x, y) = edge.point_at_pos(0.5);
            let midpoint = DVec2::new(x, y);
            let start = edge.start_point_index();
            let end = edge.end_point_index();
            let candidates = boundaries
                .entry((start.min(end), start.max(end)))
                .or_default();
            if candidates
                .iter()
                .any(|other| (*other - midpoint).length() < WINDING_OFFSET)
            {
                return false;
            }
            candidates.push(midpoint);
            true
        })
        .collect();
    let mut degrees = vec![0_usize; graph.num_points()];
    for edge in exterior {
        let boundary = graph.get_edge(edge);
        degrees[boundary.start_point_index()] += 1;
        degrees[boundary.end_point_index()] += 1;
        graph.set_edge_kind(edge, GraphPathEdgeKind::Exterior);
    }
    if degrees.into_iter().any(|degree| !degree.is_multiple_of(2)) {
        return Err("path Boolean left an open fill boundary".into());
    }
    let contours = graph.exterior_paths::<SimpleBezierPath>();
    let shape: Vec<_> = contours
        .iter()
        .map(|path| bezier_path(std::slice::from_ref(path)))
        .collect();
    contours
        .iter()
        .enumerate()
        .map(|(index, path)| {
            // The graph stores unoriented loops. Give holes and their containing loops
            // opposite orientations for the nonzero fill rule.
            let curves = || path_to_curves::<_, Curve<_>>(path);
            let Coord2(x, y) = curves()
                .next()
                .ok_or_else(|| "path Boolean produced an empty contour".to_string())?
                .point_at_pos(0.5);
            let sample = Point::new(x, y);
            let contained = shape
                .iter()
                .enumerate()
                .filter(|(other, path)| *other != index && path.winding(sample) != 0)
                .count();
            let clockwise = shape[index].area() < 0.;
            let output = if clockwise == contained.is_multiple_of(2) {
                path.clone()
            } else {
                path.reversed::<SimpleBezierPath>()
            };
            Ok((
                unmap(output.0),
                output
                    .1
                    .into_iter()
                    .map(|(first, second, end)| [unmap(first), unmap(second), unmap(end)])
                    .collect(),
            ))
        })
        .collect()
}

fn bezier_path(contours: &[SimpleBezierPath]) -> BezPath {
    let mut path = BezPath::new();
    let point = |Coord2(x, y)| Point::new(x, y);
    for (start, curves) in contours {
        path.move_to(point(*start));
        let mut previous = *start;
        for &(first, second, end) in curves {
            let first_quadratic = first * 1.5 - previous * 0.5;
            let second_quadratic = second * 1.5 - end * 0.5;
            let rounding = f64::EPSILON * NORMALIZED_SPAN * 8.;
            if first_quadratic.distance_to(&second_quadratic) <= rounding {
                // Degree-elevated quadratics have a vanishing cubic coefficient.
                // Use their quadratic roots directly for stable winding tests.
                path.quad_to(
                    point((first_quadratic + second_quadratic) * 0.5),
                    point(end),
                );
            } else {
                path.curve_to(point(first), point(second), point(end));
            }
            previous = end;
        }
        path.close_path();
    }
    path
}
