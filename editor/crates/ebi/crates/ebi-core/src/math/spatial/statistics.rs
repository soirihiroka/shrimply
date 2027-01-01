//! Grouped reductions and ordered scans on one geometry domain.
use super::{
    attributes::{Channels, Kind},
    *,
};
use panko::DVec4;
use std::collections::BTreeMap;

const STAT_NAMES: [&str; 9] = [
    "count",
    "sum",
    "mean",
    "median",
    "min",
    "max",
    "range",
    "variance",
    "standard_deviation",
];

fn result_type(name: &str, kind: Kind, unit: Option<Unit>) -> Type {
    match name {
        "count" => NUM,
        // Ebi has no squared-unit suffix. Variance uses squared base units.
        "variance" => kind.ty(),
        _ => kind.domain_ty(unit),
    }
}

// None denotes a matrix product. Numeric aggregates share the domain codec.
fn numeric(op: Op, item: &Type) -> Result<Option<(Kind, Option<Unit>)>, String> {
    if op == Op::Accumulate
        && matches!(item, Type::List(..))
        && matrices::matrix_type().accepts(item)
    {
        return Ok(None);
    }
    let (kind, unit) = Kind::domain(item)?;
    if matches!(kind, Kind::Color | Kind::Bool) {
        return Err("expected a numeric field".into());
    }
    Ok(Some((kind, unit)))
}

pub(super) fn signature(op: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    let arg = if op == Op::Statistics {
        ("selection", selection_type(), false)
    } else {
        ("groups", Type::list(NUM), false)
    };
    let mut params = vec![
        ("values", Type::Unknown, false),
        arg,
        ("geometry", Type::Unknown, false),
        ("domain", Type::string_choices(context::DOMAINS), false),
    ];
    if op == Op::Accumulate {
        params.push(("integer", Type::Bool, false));
    }
    (params, Type::Unknown)
}

pub(super) fn checked_result(op: Op, args: &BTreeMap<String, Type>) -> Result<Type, String> {
    let captured = context::checked_field_context(args)?;
    let item = match args.get("values") {
        Some(Type::List(t, _)) => t.as_ref(),
        Some(t) if captured && t.numeric_unit().is_some() => t,
        None if captured => &NUM,
        _ => return Err("expected a field list or geometry for a constant".into()),
    };
    let field = numeric(op, item)?;
    if op == Op::Accumulate {
        let ty = field.map_or_else(matrices::matrix_type, |(k, u)| k.domain_ty(u));
        if args.contains_key("integer") && ty != NUM {
            return Err("integer accumulation requires unitless scalar values".into());
        }
        return Ok(Type::record(
            ["leading", "trailing", "total"].map(|name| (name, Type::list(ty.clone()))),
        ));
    }
    let (kind, unit) = field.unwrap();
    Ok(Type::record(STAT_NAMES.map(|name| {
        let ty = result_type(name, kind, unit);
        (
            name,
            if op == Op::FieldStatistics {
                Type::list(ty)
            } else {
                ty
            },
        )
    })))
}

// Visit each group in domain order, even for noncommuting transforms.
fn scan<T: Copy>(
    a: Args<'_>,
    n: usize,
    identity: T,
    mut combine: impl FnMut(T, usize) -> Result<T, String>,
    encode: impl Fn(Vec<T>) -> Result<Value, String>,
) -> Result<Value, String> {
    let mut leading = Vec::with_capacity(n);
    let mut trailing = Vec::with_capacity(n);
    let mut step = |sum: &mut T, i| -> Result<(), String> {
        trailing.push(*sum);
        *sum = combine(*sum, i)?;
        leading.push(*sum);
        Ok(())
    };
    let total = if a.get("groups").is_some() {
        let ids = guides::groups(a, "groups", n)?;
        let mut sums = BTreeMap::new();
        for (i, &id) in ids.iter().enumerate() {
            step(sums.entry(id).or_insert(identity), i)?;
        }
        ids.iter().map(|id| sums[id]).collect()
    } else {
        let mut sum = identity;
        for i in 0..n {
            step(&mut sum, i)?;
        }
        vec![sum; n]
    };
    Ok(Value::record([
        ("leading", encode(leading)?),
        ("trailing", encode(trailing)?),
        ("total", encode(total)?),
    ]))
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let default = Value::scalar(u64::from(op == Op::Accumulate));
    let values = a.get("values").unwrap_or(&default);
    let size = if a.get("geometry").is_some() {
        Some(context::field_count(a, &mut reserve)?)
    } else {
        None
    };
    let (n, item) = match values {
        Value::List(list) => {
            if size.is_some_and(|n| list.len() != n) {
                return Err("expected one value for each element on the chosen domain".into());
            }
            (list.len(), list.element_type.as_ref().clone())
        }
        v => (size.ok_or("constant input requires geometry")?, v.ty()),
    };
    let at = |i: usize| match values {
        Value::List(list) => &list[i],
        v => v,
    };
    let field = numeric(op, &item)?;
    let width = field.map_or(16, |(k, _)| k.width());
    let columns = match op {
        Op::FieldStatistics => STAT_NAMES.len(),
        Op::Accumulate => 3,
        _ => 1,
    };
    let mut cost = point_cost(n.saturating_mul(columns * (width + 1)).div_ceil(4));
    cost.work = n.saturating_mul(24 * width);
    if op == Op::FieldStatistics || a.get("groups").is_some() {
        cost.work = cost
            .work
            .saturating_add(n.saturating_mul(1 + n.max(1).ilog2() as usize));
    }
    if op == Op::FieldStatistics {
        cost.bytes = n.saturating_mul(size_of::<[Value; 9]>() + size_of::<[Channels; 6]>());
    }
    reserve(cost)?;
    let Some((kind, unit)) = field else {
        return scan(
            a,
            n,
            DMat4::IDENTITY,
            |m, i| Ok(m * matrices::read(at(i))?),
            |rows| matrices::output(rows.into_iter()),
        );
    };
    if op == Op::Accumulate {
        if a.bool_or("integer", false)? {
            return scan(
                a,
                n,
                0_i32,
                |sum, i| Ok(sum.wrapping_add(elements::signed(at(i))?)),
                |rows| {
                    Ok(Value::List(crate::List::typed(
                        NUM,
                        rows.into_iter()
                            .map(|v| Value::scalar(i64::from(v)))
                            .collect(),
                    )))
                },
            );
        }
        return scan(
            a,
            n,
            DVec4::ZERO,
            |sum, i| Ok(sum + DVec4::from_array(kind.channels(at(i))?)),
            |rows| kind.encode_domain(rows.into_iter().map(|v| v.to_array()), unit),
        );
    }
    let mut values = match values {
        Value::List(list) => kind.decode_rows(list)?,
        v => vec![kind.channels(v)?; n],
    };
    if op == Op::FieldStatistics {
        let ids = guides::groups(a, "groups", values.len())?;
        let mut source = vec![0; values.len()];
        let mut rows = Vec::new();
        let mut buffer = Vec::new();
        for indices in guides::group_indices(&ids, &[]) {
            buffer.clear();
            for i in indices {
                source[i] = rows.len();
                buffer.push(values[i]);
            }
            rows.push(statistics(kind, unit, &mut buffer)?);
        }
        return Ok(Value::record(STAT_NAMES.into_iter().enumerate().map(
            |(k, name)| {
                let items = source.iter().map(|&i| rows[i][k].clone()).collect();
                let ty = result_type(name, kind, unit);
                (name, Value::List(crate::List::typed(ty, items)))
            },
        )));
    }
    let mut selected = topology::mask(a, values.len())?.into_iter();
    values.retain(|_| selected.next().unwrap());
    Ok(Value::record(STAT_NAMES.into_iter().zip(statistics(
        kind,
        unit,
        &mut values,
    )?)))
}

fn statistics(
    kind: Kind,
    unit: Option<Unit>,
    values: &mut [Channels],
) -> Result<[Value; 9], String> {
    let n = values.len();
    // Select medians only after the sums. An in-place partition of one
    // channel must never change the summation order of another.
    let rows = || values.iter().copied().map(DVec4::from_array);
    let sum = rows().sum::<DVec4>();
    let divisor = n.max(1) as f64;
    let mean = sum / divisor;
    let variance = rows()
        .map(|v| {
            let d = v - mean;
            d * d
        })
        .sum::<DVec4>()
        / divisor;
    let mut minimum = DVec4::ZERO;
    let mut maximum = DVec4::ZERO;
    let mut median = DVec4::ZERO;
    if n != 0 {
        for axis in 0..kind.width() {
            let (lower, mid, upper) =
                values.select_nth_unstable_by(n / 2, |x, y| x[axis].total_cmp(&y[axis]));
            let center = mid[axis];
            median[axis] = if n.is_multiple_of(2) {
                let left = lower
                    .iter()
                    .map(|x| x[axis])
                    .fold(f64::NEG_INFINITY, f64::max);
                (left + center) * 0.5
            } else {
                center
            };
            minimum[axis] = lower.iter().map(|x| x[axis]).fold(center, f64::min);
            maximum[axis] = upper.iter().map(|x| x[axis]).fold(center, f64::max);
        }
    }
    let encode = |v: DVec4| kind.domain_value(v.to_array(), unit);
    Ok([
        Value::scalar(n as u64),
        encode(sum)?,
        encode(mean)?,
        encode(median)?,
        encode(minimum)?,
        encode(maximum)?,
        encode(maximum - minimum)?,
        kind.value(variance.to_array())?,
        encode(variance.to_array().map(f64::sqrt).into())?,
    ])
}
