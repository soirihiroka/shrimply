//! Functional operations on shared dictionary and list snapshots.
use crate::{
    native::Context,
    prelude::{Builtin, register_builtins},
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
    register_builtins! { out;
        collection "with_key"("entries": Type::Dict, "key": Type::String, "value": Type::Unknown) -> Type::Dict, dictionary, "Return a dictionary with the key set to the supplied value.";
        collection "without_key"("entries": Type::Dict, "key": Type::String) -> Type::Dict, dictionary, "Return a dictionary with the key removed.";
        collection "Counter"(?"items": countable.clone()) -> Type::Dict, counter, "Count strings or characters, or copy a dictionary of signed integer counts.";
        collection "Counter.count"("counts": Type::Dict, "key": Type::String) -> number.clone(), counter, "Return the signed count for a key, or zero if absent.";
        collection "Counter.update"("counts": Type::Dict, "items": countable.clone()) -> Type::Dict, counter, "Add observations or signed counts and return the new dictionary.";
        collection "Counter.subtract"("counts": Type::Dict, "items": countable) -> Type::Dict, counter, "Subtract observations or signed counts and return the new dictionary.";
        collection "Counter.total"("counts": Type::Dict) -> number.clone(), counter, "Sum all signed counts.";
        collection "Counter.most_common"("counts": Type::Dict, ?"n": number) -> member, counter, "Return key and count records sorted by descending count, using key order to resolve ties.";
        collection "Counter.elements"("counts": Type::Dict) -> key_list, counter, "Repeat each key by its positive count in key order.";
        collection "ChainMap.get"("maps": dict_list.clone(), "key": Type::String) -> found.clone(), chain_map, "Look up a key in the first dictionary containing it.";
        collection "ChainMap.flatten"("maps": dict_list) -> Type::Dict, chain_map, "Combine a list of dictionaries, giving earlier dictionaries precedence.";
        collection "OrderedDict"() -> ordered.clone(), ordered_dict, "Create an empty dictionary with insertion-order keys.";
        collection "OrderedDict.get"("map": ordered.clone(), "key": Type::String) -> found, ordered_dict, "Look up a key in an insertion-ordered dictionary.";
        collection "OrderedDict.set"("map": ordered.clone(), "key": Type::String, "value": Type::Unknown) -> ordered.clone(), ordered_dict, "Return an ordered dictionary with the key set. New keys go at the end.";
        collection "OrderedDict.remove"("map": ordered.clone(), "key": Type::String) -> ordered.clone(), ordered_dict, "Return an ordered dictionary with the key removed.";
        collection "OrderedDict.move_to_end"("map": ordered.clone(), "key": Type::String, ?"last": Type::Bool) -> ordered, ordered_dict, "Move a key to the end, or to the front with last=false.";
    }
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
            let (mut bytes, mut items) = context.value_budget();
            for (key, count) in ranked.into_iter().take(limit) {
                let row = Value::record([
                    ("key", Value::String(key.as_str().into())),
                    ("count", Value::scalar(count)),
                ]);
                context.charge_value(&row, &mut bytes, &mut items)?;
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
