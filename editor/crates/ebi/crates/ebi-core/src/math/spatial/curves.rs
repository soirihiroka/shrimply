//! Curves evaluate to ordinary world-space point lists so they can also drive strands and solvers.
use super::*;

type Polyline = (Vec<DVec3>, Vec<f64>, Vec<DVec3>);

pub(super) fn position(a: Args<'_>, key: &str, default: DVec3) -> Result<DVec3, String> {
    a.opt(key).map_or(Ok(default), |v| {
        read_vector(v, Unit::Length).map(DVec3::from_array)
    })
}

// Primitive sockets clamp signed counts before sizing their output geometry.
pub(super) fn count(
    a: Args<'_>,
    key: &str,
    default: usize,
    minimum: usize,
) -> Result<usize, String> {
    Ok(a.opt(key)
        .map(elements::signed)
        .transpose()?
        .map_or(default, |n| (n.max(0) as usize).max(minimum)))
}

pub(super) fn control_counts(curves: &crate::Values) -> Result<Vec<usize>, String> {
    curves
        .iter()
        .map(|row| row.list().map(|v| v.len()))
        .collect()
}

// Retain the exact Ebi values for every control untouched by deformation.
pub(super) fn changed_controls(
    row: &Value,
    before: &[DVec3],
    after: &[DVec3],
) -> Result<Value, String> {
    let Value::List(mut result) = row.clone() else {
        return Err("expected curve controls".into());
    };
    for (i, p) in after.iter().enumerate() {
        if *p != before[i] {
            result.values[i] = numbers(p.to_array(), Unit::Length)?;
        }
    }
    Ok(Value::List(result))
}

pub(super) fn controls(row: &Value) -> Result<Vec<DVec3>, String> {
    let points = row.list()?;
    if points.len() > MAX_POINTS {
        return Err("curve exceeds point limit".into());
    }
    points
        .iter()
        .map(|v| read_vector(v, Unit::Length).map(DVec3::from_array))
        .collect()
}

fn points(a: Args<'_>) -> Result<Vec<DVec3>, String> {
    let points = controls(a.req("points")?)?;
    if points.len() < 2 {
        return Err("a curve requires at least two points".into());
    }
    Ok(points)
}

pub(super) fn polyline(a: Args<'_>) -> Result<Polyline, String> {
    let points = points(a)?;
    let lengths = arc_lengths(&points);
    let directions = points
        .windows(2)
        .map(|p| {
            (p[1] - p[0])
                .try_normalize()
                .ok_or("consecutive curve points must be distinct")
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok((points, lengths, directions))
}

pub(super) fn arc_lengths(points: &[DVec3]) -> Vec<f64> {
    let mut lengths = Vec::with_capacity(points.len());
    lengths.push(0.);
    for pair in points.windows(2) {
        lengths.push(lengths.last().unwrap() + pair[1].distance(pair[0]));
    }
    lengths
}

/// One distance per control. A closing edge contributes only to total length.
pub(super) fn measure(points: &[DVec3], cyclic: bool) -> (Vec<f64>, f64) {
    let Some((first, last)) = points.first().zip(points.last()) else {
        return (Vec::new(), 0.);
    };
    let arc = arc_lengths(points);
    let mut length = arc[points.len() - 1];
    if cyclic {
        length += last.distance(*first);
    }
    (arc, length)
}

fn tangent(dirs: &[DVec3], i: usize, cyclic: bool) -> DVec3 {
    let j = dirs.len() - 1;
    let a = if cyclic && i == 0 {
        j
    } else {
        i.saturating_sub(1)
    };
    let b = if cyclic && i > j { 0 } else { i.min(j) };
    (dirs[a] + dirs[b]).normalize_or_zero()
}

pub(super) fn frames(
    a: Args<'_>,
    dirs: &[DVec3],
    lengths: &[f64],
    cyclic: bool,
) -> Result<Vec<(DVec3, DVec3)>, String> {
    let custom = a
        .get("curve_normals")
        .map(|v| read_points::<3>(v, Unit::Number))
        .transpose()?;
    if let Some(normals) = &custom
        && (normals.len() != lengths.len()
            || a.get("initial").is_some()
            || cyclic && normals.first() != normals.last())
    {
        return Err("provide either a starting normal or one normal per point, repeating the first on closed curves".into());
    }
    let initial = a
        .get("initial")
        .map(|v| read_vector(v, Unit::Number).map(DVec3::from_array))
        .transpose()?;
    transport_frames(dirs, lengths, cyclic, initial, custom.as_deref())
}

pub(super) fn transport_frames(
    dirs: &[DVec3],
    lengths: &[f64],
    cyclic: bool,
    initial: Option<DVec3>,
    custom: Option<&[[f64; 3]]>,
) -> Result<Vec<(DVec3, DVec3)>, String> {
    let tangents = (0..lengths.len()).map(|i| tangent(dirs, i, cyclic));
    transport(
        tangents,
        dirs[0],
        initial,
        custom,
        cyclic.then_some(lengths),
        true,
    )
}

pub(super) fn horizontal(t: DVec3) -> DVec3 {
    // At near-vertical roots the horizontal projection is too small to
    // determine roll. GN switches to +X at this single-precision threshold.
    if ((t.x.abs() + t.y.abs()) as f32) < 1e-4 {
        DVec3::X
    } else {
        t.cross(DVec3::Z).normalize()
    }
}

/// Tangents at the controls of a polyline, without a repeated cyclic seam.
pub(super) fn point_tangents(points: &[DVec3], cyclic: bool) -> Vec<DVec3> {
    if points.len() < 2 {
        return vec![DVec3::Z; points.len()];
    }
    let mut dirs = Vec::with_capacity(points.len());
    dirs.extend(points.windows(2).map(|p| (p[1] - p[0]).normalize_or_zero()));
    if cyclic {
        dirs.push((points[0] - points[points.len() - 1]).normalize_or_zero());
    }
    let mut previous = dirs
        .iter()
        .copied()
        .find(|v| *v != DVec3::ZERO)
        .unwrap_or(DVec3::Z);
    let mut tangents = Vec::with_capacity(points.len() + usize::from(cyclic));
    // At a run of coincident controls the interior inherits the last
    // finite open direction. Resolve the cyclic seam separately so it
    // cannot replace the outgoing direction of coincident roots.
    let bisect = |incoming: DVec3, outgoing: DVec3, fallback| {
        let mean = (incoming + outgoing) * 0.5;
        // Near a reversal, normalizing the vanishing bisector amplifies
        // roundoff. GN follows the outgoing edge below this threshold.
        let length = mean.length();
        if (length as f32) >= 1e-7 {
            mean / length
        } else if outgoing != DVec3::ZERO {
            outgoing
        } else {
            fallback
        }
    };
    tangents.push(previous);
    for i in 1..points.len() {
        previous = bisect(
            dirs[i - 1],
            dirs.get(i).copied().unwrap_or_default(),
            previous,
        );
        tangents.push(previous);
    }
    if cyclic {
        tangents[0] = bisect(dirs[dirs.len() - 1], dirs[0], previous);
    }
    tangents
}

/// Blender's evaluated curve frames spread the closure twist by point
/// index. Existing Ebi sweep profiles use distance along the curve.
pub(super) fn point_frames(points: &[DVec3], cyclic: bool) -> Result<Vec<(DVec3, DVec3)>, String> {
    if points.is_empty() {
        return Ok(Vec::new());
    }
    let mut tangents = point_tangents(points, cyclic);
    if cyclic {
        tangents.push(tangents[0]);
    }
    let first = tangents[0];
    transport(
        tangents.into_iter(),
        first,
        Some(horizontal(first)),
        None,
        cyclic.then_some(&[]),
        false,
    )
}

fn transport(
    tangents: impl ExactSizeIterator<Item = DVec3>,
    mut prev: DVec3,
    initial: Option<DVec3>,
    custom: Option<&[[f64; 3]]>,
    closure: Option<&[f64]>,
    project: bool,
) -> Result<Vec<(DVec3, DVec3)>, String> {
    let mut u = initial.unwrap_or_else(|| prev.any_orthonormal_vector());
    let mut frames = Vec::with_capacity(tangents.len());
    for (i, t) in tangents.enumerate() {
        if t == DVec3::ZERO {
            return Err("curve reverses at a vertex".into());
        }
        if let Some(normals) = custom {
            u = DVec3::from_array(normals[i])
        } else if i > 0 || initial.is_none() {
            // Near a reversal 1 + dot loses precision before the rotation
            // axis does. Keep that axis until the reversal is exact.
            let dot = prev.dot(t);
            if dot < -1. + f64::EPSILON.sqrt() {
                let axis = prev.cross(t);
                let sine = axis.length();
                if sine > 4. * f64::EPSILON {
                    u = DQuat::from_axis_angle(axis / sine, sine.atan2(dot)) * u;
                }
            } else {
                u = DQuat::from_rotation_arc(prev, t) * u;
            }
        }
        // Sweeps need an orthogonal basis. Evaluated fields transport the
        // initial normal as supplied, including the near-vertical fallback.
        if project {
            u -= t * u.dot(t);
        }
        u = u
            .try_normalize()
            .ok_or("normal cannot be parallel to curve")?;
        frames.push((t, u));
        prev = t;
    }
    if let Some(lengths) = closure
        && custom.is_none()
    {
        let (t, start) = frames[0];
        let last = frames.len() - 1;
        let twist = t.dot(u.cross(start)).atan2(u.dot(start));
        for (i, (t, v)) in frames.iter_mut().enumerate() {
            let fraction = if lengths.is_empty() {
                i as f64 / last as f64
            } else {
                lengths[i] / lengths[last]
            };
            *v = DQuat::from_axis_angle(*t, twist * fraction) * *v;
        }
        frames[last] = frames[0];
    }
    Ok(frames)
}

pub(super) fn segment(lengths: &[f64], distance: f64) -> usize {
    lengths
        .partition_point(|&s| s <= distance)
        .saturating_sub(1)
        .min(lengths.len() - 2)
}

pub(super) fn sample_at(p: &[DVec3], lengths: &[f64], dirs: &[DVec3], distance: f64) -> [f64; 3] {
    let j = segment(lengths, distance);
    if lengths[j + 1] == distance {
        return p[j + 1].to_array();
    }
    (p[j] + dirs[j] * (distance - lengths[j])).to_array()
}

fn spline(
    a: Args<'_>,
    bezier: bool,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let points = points(a)?;
    let n = points.len();
    let order = if bezier {
        n
    } else {
        a.usize_in("order", 2, n, 0)?
    };
    let count = a.usize_in("count", 2, MAX_POINTS, 0)?;
    let custom = a.opt_list("knots")?;
    let mode = a.str_or(
        "knot_mode",
        if custom.is_some() {
            "custom"
        } else {
            "endpoint"
        },
    )?;
    let basis = nurbs::Basis::new(n, order, a.bool_or("cyclic", false)?, mode, custom)?
        .ok_or("invalid control count for NURBS order and knot mode")?;
    let mut cost = point_cost(count);
    basis.charge(&mut cost, count);
    reserve(cost)?;
    let input = a.opt_list("weights")?;
    if input.is_some_and(|w| w.len() != n) {
        return Err("expected one weight per control point".into());
    }
    let weights = (0..n)
        .map(|i| nurbs::weight(input.map(|values| &values[i])))
        .collect::<Result<Vec<_>, _>>()?;
    let mut result = Vec::with_capacity(count);
    basis.evaluate(count, None, &weights, |start, coefficients| {
        let p = coefficients
            .iter()
            .enumerate()
            .map(|(j, &w)| points[(start + j) % n] * w)
            .sum::<DVec3>();
        result.push(p.to_array());
    });
    vector_list(&result, Unit::Length)
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let mut data = Vec::new();
    if matches!(op, Op::Bezier | Op::Nurbs) {
        return spline(a, op == Op::Bezier, reserve);
    }
    let (p, lengths, dirs) = polyline(a)?;
    let n = p.len();
    let total = lengths[n - 1];
    let sample = |t: f64| sample_at(&p, &lengths, &dirs, total * t);
    let divisions = match op {
        Op::Resample => a.usize_in("count", 2, MAX_POINTS, 0)?,
        Op::DivideCurve => a.usize_in("cuts", 1, MAX_POINTS - 1, 1)? + 1,
        _ => 1,
    };
    let count = match op {
        Op::Resample => divisions,
        Op::DivideCurve => divisions * (n - 1) + 1,
        Op::SampleCurve => a.list("factors")?.len(),
        _ => n,
    };
    if count > MAX_POINTS {
        return Err("curve exceeds point limit".into());
    }
    reserve(point_cost(count + 3 * n))?;
    match op {
        Op::CurveNormals => {
            let normals = frames(a, &dirs, &lengths, p[0] == p[n - 1])?
                .into_iter()
                .map(|(_, u)| u.to_array())
                .collect::<Vec<_>>();
            return vector_list(&normals, Unit::Number);
        }
        Op::CurveInfo => {
            let tangents = (0..n)
                .map(|i| tangent(&dirs, i, p[0] == p[n - 1]).to_array())
                .collect::<Vec<_>>();
            return Ok(Value::record([
                (
                    "length",
                    Value::length(super::super::from_visual_f64(total)?),
                ),
                (
                    "factors",
                    numbers(lengths.iter().map(|d| d / total), Unit::Number)?,
                ),
                ("distances", numbers(lengths, Unit::Length)?),
                ("tangents", vector_list(&tangents, Unit::Number)?),
                ("root", numbers(p[0].to_array(), Unit::Length)?),
                ("tip", numbers(p[n - 1].to_array(), Unit::Length)?),
                ("cyclic", Value::Bool(p[0] == p[n - 1])),
            ]));
        }
        Op::Reverse => data.extend(p.iter().rev().map(|v| v.to_array())),
        Op::Trim => {
            let start = a.f64_in("start", 0., 1., 0.)?;
            let end = a.f64_in("end", 0., 1., 1.)?;
            if start >= end {
                return Err("trim interval must increase".into());
            }
            data.push(sample(start));
            for (i, &s) in lengths.iter().enumerate() {
                if s > start * total && s < end * total {
                    data.push(p[i].to_array());
                }
            }
            data.push(sample(end));
        }
        Op::Resample => data.extend((0..count).map(|i| sample(i as f64 / (count - 1) as f64))),
        Op::SampleCurve => {
            for factor in a.list("factors")? {
                let t = super::super::to_f64(factor.number()?.value)?;
                if !(0. ..=1.).contains(&t) {
                    return Err("sample factors must lie in [0,1]".into());
                }
                data.push(sample(t));
            }
        }
        Op::DivideCurve => {
            for pair in p.windows(2) {
                data.extend((0..divisions).map(|j| {
                    pair[0]
                        .lerp(pair[1], j as f64 / divisions as f64)
                        .to_array()
                }));
            }
            data.push(p[n - 1].to_array());
        }
        _ => unreachable!(),
    }
    vector_list(&data, Unit::Length)
}
