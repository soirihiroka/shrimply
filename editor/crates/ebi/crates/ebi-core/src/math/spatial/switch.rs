//! Stable symbolic menu keys and typed choices. Lists are ordinary values
//! unless the caller explicitly supplies one field per input socket.
use super::*;
use crate::List;
use std::collections::BTreeMap;

fn selector(op: Op) -> (&'static str, Type) {
    match op {
        Op::Switch => ("condition", Type::Bool),
        Op::IndexSwitch => ("index", NUM),
        Op::MenuSwitch => ("menu", Type::String),
        Op::Menu => ("value", Type::String),
        _ => unreachable!(),
    }
}

pub(super) fn signature(op: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    let (name, ty) = selector(op);
    let mut args = vec![(name, strands::field_type(ty), true)];
    if op == Op::Menu {
        return (args, Type::Unknown);
    }
    if op == Op::Switch {
        args.extend([
            ("if_false", Type::Unknown, true),
            ("if_true", Type::Unknown, true),
        ]);
    } else {
        let items = if op == Op::IndexSwitch {
            Type::list(Type::Unknown)
        } else {
            Type::Unknown
        };
        args.extend([("items", items, true), ("default", Type::Unknown, false)]);
    }
    args.push(("layout", Type::string_choices(["values", "fields"]), false));
    (args, Type::Unknown)
}

fn items_type(op: Op, args: &BTreeMap<String, Type>, fields: bool) -> Result<Type, String> {
    let mut item = Type::Unknown;
    let mut add = |ty: &Type| -> Result<(), String> {
        let ty = ty.clone().widen_literals();
        item = item
            .join_list_lengths(&ty)
            .ok_or("switch choices and default must have the same type")?;
        Ok(())
    };
    let mut branch = |ty: &Type| {
        if !fields {
            return add(ty);
        }
        let Type::List(inner, _) = ty else {
            return Err("expected one list per switch input for fields layout".into());
        };
        add(inner)
    };
    match op {
        Op::Switch => {
            branch(&args["if_false"])?;
            branch(&args["if_true"])?;
        }
        Op::IndexSwitch => {
            let Type::List(ty, _) = &args["items"] else {
                return Err("expected a list of switch items".into());
            };
            if **ty != Type::Unknown {
                branch(ty)?;
            }
        }
        Op::MenuSwitch => {
            let Type::Record(items) = &args["items"] else {
                return Err("expected a record of menu items".into());
            };
            for value in items.values() {
                branch(value)?;
            }
        }
        _ => unreachable!(),
    }
    if let Some(default) = args.get("default") {
        add(default)?;
    }
    if item == Type::Unknown {
        return Err("empty switch needs a typed default".into());
    }
    Ok(item)
}

pub(super) fn checked_result(op: Op, args: &BTreeMap<String, Type>) -> Result<Type, String> {
    let rows = match &args[selector(op).0] {
        Type::List(_, count) => Some(*count),
        _ => None,
    };
    let shape = |ty: Type| match rows {
        None => ty,
        Some(n) => Type::List(Box::new(ty), n),
    };
    if op == Op::Menu {
        return Ok(shape(Type::String));
    }
    let fields = match args.get("layout") {
        None => false,
        Some(Type::StringLiteral(s)) if &**s == "fields" => true,
        Some(Type::StringLiteral(s)) if &**s == "values" => false,
        _ => return Err("switch layout must be a literal values or fields".into()),
    };
    if fields && rows.is_none() {
        return Err("fields layout requires a list of selectors".into());
    }
    let result = shape(items_type(op, args, fields)?);
    if op == Op::MenuSwitch
        && let Type::Record(items) = &args["items"]
    {
        let selected = Type::record(items.keys().map(|k| (k.clone(), shape(Type::Bool))));
        return Ok(Type::record([("value", result), ("selected", selected)]));
    }
    Ok(result)
}

fn menu_key(value: &Value) -> Result<&str, String> {
    let key = value.string()?;
    if key.is_empty() {
        return Err("menu keys must be nonempty".into());
    }
    Ok(key)
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let input = a.req(selector(op).0)?;
    let many = matches!(input, Value::List(_));
    let n = if many { input.list()?.len() } else { 1 };
    let m = match op {
        Op::Switch => 2,
        Op::IndexSwitch => a.list("items")?.len(),
        Op::MenuSwitch => a.fields("items")?.len(),
        Op::Menu => 0,
        _ => unreachable!(),
    };
    if n > MAX_POINTS || m > MAX_POINTS {
        return Err("switch exceeds field or item limit".into());
    }
    let masks = if op == Op::MenuSwitch { m * n } else { 0 };
    reserve(NativeCost {
        work: 16 * (n + m) + masks,
        bytes: (n + m) * 32,
        ..point_cost(n + m + masks)
    })?;
    let row = |i: usize| match input {
        Value::List(list) => &list[i],
        _ => input,
    };
    if op == Op::Menu {
        for i in 0..n {
            menu_key(row(i))?;
        }
        return Ok(input.clone());
    }
    let fields = a.str_or("layout", "values")? == "fields";
    let types = a.map.iter().map(|(key, v)| (key.clone(), v.ty())).collect();
    let ty = items_type(op, &types, fields)?;
    let mut keys = Vec::new();
    let choices: Vec<_> = match op {
        Op::Switch => vec![a.req("if_false")?, a.req("if_true")?],
        Op::IndexSwitch => a.list("items")?.iter().collect(),
        Op::MenuSwitch => a
            .fields("items")?
            .iter()
            .map(|(name, v)| {
                keys.push(name.as_str());
                v
            })
            .collect(),
        _ => unreachable!(),
    };
    if fields
        && (!many
            || choices
                .iter()
                .any(|v| !matches!(v, Value::List(xs) if xs.len() == n)))
    {
        return Err("every switch field must match the selector list length".into());
    }
    let mut fallback = a.get("default").cloned();
    let mut selections = Vec::new();
    let mut output = Vec::with_capacity(n);
    for i in 0..n {
        let index = match op {
            Op::Switch => Some(usize::from(row(i).boolean()?)),
            Op::IndexSwitch => usize::try_from(elements::signed(row(i))?).ok(),
            Op::MenuSwitch => {
                let id = keys.binary_search(&menu_key(row(i))?).ok();
                selections.push(id);
                id
            }
            _ => unreachable!(),
        };
        let value = match index.and_then(|k| choices.get(k)) {
            Some(choice) if fields => &choice.list()?[i],
            Some(choice) => *choice,
            None => match &fallback {
                Some(value) => value,
                None => fallback.insert(lookup::default_value(&ty)?),
            },
        };
        output.push(value.clone());
    }
    let result = |ty, mut values: Vec<Value>| {
        if many {
            Value::List(List::typed(ty, values))
        } else {
            values.pop().unwrap()
        }
    };
    let value = result(ty, output);
    if op != Op::MenuSwitch {
        return Ok(value);
    }
    let selected = Value::record(keys.into_iter().enumerate().map(|(i, name)| {
        let flags = selections
            .iter()
            .map(|id| Value::Bool(*id == Some(i)))
            .collect();
        (name, result(Type::Bool, flags))
    }));
    Ok(Value::record([("value", value), ("selected", selected)]))
}
