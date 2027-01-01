//! Control-domain deformations. Retain the original polyline as the length reference.
use super::{
    strands::{field, field_type, shape_curve},
    *,
};

pub(super) fn signature(op: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    let points = points_type(3, Unit::Length);
    let curves = Type::list(points.clone());
    let mut args = vec![
        ("curves", curves.clone(), true),
        ("cyclic", selection_type(), false),
        ("shape", field_type(NUM), false),
    ];
    if matches!(op, Op::SmoothHair | Op::StraightenHair) {
        args.push(("amount", field_type(NUM), false));
    } else {
        args.push(("factor", field_type(NUM), false));
    }
    if op != Op::DisplaceHair {
        args.push(("preserve_length", selection_type(), false));
    }
    match op {
        Op::SmoothHair => args.extend([
            ("iterations", NUM, false),
            ("weight", field_type(NUM), false),
            ("lock_tips", selection_type(), false),
        ]),
        Op::StraightenHair => args.push(("target", Type::String, false)),
        Op::DisplaceHair => args.extend([
            ("displace_vector", field_type(Type::vec(LEN, 3)), false),
            ("object_space", Type::vec(Type::vec(NUM, 3), 4), false),
            ("surface_normals", field_type(Type::vec(NUM, 3)), false),
            ("surface_normal_distance", field_type(LEN), false),
        ]),
        Op::FrizzHair => {
            args.extend([
                ("distance", field_type(LEN), false),
                ("cumulative_offset", selection_type(), false),
                ("seed", field_type(NUM), false),
                ("ids", Type::list(NUM), false),
            ]);
            return (
                args,
                Type::record([("curves", curves), ("offsets", points)]),
            );
        }
        _ => unreachable!(),
    }
    (args, curves)
}

// Hair assets evaluate the spline parameter at float precision. Multiplying
// by the reciprocal can stop a single ULP short of 1, visible under a
// fractional power at the tip. Preserve that convention through shaping.
fn parameters(points: &[DVec3], cyclic: bool) -> Result<Vec<f32>, String> {
    let distance = |a: DVec3, b: DVec3| (a.as_vec3() - b.as_vec3()).length();
    let mut arc = Vec::with_capacity(points.len());
    let mut length = 0.;
    arc.push(0.);
    for pair in points.windows(2) {
        length += distance(pair[0], pair[1]);
        arc.push(length);
    }
    if cyclic {
        length += distance(points[0], points[points.len() - 1]);
    }
    if !length.is_finite() {
        return Err("curve exceeds hair field precision".into());
    }
    if length > 0. {
        let inv = length.recip();
        for t in &mut arc {
            *t *= inv;
        }
    } else {
        let end = (points.len() - 1).max(1) as f32;
        for (i, t) in arc.iter_mut().enumerate() {
            *t = i as f32 / end;
        }
    }
    Ok(arc)
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let rows = a.list("curves")?;
    let n = topology::curve_point_count(rows)?;
    let smooth = op == Op::SmoothHair;
    let frizz = op == Op::FrizzHair;
    let displace = op == Op::DisplaceHair;
    let iterations = if smooth {
        a.usize_in("iterations", 0, 10000, 10)?
    } else {
        0
    };
    let mut cost = point_cost(n * if frizz { 3 } else { 2 });
    cost.bytes = n * size_of::<[DVec3; 16]>();
    cost.work = n * (56 + iterations * 5);
    reserve(cost)?;
    let cyclic = topology::bool_field(a, "cyclic", rows.len(), false)?;
    let counts = curves::control_counts(rows)?;
    let scalar = |key, default| field(a, key, &counts, default, guides::scalar);
    let flag = |key, default| field(a, key, &counts, default, Value::boolean);
    let amount = if frizz || displace {
        scalar("factor", 1.)?
    } else {
        scalar("amount", 1.)?
    };
    let base = if frizz || displace {
        2.
    } else {
        std::f64::consts::E
    };
    let shape = field(
        a,
        "shape",
        &counts,
        shape_curve(if frizz || displace { 0.5 } else { 0. }, base),
        |v| Ok(shape_curve(guides::scalar(v)?, base)),
    )?;
    let tip = match a.str_or("target", "root")? {
        "root" => false,
        "tip" => true,
        _ => return Err("expected target root or tip".into()),
    };
    let mut restore = flag("preserve_length", !(displace || frizz))?;
    let weights = smooth.then(|| scalar("weight", 0.5)).transpose()?;
    let lock = smooth.then(|| flag("lock_tips", false)).transpose()?;
    let seeds = frizz
        .then(|| field(a, "seed", &counts, 0, elements::signed))
        .transpose()?;
    let ids = guides::column(a, "ids", n)?;
    let cumulative = frizz.then(|| flag("cumulative_offset", true)).transpose()?;
    let distance = if frizz {
        scalar("distance", 0.01)?
    } else if displace {
        scalar("surface_normal_distance", 0.)?
    } else {
        Vec::new()
    };
    let vectors = |key, unit| {
        let read = |v: &Value| read_vector(v, unit).map(DVec3::from_array);
        if let Some(v) = a.opt(key)
            && v.list()?
                .front()
                .is_some_and(|p| !matches!(p, Value::List(_)))
        {
            return Ok(vec![read(v)?; n]);
        }
        field(a, key, &counts, DVec3::ZERO, read)
    };
    if a.opt("surface_normal_distance").is_some() && a.opt("surface_normals").is_none() {
        return Err("surface_normal_distance requires surface_normals".into());
    }
    let displacement = displace
        .then(|| vectors("displace_vector", Unit::Length))
        .transpose()?;
    let normals = displace
        .then(|| vectors("surface_normals", Unit::Number))
        .transpose()?;
    let basis = super::super::mesh_shader::model(a.opt("object_space"))?;
    let mut output = Vec::with_capacity(rows.len());
    let mut offsets = Vec::with_capacity(if frizz { n } else { 0 });
    let mut start = 0;
    for (curve, row) in rows.iter().enumerate() {
        let count = counts[curve];
        let end = start + count;
        let closed = cyclic[curve];
        let path = curves::controls(row)?;
        let mut points = path.clone();
        let mut strength = Vec::with_capacity(if smooth { count } else { 0 });
        let mut root_offset = DVec3::ZERO;
        let mut accumulated = DVec3::ZERO;
        let frames = if frizz {
            curve_info::frames(&path, closed)?
        } else {
            Vec::new()
        };
        // The optional tip line ends exactly at the last control, even
        // if the asset's single-precision profile stops short of one.
        let line = tip.then(|| curves::arc_lengths(&path));
        for (j, t) in parameters(&path, closed)?.into_iter().enumerate() {
            let i = start + j;
            let f = shape[i](t);
            let blend = amount[i] * f;
            restore[i] &= amount[i] != 0.;
            let p = path[j];
            points[j] = match op {
                Op::SmoothHair => {
                    let weight = weights.as_ref().unwrap()[i];
                    restore[i] &= weight > 0. && iterations > 0;
                    let locked = j == 0 || (j + 1 == count && lock.as_ref().unwrap()[i]);
                    strength.push(if locked || weight <= 0. || amount[i] == 0. {
                        0.
                    } else {
                        weight * f
                    });
                    p
                }
                Op::StraightenHair => {
                    // The 5.3 asset uses Curve Root at *both* ends of the mix.
                    // A tip target keeps the end-to-end direction instead.
                    let target = if let Some(arc) = &line {
                        let total = arc[count - 1];
                        if total > 0. {
                            path[0].lerp(path[count - 1], arc[j] / total)
                        } else {
                            path[0]
                        }
                    } else {
                        // Preserve the two rounded products of the asset's
                        // endpoint mix before restoring a collapsed segment.
                        let root = path[0].as_vec3();
                        DVec3::from_array((root * (1. - t) + root * t).to_array().map(f64::from))
                    };
                    p.lerp(target, blend.min(1.))
                }
                Op::DisplaceHair => {
                    let v = displacement.as_ref().unwrap()[i];
                    let object =
                        (basis.x_axis * v.x + basis.y_axis * v.y + basis.z_axis * v.z).truncate();
                    let normal = normals.as_ref().unwrap()[i].normalize_or_zero();
                    p + (object + normal * distance[i]) * blend
                }
                Op::FrizzHair => {
                    let (tangent, normal) = frames[j];
                    let seed = elements::seed_hash(seeds.as_ref().unwrap()[i], 64785);
                    let id = ids.map_or(Ok(i as i32), |v| elements::signed(&v[i]))?;
                    let random = |k| {
                        f64::from(
                            (elements::hash_triple(seed, id, k) as u32 as f32) / (u32::MAX as f32)
                                * 2.
                                - 1.,
                        )
                    };
                    let shift = (tangent * random(0)
                        + tangent.cross(normal) * random(1)
                        + normal * random(2))
                        * (amount[i] * distance[i]);
                    if j == 0 {
                        root_offset = shift;
                    }
                    // Trapezoidal integration of offsets starts at zero at the root.
                    let delta = if cumulative.as_ref().unwrap()[i] {
                        accumulated + (shift - root_offset) * 0.5
                    } else {
                        shift - root_offset
                    };
                    accumulated += shift;
                    if amount[i] == 0. { p } else { p + delta * f }
                }
                _ => unreachable!(),
            };
        }
        if smooth && iterations > 0 {
            let mut edges = Vec::with_capacity(count);
            topology::curve_edges(&mut edges, 0, count, closed);
            let mut field = path
                .iter()
                .map(|p| p.extend(0.).to_array())
                .collect::<Vec<_>>();
            topology::weighted_blur(
                &mut field,
                &edges,
                iterations,
                None,
                vec![true; count],
                false,
                |i| Ok(strength[i]),
            )?;
            for (j, v) in field.into_iter().enumerate() {
                let target = DVec3::new(v[0], v[1], v[2]);
                points[j] = path[j].lerp(target, amount[start + j]);
            }
        }
        if restore[start..end].iter().any(|&v| v) {
            restore::lengths(&path, &mut points, closed, &restore[start..end], &[]);
        }
        if frizz {
            for (q, p) in points.iter().zip(&path) {
                offsets.push(numbers((*q - *p).to_array(), Unit::Length)?);
            }
        }
        output.push(curves::changed_controls(row, &path, &points)?);
        start = end;
    }
    let curves = Value::List(crate::List::typed(points_type(3, Unit::Length), output));
    if frizz {
        Ok(Value::record([
            ("curves", curves),
            (
                "offsets",
                Value::List(crate::List::typed(Type::vec(LEN, 3), offsets)),
            ),
        ]))
    } else {
        Ok(curves)
    }
}
