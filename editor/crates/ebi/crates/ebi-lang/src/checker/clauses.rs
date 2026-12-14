//! Clause selection uses checked type domains, never a second predicate language.
use super::*;
use ebi_core::math::cast::Cast;

type ClauseMatch<'e> = (Signature, Vec<Option<&'e Expr>>, Vec<Option<Type>>);

impl Checker<'_> {
    pub(super) fn declare_clauses(
        &mut self,
        statements: &[Statement],
    ) -> Result<BTreeMap<usize, usize>, Diagnostic> {
        let mut function_clauses = BTreeMap::new();
        let mut declared = BTreeSet::new();
        for statement in statements {
            let StatementKind::Function {
                capabilities,
                name,
                generics,
                parameters,
                result,
                ..
            } = &statement.kind
            else {
                continue;
            };
            if !declared.contains(name) {
                self.fresh(name, statement.span)?;
            }
            let resolved = self.generic_parameters(generics, statement.span)?;
            let mut vars = self.type_vars.clone();
            vars.extend(generic_variables(&resolved));
            let params = self.resolve_parameters(
                parameters
                    .iter()
                    .map(|p| (p.kind, p.name.as_str(), &p.ty, p.name_span)),
                &vars,
                0,
                true,
                statement.span,
            )?;
            let result = self.resolve_in(result, &vars, 0, statement.span)?;
            let signature = Signature {
                capabilities: *capabilities,
                mutates: false,
                generics: resolved,
                default_count: parameters.iter().filter(|p| p.default.is_some()).count(),
                parameters: params,
                result: Box::new(result),
            };
            let index = if declared.insert(name.clone()) {
                self.insert_env(name.clone(), Type::Function(signature), statement.span)?;
                0
            } else {
                // Charge disjointness work before mutating the environment entry.
                let previous_sigs = self.env[name.as_str()].signatures().to_vec();
                for previous in &previous_sigs {
                    for parameter in &previous.parameters {
                        crate::type_algebra::charge(&parameter.ty, self.type_budget).map_err(
                            |reason| {
                                self.error(
                                    "S105",
                                    format!("function clause analysis budget exceeded: {reason}; split '{name}' into smaller helpers"),
                                    statement.span,
                                )
                            },
                        )?;
                    }
                    if !(previous.capabilities == signature.capabilities
                        && previous.generics == signature.generics
                        && previous.default_count == signature.default_count
                        && previous.parameters.len() == signature.parameters.len()
                        && previous
                            .parameters
                            .iter()
                            .zip(&signature.parameters)
                            .all(|(a, b)| a.name == b.name && a.kind == b.kind))
                    {
                        return Err(self.error("S126", format!("clauses of '{name}' must use the same parameter names, binding kinds, generic declarations and default positions"), statement.span));
                    }
                    if matches!(previous.result.as_ref(), Type::Signal(_))
                        != matches!(signature.result.as_ref(), Type::Signal(_))
                    {
                        return Err(self.error("S126", format!("clauses of '{name}' must agree whether the return value is a signal; write sig ReturnType on every clause or none"), statement.span));
                    }
                    if previous
                        .parameters
                        .iter()
                        .zip(&signature.parameters)
                        .all(|(a, b)| a.ty.overlaps(&b.ty))
                    {
                        return Err(self.error("S126", format!("ambiguous clauses for '{name}': {} overlaps {}; make at least one parameter domain disjoint (for example Int < 1 and Int >= 1)", Type::Function(previous.clone()), Type::Function(signature.clone())), statement.span));
                    }
                }
                let existing = self.mutate_env(name, statement.span)?;
                let index = existing.signatures().len();
                match existing {
                    Type::Function(previous) => {
                        *existing = Type::Overloaded(vec![previous.clone(), signature]);
                    }
                    Type::Overloaded(clauses) => clauses.push(signature),
                    _ => unreachable!(),
                }
                index
            };
            function_clauses.insert(statement.span.start, index);
        }
        Ok(function_clauses)
    }

    pub(super) fn clause_signature<'e>(
        &mut self,
        signatures: &[Signature],
        args: &'e [(Option<String>, Expr)],
        span: Span,
    ) -> Result<ClauseMatch<'e>, Diagnostic> {
        let first = &signatures[0];
        let ordered = self.signature_arguments(args, first, false, span)?;
        let mut actual = ordered
            .iter()
            .enumerate()
            .map(|(index, value)| {
                value
                    .map(|value| {
                        if let Some(ty) = literal_type(value) {
                            return Ok(ty);
                        }
                        let expected =
                            union_param_type(signatures, index).expect("nonempty clauses");
                        self.expression(value, Some(&expected))
                    })
                    .transpose()
            })
            .collect::<Result<Vec<_>, _>>()?;
        if candidates(signatures.iter(), &actual, false).is_empty()
            && first.parameters.iter().any(|p| p.kind == BindingKind::Sig)
        {
            let mut fallback = signatures
                .iter()
                .filter_map(|sig| {
                    let conversions =
                        sig.parameters
                            .iter()
                            .zip(&actual)
                            .map(|(param, actual)| match actual {
                                None => Some(None),
                                Some(ty) if param.ty.overlaps(ty) => Some(None),
                                Some(ty) => coerce_type(&param.ty, ty, CastContext::Argument)
                                    .map(|(_, c)| c),
                            })
                            .collect::<Option<Vec<_>>>()?;
                    let cost = conversions.iter().flatten().fold((0, 0), add_cast_cost);
                    Some((sig, conversions, cost))
                })
                .collect::<Vec<_>>();
            fallback.sort_by_key(|(_, _, cost)| *cost);
            if let Some((sig, conversions, cost)) = fallback.first() {
                if !fallback
                    .iter()
                    .skip(1)
                    .take_while(|(_, _, other)| other != cost)
                    .any(|(_, other, _)| other != conversions)
                {
                    return Err(self.error("S127", "ambiguous implicit conversion across function clauses; use float(...) or str(...) on the argument you want to convert", span));
                }
                for (index, (value, convert)) in ordered.iter().zip(conversions).enumerate() {
                    if let (Some(value), Some(_)) = (value, convert) {
                        let ty = actual[index].take().expect("checked argument");
                        actual[index] = Some(self.coerce_argument(
                            &sig.parameters[index].ty,
                            ty,
                            value.span,
                        )?);
                    }
                }
            }
        }
        let matching = ranked_candidates(signatures.iter(), &actual);
        let Some(first) = matching.first() else {
            return Err(self.error(
                "S127",
                format!(
                    "no function clause accepts these argument types: {}; accepted clauses: {}",
                    actual
                        .iter()
                        .map(|ty| ty.as_ref().map_or("default".into(), ToString::to_string))
                        .collect::<Vec<_>>()
                        .join(", "),
                    Type::Overloaded(signatures.to_vec())
                ),
                span,
            ));
        };
        let mut combined = (*first).clone();
        for (index, parameter) in combined.parameters.iter_mut().enumerate() {
            parameter.ty = Type::union(matching.iter().map(|s| s.parameters[index].ty.clone()))
                .expect("nonempty candidates");
        }
        let result = Type::union(matching.iter().map(|s| strip_signal(&s.result).clone()))
            .expect("nonempty candidates");
        combined.result = Box::new(if matches!(combined.result.as_ref(), Type::Signal(_)) {
            Type::signal(result)
        } else {
            result
        });
        combined.mutates = matching.iter().any(|s| s.mutates);
        Ok((combined, ordered, actual))
    }

    pub(super) fn complete_generics(
        &self,
        signature: &Signature,
        substitutions: &mut BTreeMap<String, Type>,
        span: Span,
    ) -> Result<(), Diagnostic> {
        for parameter in &signature.generics {
            if !substitutions.contains_key(&parameter.name) {
                let default = parameter.default.as_ref().ok_or_else(|| {
                    self.error(
                        "S123",
                        format!(
                            "cannot infer type parameter '{}'; provide explicit <Type> arguments or declare a default",
                            parameter.name
                        ),
                        span,
                    )
                })?;
                substitutions.insert(
                    parameter.name.clone(),
                    self.substitute(default, substitutions, span)?,
                );
            }
            if let Some(bound) = &parameter.constraint {
                self.check_constraint(
                    &parameter.name,
                    &bound.substitute(substitutions),
                    &substitutions[&parameter.name],
                    span,
                    "type",
                )?;
            }
        }
        Ok(())
    }
}

fn add_cast_cost((n, text): (usize, usize), cast: &Cast) -> (usize, usize) {
    let (a, b) = cast.cost();
    (n + a, text + b)
}

pub(super) fn union_param_type(signatures: &[Signature], index: usize) -> Result<Type, String> {
    Type::union(signatures.iter().map(|s| s.parameters[index].ty.clone()))
}

fn arity_matches(signature: &Signature, actual: &[Option<Type>]) -> bool {
    (signature.parameters.len() - signature.default_count..=signature.parameters.len())
        .contains(&actual.len())
}

fn argument_cast(
    parameter: &ebi_core::FunctionParameter,
    actual: Option<&Type>,
    allow_casts: bool,
) -> Option<Option<Cast>> {
    let Some(actual) = actual.filter(|actual| !parameter.ty.overlaps(actual)) else {
        return Some(None);
    };
    if !allow_casts || parameter.kind == BindingKind::Sig {
        return None;
    }
    Cast::cheapest(&parameter.ty, actual).map(Some)
}

pub(super) fn candidates<'a>(
    signatures: impl Iterator<Item = &'a Signature>,
    actual: &[Option<Type>],
    allow_casts: bool,
) -> Vec<&'a Signature> {
    signatures
        .filter(|sig| {
            arity_matches(sig, actual)
                && sig
                    .parameters
                    .iter()
                    .zip(actual)
                    .all(|(p, a)| argument_cast(p, a.as_ref(), allow_casts).is_some())
        })
        .collect()
}

pub(super) fn accepts_argument(expected: &Type, actual: &Type) -> bool {
    expected.accepts(actual) || coerce_type(expected, actual, CastContext::Argument).is_some()
}

pub(super) fn overlaps_argument(expected: &Type, actual: &Type) -> bool {
    expected.overlaps(actual) || Cast::cheapest(expected, actual).is_some()
}

pub(super) fn ranked_candidates<'a>(
    signatures: impl Iterator<Item = &'a Signature> + Clone,
    actual: &[Option<Type>],
) -> Vec<&'a Signature> {
    let direct = candidates(signatures.clone(), actual, false);
    // Several direct clauses can cover the whole domain of a single argument.
    if let [Some(actual)] = actual
        && Type::union(direct.iter().map(|s| s.parameters[0].ty.clone()))
            .is_ok_and(|domain| domain.accepts(actual))
    {
        return direct;
    }
    let possible: Vec<_> = signatures
        .filter(|sig| arity_matches(sig, actual))
        .filter_map(|sig| {
            let (mut minimum, mut maximum) = ((0, 0), Some((0, 0)));
            for (param, actual) in sig.parameters.iter().zip(actual) {
                let Some(actual) = actual.as_ref().filter(|a| !param.ty.accepts(a)) else {
                    continue;
                };
                if let Some(cast) = argument_cast(param, Some(actual), true)? {
                    minimum = add_cast_cost(minimum, &cast);
                }
                maximum = maximum.and_then(|cost| {
                    if param.kind == BindingKind::Sig {
                        return None;
                    }
                    let (_, conv) = coerce_type(&param.ty, actual, CastContext::Argument)?;
                    Some(add_cast_cost(cost, &conv.filter(|c| c.guaranteed(actual))?))
                });
            }
            Some((sig, minimum, maximum))
        })
        .collect();
    let best_guaranteed = possible
        .iter()
        .filter_map(|&(_, _, max)| max)
        .min()
        .unwrap_or((usize::MAX, usize::MAX));
    possible
        .into_iter()
        .filter_map(|(sig, cost, _)| (cost <= best_guaranteed).then_some(sig))
        .collect()
}

pub(super) fn refined_context(ty: &Type) -> bool {
    matches!(ty, Type::RefinedNumeric(_))
        || matches!(ty, Type::Union(types) if types.iter().any(refined_context))
}

pub(super) fn literal_number(expr: &Expr) -> Option<Number> {
    match &expr.kind {
        ExprKind::Number(text) => Number::parse(text).ok(),
        ExprKind::Unary(op, value) if matches!(op.as_str(), "+" | "-") => {
            let mut n = literal_number(value)?;
            if op == "-" {
                n.value = -n.value;
            }
            Some(n)
        }
        _ => None,
    }
}

pub(super) fn literal_type(expr: &Expr) -> Option<Type> {
    match &expr.kind {
        ExprKind::String(text) => Some(Type::StringLiteral(text.clone().into())),
        _ => literal_number(expr)
            .map(|n| Type::RefinedNumeric(ebi_core::math::domain::NumericDomain::singleton(n))),
    }
}

pub(super) fn infer(
    parameter: &Type,
    actual: &Type,
    bindings: &mut BTreeMap<String, Type>,
    budget: &std::cell::Cell<usize>,
) -> Result<(), String> {
    match (strip_signal(parameter), strip_signal(actual)) {
        (Type::Union(patterns), actual) => {
            for pattern in patterns {
                let mut candidate = bindings.clone();
                if infer(pattern, actual, &mut candidate, budget).is_ok()
                    && pattern.substitute(&candidate).accepts(actual)
                {
                    *bindings = candidate;
                    return Ok(());
                }
            }
        }
        (param @ (Type::Variable(name) | Type::BoundedVariable(name, _)), actual) => {
            if let Some(previous) = bindings.get(name) {
                if !previous.accepts(actual) {
                    return Err(format!(
                        "generic '{name}' was {previous:?}, but this argument is {actual:?}"
                    ));
                }
            } else if *actual != Type::Unknown {
                let actual = match param {
                    Type::BoundedVariable(_, bound)
                        if (matches!(bound.as_ref(), TypeBound::Numeric)
                            || matches!(bound.as_ref(), TypeBound::Type(t) if matches!(t.as_ref(), Type::Numeric(Unit::Number))))
                            && actual.numeric_unit() == Some(Unit::Number) =>
                    {
                        Type::number()
                    }
                    Type::BoundedVariable(_, bound)
                        if matches!(bound.as_ref(), TypeBound::Type(_)) =>
                    {
                        actual.clone()
                    }
                    _ => actual.clone().widen_literals(),
                };
                crate::type_algebra::charge(&actual, budget)?;
                bindings.insert(name.clone(), actual);
            }
        }
        (Type::List(a, _), Type::List(b, _))
        | (Type::Option(a), Type::Option(b))
        | (Type::Array(a), Type::Array(b))
        | (Type::Curve(a), Type::Curve(b))
        | (Type::Series(a), Type::Series(b)) => infer(a, b, bindings, budget)?,
        (Type::DataFrame { row: a, groups: ga }, Type::DataFrame { row: b, groups: gb })
            if ga == gb =>
        {
            infer(a, b, bindings, budget)?
        }
        (Type::Function(p), Type::Function(a)) => {
            for (p, a) in p.parameters.iter().zip(&a.parameters) {
                infer(&p.ty, &a.ty, bindings, budget)?;
            }
            infer(&p.result, &a.result, bindings, budget)?;
        }
        (Type::Record(a), Type::Record(b)) => {
            for (name, ty) in a {
                if let Some(actual) = b.get(name) {
                    infer(ty, actual, bindings, budget)?;
                }
            }
        }
        _ => {}
    }
    Ok(())
}

pub(super) fn generic_variable(parameter: &GenericParameter<Type, TypeBound>) -> Type {
    parameter.constraint.as_ref().map_or_else(
        || Type::Variable(parameter.name.clone()),
        |bound| Type::BoundedVariable(parameter.name.clone(), Box::new(bound.clone())),
    )
}
pub(super) fn generic_variables(
    parameters: &[GenericParameter<Type, TypeBound>],
) -> BTreeMap<String, Type> {
    parameters
        .iter()
        .map(|p| (p.name.clone(), generic_variable(p)))
        .collect()
}
