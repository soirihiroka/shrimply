use flo_curves::Coord2;
use flo_curves::bezier::path::{
    BezierPath, GraphPath, PathLabel, PathWithIsClockwise, SimpleBezierPath, path_contains_point,
    path_to_curves,
};
use flo_curves::bezier::{BezierCurve, Curve, Tangent};
use shrimply_manim_ir::{BooleanPath, PathBoolean, PathBooleanRequest};

const COLLISION_TOLERANCE: f64 = 1e-7;
// Keep the collision library's absolute tolerances independent of scene coordinates.
const NORMALIZED_SPAN: f64 = 64.;

pub(super) fn path_boolean(request: PathBooleanRequest) -> Result<BooleanPath, String> {
    let paths = request.paths;
    if request.left_operands > paths.len() {
        return Err("invalid Manim path Boolean operand partition".into());
    }
    let mut lower = [f64::INFINITY; 2];
    let mut upper = [f64::NEG_INFINITY; 2];
    for (start, curves) in paths.iter().flatten() {
        for point in std::iter::once(start).chain(curves.iter().flatten()) {
            for (axis, coordinate) in point.iter().copied().enumerate() {
                if !coordinate.is_finite() {
                    return Err("Manim path Boolean coordinates must be finite".into());
                }
                lower[axis] = lower[axis].min(coordinate);
                upper[axis] = upper[axis].max(coordinate);
            }
        }
    }
    let span = (upper[0] - lower[0]).max(upper[1] - lower[1]);
    if span <= 0. {
        return Ok(Vec::new());
    }
    if !span.is_finite() {
        return Err("Manim path Boolean bounds exceed the coordinate range".into());
    }
    let map = |[x, y]: [f64; 2]| {
        Coord2(
            ((x - lower[0]) / span) * NORMALIZED_SPAN,
            ((y - lower[1]) / span) * NORMALIZED_SPAN,
        )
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
    let mut graph = GraphPath::from_merged_paths(paths.iter().map(|(path, label)| (path, *label)));
    graph.self_collide(COLLISION_TOLERANCE);
    graph.round(COLLISION_TOLERANCE);
    graph.set_edge_kinds_by_ray_casting(|crossings| {
        let (left, right) = crossings.split_at((request.left_operands * 2).min(crossings.len()));
        let inside = |side: &[i32]| {
            side.chunks(2)
                .any(|pair| pair[0] != pair.get(1).copied().unwrap_or_default())
        };
        let (left, right) = (inside(left), inside(right));
        match request.operation {
            PathBoolean::Union => left || right,
            PathBoolean::Difference => left && !right,
            PathBoolean::Intersection => left && right,
            PathBoolean::Xor => left ^ right,
        }
    });
    if !graph.heal_exterior_gaps() {
        return Err("Manim path Boolean could not resolve intersecting contours".into());
    }
    // The library tracks each vertex's visited edges in a u64 bit set.
    if (0..graph.num_points())
        .any(|index| graph.edge_refs_for_point(index).count() > u64::BITS as usize)
    {
        return Err("Manim path Boolean has too many edges meeting at one point".into());
    }
    let unmap = |Coord2(x, y)| {
        [
            (x / NORMALIZED_SPAN).mul_add(span, lower[0]),
            (y / NORMALIZED_SPAN).mul_add(span, lower[1]),
        ]
    };
    let contours = graph.exterior_paths::<SimpleBezierPath>();
    contours
        .iter()
        .enumerate()
        .map(|(index, path)| {
            // The graph stores unoriented loops. Give holes and their containing loops
            // opposite orientations for Manim's nonzero fill rule.
            let curves = || path_to_curves::<_, Curve<_>>(path);
            let sample = curves()
                .next()
                .ok_or_else(|| "Manim path Boolean produced an empty contour".to_string())?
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
            weight * (x * dy - y * dx)
        })
        .sum()
}
