//! Curves evaluate to ordinary world-space point lists so they can also drive strands and solvers.
use super::*;

type Polyline = (Vec<DVec3>, Vec<f64>, Vec<DVec3>);

fn points(a: Args<'_>) -> Result<Vec<DVec3>, String> {
    let points = read_points::<3>(a.req("points")?, Unit::Length)?;
    if points.len() < 2 {
        return Err("a curve requires at least two points".into());
    }
    Ok(points.into_iter().map(DVec3::from_array).collect())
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
    let mut prev = dirs[0];
    let mut u = a
        .get("initial")
        .map(|v| read_vector(v, Unit::Number).map(DVec3::from_array))
        .transpose()?
        .unwrap_or_else(|| prev.any_orthonormal_vector());
    let mut frames = Vec::with_capacity(lengths.len());
    for i in 0..lengths.len() {
        let t = tangent(dirs, i, cyclic);
        if t == DVec3::ZERO {
            return Err("curve reverses at a vertex".into());
        }
        if let Some(normals) = &custom {
            u = DVec3::from_array(normals[i])
        } else if i > 0 || a.get("initial").is_none() {
            u = DQuat::from_rotation_arc(prev, t) * u
        }
        u = (u - t * u.dot(t))
            .try_normalize()
            .ok_or("normal cannot be parallel to curve")?;
        frames.push((t, u));
        prev = t;
    }
    if cyclic && custom.is_none() {
        // Spread accumulated rotation over the loop instead of twisting one seam.
        let (t, start) = frames[0];
        let total = lengths[dirs.len()];
        let twist = t.dot(u.cross(start)).atan2(u.dot(start));
        for ((t, v), s) in frames.iter_mut().zip(lengths) {
            *v = DQuat::from_axis_angle(*t, twist * s / total) * *v;
        }
        frames[dirs.len()] = frames[0];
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
    basis.evaluate(
        count,
        None,
        &weights,
        |i| points[i].to_array(),
        |p| result.push(p),
    );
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
    if matches!(op, Op::Circle | Op::Arc | Op::Spiral | Op::Star) {
        let radius = a.positive_f64("radius", 0.)?;
        let segments = a.usize_in(
            "segments",
            if op == Op::Arc { 1 } else { 3 },
            (MAX_POINTS - 1) / 2,
            if op == Op::Star { 5 } else { 32 },
        )?;
        let count = if op == Op::Star {
            segments * 2
        } else {
            segments
        };
        reserve(point_cost(count + 1))?;
        let (start, end) = match op {
            Op::Arc => (a.f64("start")?.to_radians(), a.f64("end")?.to_radians()),
            Op::Spiral => (0., a.f64("turns")? * TAU),
            _ => (0., TAU),
        };
        if start == end {
            return Err("zero curve angle".into());
        }
        let inner = a.positive_f64("inner_radius", radius)?;
        let outer = a.nonnegative_f64_unit("end_radius", Unit::Length, radius)?;
        let height = a.f64_unit_or("height", Unit::Length, 0.)?;
        for i in 0..=count {
            let t = i as f64 / count as f64;
            let r = if op == Op::Star && i % 2 == 1 {
                inner
            } else {
                radius + (outer - radius) * t
            };
            let (s, c) = (start + (end - start) * t).sin_cos();
            data.push([c * r, s * r, height * t]);
        }
        if matches!(op, Op::Circle | Op::Star) {
            data[count] = data[0];
        }
        return vector_list(&data, Unit::Length);
    }
    let (p, lengths, dirs) = polyline(a)?;
    let n = p.len();
    let total = lengths[n - 1];
    let sample = |t: f64| sample_at(&p, &lengths, &dirs, total * t);
    let divisions = match op {
        Op::Resample => a.usize_in("count", 2, MAX_POINTS, 0)?,
        Op::Fillet => a.usize_in("segments", 1, MAX_RESOLUTION, 4)? + 1,
        Op::DivideCurve => a.usize_in("cuts", 1, MAX_POINTS - 1, 1)? + 1,
        _ => 1,
    };
    let count = match op {
        Op::Resample => divisions,
        Op::Fillet if p[0] == p[n - 1] => divisions * (n - 1) + 1,
        Op::Fillet => divisions * (n - 2) + 2,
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
        Op::Fillet => {
            let radius = a.positive_f64("radius", 0.)?;
            let closed = p[0] == p[n - 1];
            if !closed {
                data.push(p[0].to_array());
            }
            for i in usize::from(!closed)..n - 1 {
                let prev = if i == 0 { n - 2 } else { i - 1 };
                let (a, b) = (dirs[prev], dirs[i]);
                let cos = a.dot(b).clamp(-1., 1.);
                let Some(axis) = a.cross(b).try_normalize() else {
                    if cos < 0. {
                        return Err("cannot round a reversal".into());
                    }
                    data.push(p[i].to_array());
                    continue;
                };
                let angle = cos.acos();
                let tangent = (0.5 * angle).tan();
                if tangent == 0. {
                    data.push(p[i].to_array());
                    continue;
                }
                let d = (radius * tangent).min(
                    0.5 * (lengths[prev + 1] - lengths[prev]).min(lengths[i + 1] - lengths[i]),
                );
                let u = -axis.cross(a) * (d / tangent);
                let center = p[i] - a * d - u;
                for k in 0..divisions {
                    let (s, c) = (angle * k as f64 / (divisions - 1) as f64).sin_cos();
                    data.push((center + u * c + axis.cross(u) * s).to_array());
                }
            }
            data.push(if closed { data[0] } else { p[n - 1].to_array() });
            data.dedup_by(|a, b| {
                DVec3::from_array(*a).distance_squared(DVec3::from_array(*b))
                    <= f64::EPSILON * total * total
            });
            if closed {
                let last = data.len() - 1;
                data[last] = data[0];
            }
        }
        _ => unreachable!(),
    }
    vector_list(&data, Unit::Length)
}
