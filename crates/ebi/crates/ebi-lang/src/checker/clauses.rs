//! Clause selection uses checked type domains, never a second predicate language.
use super::*;
use ebi_core::math::cast::Cast;

impl Checker<'_> {
    pub(super) fn declare_clauses(
        &mut self,
        module: &Module,
        env: &mut Environment,
        outer_variables: &BTreeMap<String, Type>,
    ) -> Result<BTreeMap<usize, usize>, Diagnostic> {
        let mut function_clauses = BTreeMap::new();
        let mut declared_functions = BTreeSet::new();
        for statement in &module.statements {
            if let StatementKind::Function {
                capabilities,
                name,
                generics,
                parameters,
                result,
                ..
            } = &statement.kind
            {
                if !declared_functions.contains(name) {
                    self.fresh(name, env, statement.span)?;
                }
                let resolved = self.generic_parameters(generics, env, statement.span)?;
                let mut variables = outer_variables.clone();
                variables.extend(generic_variables(&resolved));
                let mut seen = BTreeSet::new();
                let mut params = vec![];
                for parameter in parameters {
                    let name = &parameter.name;
                    let ty = &parameter.ty;
                    self.fresh(name, env, statement.span)?;
                    if !seen.insert(name) {
                        return Err(self.error(
                            "S103",
                            format!("duplicate parameter '{name}'"),
                            statement.span,
                        ));
                    }
                    let ty = self.resolve(ty, &variables, 0, statement.span)?;
                    if ty.contains_signal() {
                        return Err(self.error("S106","write sig before the parameter name, for example fn f(sig value:Number), rather than using sig in its value type",parameter.name_span));
                    }
                    params.push(ebi_core::FunctionParameter {
                        name: name.clone(),
                        ty,
                        kind: parameter.kind,
                    });
                }
                let result = self.resolve(result, &variables, 0, statement.span)?;
                let signature = Signature {
                    capabilities: *capabilities,
                    mutates: false,
                    generics: resolved,
                    default_count: parameters
                        .iter()
                        .filter(|parameter| parameter.default.is_some())
                        .count(),
                    parameters: params,
                    result: Box::new(result),
                };
                let index = if declared_functions.insert(name.clone()) {
                    self.insert_environment(
                        env,
                        name.clone(),
                        Type::Function(signature),
                        statement.span,
                    )?;
                    0
                } else {
                    let existing = self.mutate_environment(env, name, statement.span)?;
                    for previous in existing.signatures() {
                        // Disjointness is decidable but pairwise; charge traversal
                        // work against the same finite budget as schema expansion.
                        let mut remaining = self.type_budget.get();
                        for parameter in &previous.parameters {
                            ebi_core::type_budget::charge(&parameter.ty,&mut remaining).map_err(|reason|self.error("S105",format!("function clause analysis budget exceeded: {reason}; split '{name}' into smaller helpers"),statement.span))?;
                        }
                        self.type_budget.set(remaining);
                        if previous.capabilities != signature.capabilities
                            || previous.generics != signature.generics
                            || previous.default_count != signature.default_count
                            || previous.parameters.len() != signature.parameters.len()
                            || previous
                                .parameters
                                .iter()
                                .zip(&signature.parameters)
                                .any(|(a, b)| a.name != b.name || a.kind != b.kind)
                        {
                            return Err(self.error("S126",format!("clauses of '{name}' must use the same parameter names, binding kinds, generic declarations and default positions"),statement.span));
                        }
                        if matches!(previous.result.as_ref(), Type::Signal(_))
                            != matches!(signature.result.as_ref(), Type::Signal(_))
                        {
                            return Err(self.error("S126",format!("clauses of '{name}' must agree whether the return value is a signal; write sig ReturnType on every clause or none"),statement.span));
                        }
                        if previous
                            .parameters
                            .iter()
                            .zip(&signature.parameters)
                            .all(|(a, b)| a.ty.overlaps(&b.ty))
                        {
                            return Err(self.error("S126",format!("ambiguous clauses for '{name}': {} overlaps {}; make at least one parameter domain disjoint (for example Int < 1 and Int >= 1)",Type::Function(previous.clone()),Type::Function(signature.clone())),statement.span));
                        }
                    }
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
        }
        Ok(function_clauses)
    }
    pub(super) fn clause_signature(
        &mut self,
        signatures: &[Signature],
        args: &[(Option<String>, Expr)],
        env: &Environment,
        variables: &BTreeMap<String, Type>,
        span: Span,
    ) -> Result<(Signature, Vec<Option<Type>>), Diagnostic> {
        let first = &signatures[0];
        let ordered = self.arguments(
            args,
            &first
                .parameters
                .iter()
                .enumerate()
                .map(|(index, p)| {
                    (
                        p.name.as_str(),
                        p.ty.clone(),
                        index < first.parameters.len() - first.default_count,
                    )
                })
                .collect::<Vec<_>>(),
            span,
        )?;
        let mut actual = ordered
            .iter()
            .enumerate()
            .map(|(index, value)| {
                value
                    .map(|value| {
                        if let Some(number) = literal_number(value) {
                            return Ok(Type::RefinedNumeric(
                                ebi_core::math::domain::NumericDomain::singleton(number),
                            ));
                        }
                        if let ExprKind::String(text) = &value.kind {
                            return Ok(Type::StringLiteral(text.clone().into()));
                        }
                        let expected = Type::union(
                            signatures
                                .iter()
                                .map(|signature| signature.parameters[index].ty.clone()),
                        )
                        .expect("nonempty clauses");
                        self.expression(value, env, Some(&expected), variables)
                    })
                    .transpose()
            })
            .collect::<Result<Vec<_>, _>>()?;
        let matching = candidates(signatures.iter(), &actual, false);
        if matching.is_empty() && first.parameters.iter().any(|p| p.kind == BindingKind::Sig) {
            let mut fallback = signatures
                .iter()
                .filter_map(|signature| {
                    let conversions = signature
                        .parameters
                        .iter()
                        .zip(&actual)
                        .map(|(parameter, actual)| match actual {
                            None => Some(None),
                            Some(actual) if parameter.ty.overlaps(actual) => Some(None),
                            Some(actual) => {
                                coerce_type(&parameter.ty, actual, CastContext::Argument)
                                    .map(|(_, cast)| cast)
                            }
                        })
                        .collect::<Option<Vec<_>>>()?;
                    let cost = conversions
                        .iter()
                        .flatten()
                        .fold((0, 0), |(n, text), cast| {
                            let (a, b) = cast.cost();
                            (n + a, text + b)
                        });
                    Some((signature, conversions, cost))
                })
                .collect::<Vec<_>>();
            fallback.sort_by_key(|(_, _, cost)| *cost);
            if let Some((signature, conversions, cost)) = fallback.first() {
                if fallback
                    .iter()
                    .skip(1)
                    .take_while(|(_, _, other)| other == cost)
                    .any(|(_, other, _)| other != conversions)
                {
                    return Err(self.error("S127", "ambiguous implicit conversion across function clauses; use float(...) or str(...) on the argument you want to convert", span));
                }
                for (index, (value, convert)) in ordered.iter().zip(conversions).enumerate() {
                    if let (Some(value), Some(_)) = (value, convert) {
                        let ty = actual[index].take().expect("checked argument");
                        actual[index] = Some(self.coerce_argument(
                            &signature.parameters[index].ty,
                            ty,
                            value.span,
                        )?);
                    }
                }
            }
        }
        let candidates = ranked_candidates(signatures.iter(), &actual);
        let Some(first) = candidates.first() else {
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
            parameter.ty = Type::union(
                candidates
                    .iter()
                    .map(|signature| signature.parameters[index].ty.clone()),
            )
            .expect("nonempty candidates");
        }
        combined.result = Box::new(if matches!(combined.result.as_ref(), Type::Signal(_)) {
            Type::Signal(Box::new(
                Type::union(candidates.iter().map(|signature| {
                    if let Type::Signal(inner) = signature.result.as_ref() {
                        inner.as_ref().clone()
                    } else {
                        unreachable!("checked common return mode")
                    }
                }))
                .expect("nonempty candidates"),
            ))
        } else {
            Type::union(
                candidates
                    .iter()
                    .map(|signature| signature.result.as_ref().clone()),
            )
            .expect("nonempty candidates")
        });
        combined.mutates = candidates.iter().any(|signature| signature.mutates);

        Ok((combined, actual))
    }

    pub(super) fn complete_generics(
        &self,
        signature: &Signature,
        substitutions: &mut BTreeMap<String, Type>,
        span: Span,
    ) -> Result<(), Diagnostic> {
        for parameter in &signature.generics {
            if !substitutions.contains_key(&parameter.name) {
                let default=parameter.default.as_ref().ok_or_else(||self.error("S123",format!("cannot infer type parameter '{}'; provide explicit <Type> arguments or declare a default",parameter.name),span))?;
                substitutions.insert(
                    parameter.name.clone(),
                    self.substitute(default, substitutions, span)?,
                );
            }
            let actual = &substitutions[&parameter.name];
            if let Some(bound) = &parameter.constraint
                && !bound.substitute(substitutions).accepts(actual)
            {
                return Err(self.error(
                    "S106",
                    format!(
                        "type {actual} does not satisfy constraint {bound:?} for '{}'",
                        parameter.name
                    ),
                    span,
                ));
            }
        }
        Ok(())
    }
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
        .filter(|signature| {
            arity_matches(signature, actual)
                && signature
                    .parameters
                    .iter()
                    .zip(actual)
                    .all(|(parameter, actual)| {
                        argument_cast(parameter, actual.as_ref(), allow_casts).is_some()
                    })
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
        && Type::union(
            direct
                .iter()
                .map(|signature| signature.parameters[0].ty.clone()),
        )
        .is_ok_and(|domain| domain.accepts(actual))
    {
        return direct;
    }
    let possible = signatures
        .filter(|signature| arity_matches(signature, actual))
        .filter_map(|signature| {
            let mut minimum = (0, 0);
            let mut maximum = Some((0, 0));
            for (parameter, actual) in signature.parameters.iter().zip(actual) {
                let Some(actual) = actual else {
                    continue;
                };
                let expected = &parameter.ty;
                if expected.accepts(actual) {
                    continue;
                }
                if let Some(cast) = argument_cast(parameter, Some(actual), true)? {
                    let (count, text) = cast.cost();
                    minimum.0 += count;
                    minimum.1 += text;
                }
                maximum = maximum.and_then(|(count, text)| {
                    if parameter.kind == BindingKind::Sig {
                        return None;
                    }
                    let (_, conversion) = coerce_type(expected, actual, CastContext::Argument)?;
                    let (a, b) = conversion.filter(|cast| cast.guaranteed(actual))?.cost();
                    Some((count + a, text + b))
                });
            }
            Some((signature, minimum, maximum))
        })
        .collect::<Vec<_>>();
    let best_guaranteed = possible
        .iter()
        .filter_map(|&(_, _, maximum)| maximum)
        .min()
        .unwrap_or((usize::MAX, usize::MAX));
    possible
        .into_iter()
        .filter_map(|(signature, cost, _)| (cost <= best_guaranteed).then_some(signature))
        .collect()
}

pub(super) fn refined_context(ty: &Type) -> bool {
    matches!(ty, Type::RefinedNumeric(_))
        || matches!(ty,Type::Union(types) if types.iter().any(refined_context))
}

pub(super) fn literal_number(expr: &Expr) -> Option<Number> {
    match &expr.kind {
        ExprKind::Number(text) => Number::parse(text).ok(),
        ExprKind::Unary(operator, value) if matches!(operator.as_str(), "+" | "-") => {
            let mut number = literal_number(value)?;
            if operator == "-" {
                number.value = -number.value;
            }
            Some(number)
        }
        _ => None,
    }
}

pub(super) fn infer(
    parameter: &Type,
    actual: &Type,
    bindings: &mut BTreeMap<String, Type>,
    budget: &std::cell::Cell<usize>,
) -> Result<(), String> {
    match (parameter, actual) {
        (Type::Signal(inner), Type::Signal(actual)) => infer(inner, actual, bindings, budget)?,
        (Type::Signal(inner), actual) => infer(inner, actual, bindings, budget)?,
        (parameter, Type::Signal(actual)) => infer(parameter, actual, bindings, budget)?,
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

        (Type::Variable(name) | Type::BoundedVariable(name, _), actual) => {
            if let Some(previous) = bindings.get(name) {
                if !previous.accepts(actual) {
                    return Err(format!(
                        "generic '{name}' was {previous:?}, but this argument is {actual:?}"
                    ));
                }
            } else if *actual != Type::Unknown {
                let actual = if matches!(parameter,Type::BoundedVariable(_,bound) if (matches!(bound.as_ref(),TypeBound::Numeric) || matches!(bound.as_ref(),TypeBound::Type(ty) if matches!(ty.as_ref(),Type::Numeric(Unit::Number)))))
                    && actual.numeric_unit() == Some(Unit::Number)
                {
                    Type::Numeric(Unit::Number)
                } else if matches!(parameter,Type::BoundedVariable(_,bound) if matches!(bound.as_ref(),TypeBound::Type(_)))
                {
                    actual.clone()
                } else {
                    actual.clone().widen_literals()
                };
                let mut remaining = budget.get();
                ebi_core::type_budget::charge(&actual, &mut remaining)?;
                budget.set(remaining);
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
        (Type::Function(parameter), Type::Function(actual)) => {
            for (parameter, actual) in parameter.parameters.iter().zip(&actual.parameters) {
                infer(&parameter.ty, &actual.ty, bindings, budget)?;
            }
            infer(&parameter.result, &actual.result, bindings, budget)?;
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
