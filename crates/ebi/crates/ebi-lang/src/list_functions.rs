//! One declaration registry for typed persistent-list methods and their callback effects.
use crate::prelude::{Builtin, Execution, Parameter};
use ebi_core::{Number, Type, Unit, math};
use std::sync::OnceLock;

pub(crate) const SLICE_NAME: &str = "List.slice";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Operation {
    Map,
    Filter,
    FlatMap,
    Reduce,
    Fold,
    Scan,
    Any,
    All,
    Find,
    Position,
    Enumerate,
    Zip,
    Take,
    Drop,
    Slice,
    Reverse,
    Sort,
    Unique,
    BisectLeft,
    BisectRight,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CallbackCount {
    All,
    WithoutFirst,
    EarlyExit,
}
#[derive(Clone, Copy, Debug)]
pub(crate) struct Callback {
    pub name: &'static str,
    pub index: usize,
    pub arity: usize,
    pub count: CallbackCount,
}
pub(crate) struct Definition {
    pub builtin: Builtin,
    pub operation: Operation,
    pub callback: Option<Callback>,
}
type Spec = (
    &'static str,
    &'static str,
    Operation,
    &'static [(&'static str, bool)],
    Option<Callback>,
);
pub(crate) fn definitions() -> &'static [Definition] {
    static REGISTRY: OnceLock<Vec<Definition>> = OnceLock::new();
    REGISTRY.get_or_init(|| {
        use CallbackCount::{EarlyExit, WithoutFirst};
        use Operation::*;
        let callback = |name, index, arity, count| {
            Some(Callback {
                name,
                index,
                arity,
                count,
            })
        };
        let specs: &[Spec] = &[
            (
                "List.map", "Call the callback for each item and collect its results in order.",
                Map,
                &[("callback", true)],
                callback("callback", 1, 1, CallbackCount::All),
            ),
            (
                "List.filter", "Keep items for which the callback returns true.",
                Filter,
                &[("callback", true)],
                callback("callback", 1, 1, CallbackCount::All),
            ),
            (
                "List.flat_map", "Map items to lists and concatenate the results in order.",
                FlatMap,
                &[("callback", true)],
                callback("callback", 1, 1, CallbackCount::All),
            ),
            (
                "List.reduce", "Use the first item as the accumulator and combine it with each following item.",
                Reduce,
                &[("callback", true)],
                callback("callback", 1, 2, WithoutFirst),
            ),
            (
                "List.fold", "Accumulate from an explicit initial value and return the final accumulator.",
                Fold,
                &[("initial", true), ("callback", true)],
                callback("callback", 2, 2, CallbackCount::All),
            ),
            (
                "List.scan", "Accumulate from an initial value and collect the running accumulators.",
                Scan,
                &[("initial", true), ("callback", true)],
                callback("callback", 2, 2, CallbackCount::All),
            ),
            (
                "List.any", "Return whether the predicate succeeds for at least one item. An empty list returns false.",
                Any,
                &[("callback", true)],
                callback("callback", 1, 1, EarlyExit),
            ),
            (
                "List.all", "Return whether the predicate succeeds for every item. An empty list returns true.",
                Operation::All,
                &[("callback", true)],
                callback("callback", 1, 1, EarlyExit),
            ),
            (
                "List.find", "Return the first matching item as an Option.",
                Find,
                &[("callback", true)],
                callback("callback", 1, 1, EarlyExit),
            ),
            (
                "List.position", "Return the zero-based index of the first matching item as an Option.",
                Position,
                &[("callback", true)],
                callback("callback", 1, 1, EarlyExit),
            ),
            ("List.enumerate", "Pair every item with its zero-based index.", Enumerate, &[], None),
            ("List.zip", "Pair items by position, stopping at the end of the shorter list.", Zip, &[("other", true)], None),
            ("List.take", "Keep up to the requested number of leading items.", Take, &[("count", true)], None),
            ("List.drop", "Skip the requested number of leading items.", Drop, &[("count", true)], None),
            (
                SLICE_NAME, "Slice a List or the leading axis of an Array with an exclusive end and optional signed step.",
                Slice,
                &[("start", false), ("end", false), ("step", false)],
                None,
            ),
            ("List.reverse", "Return the items in reverse order.", Reverse, &[], None),
            (
                "List.sort", "Return items ordered by their value or a callback key, optionally in reverse.",
                Sort,
                &[("key", false), ("reverse", false)],
                callback("key", 1, 1, CallbackCount::All),
            ),
            (
                "List.unique", "Keep the first item for each distinct value or callback key.",
                Unique,
                &[("key", false)],
                callback("key", 1, 1, CallbackCount::All),
            ),
            (
                "List.bisect_left", "Find the insertion index before equal keys in a sorted list or its selected index interval.",
                BisectLeft,
                &[("value", true), ("lo", false), ("hi", false)],
                None,
            ),
            (
                "List.bisect_right", "Find the insertion index after equal keys in a sorted list or its selected index interval.",
                BisectRight,
                &[("value", true), ("lo", false), ("hi", false)],
                None,
            ),
        ];
        specs
            .iter()
            .map(|(name, documentation, operation, arguments, callback)| {
                let mut parameters = vec![Parameter {
                    name: "items",
                    ty: if *operation == Slice {
                        Type::Unknown
                    } else {
                        Type::List(Box::new(Type::Unknown), ebi_core::ListLength::Unknown)
                    },
                    required: true,
                }];
                parameters.extend(arguments.iter().map(|(name, required)| Parameter {
                    name,
                    ty: match *name {
                        "other" => {
                            Type::List(Box::new(Type::Unknown), ebi_core::ListLength::Unknown)
                        }
                        "count" | "start" | "end" | "step" | "lo" | "hi" => Type::Numeric(Unit::Number),
                        "reverse" => Type::Bool,
                        _ => Type::Unknown,
                    },
                    required: *required,
                }));
                let mut builtin = Builtin {
                    name,
                    documentation,
                    parameters,
                    result: Type::Unknown,
                    state_effect: false,
                    timing: Default::default(),
                    content: Default::default(),
                    execute: Execution::List,
                    check: crate::native_types::fixed,
                };
                crate::prelude::finalize(&mut builtin);
                Definition {
                    builtin,
                    operation: *operation,
                    callback: *callback,
                }
            })
            .collect()
    })
}
pub(crate) fn definition(name: &str) -> Option<&'static Definition> {
    definitions()
        .iter()
        .find(|definition| definition.builtin.name == name)
}
pub(crate) fn methods_for(receiver: &Type) -> impl Iterator<Item = &'static Builtin> {
    let list = matches!(receiver, Type::List(..));
    let array = matches!(receiver, Type::Array(_));
    definitions()
        .iter()
        .filter(move |definition| list || array && definition.operation == Operation::Slice)
        .map(|definition| &definition.builtin)
}
pub(crate) fn callback_argument<'a>(
    call: &crate::timing::BuiltinCall<'a>,
) -> Option<&'a crate::ast::Expr> {
    let callback = definition(call.builtin.name)?.callback?;
    call.argument(callback.index)
}
pub(crate) fn callback_type<'a>(
    call: &crate::timing::BuiltinCall<'_>,
    env: &'a impl crate::checker::TypeScope,
) -> Option<&'a Type> {
    crate::analysis::lookup(callback_argument(call)?, env)
}
pub(crate) fn ordered(ty: &Type) -> bool {
    *ty == Type::Unknown || ebi_core::math::operations::binary_type("<", ty, ty).is_ok()
}
pub(crate) fn record(fields: impl IntoIterator<Item = (&'static str, Type)>) -> Type {
    Type::Record(
        fields
            .into_iter()
            .map(|(name, ty)| (name.into(), ty))
            .collect(),
    )
}
pub(crate) fn constant_count(
    expression: Option<&crate::ast::Expr>,
    default: Option<usize>,
) -> Option<usize> {
    let Some(expression) = expression else {
        return default;
    };
    constant_number(expression)?.usize().ok()
}

pub(crate) fn constant_slice_bound(expression: &crate::ast::Expr) -> Option<i128> {
    math::slice::integer(constant_number(expression)?)
}

fn constant_number(expression: &crate::ast::Expr) -> Option<Number> {
    let value = crate::analysis::constant(expression, &std::collections::BTreeMap::new())?;
    ebi_core::math::cast::coerce_value(
        &Type::Numeric(Unit::Number),
        value,
        ebi_core::math::cast::CastContext::Argument,
    )
    .ok()?
    .number()
    .ok()
}
