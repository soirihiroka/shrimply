//! Field sockets broadcast constants. A single XYZ or RGBA value is itself
//! a flat numeric list, whereas a column of tuples has an outer row axis.
use super::*;

pub(super) fn tuple_len(value: &Value) -> Result<Option<usize>, String> {
    if matches!(value, Value::Color(_)) {
        return Ok(None);
    }
    let rows = value.list()?;
    Ok((!rows.iter().next().is_some_and(|x| x.number().is_ok())).then_some(rows.len()))
}

#[derive(Clone, Copy)]
pub(super) enum Shape {
    Scalar,
    Tuple,
    Matrix,
}
fn column_len(value: &Value, rank: Shape) -> Result<Option<usize>, String> {
    match rank {
        Shape::Scalar => Ok(value.list().ok().map(|v| v.len())),
        Shape::Tuple => tuple_len(value),
        Shape::Matrix => {
            let rows = value.list()?;
            if let Some(first) = rows.iter().next()
                && tuple_len(first)?.is_none()
            {
                return Ok(None);
            }
            Ok(Some(rows.len()))
        }
    }
}

pub(super) fn vectors<const N: usize>(
    rows: impl Iterator<Item = [f64; N]>,
    unit: Unit,
) -> Result<Value, String> {
    let values = rows
        .map(|row| numbers(row, unit))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Value::List(crate::List::typed(
        Type::vec(Type::num(unit), N),
        values,
    )))
}

pub(super) fn directions(
    a: Args<'_>,
    key: &str,
    n: usize,
    default: DVec3,
) -> Result<Vec<DVec3>, String> {
    read(a, key, n, default, Shape::Tuple, |v| {
        read_vector(v, Unit::Number).map(DVec3::from_array)
    })
}

pub(super) fn count(a: Args<'_>, scalars: &[&str], tuples: &[&str]) -> Result<usize, String> {
    count_inputs(a, scalars, tuples, &[])
}

pub(super) fn count_inputs(
    a: Args<'_>,
    scalars: &[&str],
    tuples: &[&str],
    matrices: &[&str],
) -> Result<usize, String> {
    let mut rows = None;
    for (name, rank) in scalars
        .iter()
        .map(|k| (k, Shape::Scalar))
        .chain(tuples.iter().map(|k| (k, Shape::Tuple)))
        .chain(matrices.iter().map(|k| (k, Shape::Matrix)))
    {
        let Some(value) = a.opt(name) else {
            continue;
        };
        if let Some(n) = column_len(value, rank)? {
            if n > MAX_POINTS {
                return Err(format!("{name} exceeds the {MAX_POINTS} row limit"));
            }
            if let Some(expected) = rows
                && expected != n
            {
                return Err(format!("expected {expected} rows for {name}, got {n}"));
            }
            rows = Some(n);
        }
    }
    Ok(rows.unwrap_or(1))
}

pub(super) fn read<T: Copy>(
    a: Args<'_>,
    key: &str,
    n: usize,
    default: T,
    rank: Shape,
    parse: impl Fn(&Value) -> Result<T, String>,
) -> Result<Vec<T>, String> {
    let Some(value) = a.opt(key) else {
        return Ok(vec![default; n]);
    };
    match column_len(value, rank)? {
        None => Ok(vec![parse(value)?; n]),
        Some(m) if m == n => value.list()?.iter().map(parse).collect(),
        _ => Err(format!("expected one {key} value per row")),
    }
}

// Scalars are expressed in multiples of a user-selected unit. Keep the
// division in f64 until the component fits the numeric field's f32 range.
pub(super) fn xyz(
    a: Args<'_>,
    name: &str,
    n: usize,
    default: [f32; 3],
    unit: Unit,
    scale: f64,
) -> Result<Vec<[f32; 3]>, String> {
    let read = |v: &Value| {
        let p = read_vector::<3>(v, unit)?.map(|x| (x / scale) as f32);
        if !p.iter().all(|v| v.is_finite()) {
            return Err(format!("expected finite {name}"));
        }
        Ok(p)
    };
    self::read(a, name, n, default, Shape::Tuple, read)
}

pub(super) fn components<const N: usize>(
    names: &[&str; N],
    rows: impl Iterator<Item = [f64; N]> + Clone,
) -> Result<Value, String> {
    let mut fields = Vec::with_capacity(N);
    for (i, &key) in names.iter().enumerate() {
        fields.push((key, numbers(rows.clone().map(|row| row[i]), Unit::Number)?));
    }
    Ok(Value::record(fields))
}
