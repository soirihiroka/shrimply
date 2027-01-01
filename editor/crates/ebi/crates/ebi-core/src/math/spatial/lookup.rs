//! Evaluate a captured field or a set of aligned fields with one signed index map.
use super::*;
use crate::{List, ListLength::Exact};
use std::collections::BTreeMap;

pub(super) fn signature(op: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    let mut params = match op {
        Op::EvaluateAtIndex => vec![
            ("values", Type::Unknown, false),
            ("indices", strands::field_type(NUM), false),
            ("fields", Type::Unknown, false),
        ],
        Op::Gather => vec![
            ("values", Type::Unknown, false),
            ("indices", strands::field_type(NUM), true),
            ("clamp", Type::Bool, false),
            ("fallback", Type::Unknown, false),
            ("fields", Type::Unknown, false),
        ],
        Op::FieldToList => vec![("fields", Type::Unknown, true), ("count", NUM, false)],
        _ => unreachable!(),
    };
    params.extend([
        ("geometry", Type::Unknown, false),
        ("domain", Type::string_choices(context::DOMAINS), false),
    ]);
    (params, Type::Unknown)
}

pub(super) fn checked_result(op: Op, args: &BTreeMap<String, Type>) -> Result<Type, String> {
    let captured = context::checked_field_context(args)?;
    if captured && args.contains_key("count") {
        return Err("geometry determines the list count".into());
    }
    let sample = op == Op::Gather;
    let size = match (sample, args.get("indices")) {
        (true, Some(Type::List(_, size))) => *size,
        (true, _) if captured => Exact(1),
        (true, _) => return Err("expected an index list".into()),
        _ => crate::ListLength::Unknown,
    };
    let column = |ty: &Type| -> Result<Type, String> {
        let item = match ty {
            Type::List(item, _) => item.as_ref(),
            constant if captured || op == Op::FieldToList => constant,
            _ => return Err("expected a list of values".into()),
        };
        let mut item = if sample && !captured {
            item.clone()
        } else {
            item.clone().widen_literals()
        };
        if let Some(default) = args.get("fallback") {
            if item == Type::Unknown {
                item = default.clone();
            } else if !item.accepts(default) {
                return Err(format!("expected fallback of type {item}"));
            }
        }
        Ok(Type::List(Box::new(item), size))
    };
    let (name, ty) = match (args.get("values"), args.get("fields")) {
        (Some(values), None) => ("values", column(values)?),
        (None, Some(Type::Record(fields))) if !fields.is_empty() => {
            if args.contains_key("fallback") {
                return Err("fallback requires values".into());
            }
            let mut columns = BTreeMap::new();
            for (name, field) in fields {
                columns.insert(name.clone(), column(field)?);
            }
            ("fields", Type::Record(columns))
        }
        _ => return Err("supply a nonempty record of fields or a single list of values".into()),
    };
    Ok(if op == Op::EvaluateAtIndex {
        Type::record([(name, ty), ("valid", Type::list(Type::Bool))])
    } else {
        ty
    })
}

// Blender's invalid quaternion and matrix results are zero, not identity.
// Restrict nested defaults to fixed-size vectors and matrices.
pub(super) fn default_value(item: &Type) -> Result<Value, String> {
    if let Some(unit) = item.numeric_unit() {
        return Ok(Value::num(0.into(), unit));
    }
    match item {
        Type::String | Type::StringLiteral(_) => Ok(Value::String("".into())),
        Type::Option(_) => Ok(Value::None),
        Type::List(component, Exact(n @ 2..=4))
            if component.numeric_unit().is_some()
                || *n == 4
                    && matches!(component.as_ref(), Type::List(v, Exact(3 | 4)) if v.numeric_unit().is_some()) =>
        {
            Ok(Value::List(List::typed(
                *component.clone(),
                vec![default_value(component)?; *n],
            )))
        }
        _ => attributes::Kind::infer(item).map(attributes::Kind::zero),
    }
}

pub(super) fn lookup(
    values: &List,
    indices: &[usize],
    fallback: Option<&Value>,
) -> Result<Value, String> {
    gather(&values.element_type, indices, fallback, |i| values.get(i))
}

// A constant field is a virtual column. Its input domain can be large even
// when the query asks for only one value.
fn gather<'a>(
    item: &Type,
    indices: &[usize],
    fallback: Option<&Value>,
    get: impl Fn(usize) -> Option<&'a Value>,
) -> Result<Value, String> {
    let mut default = fallback.cloned();
    let mut result = Vec::with_capacity(indices.len());
    for &index in indices {
        if let Some(value) = get(index) {
            result.push(value.clone());
        } else {
            let missing = match &default {
                Some(v) => v,
                None => default.insert(default_value(item)?),
            };
            result.push(missing.clone());
        }
    }
    let ty = if *item == Type::Unknown
        && let Some(default) = default
    {
        default.ty()
    } else {
        item.clone()
    };
    Ok(Value::List(List::typed(ty, result)))
}

fn materialize(
    a: Args<'_>,
    domain: Option<usize>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let count = match domain {
        Some(n) => n,
        None => curves::count(a, "count", 1, 0)?,
    };
    let columns = a.fields("fields")?;
    if count > MAX_POINTS || columns.is_empty() {
        return Err("expected fields and a bounded list count".into());
    }
    reserve(point_cost(columns.len().saturating_mul(count + 1)))?;
    let mut result = OrdMap::new();
    for (key, field) in columns {
        let list = match field {
            Value::List(values) => {
                if domain.is_some() && values.len() != count {
                    return Err(format!("expected {count} values for fields.{key}"));
                }
                if values.len() < count {
                    return Err(format!("fields.{key} requires at least {count} rows"));
                }
                let mut list = values.clone();
                if list.len() > count {
                    list.values.split_off(count);
                }
                list
            }
            value => List::typed(value.ty(), vec![value.clone(); count]),
        };
        result.insert(key.clone(), Value::List(list));
    }
    Ok(Value::Record(result))
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let domain = if a.get("geometry").is_some() {
        Some(context::field_count(a, &mut reserve)?)
    } else {
        None
    };
    if op == Op::FieldToList {
        return materialize(a, domain, reserve);
    }
    let values = a.get("values");
    let fields = a.get("fields").map(Value::fields).transpose()?;
    let n = match domain {
        Some(n) => n,
        None => values
            .or_else(|| fields?.values().next())
            .ok_or("expected a field list")?
            .list()?
            .len(),
    };
    let query = a.opt("indices");
    let count = match query {
        Some(Value::List(ids)) => ids.len(),
        _ => 1,
    };
    if count > MAX_POINTS {
        return Err("too many field queries".into());
    }
    let sample = op == Op::Gather;
    let legacy = sample && domain.is_none();
    let clamp = a.bool_or("clamp", false)?;
    let fallback = a.get("fallback");
    if clamp && fallback.is_some() {
        return Err("choose clamping or a fallback".into());
    }
    let width =
        usize::from(!sample) + usize::from(values.is_some()) + fields.map_or(0, |f| f.len());
    reserve(NativeCost {
        bytes: count * size_of::<usize>(),
        ..point_cost(width.saturating_mul(count + 1))
    })?;
    let index = |v: &Value| -> Result<usize, String> {
        let i = if legacy {
            super::super::integer_i64(v.number()?.value).ok_or("expected an integer index")?
        } else {
            i64::from(elements::signed(v)?)
        };
        let row = if clamp && n > 0 {
            i.clamp(0, n as i64 - 1) as usize
        } else {
            usize::try_from(i).unwrap_or(usize::MAX)
        };
        if legacy && row >= n && fallback.is_none() {
            return Err("field index out of bounds".into());
        }
        Ok(row)
    };
    let map = match query {
        Some(Value::List(ids)) => ids.iter().map(index).collect::<Result<Vec<_>, _>>()?,
        Some(v) => vec![index(v)?],
        None => vec![0],
    };
    let read = |field: &Value, missing: Option<&Value>| -> Result<Value, String> {
        if let Value::List(list) = field {
            if list.len() != n {
                return Err(format!("expected {n} values per field"));
            }
            lookup(list, &map, missing)
        } else if domain.is_some() {
            gather(&field.ty(), &map, missing, |i| (i < n).then_some(field))
        } else {
            Err("expected a list of values".into())
        }
    };
    let mut out = Vec::new();
    if let Some(values) = values {
        let column = read(values, fallback)?;
        if sample {
            return Ok(column);
        }
        out.push(("values", column));
    }
    if let Some(fields) = fields {
        let mut columns = OrdMap::new();
        for (key, field) in fields {
            columns.insert(key.clone(), read(field, None)?);
        }
        let columns = Value::Record(columns);
        if sample {
            return Ok(columns);
        }
        out.push(("fields", columns));
    }
    out.push(("valid", topology::flags(map.iter().map(|&i| i < n))));
    Ok(Value::record(out))
}
