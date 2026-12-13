use super::*;
use std::sync::Arc;

pub(super) fn arguments<'a>(
    lowered: &'a BTreeMap<(usize, usize), CallArguments>,
    span: Span,
    original: &'a [(Option<String>, Expr)],
) -> &'a [(Option<String>, Expr)] {
    lowered.get(&span_key(span)).map_or(original, AsRef::as_ref)
}

impl Checker<'_> {
    pub(super) fn lower_markup_arguments(
        &mut self,
        expr: &Expr,
        parameters: Vec<(&str, Type)>,
    ) -> Result<Option<CallArguments>, Diagnostic> {
        let ExprKind::Call {
            callee,
            args,
            markup: Some(attributes),
            ..
        } = &expr.kind
        else {
            unreachable!("markup call")
        };
        let parameter = |name: &str| {
            parameters
                .iter()
                .find_map(|(arg, ty)| (*arg == name).then_some(ty))
        };
        let supplied = |name: &str| args.iter().any(|(arg, _)| arg.as_deref() == Some(name));
        let target = callee.qualified_name().expect("named markup callable");
        let supports_gradient =
            parameter("fill").is_some_and(|ty| ty.accepts(&ebi_core::Paint::gradient_type()));
        let mut gradient = crate::utilities::Gradient::default();
        let mut shorthand = BTreeMap::new();
        for BareAttribute {
            name: attribute,
            span,
        } in attributes
        {
            let named = attribute
                .split_once('-')
                .and_then(|(name, value)| Some((name, value, parameter(name)?)));
            if let Some((name, kind)) = named
                .and_then(|(name, value, ty)| shorthand_value(value, ty).map(|k| (name, k)))
                .or_else(|| {
                    let ty = parameter(attribute)?;
                    (ty.accepts(&Type::Bool) || matches!(ty, Type::Variable(_)))
                        .then_some((attribute.as_str(), ExprKind::Bool(true)))
                })
            {
                shorthand.insert(name.to_owned(), Expr::new(kind, *span));
                continue;
            }
            if !gradient
                .apply(&target, attribute, *span, supports_gradient)
                .map_err(self.err("S124", *span))?
            {
                let lowered = crate::utilities::lower(&target, attribute, *span, |name| {
                    parameter(name).is_some()
                })
                .map_err(|err| {
                    self.error(
                        "S124",
                        named.map_or(err, |(name, _, ty)| {
                            format!("'{attribute}' is not a shorthand value for {name}: {ty}; use {name}={{value}}")
                        }),
                        *span,
                    )
                })?;
                shorthand.extend(lowered);
            }
        }
        if let Some(fill) = gradient
            .finish(supplied("fill"))
            .map_err(|(msg, span)| self.error("S124", msg, span))?
        {
            shorthand.insert("fill".into(), fill);
        }
        shorthand.retain(|name, _| !supplied(name));
        let implicit_span = Span {
            end: callee.span.start,
            ..callee.span
        };
        for (name, ty) in &parameters {
            if *ty == Type::Bool && !supplied(name) {
                shorthand
                    .entry((*name).into())
                    .or_insert_with(|| Expr::new(ExprKind::Bool(false), implicit_span));
            }
        }
        let color_arg = |name: &Option<String>, value: &Expr| {
            let ExprKind::String(text) = &value.kind else {
                return false;
            };
            name.as_deref().and_then(parameter).is_some_and(|ty| {
                ty.accepts(&Type::Color)
                    && !ty.accepts(&Type::String)
                    && !ty.string_literal_choices().contains(&text.as_str())
            })
        };
        if shorthand.is_empty() && !args.iter().any(|(n, v)| color_arg(n, v)) {
            return Ok(None);
        }
        let lowered: CallArguments = args
            .iter()
            .map(|(name, value)| {
                let value = if color_arg(name, value) {
                    Expr::call(
                        Expr::name("Color", implicit_span),
                        [(None, value.clone())].into(),
                        value.span,
                    )
                } else {
                    value.clone()
                };
                (name.clone(), value)
            })
            .chain(shorthand.into_iter().map(|(n, v)| (Some(n), v)))
            .collect();
        self.environment_bytes(
            lowered.len() * std::mem::size_of::<(Option<String>, Expr)>(),
            expr.span,
        )?;
        self.checked
            .markup_arguments
            .insert(span_key(expr.span), Arc::clone(&lowered));
        Ok(Some(lowered))
    }
}

fn shorthand_value(value: &str, ty: &Type) -> Option<ExprKind> {
    if ty.string_literal_choices().contains(&value) {
        return Some(ExprKind::String(value.into()));
    }
    let numeric = Type::Numeric(Number::parse(value).ok()?.unit);
    ty.overlaps(&numeric)
        .then(|| ExprKind::Number(value.into()))
}
