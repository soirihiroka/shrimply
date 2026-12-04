use flo_curves::Coord2;
use flo_curves::bezier::path::{
    BezierPath, GraphPath, PathLabel, PathWithIsClockwise, SimpleBezierPath, path_contains_point,
    path_to_curves,
};
use flo_curves::bezier::{BezierCurve, Curve, Tangent};
use panko::DVec2;

pub type CubicContour = (DVec2, Vec<[DVec2; 3]>);
pub type CubicPath = Vec<CubicContour>;

#[derive(Clone, Copy)]
pub enum PathBoolean {
    Union,
    Difference,
    Intersection,
    Xor,
}

const COLLISION_TOLERANCE: f64 = 1e-3;
// Keep the collision library's absolute tolerances independent of scene coordinates.
const NORMALIZED_SPAN: f64 = 4_096.;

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
    let paths: Vec<(SimpleBezierPath, PathLabel)> = paths
        .into_iter()
        .enumerate()
        .flat_map(|(index, contours)| {
            contours
                .into_iter()
                .filter(|(_, curves)| !curves.is_empty())
                .map(move |(start, curves)| {
                    let contour: SimpleBezierPath = (
                        map(start),
                        curves
                            .into_iter()
                            .map(|[first, second, end]| (map(first), map(second), map(end)))
                            .collect(),
                    );
                    // The graph turns all inputs clockwise. Separate the original
                    // directions so counterclockwise contours subtract their winding.
                    let label = index * 2 + usize::from(!contour.is_clockwise());
                    (contour, PathLabel(label as u32))
                })
        })
        .collect();
    let mut graph = paths.iter().fold(GraphPath::new(), |graph, (path, label)| {
        let mut contour = GraphPath::from_path(path, *label);
        contour.self_collide(COLLISION_TOLERANCE);
        graph.collide(contour, COLLISION_TOLERANCE)
    });
    graph.round(COLLISION_TOLERANCE);
    // The library tracks each vertex's visited edges in a u64 bit set.
    if (0..graph.num_points())
        .any(|index| graph.edge_refs_for_point(index).count() > u64::BITS as usize)
    {
        return Err("path Boolean has too many edges meeting at one point".into());
    }
    let unmap =
        |Coord2(x, y)| (DVec2::new(x, y) / NORMALIZED_SPAN).mul_add(DVec2::splat(span), lower);
    let select = |graph, visible| extract_contours(graph, left_operands, visible, unmap);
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
}

fn extract_contours(
    mut graph: GraphPath<Coord2, PathLabel>,
    left_operands: usize,
    visible: fn(bool, bool) -> bool,
    unmap: impl Fn(Coord2) -> DVec2,
) -> Result<CubicPath, String> {
    graph.set_edge_kinds_by_ray_casting(|crossings| {
        let (left, right) = crossings.split_at((left_operands * 2).min(crossings.len()));
        let inside = |side: &[i32]| {
            side.chunks(2)
                .any(|pair| pair[0] != pair.get(1).copied().unwrap_or_default())
        };
        visible(inside(left), inside(right))
    });
    // Near tangency, a short unrelated open edge can remain. Extract the closed
    // fill boundaries even when the graph cannot connect every open edge.
    graph.heal_exterior_gaps();
    let contours = graph.exterior_paths::<SimpleBezierPath>();
    contours
        .iter()
        .enumerate()
        .map(|(index, path)| {
            // The graph stores unoriented loops. Give holes and their containing loops
            // opposite orientations for the nonzero fill rule.
            let curves = || path_to_curves::<_, Curve<_>>(path);
            let sample = curves()
                .next()
                .ok_or_else(|| "path Boolean produced an empty contour".to_string())?
                .point_at_pos(0.5);
            let contained = contours
                .iter()
                .enumerate()
                .filter(|(other, path)| *other != index && path_contains_point(*path, &sample))
                .count();
            let clockwise = curves().map(signed_area).sum::<f64>() < 0.;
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

fn signed_area(curve: Curve<Coord2>) -> f64 {
    // Three-point Gaussian quadrature integrates the cubic curve's area exactly.
    let tangent = Tangent::from(&curve);
    let offset = (3_f64 / 5.).sqrt() * 0.5;
    [(0.5 - offset, 5.), (0.5, 8.), (0.5 + offset, 5.)]
        .into_iter()
        .map(|(t, weight)| {
            let Coord2(x, y) = curve.point_at_pos(t);
            let Coord2(dx, dy) = tangent.tangent(t);
            weight * DVec2::new(x, y).perp_dot(DVec2::new(dx, dy))
        })
        .sum()
}
