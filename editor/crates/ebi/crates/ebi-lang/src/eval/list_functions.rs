//! Persistent list algorithms; callbacks use the same checked invocation path as ordinary calls.
use super::*;
use crate::list_functions::Operation;
use std::{collections::BTreeSet, ops::Range};

fn shared_window(values: &ebi_core::Values, range: Range<usize>) -> ebi_core::Values {
    if range.start == 0 && range.end == values.len() {
        values.clone()
    } else if range.is_empty() {
        ebi_core::Values::new()
    } else {
        values.clone().slice(range)
    }
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Key {
    Number(Fraction),
    String(Arc<str>),
}
impl Key {
    fn new(value: &Value) -> Result<Self, String> {
        if let Value::String(value) = value {
            Ok(Self::String(value.clone()))
        } else {
            Ok(Self::Number(value.number()?.value))
        }
    }
    fn work(&self) -> u64 {
        match self {
            Self::String(value) => value.len().max(1) as u64,
            _ => 1,
        }
    }
}
impl Runtime<'_, '_> {
    fn slice_collection(&mut self, args: &Values, span: Span) -> Result<Value, Diagnostic> {
        let input = args.get("items").expect("checked slice receiver");
        let (values, length, width) = match input {
            Value::List(items) => (&items.values, items.len(), 1),
            Value::Array { shape, values, .. } => {
                let length = shape.first().copied().ok_or_else(|| {
                    self.error("S305", "slicing an Array requires at least one axis", span)
                })?;
                (
                    values,
                    length,
                    values.len().checked_div(length).unwrap_or(0),
                )
            }
            _ => unreachable!("checked slice collection type"),
        };
        let bound = |name| {
            args.get(name)
                .map(|v| {
                    v.number()
                        .ok()
                        .and_then(math::slice::integer)
                        .ok_or_else(|| {
                            self.error("S305", format!("slice {name} must be an integer"), span)
                        })
                })
                .transpose()
        };
        let slice =
            math::slice::Slice::new(length, [bound("start")?, bound("end")?, bound("step")?])
                .map_err(self.err("S305", span))?;
        let selected = if let Some(range) = slice.contiguous() {
            self.charge_work(values.len().max(1).ilog2() as u64 + 1, span)?;
            shared_window(values, range.start * width..range.end * width)
        } else if width == 0 {
            values.clone()
        } else {
            self.charge_work((slice.count() * width) as u64, span)?;
            let mut focus = values.focus();
            slice
                .indices()
                .flat_map(|index| index * width..(index + 1) * width)
                .map(|index| focus.get(index).expect("normalized slice index").clone())
                .collect()
        };
        Ok(match input {
            Value::List(items) => {
                Value::List(List::from_values(items.element_type.clone(), selected))
            }
            Value::Array {
                element_type,
                shape,
                ..
            } => {
                let mut shape = shape.clone();
                shape[0] = slice.count();
                Value::Array {
                    element_type: element_type.clone(),
                    shape,
                    values: selected,
                }
            }
            _ => unreachable!("checked slice collection type"),
        })
    }

    fn list_callback(
        &mut self,
        key: &str,
        values: &[Value],
        span: Span,
        index: usize,
        ordinal: usize,
    ) -> Result<Value, Diagnostic> {
        if ordinal >= self.limits.max_iterations {
            return Err(self.error("S303",format!("List callback exceeded the {}-visit iteration limit at item index {index}; reduce the input or increase the host limit",self.limits.max_iterations),span));
        }
        self.invoke_sample(key, values, span, "list", index)
            .map_err(|mut error| {
                error.message = format!("List callback at item index {index}: {}", error.message);
                error
            })
    }

    pub(super) fn list_function(
        &mut self,
        builtin: &prelude::Builtin,
        args: &Values,
        span: Span,
    ) -> Result<Value, Diagnostic> {
        let definition =
            crate::list_functions::definition(builtin.name).expect("registered list method");
        if definition.operation == Operation::Slice {
            return self.slice_collection(args, span);
        }
        let Some(Value::List(items)) = args.get("items") else {
            return Err(self.error("S305", "List method requires List<T>", span));
        };
        let result_type =
            self.checked_result_type(span, "List call is missing its checked result schema")?;
        let list_type = if let Type::List(inner, _) = &result_type {
            Some(Arc::new(inner.as_ref().clone()))
        } else {
            None
        };
        let callback = definition
            .callback
            .and_then(|callback| args.get(callback.name))
            .map(|value| {
                if let Value::Function { key, .. } = value {
                    Ok(key.as_str())
                } else {
                    Err(self.error("S305", "List callback must be a declared function", span))
                }
            })
            .transpose()?;
        let a = ebi_core::args::Args::new(args);
        let index = |name, default| {
            a.usize_or(name, default).map_err(|reason| {
                self.error(
                    "S305",
                    format!(
                        "{}: {name} must be a nonnegative integer; {reason}",
                        builtin.name
                    ),
                    span,
                )
            })
        };
        use Operation::*;
        if matches!(definition.operation, Take | Drop) {
            let (start, end) = match definition.operation {
                Take => (0, index("count", items.len())?.min(items.len())),
                Drop => (index("count", items.len())?.min(items.len()), items.len()),
                _ => unreachable!("checked structural list operation"),
            };
            self.charge_work(items.len().max(1).ilog2() as u64 + 1, span)?;
            return Ok(Value::List(List::from_values(
                items.element_type.clone(),
                shared_window(&items.values, start..end),
            )));
        }
        if matches!(definition.operation, BisectLeft | BisectRight) {
            let mut lo = index("lo", 0)?;
            let mut hi = index("hi", items.len())?;
            if lo > hi || hi > items.len() {
                return Err(self.error(
                    "S305",
                    format!(
                        "{} requires 0 <= lo <= hi <= len; got lo={lo}, hi={hi}, len={}",
                        builtin.name,
                        items.len()
                    ),
                    span,
                ));
            }
            let needle = Key::new(args.get("value").expect("checked search value"))
                .map_err(|reason| self.error("S305", reason, span))?;
            while lo < hi {
                let middle = lo + (hi - lo) / 2;
                let value =
                    Key::new(&items[middle]).map_err(|reason| self.error("S305", reason, span))?;
                self.charge_work(value.work().max(needle.work()), span)?;
                if value < needle || definition.operation == BisectRight && value == needle {
                    lo = middle + 1;
                } else {
                    hi = middle;
                }
            }
            return Ok(Value::scalar(lo as u64));
        }
        if definition.operation == Reduce && items.is_empty() {
            return Err(self.error("S305","List.reduce cannot reduce an empty list; use items.fold(initial, callback) to supply an empty-list result",span));
        }
        let mut output = ebi_core::Values::new();
        let mut bytes = self.limits.data.max_bytes;
        let mut values = self.limits.data.max_values;
        let mut shared = ebi_core::value_budget::Budget::default();
        let (max_values, max_depth) = (self.limits.data.max_values, self.limits.data.max_depth);
        let mut append = |value: Value| -> Result<(), String> {
            if output.len() >= max_values {
                return Err(format!(
                    "{} output exceeds the list item limit {max_values}",
                    builtin.name
                ));
            }
            ebi_core::value_budget::charge_with_budget(
                &value,
                &mut bytes,
                &mut values,
                max_depth,
                &mut shared,
            )?;
            output.push_back(value);
            Ok(())
        };
        if definition.operation == Reverse {
            if items.len() <= 1 {
                return Ok(Value::List(items.clone()));
            }
            for item in items.iter().rev() {
                self.charge_work(1, span)?;
                append(item.clone()).map_err(self.err("S303", span))?;
            }
            return Ok(Value::List(List::from_values(
                list_type.expect("reversed list schema"),
                output,
            )));
        }
        let mut accumulator = if definition.operation == Reduce {
            items.front().cloned()
        } else {
            args.get("initial").cloned()
        };
        let (mut sortable, mut seen) = (Vec::new(), BTreeSet::new());
        let reversed = a
            .bool_or("reverse", false)
            .map_err(self.err("S305", span))?;
        let other = a.opt_list("other").map_err(self.err("S305", span))?;
        let skip_first = definition
            .callback
            .is_some_and(|c| c.count == crate::list_functions::CallbackCount::WithoutFirst);
        let mut all_unchanged = true;
        for (position, item) in items.iter().enumerate() {
            if definition.operation == Zip && position >= other.expect("checked zip input").len() {
                break;
            }
            if skip_first && position == 0 {
                continue;
            }
            self.charge_work(1, span)?;
            let called = if let Some(key) = callback {
                let arguments = if matches!(definition.operation, Reduce | Fold | Scan) {
                    vec![
                        accumulator.as_ref().expect("initial accumulator").clone(),
                        item.clone(),
                    ]
                } else {
                    vec![item.clone()]
                };
                Some(self.list_callback(
                    key,
                    &arguments,
                    span,
                    position,
                    position - usize::from(skip_first),
                )?)
            } else {
                None
            };
            match definition.operation {
                Map => {
                    let value = called.expect("callback result");
                    all_unchanged &= value == *item;
                    append(value).map_err(self.err("S303", span))?;
                }
                FlatMap => {
                    let value = called.expect("callback result");
                    for v in value.list().map_err(self.err("S305", span))? {
                        append(v.clone()).map_err(self.err("S303", span))?;
                    }
                }
                Filter => {
                    let keep = called
                        .expect("callback result")
                        .boolean()
                        .map_err(self.err("S305", span))?;
                    all_unchanged &= keep;
                    if keep {
                        append(item.clone()).map_err(self.err("S303", span))?;
                    }
                }
                Reduce | Fold | Scan => {
                    accumulator = called;
                    if definition.operation == Scan {
                        append(accumulator.as_ref().expect("callback accumulator").clone())
                            .map_err(self.err("S303", span))?;
                    }
                }
                Any | All | Find | Position => {
                    let selected = called
                        .expect("predicate result")
                        .boolean()
                        .map_err(self.err("S305", span))?;
                    match definition.operation {
                        Any if selected => return Ok(Value::Bool(true)),
                        All if !selected => return Ok(Value::Bool(false)),
                        Find if selected => return Ok(Value::some(item.clone())),
                        Position if selected => {
                            return Ok(Value::some(Value::scalar(position as u64)));
                        }
                        _ => {}
                    }
                }
                Enumerate => append(Value::record([
                    ("index", Value::scalar(position as u64)),
                    ("value", item.clone()),
                ]))
                .map_err(self.err("S303", span))?,
                Zip => append(Value::record([
                    ("left", item.clone()),
                    ("right", other.expect("zip input")[position].clone()),
                ]))
                .map_err(self.err("S303", span))?,
                Sort | Unique => {
                    let key = Key::new(called.as_ref().unwrap_or(item)).map_err(|r| {
                        self.error("S305", format!("{} key: {r}", builtin.name), span)
                    })?;
                    self.charge_work(
                        key.work()
                            .saturating_mul(items.len().max(1).ilog2() as u64 + 1),
                        span,
                    )?;
                    if definition.operation == Sort {
                        sortable.push((key, item.clone()));
                    } else if seen.insert(key) {
                        append(item.clone()).map_err(self.err("S303", span))?;
                    } else {
                        all_unchanged = false;
                    }
                }
                _ => unreachable!("early-return list operation"),
            }
        }
        match definition.operation {
            Reduce | Fold => {
                return Ok(accumulator.expect("nonempty reduction or explicit fold initial"));
            }
            Any => return Ok(Value::Bool(false)),
            All => return Ok(Value::Bool(true)),
            Find | Position => return Ok(Value::None),
            Sort => {
                sortable.sort_by(|(a, _), (b, _)| if reversed { b.cmp(a) } else { a.cmp(b) });
                for (_, item) in sortable {
                    append(item).map_err(self.err("S303", span))?;
                }
            }
            _ => {}
        }
        if matches!(definition.operation, Map | Filter | Unique)
            && all_unchanged
            && list_type.as_deref() == Some(items.element_type.as_ref())
        {
            return Ok(Value::List(items.clone()));
        }
        Ok(Value::List(List::from_values(
            list_type.expect("list result"),
            output,
        )))
    }
}
