//! Deterministic fields keyed by persistent IDs, independent of evaluation order.
use super::*;
use texture::{float_hash, hash};

pub(super) fn signature(op: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    let scalar = strands::field_type(NUM);
    let vector = Type::vec(NUM, 3);
    let seeds = ("seed", scalar.clone(), false);
    if op == Op::HashValue {
        let columns = Type::union_of(
            [
                NUM,
                vector,
                Type::Color,
                Type::String,
                Type::vec(NUM, 4),
                Type::vec(Type::vec(NUM, 4), 4),
            ]
            .map(Type::list),
        );
        return (
            vec![
                ("values", columns, true),
                (
                    "kind",
                    Type::string_choices([
                        "int", "float", "vector", "color", "string", "rotation", "matrix",
                    ]),
                    false,
                ),
                seeds,
            ],
            Type::list(NUM),
        );
    }
    let mut args = vec![("ids", Type::list(NUM), true), seeds];
    let item = match op {
        Op::RandomBool => {
            args.push(("probability", scalar, false));
            Type::Bool
        }
        Op::RandomVector | Op::RandomFloat | Op::RandomInt => {
            let t = if op == Op::RandomVector { vector } else { NUM };
            args.extend(["min", "max"].map(|k| (k, strands::field_type(t.clone()), false)));
            t
        }
        _ => unreachable!(),
    };
    (args, Type::list(item))
}

fn key(v: &Value, kind: &str) -> Result<u32, String> {
    Ok(match kind {
        "int" => elements::hash_one(elements::signed(v)?) as u32,
        "float" => float_hash(&[guides::scalar(v)? as f32]),
        "vector" => float_hash(&read_vector::<3>(v, Unit::Number)?.map(|x| x as f32)),
        // A linear tuple preserves the exact channel bits of an upstream field.
        "color" if matches!(v, Value::List(_)) => {
            float_hash(&read_vector::<4>(v, Unit::Number)?.map(|x| x as f32))
        }
        "color" => float_hash(&attributes::Kind::Color.channels(v)?.map(|x| x as f32)),
        "string" => v
            .string()?
            .bytes()
            .take_while(|&c| c != 0)
            .fold(0u32, |k, b| k.wrapping_mul(37).wrapping_add(u32::from(b))),
        "rotation" => {
            let mut q = read_vector::<4>(v, Unit::Number)?.map(|x| x as f32);
            q.rotate_right(1);
            float_hash(&q)
        }
        "matrix" => hash(
            &matrices::read(v)?
                .to_cols_array_2d()
                .map(|col| float_hash(&col.map(|x| x as f32))),
        ),
        _ => return Err("invalid hash kind".into()),
    })
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let rows = a.list(if op == Op::HashValue { "values" } else { "ids" })?;
    let n = rows.len();
    if n > MAX_POINTS {
        return Err(format!("field exceeds {MAX_POINTS} rows"));
    }
    reserve(NativeCost {
        work: n * 256,
        bytes: n * 48,
        ..point_cost(n)
    })?;
    let integers = |name: &'static str, default| {
        strands::profile_field(a, (n, n), name, default, elements::signed)
    };
    let seeds = integers("seed", 0)?;
    let mut out = Vec::with_capacity(n);
    if op == Op::HashValue {
        let kind = a.str_or("kind", "int")?;
        if kind == "string" {
            let bytes = rows
                .iter()
                .try_fold(0usize, |n, v| v.string().map(|s| n.saturating_add(s.len())))?;
            reserve(NativeCost {
                work: bytes,
                bytes: 0,
                output_bytes: 0,
            })?;
        }
        for (i, v) in rows.iter().enumerate() {
            let id = elements::hash_pair(key(v, kind)? as i32, seeds(i, i));
            out.push(Value::scalar(i64::from(id)));
        }
        return Ok(Value::List(crate::List::typed(NUM, out)));
    }
    let ids = rows
        .iter()
        .enumerate()
        .map(|(i, v)| Ok::<_, String>((i, elements::signed(v)?, seeds(i, i))));
    let fraction = |x: i32| x as u32 as f32 / u32::MAX as f32;
    let mix = |min: f32, max: f32, t: f32| min + (max - min) * t;
    let ty = match op {
        Op::RandomBool => {
            let p = texture::field(&a, "probability", n, 0.5)?;
            for row in ids {
                let (i, id, s) = row?;
                out.push(Value::Bool(fraction(elements::hash_pair(id, s)) <= p[i]));
            }
            Type::Bool
        }
        Op::RandomInt => {
            let low = integers("min", 0)?;
            let high = integers("max", 100)?;
            for row in ids {
                let (i, id, s) = row?;
                let (x, y) = (low(i, i), high(i, i));
                let lo = i64::from(x.min(y));
                let range = i64::from(x.max(y)) - lo + 1;
                let pick = i64::from(elements::hash_pair(id, s) as u32) % range;
                out.push(Value::scalar(lo + pick));
            }
            NUM
        }
        Op::RandomFloat => {
            let low = texture::field(&a, "min", n, 0.)?;
            let high = texture::field(&a, "max", n, 1.)?;
            for row in ids {
                let (i, id, s) = row?;
                let x = mix(low[i], high[i], fraction(elements::hash_pair(s, id)));
                out.push(Value::scalar(super::super::from_visual_f64(f64::from(x))?));
            }
            NUM
        }
        Op::RandomVector => {
            let low = texture::vectors(a, "min", n, [0.; 3])?;
            let high = texture::vectors(a, "max", n, [1.; 3])?;
            for row in ids {
                let (i, id, s) = row?;
                out.push(numbers(
                    (0..3).map(|k| {
                        f64::from(mix(
                            low[i][k],
                            high[i][k],
                            fraction(elements::hash_triple(s, id, k as i32)),
                        ))
                    }),
                    Unit::Number,
                )?);
            }
            Type::vec(NUM, 3)
        }
        _ => unreachable!(),
    };
    Ok(Value::List(crate::List::typed(ty, out)))
}
