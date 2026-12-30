//! A batch retains one prototype. Its first transform is the ordinary mesh model.
use super::{super::mesh_shader, *};

// Ebi angle vectors always contain [X, Y, Z]. A fixed-axis sequence
// applies its first rotation on the right of the quaternion product.
type Order = (EulerRot, [usize; 3]);
const LEGACY: Order = (EulerRot::XYZ, [0, 1, 2]);

pub(super) fn order(a: Args<'_>) -> Result<Order, String> {
    match a.str_or("rotation_order", "ZYX")? {
        "ZYX" => Ok(LEGACY),
        "ZXY" => Ok((EulerRot::YXZ, [1, 0, 2])),
        "YZX" => Ok((EulerRot::XZY, [0, 2, 1])),
        "YXZ" => Ok((EulerRot::ZXY, [2, 0, 1])),
        "XZY" => Ok((EulerRot::YZX, [1, 2, 0])),
        "XYZ" => Ok((EulerRot::ZYX, [2, 1, 0])),
        _ => Err("rotation_order must be a permutation of XYZ".into()),
    }
}

pub(super) fn rotation(angles: [f64; 3]) -> DQuat {
    from_angles(LEGACY, angles)
}

pub(super) fn from_angles((order, indices): Order, angles: [f64; 3]) -> DQuat {
    let [a, b, c] = indices.map(|i| angles[i].to_radians());
    DQuat::from_euler(order, a, b, c)
}

pub(super) fn to_angles((order, indices): Order, q: DQuat) -> [f64; 3] {
    let (a, b, c) = q.to_euler(order);
    let mut angles = [0.; 3];
    for (i, angle) in indices.into_iter().zip([a, b, c]) {
        angles[i] = angle.to_degrees();
    }
    angles
}

pub(super) fn decompose(m: &DMat4) -> Result<(DVec3, DQuat, DVec3), String> {
    let [x, y, z] = [m.x_axis, m.y_axis, m.z_axis].map(|v| v.truncate().try_normalize());
    let [Some(x), Some(y), Some(z)] = [x, y, z] else {
        return Err("cannot decompose singular transform".into());
    };
    if x.dot(y).abs().max(y.dot(z).abs()).max(z.dot(x).abs()) > 1e-6 {
        return Err("cannot separate shear into rotation and scale".into());
    }
    Ok(m.to_scale_rotation_translation())
}

fn info(models: &[DMat4], order: Order) -> Result<Value, String> {
    let mut points = Vec::new();
    let mut scales = Vec::new();
    let mut rotations = Vec::new();
    for m in models {
        let (s, r, p) = decompose(m)?;
        points.push(p.to_array());
        scales.push(s.to_array());
        rotations.push(to_angles(order, r));
    }
    Ok(Value::record([
        ("points", vector_list(&points, Unit::Length)?),
        ("scales", vector_list(&scales, Unit::Number)?),
        ("rotations", vector_list(&rotations, Unit::Angle)?),
        ("matrices", mesh_shader::models_value(models)?),
    ]))
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let strands = op == Op::StrandInstances;
    let (op, mut fields) = if strands {
        let matrices = a.opt("matrices").is_some();
        if matrices == a.opt("points").is_some() {
            return Err("StrandInstances3D requires exactly one of points or matrices".into());
        }
        if matrices
            && ["normals", "rotations", "scales", "rotation_order"]
                .iter()
                .any(|key| a.opt(key).is_some())
        {
            return Err("normals, rotations, rotation_order and scales require points".into());
        }
        (
            if matrices {
                Op::SetInstances
            } else {
                Op::Instances
            },
            OrdMap::new(),
        )
    } else {
        let fields = a.req("object")?.fields()?.clone();
        if !matches!(Args::new(&fields).str("kind")?, "mesh" | "model") {
            return Err("instances require a mesh or Model3D".into());
        }
        (op, fields)
    };
    if op == Op::Prototype {
        fields.insert("model".into(), mesh_shader::model_value(&DMat4::IDENTITY)?);
        fields.insert("instance_models".into(), mesh_shader::models_value(&[])?);
        fields.insert("instance_colors".into(), Value::List(Vec::new().into()));
        return Ok(Value::Record(fields));
    }
    let mut bases = mesh_shader::instance_models(&fields)?;
    bases.insert(0, mesh_shader::model(fields.get("model"))?);
    let count = match op {
        Op::Array => a.usize_in("count", 1, MAX_POINTS, 0)?,
        Op::Instances => a.list("points")?.len(),
        Op::SetInstances => a.list("matrices")?.len(),
        _ => bases.len(),
    };
    let total = if matches!(op, Op::Array | Op::Instances) {
        count.saturating_mul(bases.len())
    } else {
        count
    };
    if !(1..=MAX_POINTS).contains(&total) {
        return Err(format!("expected 1 to {MAX_POINTS} placements"));
    }
    reserve(point_cost(
        total * if op == Op::InstanceInfo { 8 } else { 5 },
    ))?;
    if op == Op::InstanceBounds {
        let source = Args::new(&fields);
        let (lo, hi) = if source.str("kind")? == "model" {
            let series = Series::read(a.req("object")?)?;
            points::bounds(
                &series
                    .model_instance
                    .ok_or("missing model")?
                    .local_bounds_corners(),
            )?
        } else {
            if source.opt("vertex_shader").is_some() || source.opt("generator").is_some() {
                return Err("cannot bound GPU-generated or deformed vertices".into());
            }
            let vertices = source.req("points")?;
            reserve(point_cost(vertices.list()?.len()))?;
            points::bounds(&read_points(vertices, Unit::Length)?)?
        };
        let half = (hi - lo) * 0.5;
        let center = (lo + hi) * 0.5;
        let mut min = Vec::with_capacity(total);
        let mut max = Vec::with_capacity(total);
        for m in bases {
            let c = m.transform_point3(center);
            let radius =
                (m.x_axis.abs() * half.x + m.y_axis.abs() * half.y + m.z_axis.abs() * half.z)
                    .truncate();
            min.push((c - radius).to_array());
            max.push((c + radius).to_array());
        }
        return Ok(Value::record([
            ("min", vector_list(&min, Unit::Length)?),
            ("max", vector_list(&max, Unit::Length)?),
        ]));
    }
    let order = order(a)?;
    if op == Op::InstanceInfo {
        return info(&bases, order);
    }
    let field = |name| -> Result<_, String> {
        let field = a.opt_list(name)?;
        if field.is_some_and(|v| v.len() != count) {
            return Err(format!("expected one {name} value per placement"));
        }
        Ok(field)
    };
    let tint = field("colors")?;
    let old = Args::new(&fields)
        .opt_list("instance_colors")?
        .filter(|v| !v.is_empty());
    if old.is_some_and(|v| v.len() != bases.len()) {
        return Err("mismatched instance colors".into());
    }
    let selected = topology::mask(a, count)?;
    let mut colors = Vec::new();
    if tint.is_some() || old.is_some() {
        let copies = total / count;
        colors.reserve(total);
        for (i, &active) in selected.iter().enumerate() {
            for j in 0..copies {
                let source = if matches!(op, Op::Instances | Op::Array) {
                    j
                } else {
                    i
                };
                let value = if active && let Some(list) = tint {
                    list[i].clone()
                } else if let Some(list) = old {
                    list.get(source)
                        .ok_or("provide new colors when changing tinted batch size")?
                        .clone()
                } else {
                    Value::Color(crate::Color::parse("white")?)
                };
                if value.color()?.srgba()?[3] != 1. {
                    return Err("instance tints must be opaque".into());
                }
                colors.push(value)
            }
        }
    }
    let rotations = field("rotations")?;
    let scales = field("scales")?;
    let angles = |i: usize| {
        rotations.map_or(Ok(DQuat::IDENTITY), |values| {
            read_vector(&values[i], Unit::Angle).map(|v| from_angles(order, v))
        })
    };
    // Explicit strand transforms can retain the immutable input after validation.
    let shared = a.opt("matrices").filter(|_| strands);
    let mut result = Vec::with_capacity(if shared.is_some() { 0 } else { total });
    if op == Op::SetInstances {
        for row in a.list("matrices")? {
            let model = mesh_shader::model(Some(row))?;
            if !model
                .inverse()
                .to_affine_rows()
                .iter()
                .flatten()
                .all(|v| v.is_finite())
            {
                return Err("instance matrices must be invertible".into());
            }
            if shared.is_none() {
                result.push(model);
            }
        }
    } else if matches!(op, Op::Instances | Op::Array) {
        let normals = field("normals")?;
        let positions = field("points")?;
        let offset = a
            .get("offset")
            .map(|v| read_vector(v, Unit::Length))
            .transpose()?
            .map(DVec3::from_array)
            .unwrap_or_default();
        for i in 0..count {
            let p = positions.map_or(Ok(offset * i as f64), |v| {
                read_vector(&v[i], Unit::Length).map(DVec3::from_array)
            })?;
            let scale = scales.map_or(Ok(1.), |v| super::super::to_f64(v[i].number()?.value))?;
            if scale <= 0. {
                return Err("instance scales must be positive".into());
            }
            let mut r = angles(i)?;
            if let Some(n) = normals {
                let direction = DVec3::from_array(read_vector(&n[i], Unit::Number)?)
                    .try_normalize()
                    .ok_or("zero instance normal")?;
                r = DQuat::from_rotation_arc(DVec3::Z, direction) * r;
            }
            let transform = DMat4::from_scale_rotation_translation(DVec3::splat(scale), r, p);
            if strands {
                result.push(transform);
            } else {
                result.extend(bases.iter().map(|&base| transform * base));
            }
        }
    } else {
        let translations = field("translations")?;
        let local = a.bool_or("local", false)?;
        let jitter = |key, unit| {
            a.get(key)
                .map(|v| read_vector::<3>(v, unit))
                .transpose()
                .map(|v| v.unwrap_or_default())
        };
        let shift = jitter("translation", Unit::Length)?;
        let turn = jitter("rotation", Unit::Angle)?;
        let [lo, hi] = a
            .get("scale_range")
            .map(|v| read_vector(v, Unit::Number))
            .transpose()?
            .unwrap_or([1.; 2]);
        if lo <= 0. || hi < lo {
            return Err("expected a positive ordered scale range".into());
        }
        let mut random = scatter::random_stream(a)?;
        for (i, base) in bases.into_iter().enumerate() {
            if !selected[i] {
                result.push(base);
                continue;
            }
            let (s, r, t) = if op == Op::RandomInstances {
                let scale = DVec3::splat(lo + random() * (hi - lo));
                let mut vary = |v: f64| v * (random() * 2. - 1.);
                (
                    scale,
                    from_angles(order, turn.map(&mut vary)),
                    DVec3::from_array(shift.map(vary)),
                )
            } else {
                let t = translations.map_or(Ok(DVec3::ZERO), |v| {
                    read_vector(&v[i], Unit::Length).map(DVec3::from_array)
                })?;
                let s = scales.map_or(Ok([1.; 3]), |v| read_vector(&v[i], Unit::Number))?;
                if s.iter().any(|&x| x <= 0.) {
                    return Err("expected positive scales".into());
                }
                (DVec3::from_array(s), angles(i)?, t)
            };
            let mut transformed = if local {
                base * DMat4::from_scale_rotation_translation(s, r, t)
            } else {
                DMat4::from_scale_rotation_translation(s, r, DVec3::ZERO) * base
            };
            if !local {
                transformed.w_axis = base.w_axis + t.extend(0.);
            }
            result.push(transformed);
        }
    }
    if strands {
        let matrices = match shared {
            Some(values) => values.clone(),
            None => mesh_shader::models_value(&result)?,
        };
        return Ok(Value::record([
            ("profiles", a.req("profiles")?.clone()),
            ("matrices", matrices),
            ("colors", Value::List(colors.into())),
        ]));
    }
    if !colors.is_empty() {
        fields.insert("instance_colors".into(), Value::List(colors.into()));
    }
    fields.insert("model".into(), mesh_shader::model_value(&result[0])?);
    fields.insert(
        "instance_models".into(),
        mesh_shader::models_value(&result[1..])?,
    );
    Ok(Value::Record(fields))
}
