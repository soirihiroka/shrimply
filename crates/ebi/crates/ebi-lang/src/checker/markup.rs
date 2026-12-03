use super::*;
use std::sync::Arc;

pub(super) fn arguments<'a>(
    lowered: &'a BTreeMap<(usize, usize), CallArguments>,
    span: Span,
    original: &'a [(Option<String>, Expr)],
) -> &'a [(Option<String>, Expr)] {
    lowered
        .get(&(span.start, span.end))
        .map_or(original, AsRef::as_ref)
}

impl Checker<'_> {
    pub(super) fn native_markup_arguments(
        &mut self,
        expr: &Expr,
        name: &str,
        receiver: bool,
    ) -> Result<Option<CallArguments>, Diagnostic> {
        if !matches!(
            expr.kind,
            ExprKind::Call {
                markup: Some(_),
                ..
            }
        ) {
            return Ok(None);
        }
        let parameters = self
            .builtin(name)
            .expect("registered callable")
            .parameters
            .iter()
            .skip(usize::from(receiver))
            .map(|parameter| (parameter.name, parameter.ty.clone()))
            .collect();
        self.lower_markup_arguments(expr, parameters)
    }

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
                .find(|(argument, _)| *argument == name)
                .map(|(_, ty)| ty)
        };
        let supplied = |name: &str| {
            args.iter()
                .any(|(argument, _)| argument.as_deref() == Some(name))
        };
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
            let named_value = attribute
                .split_once('-')
                .and_then(|(name, value)| Some((name, value, parameter(name)?)));
            if let Some((name, kind)) = named_value
                .and_then(|(name, value, ty)| shorthand_value(value, ty).map(|kind| (name, kind)))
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
                .map_err(|error| self.error("S124", error, *span))?
            {
                let arguments = crate::utilities::lower(&target, attribute, *span, |name| {
                    parameter(name).is_some()
                }).map_err(|error| {
                    let message = named_value.map_or(error, |(name, _, ty)| {
                        format!("'{attribute}' is not a shorthand value for {name}: {ty}; use {name}={{value}}")
                    });
                    self.error("S124", message, *span)
                })?;
                shorthand.extend(arguments);
            }
        }
        if let Some(fill) = gradient
            .finish(supplied("fill"))
            .map_err(|(message, span)| self.error("S124", message, span))?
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
        let color_argument = |name: &Option<String>, value: &Expr| {
            matches!(value.kind, ExprKind::String(_))
                && name
                    .as_deref()
                    .and_then(parameter)
                    .is_some_and(|ty| ty.accepts(&Type::Color) && !ty.accepts(&Type::String))
        };
        if shorthand.is_empty() && !args.iter().any(|(name, value)| color_argument(name, value)) {
            return Ok(None);
        }
        let lowered: CallArguments = args
            .iter()
            .map(|(name, value)| {
                let value = if color_argument(name, value) {
                    Expr::new(
                        ExprKind::Call {
                            callee: Box::new(Expr::new(
                                ExprKind::Name("Color".into()),
                                implicit_span,
                            )),
                            types: Vec::new(),
                            args: [(None, value.clone())].into(),
                            markup: None,
                        },
                        value.span,
                    )
                } else {
                    value.clone()
                };
                (name.clone(), value)
            })
            .chain(
                shorthand
                    .into_iter()
                    .map(|(name, value)| (Some(name), value)),
            )
            .collect();
        self.environment_bytes(
            lowered.len() * std::mem::size_of::<(Option<String>, Expr)>(),
            expr.span,
        )?;
        self.markup_arguments
            .insert((expr.span.start, expr.span.end), Arc::clone(&lowered));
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
