//! Higher-order list calls are checked against declared callable signatures, not sampled values.
use super::clauses::{accepts_argument, candidates, overlaps_argument, ranked_candidates};
use super::native::constant_arg_count;
use super::*;
use crate::list_functions::{Operation, ordered};
use ebi_core::ListLength;

impl Checker<'_> {
    pub(super) fn list_function(
        &mut self,
        expr: &Expr,
        builtin: &prelude::Builtin,
        args: &[(Option<String>, Expr)],
        expected: Option<&Type>,
    ) -> Result<Type, Diagnostic> {
        let def = crate::list_functions::definition(builtin.name).expect("registered list op");
        let ordered_args = self.builtin_arguments(args, builtin, expr.span)?;
        let mut actuals = Vec::with_capacity(ordered_args.len());
        for (param, value) in builtin.parameters.iter().zip(&ordered_args) {
            actuals.push(if let Some(value) = value {
                let ty = self.expression(value, None)?;
                let expected = match (def.operation, param.name, actuals.first()) {
                    (Operation::BisectLeft | Operation::BisectRight, "value", Some(Type::List(i, _))) => i,
                    _ => &param.ty,
                };
                let ty = self.coerce_argument(expected, ty, value.span)?;
                if def.callback.is_none_or(|cb| cb.name != param.name) {
                    self.expect(expected, &ty, value.span)?;
                } else {
                    if ty.signatures().is_empty() { return Err(self.error("S106", format!("{} requires a function, such as items.map(fn(value:Number):Number {{ return value * 2 }}); found {ty}", param.name), value.span)); }
                }
                ty
            } else {
                Type::Unit
            });
        }
        if def.operation == Operation::Slice {
            let bounds = std::array::from_fn(|i| {
                ordered_args[i + 1].map_or(Some(None), |a| {
                    crate::list_functions::constant_slice_bound(a).map(Some)
                })
            });
            if bounds[2] == Some(Some(0)) {
                return Err(self.error("S106", "slice step must be nonzero", expr.span));
            }
            return match &actuals[0] {
                ty @ Type::Array(_) => Ok(ty.clone()),
                Type::List(inner, len) => {
                    let out = match (*len, bounds) {
                        (_, [Some(None), Some(None), Some(None | Some(-1 | 1))]) => *len,
                        (ListLength::Exact(len), [Some(s), Some(e), Some(st)]) => {
                            let slice = ebi_core::math::slice::Slice::new(len, [s, e, st])
                                .map_err(self.err("S106", expr.span))?;
                            ListLength::Exact(slice.count())
                        }
                        (ListLength::Exact(0), _) => ListLength::Exact(0),
                        (_, [_, Some(Some(0)), Some(st)]) if st.unwrap_or(1) > 0 => {
                            ListLength::Exact(0)
                        }
                        (_, [Some(Some(s)), Some(Some(e)), Some(st)])
                            if s == e || s >= e && e >= 0 && st.unwrap_or(1) > 0 =>
                        {
                            ListLength::Exact(0)
                        }
                        _ => ListLength::Unknown,
                    };
                    Ok(Type::List(inner.clone(), out))
                }
                ty => {
                    return Err(self.error(
                        "S106",
                        format!("slicing requires List or Array, found {ty}"),
                        expr.span,
                    ));
                }
            };
        }
        let Type::List(inner, input_length) = &actuals[0] else {
            return Err(self.error("S106", "List method receiver must be List<T>", expr.span));
        };
        let (input_length, inner) = (*input_length, inner.as_ref().clone());
        let arg = |name| param_index(builtin, name).map(|i| &actuals[i]);
        let initial = arg("initial").cloned().unwrap_or_else(|| inner.clone());
        let seed = param_index(builtin, "initial")
            .and_then(|i| ordered_args[i])
            .and_then(clauses::literal_type)
            .unwrap_or_else(|| initial.clone());
        let accumulating = matches!(
            def.operation,
            Operation::Reduce | Operation::Fold | Operation::Scan
        );
        let mut accumulator_types = Vec::new();
        let callback = if let Some(cb) = def.callback.filter(|cb| ordered_args[cb.index].is_some())
        {
            let cb_expr = ordered_args[cb.index].expect("present callback");
            if cb_expr
                .qualified_name()
                .is_some_and(|n| crate::analysis::constructor_name(&n, &self.checked.schemas))
            {
                return Err(self.error("S106", "List callbacks must be declared fn helpers; wrap the type constructor in a function", cb_expr.span));
            }
            let arguments = if cb.arity == 1 {
                vec![inner.clone()]
            } else {
                vec![seed.clone(), inner.clone()]
            };
            let expected_result = match def.operation {
                Operation::Filter
                | Operation::Any
                | Operation::All
                | Operation::Find
                | Operation::Position => Some(Type::Bool),
                Operation::Map => expected.and_then(|ty| match ty {
                    Type::List(inner, _) => Some(inner.as_ref().clone()),
                    _ => None,
                }),
                Operation::FlatMap => expected.cloned(),
                _ => None,
            };
            let mut actual_args: Vec<_> = arguments.iter().cloned().map(Some).collect();
            if accumulating {
                actual_args[0] = None;
            }
            let sigs = actuals[cb.index].signatures();
            let matching = if accumulating {
                candidates(sigs.iter(), &actual_args, true)
            } else {
                ranked_candidates(sigs.iter(), &actual_args)
            };
            let (mut checked_clauses, mut reasons) = (Vec::new(), Vec::new());
            for sig in matching {
                let checked = (|| -> Result<(Type, BTreeMap<String, Type>), Diagnostic> {
                    let mut bindings = BTreeMap::new();
                    for (index, (param, actual)) in
                        sig.parameters.iter().zip(&arguments).enumerate()
                    {
                        if param.kind == BindingKind::Sig {
                            return Err(self.error("S106", "List callbacks receive snapshot values; use a let or mut parameter instead of sig", cb_expr.span));
                        }
                        let wanted = self.substitute(&param.ty, &bindings, cb_expr.span)?;
                        let converted = (!wanted.accepts(actual))
                            .then(|| coerce_type(&wanted, actual, CastContext::Argument))
                            .flatten();
                        let actual = converted.as_ref().map_or(actual, |(ty, _)| ty);
                        infer(&param.ty, actual, &mut bindings, self.type_budget)
                            .map_err(self.err("S106", cb_expr.span))?;
                        let wanted = self.substitute(&param.ty, &bindings, cb_expr.span)?;
                        if !(accumulating && index == 0
                            || *actual == Type::Unknown && input_length == ListLength::Exact(0)
                            || sigs.len() > 1 && overlaps_argument(&wanted, actual))
                        {
                            self.expect(&wanted, actual, cb_expr.span)?;
                        }
                    }
                    if let Some(expected) = &expected_result {
                        infer(&sig.result, expected, &mut bindings, self.type_budget)
                            .map_err(self.err("S106", cb_expr.span))?;
                    }
                    self.complete_generics(sig, &mut bindings, cb_expr.span)?;
                    let result = self.substitute(&sig.result, &bindings, cb_expr.span)?;
                    if let Some(expected) = &expected_result {
                        self.expect(expected, &result, cb_expr.span)?;
                    }
                    Ok((result, bindings))
                })();
                match checked {
                    Ok((result, bindings)) => {
                        let domains = sig
                            .parameters
                            .iter()
                            .take(arguments.len())
                            .map(|p| self.substitute(&p.ty, &bindings, cb_expr.span))
                            .collect::<Result<Vec<_>, _>>()?;
                        checked_clauses.push((sig, result, bindings, domains));
                    }
                    Err(error) => reasons.push(error.message),
                }
            }
            let (mut results, mut domains, mut substitutions, mut mutates) =
                (Vec::new(), Vec::new(), None, false);
            let mut reachable = seed.clone();
            let mut accept_clause = |reachable: &mut Type,
                                     sig: &Signature,
                                     result: Type,
                                     bindings: BTreeMap<String, Type>,
                                     params: Vec<Type>|
             -> Result<(), Diagnostic> {
                if substitutions.as_ref().is_some_and(|prev| prev != &bindings) {
                    return Err(self.error("S106", "callback clauses infer conflicting generic substitutions; use one compatible generic schema across clauses", cb_expr.span));
                }
                substitutions = Some(bindings);
                if accumulating {
                    accumulator_types.push(params[0].clone());
                    *reachable = self.union_types(
                        [reachable.clone(), result.clone()],
                        "S106",
                        cb_expr.span,
                    )?;
                }
                domains.push(params);
                results.push(result);
                mutates |= sig.mutates;
                Ok(())
            };
            if accumulating {
                // Follow accumulator transitions without evaluating callbacks.
                let valid: Vec<_> = checked_clauses.iter().map(|(s, ..)| *s).collect();
                loop {
                    actual_args[0] = Some(reachable.clone());
                    let eligible: BTreeSet<_> =
                        ranked_candidates(valid.iter().copied(), &actual_args)
                            .into_iter()
                            .map(std::ptr::from_ref)
                            .collect();
                    let (mut progressed, mut pending) = (false, Vec::new());
                    for (sig, result, bindings, params) in checked_clauses {
                        if !eligible.contains(&std::ptr::from_ref(sig)) {
                            pending.push((sig, result, bindings, params));
                            continue;
                        }
                        accept_clause(&mut reachable, sig, result, bindings, params)?;
                        progressed = true;
                    }
                    checked_clauses = pending;
                    if !progressed || checked_clauses.is_empty() {
                        break;
                    }
                }
            } else {
                for (sig, result, bindings, params) in checked_clauses {
                    accept_clause(&mut reachable, sig, result, bindings, params)?;
                }
            }
            if results.is_empty() {
                return Err(self.error("S106", format!("{} callback does not accept the list's {} arguments: {}", builtin.name, join_types(&arguments), if reasons.is_empty() {
                    format!(
                        "expected a declared callback accepting {} positional arguments; found {}",
                        arguments.len(),
                        actuals[cb.index]
                    )
                } else {
                    reasons.join("; ")
                }), cb_expr.span));
            }
            if input_length != ListLength::Exact(0) {
                let mut covered = arguments.clone();
                if accumulating {
                    let contract =
                        self.union_types(accumulator_types.iter().cloned(), "S106", cb_expr.span)?;
                    if !accepts_argument(&contract, &reachable) {
                        return Err(self.error("S106", format!("{} accumulator contract is not closed: reachable values {reachable} must all be accepted by {contract}", builtin.name), cb_expr.span));
                    }
                    covered[0] = reachable;
                }
                if !callback_coverage(&domains, &covered, self.type_budget)
                    .map_err(self.err("S106", cb_expr.span))?
                {
                    return Err(self.error("S106", format!("{} callback clauses do not cover every combination of argument types {}; add clauses accepting the missing cases or use one helper with a complete input contract", builtin.name, join_types(&covered)), cb_expr.span));
                }
            }
            let stored = self.copy_substitutions(&substitutions.unwrap_or_default(), expr.span)?;
            self.checked.call_types.insert(span_key(expr.span), stored);
            if let Some(function) = &self.function {
                if mutates {
                    self.mutations.insert(function.clone());
                }
                if let ExprKind::Name(name) = &cb_expr.kind {
                    self.calls
                        .entry(function.clone())
                        .or_default()
                        .insert(name.clone());
                }
            }
            Some(self.union_types(results, "S106", cb_expr.span)?)
        } else {
            None
        };
        use Operation::*;
        let length = match def.operation {
            Map | Scan | Enumerate | Reverse | Sort => input_length,
            Filter if input_length == ListLength::Exact(0) => input_length,
            Unique if matches!(input_length, ListLength::Exact(0 | 1)) => input_length,
            Zip => match arg("other").expect("zip schema") {
                Type::List(_, other) => input_length.min(*other),
                _ => unreachable!("checked zip list"),
            },
            Take => input_length.min(
                constant_arg_count(builtin, &ordered_args, "count", None)
                    .map_or(ListLength::Unknown, ListLength::Exact),
            ),
            Drop => match (
                input_length,
                constant_arg_count(builtin, &ordered_args, "count", None),
            ) {
                (ListLength::Exact(len), Some(n)) => ListLength::Exact(len.saturating_sub(n)),
                (ListLength::Exact(0), _) => ListLength::Exact(0),
                _ => ListLength::Unknown,
            },
            _ => ListLength::Unknown,
        };
        let list = |ty| Type::List(Box::new(ty), length);
        let mut accumulator = if accumulator_types.is_empty() {
            initial.clone()
        } else {
            self.union_types(accumulator_types, "S106", expr.span)?
        };
        // Fold and reduce can return an unconverted seed when no callback runs.
        let uncalled = match def.operation {
            Fold => matches!(input_length, ListLength::Exact(0) | ListLength::Unknown),
            Reduce => matches!(input_length, ListLength::Exact(1) | ListLength::Unknown),
            _ => false,
        };
        for ty in callback
            .iter()
            .filter(|_| accumulating)
            .chain(uncalled.then_some(&initial))
        {
            if !accumulator.accepts(ty) {
                accumulator = self.union_types([accumulator, ty.clone()], "S106", expr.span)?;
            }
        }
        let result = match def.operation {
            Map => list(callback.expect("required callback")),
            FlatMap => {
                let alternatives = match callback.expect("required callback") {
                    Type::Union(types) => types,
                    ty => vec![ty],
                };
                let (elements, each) =
                    alternatives.into_iter().try_fold(
                        (Vec::new(), None::<ListLength>),
                        |(mut elems, each), alt| {
                            let Type::List(inner, len) = alt else {
                                return Err(self.error(
                                    "S106",
                                    format!("flat_map callback must return List<U>, found {alt}"),
                                    expr.span,
                                ));
                            };
                            elems.push(*inner);
                            Ok((
                                elems,
                                Some(each.map_or(len, |p| {
                                    if p == len { len } else { ListLength::Unknown }
                                })),
                            ))
                        },
                    )?;
                Type::List(
                    Box::new(self.union_types(elements, "S106", expr.span)?),
                    input_length
                        .checked_mul(each.unwrap_or(ListLength::Unknown))
                        .map_err(self.err("S106", expr.span))?,
                )
            }
            Filter | Take | Drop | Reverse => list(inner),
            Slice => unreachable!("checked above"),
            Reduce => accumulator,
            Fold => match (input_length, &initial, &accumulator) {
                (ListLength::Exact(0), Type::List(_, len), Type::List(i, _)) => {
                    Type::List(i.clone(), *len)
                }
                (ListLength::Exact(0), _, _) => initial,
                _ => accumulator,
            },
            Scan => list(accumulator),
            Any | All => Type::Bool,
            Find => Type::opt(inner),
            Position => Type::opt(Type::number()),
            Enumerate => list(Type::record([("index", Type::number()), ("value", inner)])),
            Zip => {
                let Type::List(other, _) = arg("other").expect("required other") else {
                    unreachable!("checked list argument")
                };
                list(Type::record([
                    ("left", inner),
                    ("right", other.as_ref().clone()),
                ]))
            }
            Sort | Unique => {
                let key = callback.as_ref().unwrap_or(&inner);
                if !ordered(key) {
                    return Err(self.error("S106", format!("{} needs ordered numeric or String keys, found {key}; use key= a declared projection function for records", builtin.name), expr.span));
                }
                list(inner)
            }
            BisectLeft | BisectRight => {
                if !ordered(&inner) {
                    return Err(self.error("S106", format!("{} requires an ascending list of ordered numeric or String values; found {inner}", builtin.name), expr.span));
                }
                Type::number()
            }
        };
        self.record_result(expr.span, &result)?;
        Ok(result)
    }
}

/// Prove coverage of the argument product, rather than independent parameter unions.
/// Explicit alternatives distribute; numeric intervals use canonical union normalization.
fn callback_coverage(
    domains: &[Vec<Type>],
    actual: &[Type],
    budget: &std::cell::Cell<usize>,
) -> Result<bool, String> {
    budget.set(
        budget
            .get()
            .checked_sub(1)
            .ok_or("callback coverage exceeds the type complexity budget")?,
    );
    if domains.iter().any(|d| {
        d.iter()
            .zip(actual)
            .all(|(exp, act)| accepts_argument(exp, act))
    }) {
        return Ok(true);
    }
    if let Some((index, Type::Union(alts))) = actual
        .iter()
        .enumerate()
        .find(|(_, ty)| matches!(ty, Type::Union(_)))
    {
        for alt in alts {
            for ty in actual.iter().chain(std::iter::once(alt)) {
                crate::type_algebra::charge(ty, budget)?;
            }
            let mut branch = actual.to_vec();
            branch[index] = alt.clone();
            if !callback_coverage(domains, &branch, budget)? {
                return Ok(false);
            }
        }
        return Ok(true);
    }
    for index in 0..actual.len() {
        let mut merged = Vec::new();
        for domain in domains.iter().filter(|d| {
            d.iter()
                .zip(actual)
                .enumerate()
                .all(|(o, (exp, act))| o == index || accepts_argument(exp, act))
        }) {
            crate::type_algebra::charge(&domain[index], budget)?;
            merged.push(domain[index].clone());
        }
        if !merged.is_empty() && accepts_argument(&Type::union(merged)?, &actual[index]) {
            return Ok(true);
        }
    }
    Ok(false)
}
