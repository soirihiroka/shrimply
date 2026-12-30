//! Four homogeneous columns per matrix. Instance transforms omit the last row.
use super::{super::mesh_shader, *};

const ENTRIES: [&str; 16] = [
    "c1r1", "c1r2", "c1r3", "c1r4", "c2r1", "c2r2", "c2r3", "c2r4", "c3r1", "c3r2", "c3r3", "c3r4",
    "c4r1", "c4r2", "c4r3", "c4r4",
];

pub(super) fn matrix_type() -> Type {
    Type::vec(Type::vec(NUM, 4), 4)
}

pub(super) fn signature(op: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    let field = strands::field_type(matrix_type());
    let matrices = ("matrices", field.clone(), true);
    let vectors = strands::field_type(Type::vec(NUM, 3));
    let xyz = points_type(3, Unit::Number);
    let mut out = Type::list(matrix_type());
    let inputs = match op {
        Op::CombineMatrix => Vec::from(ENTRIES.map(|k| (k, strands::field_type(NUM), false))),
        Op::CombineTransforms => vec![
            (
                "translations",
                Type::union_of([vectors.clone(), strands::field_type(Type::vec(LEN, 3))]),
                false,
            ),
            ("rotations", strands::field_type(Type::vec(NUM, 4)), false),
            ("scales", vectors, false),
        ],
        Op::MultiplyMatrices => vec![("a", field.clone(), true), ("b", field, true)],
        Op::TransformPoints | Op::ProjectPoints | Op::TransformDirections => {
            out = xyz;
            let key = if op == Op::TransformDirections {
                "vectors"
            } else {
                "points"
            };
            vec![matrices, (key, vectors, true)]
        }
        Op::HomogeneousMatrices => vec![(
            "matrices",
            strands::field_type(Type::vec(Type::vec(NUM, 3), 4)),
            true,
        )],
        _ => {
            out = match op {
                Op::SeparateMatrix => Type::record(ENTRIES.map(|k| (k, Type::list(NUM)))),
                Op::SeparateTransforms => Type::record([
                    ("translations", xyz.clone()),
                    ("rotations", points_type(4, Unit::Number)),
                    ("scales", xyz),
                ]),
                Op::InvertMatrices => {
                    Type::record([("matrices", out), ("invertible", Type::list(Type::Bool))])
                }
                Op::MatrixDeterminants => Type::list(NUM),
                Op::MatrixSvdFields => Type::record([("u", out.clone()), ("s", xyz), ("v", out)]),
                Op::TransposeMatrices => out,
                Op::InstanceMatrices => instance_matrices_type(),
                _ => unreachable!(),
            };
            vec![matrices]
        }
    };
    (inputs, out)
}

pub(super) fn read(v: &Value) -> Result<DMat4, String> {
    let cols = v.list()?;
    if cols.len() != 4 {
        return Err("expected four homogeneous columns".into());
    }
    let mut m = [[0.; 4]; 4];
    for (dest, col) in m.iter_mut().zip(cols.iter()) {
        *dest = read_vector(col, Unit::Number)?;
    }
    Ok(DMat4::from_cols_array_2d(&m))
}

pub(super) fn output(rows: impl Iterator<Item = DMat4>) -> Result<Value, String> {
    let values = rows
        .map(|m| vector_list(&m.to_cols_array_2d(), Unit::Number))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Value::List(crate::List::typed(matrix_type(), values)))
}

pub(super) fn affine(m: &DMat4) -> bool {
    m.x_axis.w == 0. && m.y_axis.w == 0. && m.z_axis.w == 0. && m.w_axis.w == 1.
}

// Expand along the last row, avoiding elimination residuals for dependent
// integer columns. The first triple product suffices for affine placements.
fn determinant(m: &DMat4) -> f64 {
    let [a, b, c, d] = [m.x_axis, m.y_axis, m.z_axis, m.w_axis];
    let ab = a.truncate().cross(b.truncate());
    let linear = ab.dot(c.truncate());
    if affine(m) {
        return linear;
    }
    let cd = c.truncate().cross(d.truncate());
    d.w * linear - c.w * ab.dot(d.truncate()) + b.w * cd.dot(a.truncate())
        - a.w * cd.dot(b.truncate())
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let n = match op {
        Op::CombineMatrix => sockets::count(a, &ENTRIES, &[])?,
        Op::CombineTransforms => sockets::count(a, &[], &["translations", "rotations", "scales"])?,
        Op::MultiplyMatrices => sockets::count_inputs(a, &[], &[], &["a", "b"])?,
        _ => sockets::count_inputs(a, &[], &["vectors", "points"], &["matrices"])?,
    };
    let blocks = if op == Op::MatrixSvdFields { 12 } else { 5 };
    reserve(NativeCost {
        bytes: 3 * n * size_of::<DMat4>(),
        ..point_cost(blocks * n)
    })?;
    let rows = |key| sockets::read(a, key, n, DMat4::IDENTITY, sockets::Shape::Matrix, read);
    match op {
        Op::CombineMatrix => {
            let mut data = vec![DMat4::IDENTITY.to_cols_array_2d(); n];
            for (i, key) in ENTRIES.iter().enumerate() {
                if a.opt(key).is_none() {
                    continue;
                }
                let values = sockets::read(a, key, n, 0., sockets::Shape::Scalar, guides::scalar)?;
                for (m, x) in data.iter_mut().zip(values) {
                    m[i / 4][i % 4] = x;
                }
            }
            return output(data.iter().map(DMat4::from_cols_array_2d));
        }
        Op::CombineTransforms => {
            let rotations = rotations::read(a, "rotations", n)?;
            let translations = sockets::read(
                a,
                "translations",
                n,
                DVec3::ZERO,
                sockets::Shape::Tuple,
                |v| {
                    let (p, unit) = v.fixed_vector::<3>()?;
                    if !matches!(unit, Unit::Number | Unit::Length)
                        || p.iter().any(|x| !x.is_finite())
                    {
                        return Err("translations must be finite XYZ numbers or lengths".into());
                    }
                    Ok(DVec3::from_array(p))
                },
            )?;
            let scales = sockets::directions(a, "scales", n, DVec3::ONE)?;
            return output((0..n).map(|i| {
                DMat4::from_scale_rotation_translation(scales[i], rotations[i], translations[i])
            }));
        }
        Op::MultiplyMatrices => {
            return output(rows("a")?.into_iter().zip(rows("b")?).map(|(x, y)| x * y));
        }
        Op::HomogeneousMatrices => {
            return output(
                sockets::read(
                    a,
                    "matrices",
                    n,
                    DMat4::IDENTITY,
                    sockets::Shape::Matrix,
                    |v| mesh_shader::model(Some(v)),
                )?
                .into_iter(),
            );
        }
        _ => {}
    }
    let values = rows("matrices")?;
    match op {
        Op::InstanceMatrices => {
            if !values.iter().all(affine) {
                return Err(
                    "instance matrices must have a homogeneous last row of [0, 0, 0, 1]".into(),
                );
            }
            mesh_shader::models_value(&values)
        }
        Op::SeparateMatrix => {
            sockets::components(&ENTRIES, values.iter().map(|m| m.to_cols_array()))
        }
        Op::TransposeMatrices => output(values.into_iter().map(DMat4::transpose)),
        Op::MatrixDeterminants => numbers(values.iter().map(determinant), Unit::Number),
        Op::InvertMatrices => {
            let mut invertible = Vec::with_capacity(n);
            // A residual pivot during elimination can make dependent columns
            // look invertible. Use the fixed-size cofactor inverse here.
            let matrices = output(values.iter().map(|m| {
                let inverse =
                    nalgebra::Matrix4::from_column_slice(&m.to_cols_array()).try_inverse();
                invertible.push(inverse.is_some());
                inverse.map_or(DMat4::IDENTITY, |v| {
                    let inv = DMat4::from_cols_array_2d(&v.into());
                    // Cofactor scaling may round det * (1/det) away from
                    // one. Preserve the exact affine row for instance reuse.
                    if affine(m) {
                        DMat4::from_affine_rows(inv.to_affine_rows())
                    } else {
                        inv
                    }
                })
            }))?;
            Ok(Value::record([
                ("matrices", matrices),
                ("invertible", topology::flags(invertible)),
            ]))
        }
        Op::SeparateTransforms => {
            let parts = values
                .into_iter()
                .map(factorization::decompose)
                .collect::<Result<Vec<_>, _>>()?;
            Ok(Value::record([
                (
                    "translations",
                    sockets::vectors(parts.iter().map(|p| p.0.to_array()), Unit::Number)?,
                ),
                (
                    "rotations",
                    sockets::vectors(parts.iter().map(|p| p.1.to_array()), Unit::Number)?,
                ),
                (
                    "scales",
                    sockets::vectors(parts.iter().map(|p| p.2.to_array()), Unit::Number)?,
                ),
            ]))
        }
        Op::MatrixSvdFields => {
            let parts = values
                .into_iter()
                .map(factorization::svd)
                .collect::<Result<Vec<_>, _>>()?;
            Ok(Value::record([
                ("u", output(parts.iter().map(|p| p.0))?),
                (
                    "s",
                    sockets::vectors(parts.iter().map(|p| p.1.to_array()), Unit::Number)?,
                ),
                ("v", output(parts.iter().map(|p| p.2))?),
            ]))
        }
        Op::TransformDirections | Op::TransformPoints | Op::ProjectPoints => {
            let direction = op == Op::TransformDirections;
            let input = sockets::directions(
                a,
                if direction { "vectors" } else { "points" },
                n,
                DVec3::ZERO,
            )?;
            sockets::vectors(
                values.into_iter().zip(input).map(|(matrix, v)| {
                    let p = matrix * v.extend(if direction { 0. } else { 1. });
                    let point = if op != Op::ProjectPoints {
                        p.truncate()
                    } else if p.w == 0. {
                        DVec3::ZERO
                    } else {
                        p.truncate() / p.w.abs()
                    };
                    point.to_array()
                }),
                Unit::Number,
            )
        }
        _ => unreachable!(),
    }
}
