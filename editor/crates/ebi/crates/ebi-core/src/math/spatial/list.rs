//! Typed list nodes keep element values and optional side columns in lockstep.
use super::*;
use crate::List;
use std::collections::BTreeMap;

pub(super) fn signature(op: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    let list = Type::list(Type::Unknown);
    let mut inputs = vec![("values", list.clone(), op != Op::CombineList)];
    match op {
        Op::FilterList => inputs.push(("selection", selection_type(), false)),
        Op::SortList => inputs.extend([
            ("weights", strands::field_type(NUM), false),
            ("groups", strands::field_type(NUM), false),
            ("selection", selection_type(), false),
            ("reverse", Type::Bool, false),
        ]),
        Op::GetListItem => inputs.extend([
            ("indices", strands::field_type(NUM), false),
            ("fallback", Type::Unknown, false),
        ]),
        Op::CombineList => inputs.push(("lists", Type::list(list), false)),
        _ => unreachable!(),
    }
    inputs.push(("fields", Type::Unknown, false));
    (inputs, Type::Unknown)
}

fn item_type<'a>(values: Option<&'a Type>, lists: Option<&'a Type>) -> Result<&'a Type, String> {
    match (values, lists) {
        (Some(Type::List(item, _)), None) => Ok(item),
        (None, Some(Type::List(list, _))) => match list.as_ref() {
            Type::List(item, _) => Ok(item),
            Type::Unknown => Ok(list),
            _ => Err("expected lists of the same element type".into()),
        },
        _ => Err("supply exactly one of values or lists".into()),
    }
}

pub(super) fn checked_result(op: Op, args: &BTreeMap<String, Type>) -> Result<Type, String> {
    let mut item = item_type(args.get("values"), args.get("lists"))?
        .clone()
        .widen_literals();
    if let Some(default) = args.get("fallback") {
        if item == Type::Unknown {
            item = default.clone().widen_literals();
        } else if !item.accepts(default) {
            return Err("fallback must match list element type".into());
        }
    }
    let mut out = vec![("values", Type::list(item))];
    if op == Op::GetListItem {
        out.push(("valid", Type::list(Type::Bool)));
    } else {
        out.push(("indices", Type::list(NUM)));
    }
    if let Some(fields) = args.get("fields") {
        out.push((
            "fields",
            Type::Record(elements::field_record("fields", fields)?),
        ));
    }
    let result = Type::record(out);
    Ok(if op == Op::FilterList {
        Type::record([("selection", result.clone()), ("inverted", result)])
    } else {
        result
    })
}

// Sharing the element transforms keeps group/tie order, masks, budgets,
// source indices and arbitrary field records identical to the geometry nodes.
fn reorder(
    op: Op,
    a: Args<'_>,
    reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let mut args = a.map.clone();
    let values = args.remove("values").ok_or("expected list values")?;
    args.insert("elements".into(), values);
    // A scalar key is constant across all rows. Avoid expanding it to a list.
    for name in ["groups", "weights"] {
        if let Some(key) = a.opt(name)
            && !matches!(key, Value::List(_))
        {
            if name == "groups" {
                elements::signed(key)?;
            } else {
                key.number()?;
            }
            args.remove(name);
        }
    }
    let filter = op == Op::FilterList;
    let operation = if filter {
        Op::SeparateGeometry
    } else {
        Op::SortElements
    };
    let result = elements::evaluate(operation, Args::new(&args), reserve)?;
    let adapt = |part: &Value| -> Result<Value, String> {
        let mut output = part.fields()?.clone();
        let values = output.remove("elements").ok_or("missing list elements")?;
        output.insert("values".into(), values);
        Ok(Value::Record(output))
    };
    if filter {
        let parts = Args::new(result.fields()?);
        Ok(Value::record([
            ("selection", adapt(parts.req("selection")?)?),
            ("inverted", adapt(parts.req("inverted")?)?),
        ]))
    } else {
        adapt(&result)
    }
}

fn combine(
    a: Args<'_>,
    reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let rows = match (a.opt("values"), a.opt("lists")) {
        (Some(values), None) => values.clone(),
        (None, Some(Value::List(lists))) => {
            if lists.len() > MAX_POINTS {
                return Err("too many lists".into());
            }
            reserve(point_cost(lists.len()))?;
            let mut total = 0;
            for list in lists.iter() {
                let len = list.list()?.len();
                if len > MAX_POINTS - total {
                    return Err("combined list exceeds limit".into());
                }
                total += len;
            }
            reserve(point_cost(total))?;
            let ty = match lists.element_type.as_ref() {
                Type::List(item, _) => *item.clone(),
                Type::Unknown if lists.is_empty() => Type::Unknown,
                _ => return Err("expected lists of the same element type".into()),
            };
            let mut flat = Vec::with_capacity(total);
            for list in lists.iter() {
                flat.extend(list.list()?.iter().cloned());
            }
            Value::List(List::typed(ty, flat))
        }
        _ => return Err("supply exactly one of values or lists".into()),
    };
    let n = rows.list()?.len();
    if n > MAX_POINTS {
        return Err("combined list exceeds limit".into());
    }
    reserve(point_cost(n))?;
    let mut out = vec![("values", rows), ("indices", topology::indices(0..n))];
    if let Some(fields) = a.opt("fields") {
        elements::validate_columns(fields, "fields", n, reserve)?;
        out.push(("fields", fields.clone()));
    }
    Ok(Value::record(out))
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    match op {
        Op::FilterList | Op::SortList => reorder(op, a, reserve),
        Op::CombineList => combine(a, &mut reserve),
        Op::GetListItem => lookup::evaluate(op, a, reserve),
        _ => unreachable!(),
    }
}
