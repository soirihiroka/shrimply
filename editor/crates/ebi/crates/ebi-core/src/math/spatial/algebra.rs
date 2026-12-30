//! Unit-aware spatial transforms. Affines use the same four columns as a mesh model.
use super::{
    super::{mesh_shader, projection::Camera},
    *,
};
use nalgebra::DMatrix;
type Signature = (Vec<(&'static str, Type, bool)>, Type);

pub(super) fn signature(op: Op) -> Signature {
    let q = || Type::vec(NUM, 4);
    let v = || Type::vec(NUM, 3);
    let p = || Type::vec(LEN, 3);
    let e = || Type::vec(Type::angle(), 3);
    let m = || Type::vec(v(), 4);
    let matrix = || Type::list(Type::list(NUM));
    let angle = Type::angle();
    match op {
        Op::EulerRotation => (
            vec![
                ("angles", e(), true),
                ("rotation_order", Type::String, false),
            ],
            q(),
        ),
        Op::ToAxisAngle => (
            vec![("rotation", q(), true)],
            Type::record([("axis", v()), ("angle", angle)]),
        ),
        Op::AxisAngle => (vec![("axis", v(), true), ("angle", angle, true)], q()),
        Op::Align => (vec![("from", v(), true), ("to", v(), true)], q()),
        Op::Axes => (vec![("z", v(), true), ("x", v(), true)], q()),
        Op::InvertRotation => (vec![("rotation", q(), true)], q()),
        Op::MixRotation => (
            vec![
                ("first", q(), true),
                ("second", q(), true),
                ("factor", NUM, true),
            ],
            q(),
        ),
        Op::ComposeRotation => (vec![("first", q(), true), ("second", q(), true)], q()),
        Op::EulerAngles => (
            vec![
                ("rotation", q(), true),
                ("rotation_order", Type::String, false),
            ],
            e(),
        ),
        Op::RotateVector => (vec![("rotation", q(), true), ("vector", v(), true)], v()),
        Op::RandomRotation => (vec![("seed", NUM, false)], q()),
        Op::Matrix => (
            vec![
                ("translation", p(), false),
                ("rotation", e(), false),
                ("scale", Type::union_of([NUM, v()]), false),
                ("rotation_order", Type::String, false),
            ],
            m(),
        ),
        Op::Decompose => (
            vec![("matrix", m(), true)],
            Type::record([("translation", p()), ("rotation", q()), ("scale", v())]),
        ),
        Op::ApplyPoint => (vec![("matrix", m(), true), ("point", p(), true)], p()),
        Op::ApplyDirection => (vec![("matrix", m(), true), ("vector", v(), true)], v()),
        Op::Homogeneous => (
            vec![
                ("matrix", Type::vec(Type::vec(NUM, 4), 4), true),
                ("point", p(), true),
            ],
            p(),
        ),
        Op::BitMath => (
            vec![
                ("a", NUM, true),
                ("operation", Type::String, true),
                ("b", NUM, false),
                ("shift", NUM, false),
            ],
            NUM,
        ),
        Op::Project => (
            vec![("camera", Camera::ty(), true), ("point", p(), true)],
            p(),
        ),
        Op::Unproject => (
            vec![("camera", Camera::ty(), true), ("screen", p(), true)],
            p(),
        ),
        Op::Svd => (
            vec![("matrix", matrix(), true)],
            Type::record([("u", matrix()), ("s", Type::list(NUM)), ("vt", matrix())]),
        ),
        Op::Determinant => (vec![("matrix", matrix(), true)], NUM),
        Op::Cartesian => (
            vec![
                ("radius", LEN, true),
                ("azimuth", angle.clone(), true),
                ("inclination", angle, true),
            ],
            p(),
        ),
        Op::CylinderPoint => (
            vec![
                ("radius", LEN, true),
                ("azimuth", angle, true),
                ("z", LEN, true),
            ],
            p(),
        ),
        Op::Polar => (
            vec![("point", p(), true)],
            Type::record([
                ("radius", LEN),
                ("azimuth", angle.clone()),
                ("inclination", angle),
            ]),
        ),
        Op::CylinderCoords => (
            vec![("point", p(), true)],
            Type::record([("radius", LEN), ("azimuth", angle), ("z", LEN)]),
        ),
        _ => unreachable!(),
    }
}

fn matrix_value(m: DMatrix<f64>) -> Result<Value, String> {
    m.row_iter()
        .map(|row| numbers(row.iter().copied(), Unit::Number))
        .collect::<Result<_, _>>()
        .map(Value::List)
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let vec = |key, unit| read_vector(a.req(key)?, unit).map(DVec3::from_array);
    let axis = |key| -> Result<DVec3, String> {
        vec(key, Unit::Number)?
            .try_normalize()
            .ok_or_else(|| "zero rotation axis".into())
    };
    let rotation = |key| -> Result<DQuat, String> {
        let [x, y, z, w] = read_vector(a.req(key)?, Unit::Number)?;
        let q = DQuat::from_xyzw(x, y, z, w);
        if q.length_squared() == 0. {
            return Err("rotation quaternion must be nonzero".into());
        }
        Ok(q.normalize())
    };
    let output = |p: DVec3| numbers(p.to_array(), Unit::Length);
    let number = |x, unit| super::super::from_visual_f64(x).map(|v| Value::num(v, unit));
    let q = match op {
        Op::EulerRotation => instances::from_angles(
            instances::order(a)?,
            read_vector(a.req("angles")?, Unit::Angle)?,
        ),
        Op::ToAxisAngle => {
            let [x, y, z, w] = rotation("rotation")?.to_array();
            let v = DVec3::new(x, y, z) * w.signum();
            let angle = 2. * v.length().atan2(w.abs());
            let direction = v.try_normalize().unwrap_or(DVec3::Z);
            return Ok(Value::record([
                ("axis", numbers(direction.to_array(), Unit::Number)?),
                ("angle", number(angle.to_degrees(), Unit::Angle)?),
            ]));
        }
        Op::AxisAngle => DQuat::from_axis_angle(axis("axis")?, a.f64("angle")?.to_radians()),
        Op::Align => DQuat::from_rotation_arc(axis("from")?, axis("to")?),
        Op::Axes => {
            let z = axis("z")?;
            let y = z.cross(axis("x")?).try_normalize().ok_or("parallel axes")?;
            DMat4::from_cols(
                y.cross(z).extend(0.),
                y.extend(0.),
                z.extend(0.),
                panko::DVec4::W,
            )
            .to_scale_rotation_translation()
            .1
        }
        Op::RandomRotation => {
            let mut rng = scatter::random_stream(a)?;
            let u = rng();
            let (s, c) = (TAU * rng()).sin_cos();
            let (v, w) = (TAU * rng()).sin_cos();
            DQuat::from_xyzw(
                (1. - u).sqrt() * s,
                (1. - u).sqrt() * c,
                u.sqrt() * v,
                u.sqrt() * w,
            )
        }
        Op::InvertRotation => rotation("rotation")?.inverse(),
        Op::ComposeRotation => rotation("second")? * rotation("first")?,
        Op::MixRotation => {
            rotation("first")?.slerp(rotation("second")?, a.f64_in("factor", 0., 1., 0.)?)
        }
        Op::EulerAngles => {
            return numbers(
                instances::to_angles(instances::order(a)?, rotation("rotation")?),
                Unit::Angle,
            );
        }
        Op::RotateVector => {
            return numbers(
                (rotation("rotation")? * vec("vector", Unit::Number)?).to_array(),
                Unit::Number,
            );
        }
        Op::Matrix => {
            return mesh_shader::model_value(&trs_model_matrix(a.map, "CombineTransform3D")?);
        }
        Op::ApplyPoint | Op::ApplyDirection | Op::Decompose => {
            let m = mesh_shader::model(a.get("matrix"))?;
            if op == Op::ApplyPoint {
                return output(m.transform_point3(vec("point", Unit::Length)?));
            }
            if op == Op::ApplyDirection {
                return numbers(
                    (m * vec("vector", Unit::Number)?.extend(0.))
                        .truncate()
                        .to_array(),
                    Unit::Number,
                );
            }
            let (s, r, t) = instances::decompose(&m)?;
            return Ok(Value::record([
                ("translation", output(t)?),
                ("rotation", numbers(r.to_array(), Unit::Number)?),
                ("scale", numbers(s.to_array(), Unit::Number)?),
            ]));
        }
        Op::Homogeneous => {
            let cols = a.list("matrix")?;
            if cols.len() != 4 {
                return Err("projection requires four columns".into());
            }
            let col = |i: usize| read_vector(&cols[i], Unit::Number).map(panko::DVec4::from_array);
            let v = DMat4::from_cols(col(0)?, col(1)?, col(2)?, col(3)?)
                * vec("point", Unit::Length)?.extend(1.);
            if !v.is_finite() || v.w == 0. {
                return Err("point projects to infinity".into());
            }
            return output(v.truncate() / v.w);
        }
        Op::BitMath => {
            let int = |key: &str| -> Result<i32, String> {
                super::super::slice::integer(a.number(key)?)
                    .and_then(|v| i32::try_from(v).ok())
                    .ok_or_else(|| "expected signed 32-bit integer".into())
            };
            let x = int("a")?;
            let op = a.str("operation")?;
            if a.get("b").is_some() != matches!(op, "and" | "or" | "xor")
                || a.get("shift").is_some() != matches!(op, "rotate" | "shift")
            {
                return Err(
                    "expected b for and/or/xor, shift for rotate/shift, or neither for not".into(),
                );
            }
            let result = match op {
                "and" => x & int("b")?,
                "or" => x | int("b")?,
                "xor" => x ^ int("b")?,
                "not" => !x,
                "rotate" => x.rotate_left(int("shift")? as u32),
                "shift" => {
                    let shift = int("shift")?;
                    if shift < 0 {
                        x.checked_shr(shift.unsigned_abs()).unwrap_or(x >> 31)
                    } else {
                        x.checked_shl(shift as u32).unwrap_or(0)
                    }
                }
                _ => return Err("unknown bit operation".into()),
            };
            return Ok(Value::scalar(i64::from(result)));
        }
        Op::Project | Op::Unproject => {
            let camera = Camera::read(a.req("camera")?.fields()?)?;
            let view = camera.view();
            if op == Op::Project {
                let p = vec("point", Unit::Length)?.to_array();
                let [x, y] = camera.project(p)?;
                return numbers([x, y, view.transform(p).z], Unit::Length);
            }
            let [x, y, z] = read_vector(a.req("screen")?, Unit::Length)?;
            if camera.perspective && z > view.near() {
                return Err("point closer than camera near plane".into());
            }
            let scale = camera.zoom
                * if camera.perspective {
                    view.closeness(z)
                } else {
                    1.
                };
            return output(view.matrix().inverse().transform_point3(DVec3::new(
                x / scale,
                -y / scale,
                z,
            )));
        }
        Op::Cartesian | Op::CylinderPoint => {
            let r = a.nonnegative_f64_unit("radius", Unit::Length, 0.)?;
            let (s, c) = a.f64("azimuth")?.to_radians().sin_cos();
            let (rho, z) = if op == Op::Cartesian {
                let (v, w) = a.f64("inclination")?.to_radians().sin_cos();
                (r * v, r * w)
            } else {
                (r, a.f64("z")?)
            };
            return numbers([rho * c, rho * s, z], Unit::Length);
        }
        Op::Polar | Op::CylinderCoords => {
            let p = vec("point", Unit::Length)?;
            let radius = p.x.hypot(p.y);
            let (r, component) = if op == Op::Polar {
                (
                    p.length(),
                    (
                        "inclination",
                        number(radius.atan2(p.z).to_degrees(), Unit::Angle)?,
                    ),
                )
            } else {
                (radius, ("z", number(p.z, Unit::Length)?))
            };
            return Ok(Value::record([
                ("radius", number(r, Unit::Length)?),
                ("azimuth", number(p.y.atan2(p.x).to_degrees(), Unit::Angle)?),
                component,
            ]));
        }
        Op::Svd | Op::Determinant => {
            let rows = a.list("matrix")?;
            if rows.is_empty() {
                return Err("expected a nonempty matrix".into());
            }
            let (m, n) = (rows.len(), rows[0].list()?.len());
            if n == 0 || m.saturating_mul(n) > MAX_POINTS {
                return Err("matrix exceeds geometry budget".into());
            }
            let mut cost = point_cost(m * n * 3);
            cost.work = m * n * m.min(n) * 12;
            reserve(cost)?;
            let mut data = Vec::with_capacity(m * n);
            for row in rows {
                let row = row.list()?;
                if row.len() != n {
                    return Err("matrix rows must have the same length".into());
                }
                for v in row {
                    data.push(super::super::to_f64(v.number()?.value)?);
                }
            }
            let matrix = DMatrix::from_row_slice(m, n, &data);
            if op == Op::Determinant {
                if m != n {
                    return Err("determinant requires a square matrix".into());
                }
                return number(matrix.determinant(), Unit::Number);
            }
            let svd = matrix
                .try_svd(true, true, f64::EPSILON * 5., 1024)
                .ok_or("SVD failed to converge")?;
            return Ok(Value::record([
                ("u", matrix_value(svd.u.unwrap())?),
                (
                    "s",
                    numbers(svd.singular_values.iter().copied(), Unit::Number)?,
                ),
                ("vt", matrix_value(svd.v_t.unwrap())?),
            ]));
        }
        _ => unreachable!(),
    };
    numbers(q.to_array(), Unit::Number)
}
