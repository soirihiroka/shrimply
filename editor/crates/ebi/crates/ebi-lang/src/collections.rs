//! Functional operations on shared dictionary and list snapshots.
use crate::{
    native::Context,
    prelude::{Builtin, opt, parameter, req},
};
use ebi_core::{Dict, List, Type, Value, args::Args};
use serde_json::Value as Json;
use std::sync::Arc;

pub(crate) const DICT_METHODS: &[&str] = &["with_key", "without_key"];

pub(crate) fn register(out: &mut Vec<Builtin>) {
    let key_list = Type::list(Type::String);
    let dict_list = Type::list(Type::Dict);
    let number = Type::number();
    let member = Type::list(counted_key_type());
    let ordered = Type::record([("entries", Type::Dict), ("keys", key_list.clone())]);
    let found = Type::opt(Type::Data);
    let countable = Type::union_of([key_list.clone(), Type::String, Type::Dict]);
    let key = || req("key", Type::String);
    let value = || req("value", Type::Unknown);
    let dict = || req("entries", Type::Dict);
    let tally = || req("counts", Type::Dict);
    let chain = || req("maps", dict_list.clone());
    let ordered_map = || req("map", ordered.clone());
    let input = |required| parameter("items", countable.clone(), required);

    out.extend([
        Builtin::collection("with_key", "Return a dictionary with the key set to the supplied value.", vec![dict(), key(), value()], Type::Dict, dictionary),
        Builtin::collection("without_key", "Return a dictionary with the key removed.", vec![dict(), key()], Type::Dict, dictionary),
        Builtin::collection("Counter", "Count strings or characters, or copy a dictionary of signed integer counts.", vec![input(false)], Type::Dict, counter),
        Builtin::collection("Counter.count", "Return the signed count for a key, or zero if absent.", vec![tally(), key()], number.clone(), counter),
        Builtin::collection("Counter.update", "Add observations or signed counts and return the new dictionary.", vec![tally(), input(true)], Type::Dict, counter),
        Builtin::collection("Counter.subtract", "Subtract observations or signed counts and return the new dictionary.", vec![tally(), input(true)], Type::Dict, counter),
        Builtin::collection("Counter.total", "Sum all signed counts.", vec![tally()], number.clone(), counter),
        Builtin::collection("Counter.most_common", "Return key and count records sorted by descending count, using key order to resolve ties.", vec![tally(), opt("n", number)], member, counter),
        Builtin::collection("Counter.elements", "Repeat each key by its positive count in key order.", vec![tally()], key_list, counter),
        Builtin::collection("ChainMap.get", "Look up a key in the first dictionary containing it.", vec![chain(), key()], found.clone(), chain_map),
        Builtin::collection("ChainMap.flatten", "Combine a list of dictionaries, giving earlier dictionaries precedence.", vec![chain()], Type::Dict, chain_map),
        Builtin::collection("OrderedDict", "Create an empty dictionary with insertion-order keys.", vec![], ordered.clone(), ordered_dict),
        Builtin::collection("OrderedDict.get", "Look up a key in an insertion-ordered dictionary.", vec![ordered_map(), key()], found, ordered_dict),
        Builtin::collection("OrderedDict.set", "Return an ordered dictionary with the key set. New keys go at the end.", vec![ordered_map(), key(), value()], ordered.clone(), ordered_dict),
        Builtin::collection("OrderedDict.remove", "Return an ordered dictionary with the key removed.", vec![ordered_map(), key()], ordered.clone(), ordered_dict),
        Builtin::collection("OrderedDict.move_to_end", "Move a key to the end, or to the front with last=false.", vec![ordered_map(), key(), opt("last", Type::Bool)], ordered, ordered_dict),
    ]);
}

type Arguments = imbl::OrdMap<String, Value>;

fn as_dict(value: &Value) -> Result<&Dict, String> {
    match value {
        Value::Dict(entries) => Ok(entries),
        _ => Err("expected a Dict".into()),
    }
}

fn found(value: Option<&Arc<Json>>) -> Value {
    Value::opt(value.map(|v| Value::Data(v.clone())))
}

fn dictionary(name: &str, args: &Arguments, mut context: Context<'_>) -> Result<Value, String> {
    let a = Args::new(args);
    let mut entries = as_dict(a.req("entries")?)?.clone();
    let key = a.str("key")?;
    context.charge_work(1)?;
    if name == "with_key" {
        entries.insert(key.into(), ebi_data::to_shared_json(a.req("value")?)?);
    } else {
        entries.remove(key);
    }
    Ok(Value::Dict(entries))
}

fn count(key: &str, value: &Json) -> Result<i64, String> {
    value
        .as_i64()
        .ok_or_else(|| format!("count for {key:?} must be a signed 64-bit integer"))
}

fn counts(dict: &Dict) -> impl Iterator<Item = Result<(&String, i64), String>> {
    dict.iter()
        .map(|(key, value)| Ok((key, count(key, value)?)))
}

fn count_for(dict: &Dict, key: &str) -> Result<i64, String> {
    dict.get(key).map_or(Ok(0), |value| count(key, value))
}

fn counted_key_type() -> Type {
    Type::record([("key", Type::String), ("count", Type::number())])
}

fn tally_items(
    dict: &mut Dict,
    items: &Value,
    subtract: bool,
    context: &mut Context<'_>,
) -> Result<(), String> {
    let mut change = |key: &str, delta| {
        context.charge_work(1)?;
        let previous = count_for(dict, key)?;
        let next = if subtract {
            previous.checked_sub(delta)
        } else {
            previous.checked_add(delta)
        }
        .ok_or_else(|| format!("count overflow for {key:?}"))?;
        if dict.len() >= context.limits.data.max_values && !dict.contains_key(key) {
            return Err("counter exceeds the dictionary item limit".into());
        }
        dict.insert(key.to_owned(), Arc::new(Json::from(next)));
        Ok(())
    };
    match items {
        Value::String(items) => items
            .chars()
            .try_for_each(|item| change(item.encode_utf8(&mut [0; 4]), 1)),
        Value::List(items) => items.iter().try_for_each(|item| change(item.string()?, 1)),
        Value::Dict(items) => counts(items).try_for_each(|entry| {
            let (key, count) = entry?;
            change(key, count)
        }),
        _ => Err("expected a String, List<String>, or Dict of counts".into()),
    }
}

fn counter(name: &str, args: &Arguments, mut context: Context<'_>) -> Result<Value, String> {
    let a = Args::new(args);
    if name == "Counter" {
        if let Some(Value::Dict(items)) = a.get("items") {
            context.charge_work(items.len())?;
            counts(items).try_for_each(|entry| entry.map(|_| ()))?;
            return Ok(Value::Dict(items.clone()));
        }
        let mut entries = Dict::new();
        if let Some(items) = a.get("items") {
            tally_items(&mut entries, items, false, &mut context)?;
        }
        return Ok(Value::Dict(entries));
    }

    let dict = as_dict(a.req("counts")?)?;
    match name {
        "Counter.count" => {
            context.charge_work(1)?;
            Ok(Value::scalar(count_for(dict, a.str("key")?)?))
        }
        "Counter.update" | "Counter.subtract" => {
            let mut updated = dict.clone();
            tally_items(
                &mut updated,
                a.req("items")?,
                name == "Counter.subtract",
                &mut context,
            )?;
            Ok(Value::Dict(updated))
        }
        "Counter.total" => {
            context.charge_work(dict.len())?;
            let total = counts(dict).try_fold(0_i128, |total, entry| {
                entry.map(|(_, count)| total + i128::from(count))
            })?;
            Ok(Value::scalar(
                i64::try_from(total).map_err(|_| "counter total overflow")?,
            ))
        }
        "Counter.most_common" => {
            let limit = a.usize_or("n", dict.len())?;
            context.charge_work(
                dict.len()
                    .saturating_mul(dict.len().max(1).ilog2() as usize + 1),
            )?;
            let mut ranked = counts(dict).collect::<Result<Vec<_>, _>>()?;
            ranked.sort_unstable_by(|(a, a_count), (b, b_count)| {
                b_count.cmp(a_count).then_with(|| a.cmp(b))
            });
            let mut values = ebi_core::Values::default();
            let limits = context.limits.data;
            let (mut bytes, mut items) = (limits.max_bytes, limits.max_values);
            for (key, count) in ranked.into_iter().take(limit) {
                let row = Value::record([
                    ("key", Value::String(key.as_str().into())),
                    ("count", Value::scalar(count)),
                ]);
                ebi_core::value_budget::charge(&row, &mut bytes, &mut items, limits.max_depth)?;
                values.push_back(row);
            }
            Ok(Value::List(List::from_values(
                counted_key_type().into(),
                values,
            )))
        }
        "Counter.elements" => {
            context.charge_work(dict.len())?;
            let max = context
                .limits
                .data
                .max_values
                .min(context.limits.data.max_bytes / std::mem::size_of::<Value>());
            let mut values = Vec::new();
            for entry in counts(dict) {
                let (key, count) = entry?;
                let amount = usize::try_from(count.max(0))
                    .map_err(|_| "counter elements exceed the list limit")?;
                if amount > max - values.len() {
                    return Err("counter elements exceed the list limit".into());
                }
                context.charge_work(amount)?;
                if amount != 0 {
                    values.extend(std::iter::repeat_n(
                        Value::String(key.as_str().into()),
                        amount,
                    ));
                }
            }
            Ok(Value::List(List::typed(Type::String, values)))
        }
        _ => unreachable!("registered Counter operation"),
    }
}

fn chain_map(name: &str, args: &Arguments, mut context: Context<'_>) -> Result<Value, String> {
    let a = Args::new(args);
    let maps = a.req("maps")?.list()?;
    if name == "ChainMap.get" {
        let key = a.str("key")?;
        for map in maps {
            context.charge_work(1)?;
            if let Some(value) = as_dict(map)?.get(key) {
                return Ok(found(Some(value)));
            }
        }
        return Ok(Value::None);
    }
    let mut entries = Dict::new();
    for map in maps.iter().rev() {
        let map = as_dict(map)?;
        context.charge_work(entries.len().min(map.len()).saturating_add(1))?;
        entries = map.clone().union(entries);
        if entries.len() > context.limits.data.max_values {
            return Err("merged dictionaries exceed the item limit".into());
        }
    }
    Ok(Value::Dict(entries))
}

fn ordered_dict(name: &str, args: &Arguments, mut context: Context<'_>) -> Result<Value, String> {
    let a = Args::new(args);
    let make = |entries, keys| {
        Value::record([
            ("entries", Value::Dict(entries)),
            ("keys", Value::List(keys)),
        ])
    };
    if name == "OrderedDict" {
        return Ok(make(Dict::new(), List::typed(Type::String, Vec::new())));
    }
    let m = Args::new(
        a.fields("map")
            .map_err(|_| "expected an OrderedDict snapshot")?,
    );
    let entries = as_dict(m.req("entries")?)?;
    let Value::List(keys) = m.req("keys")? else {
        return Err("expected OrderedDict keys".into());
    };
    let key = a.str("key")?;
    context.charge_work(1)?;
    if name == "OrderedDict.get" {
        return Ok(found(entries.get(key)));
    }
    let (mut keys, mut entries) = (keys.clone(), entries.clone());
    match name {
        "OrderedDict.set" => {
            if entries
                .insert(key.into(), ebi_data::to_shared_json(a.req("value")?)?)
                .is_none()
            {
                keys.values.push_back(Value::String(key.into()));
            }
        }
        "OrderedDict.remove" | "OrderedDict.move_to_end" => {
            if entries.contains_key(key) {
                context.charge_work(keys.len())?;
                let index = keys
                    .iter()
                    .position(|item| item.string() == Ok(key))
                    .ok_or("ordered dictionary is missing a key in its insertion order")?;
                let item = keys.values.remove(index);
                if name == "OrderedDict.remove" {
                    entries.remove(key);
                } else if a.bool_or("last", true)? {
                    keys.values.push_back(item);
                } else {
                    keys.values.push_front(item);
                }
            } else if name == "OrderedDict.move_to_end" {
                return Err(format!("unknown ordered dictionary key {key:?}"));
            }
        }
        _ => unreachable!("registered OrderedDict operation"),
    }
    Ok(make(entries, keys))
}
