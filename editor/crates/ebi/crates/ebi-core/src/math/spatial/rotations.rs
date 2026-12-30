//! Batch orientations use XYZW internally. Angle lists carry Ebi's angle unit.
use super::*;

const COMPONENTS: [&str; 4] = ["x", "y", "z", "w"];
const AXES: [&str; 3] = ["X", "Y", "Z"];

pub(super) fn signature(op: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    let vector = strands::field_type(Type::vec(NUM, 3));
    let quaternion = strands::field_type(Type::vec(NUM, 4));
    let rotations = ("rotations", quaternion.clone(), true);
    let order = ("rotation_order", Type::String, false);
    let axes = Type::string_choices(AXES);
    let mut out = points_type(4, Unit::Number);
    let inputs = match op {
        Op::EulerRotations => vec![
            (
                "angles",
                strands::field_type(Type::vec(Type::angle(), 3)),
                true,
            ),
            order,
        ],
        Op::RotationsToEuler => {
            out = points_type(3, Unit::Angle);
            vec![rotations, order]
        }
        Op::AxisAngleRotations => vec![
            ("axes", vector, false),
            ("angles", strands::field_type(Type::angle()), false),
        ],
        Op::RotationsToAxisAngle => {
            out = Type::record([
                ("axes", points_type(3, Unit::Number)),
                ("angles", Type::list(Type::angle())),
            ]);
            vec![rotations]
        }
        Op::QuaternionToRotation => {
            Vec::from(COMPONENTS.map(|key| (key, strands::field_type(NUM), false)))
        }
        Op::RotationToQuaternion => {
            out = Type::record(COMPONENTS.map(|k| (k, Type::list(NUM))));
            vec![rotations]
        }
        Op::AlignRotations => vec![
            ("rotations", quaternion, false),
            ("vectors", vector, false),
            ("factor", strands::field_type(NUM), false),
            ("axis", axes, false),
            (
                "pivot",
                Type::string_choices(["AUTO", "X", "Y", "Z"]),
                false,
            ),
        ],
        Op::AxesToRotations => vec![
            ("primary", vector.clone(), false),
            ("secondary", vector, false),
            ("primary_axis", axes.clone(), false),
            ("secondary_axis", axes, false),
        ],
        Op::InvertRotations => vec![rotations],
        Op::MixRotations => vec![
            ("first", quaternion.clone(), true),
            ("second", quaternion, true),
            ("factor", strands::field_type(NUM), false),
            ("clamp", Type::Bool, false),
        ],
        Op::ComposeRotations => vec![
            ("first", quaternion.clone(), true),
            ("second", quaternion, true),
            ("local", Type::Bool, false),
        ],
        Op::RotateVectors => {
            out = points_type(3, Unit::Number);
            vec![rotations, ("vectors", vector, true)]
        }
        _ => unreachable!(),
    };
    (inputs, out)
}

fn normalized(q: DQuat) -> DQuat {
    if q.length_squared() == 0. {
        DQuat::IDENTITY
    } else {
        q.normalize()
    }
}

pub(super) fn read(a: Args<'_>, key: &str, n: usize) -> Result<Vec<DQuat>, String> {
    sockets::read(a, key, n, DQuat::IDENTITY, sockets::Shape::Tuple, |v| {
        read_vector(v, Unit::Number).map(|xyzw| normalized(DQuat::from_array(xyzw)))
    })
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let n = match op {
        Op::QuaternionToRotation => sockets::count(a, &COMPONENTS, &[])?,
        Op::EulerRotations => sockets::count(a, &[], &["angles"])?,
        Op::AxisAngleRotations => sockets::count(a, &["angles"], &["axes"])?,
        Op::ComposeRotations | Op::MixRotations => {
            sockets::count(a, &["factor"], &["first", "second"])?
        }
        Op::AxesToRotations => sockets::count(a, &[], &["primary", "secondary"])?,
        _ => sockets::count(a, &["factor"], &["rotations", "vectors"])?,
    };
    reserve(NativeCost {
        bytes: n * size_of::<DQuat>() * 3,
        ..point_cost(n)
    })?;
    let axis = |name: &str| {
        AXES.iter()
            .position(|&k| k == name)
            .ok_or_else(|| "expected X, Y or Z".to_string())
    };
    let rows = |key| read(a, key, n);
    let vectors = |key, default| sockets::directions(a, key, n, default);
    let order = a.str_or("rotation_order", "XYZ")?;
    let out = match op {
        Op::EulerRotations => {
            let order = instances::rotation_order(order)?;
            sockets::read(
                a,
                "angles",
                n,
                DQuat::IDENTITY,
                sockets::Shape::Tuple,
                |v| Ok(instances::from_angles(order, read_vector(v, Unit::Angle)?)),
            )?
        }
        Op::RotationsToEuler => {
            let sequence = instances::rotation_order(order)?;
            return sockets::vectors(
                rows("rotations")?.into_iter().map(|q| {
                    if order == "XYZ" {
                        factorization::euler([DVec3::X, DVec3::Y, DVec3::Z].map(|v| q * v))
                            .to_array()
                            .map(f64::to_degrees)
                    } else {
                        instances::to_angles(sequence, q)
                    }
                }),
                Unit::Angle,
            );
        }
        Op::QuaternionToRotation => {
            let [x, y, z, w] = COMPONENTS.map(|key| {
                sockets::read(
                    a,
                    key,
                    n,
                    if key == "w" { 1. } else { 0. },
                    sockets::Shape::Scalar,
                    guides::scalar,
                )
            });
            let (x, y, z, w) = (x?, y?, z?, w?);
            (0..n)
                .map(|i| normalized(DQuat::from_xyzw(x[i], y[i], z[i], w[i])))
                .collect()
        }
        Op::RotationToQuaternion => {
            let qs = rows("rotations")?;
            return sockets::components(&COMPONENTS, qs.iter().map(|q| q.to_array()));
        }
        Op::AxisAngleRotations => {
            let angles = sockets::read(a, "angles", n, 0., sockets::Shape::Scalar, guides::scalar)?;
            vectors("axes", DVec3::Z)?
                .into_iter()
                .zip(angles)
                .map(|(axis, angle)| {
                    if axis == DVec3::ZERO {
                        DQuat::IDENTITY
                    } else {
                        DQuat::from_axis_angle(
                            axis.normalize(),
                            f64::from(angle.to_radians() as f32),
                        )
                    }
                })
                .collect()
        }
        Op::RotationsToAxisAngle => {
            let qs = rows("rotations")?;
            // At the identity the axis is unconstrained. Match the GN threshold
            // in quaternion space and preserve the sign of the stored pole.
            let mut axes = Vec::with_capacity(n);
            let mut angles = Vec::with_capacity(n);
            for q in qs {
                let v = DVec3::new(q.x, q.y, q.z);
                let r = v.length();
                if (r as f32) < 0.0005 {
                    axes.push((DVec3::Y * q.w.signum()).to_array());
                    angles.push(0.);
                } else {
                    axes.push((v / r).to_array());
                    angles.push((2. * r.atan2(q.w)).to_degrees());
                }
            }
            return Ok(Value::record([
                ("axes", sockets::vectors(axes.into_iter(), Unit::Number)?),
                ("angles", numbers(angles, Unit::Angle)?),
            ]));
        }
        Op::AxesToRotations => {
            let u = axis(a.str_or("primary_axis", "Z")?)?;
            let v = axis(a.str_or("secondary_axis", "X")?)?;
            vectors("primary", DVec3::Z)?
                .into_iter()
                .zip(vectors("secondary", DVec3::X)?)
                .map(|(p, s)| orientation::axes(p, s, u, v))
                .collect()
        }
        Op::RotateVectors => {
            let vs = vectors("vectors", DVec3::ZERO)?;
            return sockets::vectors(
                rows("rotations")?
                    .into_iter()
                    .zip(vs)
                    .map(|(q, v)| (q * v).to_array()),
                Unit::Number,
            );
        }
        Op::MixRotations => {
            let clamp = a.bool_or("clamp", true)?;
            let factors =
                sockets::read(a, "factor", n, 0.5, sockets::Shape::Scalar, guides::scalar)?;
            rows("first")?
                .into_iter()
                .zip(rows("second")?)
                .zip(factors)
                .map(|((p, q), t)| p.slerp(q, if clamp { t.clamp(0., 1.) } else { t }))
                .collect()
        }
        Op::ComposeRotations => {
            let local = a.bool_or("local", false)?;
            rows("first")?
                .into_iter()
                .zip(rows("second")?)
                .map(|(p, q)| if local { p * q } else { q * p })
                .collect()
        }
        Op::InvertRotations => rows("rotations")?.into_iter().map(DQuat::inverse).collect(),
        Op::AlignRotations => {
            let aligned = axis(a.str_or("axis", "Z")?)?;
            let pivot = match a.str_or("pivot", "AUTO")? {
                "AUTO" => None,
                k => Some(axis(k)?),
            };
            let factors =
                sockets::read(a, "factor", n, 1., sockets::Shape::Scalar, guides::scalar)?;
            let targets = vectors("vectors", DVec3::Z)?;
            rows("rotations")?
                .into_iter()
                .enumerate()
                .map(|(i, q)| orientation::align(q, factors[i], targets[i], aligned, pivot))
                .collect()
        }
        _ => unreachable!(),
    };
    sockets::vectors(out.into_iter().map(DQuat::to_array), Unit::Number)
}
