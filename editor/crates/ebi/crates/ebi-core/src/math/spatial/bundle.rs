//! Compile-time record shapes follow the same edits as persistent runtime records.
use super::*;
use std::collections::BTreeMap;

pub(super) fn signature(op: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    let mut args = vec![("bundle", Type::Unknown, true)];
    match op {
        Op::JoinBundle => args.push(("other", Type::Unknown, true)),
        Op::StoreBundle | Op::GetBundle => {
            args.push(("path", Type::String, true));
            if op == Op::StoreBundle {
                args.push(("item", Type::Unknown, true))
            }
        }
        Op::BundlePaths => {
            args.push(("pattern", Type::String, false));
            args.push((
                "kind",
                Type::string_choices([
                    "all", "record", "list", "number", "length", "angle", "color", "string", "bool",
                ]),
                false,
            ));
            return (args, Type::list(Type::String));
        }
        _ => unreachable!(),
    }
    (args, Type::Unknown)
}

const MAX_DEPTH: usize = 32;

// Type uses BTreeMap, Value uses a shared imbl map.
macro_rules! record_ops {
    ($fn:ident,$t:ident) => {
        fn $fn(
            bundle: &$t,
            other: Option<&$t>,
            path: Option<&str>,
            item: Option<&$t>,
        ) -> Result<$t, String> {
            let $t::Record(fields) = bundle else {
                return Err("expected a record bundle".into());
            };
            if let Some(other) = other {
                let $t::Record(extra) = other else {
                    return Err("expected a second record bundle".into());
                };
                let mut out = extra.clone();
                out.extend(fields.iter().map(|(k, v)| (k.clone(), v.clone())));
                return Ok($t::Record(out));
            }
            let path = path.ok_or("expected a literal bundle path")?;
            if path.split('/').take(MAX_DEPTH + 1).count() > MAX_DEPTH
                || path.split('/').any(str::is_empty)
            {
                return Err("invalid or excessively deep bundle path".into());
            }
            if let Some(value) = item {
                let mut out = fields.clone();
                let mut node = &mut out;
                let mut keys = path.split('/').peekable();
                while let Some(key) = keys.next() {
                    if keys.peek().is_none() {
                        node.insert(key.to_owned(), value.clone());
                        break;
                    }
                    let $t::Record(child) = node
                        .entry(key.to_owned())
                        .or_insert_with(|| $t::Record(Default::default()))
                    else {
                        return Err(format!("bundle path crosses non-record field '{key}'"));
                    };
                    node = child;
                }
                Ok($t::Record(out))
            } else {
                let mut value = bundle;
                for key in path.split('/') {
                    let $t::Record(fields) = value else {
                        return Err(format!("expected a bundle before '{key}'"));
                    };
                    value = fields
                        .get(key)
                        .ok_or_else(|| format!("missing bundle field '{key}'"))?;
                }
                Ok(value.clone())
            }
        }
    };
}
record_ops!(infer, Type);
record_ops!(edit, Value);

pub(crate) fn checked_result(
    op: Op,
    args: &BTreeMap<String, Type>,
    result: Type,
) -> Result<Type, String> {
    let ty = match op {
        Op::JoinBundle | Op::StoreBundle | Op::GetBundle => {
            let path = match args.get("path") {
                Some(Type::StringLiteral(s)) => Some(s.as_ref()),
                _ => None,
            };
            infer(&args["bundle"], args.get("other"), path, args.get("item"))?
        }
        Op::BundlePaths if !matches!(args["bundle"], Type::Record(_)) => {
            return Err("expected a record bundle".into());
        }
        _ => return Ok(result),
    };
    let mut pending = vec![(&ty, 0)];
    let mut count = 0;
    while let Some((item, depth)) = pending.pop() {
        if let Type::Record(fields) = item
            && !fields.is_empty()
        {
            count += fields.len();
            if count > MAX_POINTS || depth >= MAX_DEPTH {
                return Err("bundle exceeds size or nesting limits".into());
            }
            pending.extend(fields.values().map(|child| (child, depth + 1)));
        }
    }
    Ok(ty)
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let root = a.fields("bundle")?;
    if op != Op::BundlePaths {
        let path = a.opt_str("path")?;
        reserve(point_cost(
            root.len()
                + a.get("other")
                    .map_or(Ok(0), |v| v.fields().map(|f| f.len()))?
                + path.map_or(0, str::len),
        ))?;
        return edit(a.req("bundle")?, a.get("other"), path, a.get("item"));
    }
    let kind = a.str_or("kind", "all")?;
    let pattern = a.str_or("pattern", "*")?;
    let parts = pattern.split_once('*');
    if parts.is_some_and(|(_, end)| end.contains('*')) {
        return Err("expected at most one wildcard".into());
    }
    let mut paths = Vec::new();
    let mut pending = vec![(String::new(), root, 0)];
    let mut count = 0;
    while let Some((prefix, fields, depth)) = pending.pop() {
        if depth >= MAX_DEPTH {
            return Err("bundle is too deeply nested".into());
        }
        count += fields.len();
        if count > MAX_POINTS {
            return Err("too many bundle entries".into());
        }
        for (key, value) in fields {
            let bytes = prefix.len() + key.len();
            reserve(NativeCost {
                work: bytes,
                bytes: bytes + std::mem::size_of::<(String, &ArgMap, usize)>(),
                output_bytes: 0,
            })?;
            let mut path = format!("{prefix}{key}");
            let matches = match parts {
                None => path == pattern,
                Some((start, end)) => path.strip_prefix(start).is_some_and(|s| s.ends_with(end)),
            };
            let ty = match value {
                Value::Record(_) => "record",
                Value::List(_) => "list",
                Value::Number(n) => match n.unit {
                    Unit::Number => "number",
                    Unit::Length => "length",
                    Unit::Angle => "angle",
                    _ => "other",
                },
                Value::Bool(_) => "bool",
                Value::String(_) => "string",
                Value::Color(_) => "color",
                _ => "other",
            };
            if matches && (kind == "all" || kind == ty) {
                reserve(NativeCost {
                    work: bytes.saturating_mul(MAX_POINTS.ilog2() as usize),
                    bytes: 0,
                    output_bytes: bytes + std::mem::size_of::<Value>(),
                })?;
                paths.push(path.clone())
            }
            if let Value::Record(children) = value
                && !children.is_empty()
            {
                path.push('/');
                pending.push((path, children, depth + 1))
            }
        }
    }
    paths.sort_unstable();
    Ok(Value::List(
        paths.into_iter().map(|s| Value::String(s.into())).collect(),
    ))
}
