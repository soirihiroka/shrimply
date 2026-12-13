//! One declaration registry for typed persistent-list methods and their callback effects.
use crate::prelude::{Builtin, Execution, parameter, req};
use ebi_core::{Number, Type, math};
use std::sync::OnceLock;

pub(crate) const SLICE_NAME: &str = "List.slice";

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

macro_rules! list_ops {
    ($( $op:ident => $name:literal, $doc:literal, [$($p:expr),*] $(, cb: ($cb_name:literal, $idx:expr, $arity:expr, $cnt:ident))?; )*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(crate) enum Operation { $($op),* }

        pub(crate) fn definitions() -> &'static [Definition] {
            static REGISTRY: OnceLock<Vec<Definition>> = OnceLock::new();
            REGISTRY.get_or_init(|| {
                let specs: &[(&str, &str, Operation, &[(&str, bool)], Option<Callback>)] = &[$(
                    (
                        concat!("List.", $name),
                        $doc,
                        Operation::$op,
                        &[$($p),*],
                        list_ops!(@cb $(($cb_name, $idx, $arity, $cnt))?),
                    ),
                )*];
                specs
                    .iter()
                    .map(|&(name, documentation, operation, arguments, callback)| {
                        let mut parameters = vec![req(
                            "items",
                            if operation == Operation::Slice { Type::Unknown } else { Type::list(Type::Unknown) },
                        )];
                        parameters.extend(arguments.iter().map(|&(name, required)| {
                            parameter(
                                name,
                                match name {
                                    "other" => Type::list(Type::Unknown),
                                    "count" | "start" | "end" | "step" | "lo" | "hi" => Type::number(),
                                    "reverse" => Type::Bool,
                                    _ => Type::Unknown,
                                },
                                required,
                            )
                        }));
                        let mut builtin =
                            Builtin::new(name, documentation, parameters, Type::Unknown, Execution::List);
                        crate::prelude::finalize(&mut builtin);
                        Definition { builtin, operation, callback }
                    })
                    .collect()
            })
        }
    };
    (@cb) => { None };
    (@cb ($name:literal, $index:expr, $arity:expr, $count:ident)) => {
        Some(Callback { name: $name, index: $index, arity: $arity, count: CallbackCount::$count })
    };
}

list_ops! {
    Map => "map", "Call the callback for each item and collect its results in order.", [("callback", true)], cb: ("callback", 1, 1, All);
    Filter => "filter", "Keep items for which the callback returns true.", [("callback", true)], cb: ("callback", 1, 1, All);
    FlatMap => "flat_map", "Map items to lists and concatenate the results in order.", [("callback", true)], cb: ("callback", 1, 1, All);
    Reduce => "reduce", "Use the first item as the accumulator and combine it with each following item.", [("callback", true)], cb: ("callback", 1, 2, WithoutFirst);
    Fold => "fold", "Accumulate from an explicit initial value and return the final accumulator.", [("initial", true), ("callback", true)], cb: ("callback", 2, 2, All);
    Scan => "scan", "Accumulate from an initial value and collect the running accumulators.", [("initial", true), ("callback", true)], cb: ("callback", 2, 2, All);
    Any => "any", "Return whether the predicate succeeds for at least one item. An empty list returns false.", [("callback", true)], cb: ("callback", 1, 1, EarlyExit);
    All => "all", "Return whether the predicate succeeds for every item. An empty list returns true.", [("callback", true)], cb: ("callback", 1, 1, EarlyExit);
    Find => "find", "Return the first matching item as an Option.", [("callback", true)], cb: ("callback", 1, 1, EarlyExit);
    Position => "position", "Return the zero-based index of the first matching item as an Option.", [("callback", true)], cb: ("callback", 1, 1, EarlyExit);
    Enumerate => "enumerate", "Pair every item with its zero-based index.", [];
    Zip => "zip", "Pair items by position, stopping at the end of the shorter list.", [("other", true)];
    Take => "take", "Keep up to the requested number of leading items.", [("count", true)];
    Drop => "drop", "Skip the requested number of leading items.", [("count", true)];
    Slice => "slice", "Slice a List or the leading axis of an Array with an exclusive end and optional signed step.", [("start", false), ("end", false), ("step", false)];
    Reverse => "reverse", "Return the items in reverse order.", [];
    Sort => "sort", "Return items ordered by their value or a callback key, optionally in reverse.", [("key", false), ("reverse", false)], cb: ("key", 1, 1, All);
    Unique => "unique", "Keep the first item for each distinct value or callback key.", [("key", false)], cb: ("key", 1, 1, All);
    BisectLeft => "bisect_left", "Find the insertion index before equal keys in a sorted list or its selected index interval.", [("value", true), ("lo", false), ("hi", false)];
    BisectRight => "bisect_right", "Find the insertion index after equal keys in a sorted list or its selected index interval.", [("value", true), ("lo", false), ("hi", false)];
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
        &Type::number(),
        value,
        ebi_core::math::cast::CastContext::Argument,
    )
    .ok()?
    .number()
    .ok()
}
