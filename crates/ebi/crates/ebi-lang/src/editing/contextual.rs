use super::{
    Completion, CompletionCandidate, CompletionKind, collect_symbols, local_callee, visible,
};
use crate::{
    ast::{Expr, ExprKind, StatementKind, TypeExpr},
    core::{Color, Span, Type, code::Highlight, template::quote_string},
    parser::{MarkupOpening, Recovery},
    prelude, utilities,
};
use std::ops::Range;

pub fn markup_opening_at(openings: &[MarkupOpening], offset: usize) -> Option<&MarkupOpening> {
    let mut index = openings
        .partition_point(|opening| opening.name_span.start <= offset)
        .checked_sub(1)?;
    loop {
        let opening = &openings[index];
        if contains(opening.element_span, offset)
            && (contains(opening.name_span, offset)
                || contains(opening.span, offset)
                || opening.closing.is_some_and(|span| contains(span, offset))
                || prelude::builtin(&opening.name).is_some_and(|builtin| {
                    matches!(builtin.content, prelude::MarkupContent::Literal { .. })
                }))
        {
            return Some(opening);
        }
        index = opening.parent?;
    }
}

pub fn markup_attribute_span(opening: &MarkupOpening, offset: usize) -> Option<Span> {
    if !contains(opening.span, offset)
        || opening
            .attributes
            .iter()
            .any(|attribute| attribute.value.is_some_and(|span| contains(span, offset)))
    {
        return None;
    }
    Some(
        opening
            .attributes
            .iter()
            .find(|attribute| contains(attribute.span, offset))
            .map_or(
                Span {
                    start: offset,
                    end: offset,
                    ..Default::default()
                },
                |attribute| attribute.span,
            ),
    )
}

pub fn utility_completions(
    opening: &MarkupOpening,
    span: Span,
    prefix: &str,
) -> Vec<utilities::Description> {
    utilities::completions(&opening.name, prefix)
        .into_iter()
        .filter(|utility| {
            opening
                .attributes
                .iter()
                .filter(|attribute| attribute.span != span)
                .all(|attribute| {
                    attribute.name != utility.token
                        && if attribute.utility {
                            !utilities::conflicts(&attribute.name, &utility.token)
                        } else {
                            !utility
                                .property_names()
                                .any(|property| property == attribute.name)
                        }
                })
        })
        .collect()
}

/// String choices from the same metadata used to check and evaluate the argument.
pub fn static_values(ty: &Type, color_constructor: bool) -> Vec<String> {
    if color_constructor || ty.accepts(&Type::Color) && !ty.accepts(&Type::String) {
        return Color::names().map(str::to_owned).collect();
    }
    ty.string_literal_choices()
        .into_iter()
        .map(str::to_owned)
        .collect()
}

fn contains(span: Span, offset: usize) -> bool {
    span.start <= offset && offset <= span.end
}

fn candidates(
    source: &str,
    replacement: Range<usize>,
    prefix: &str,
    kind: CompletionKind,
    names: impl IntoIterator<Item = String>,
) -> Option<Completion> {
    let mut names: Vec<_> = names
        .into_iter()
        .filter(|name| name.starts_with(prefix) && name != &source[replacement.clone()])
        .collect();
    names.sort_unstable();
    names.dedup();
    (!names.is_empty()).then(|| Completion {
        replacement,
        candidates: names
            .into_iter()
            .map(|name| CompletionCandidate { name, kind })
            .collect(),
    })
}

fn binding_type(
    source: &str,
    recovery: &Recovery,
    name: &str,
    cursor: usize,
    depth: usize,
) -> Option<Type> {
    let symbol = collect_symbols(&recovery.module, None, source.len())
        .into_iter()
        .filter(|symbol| {
            symbol.name == name
                && (symbol.forward || symbol.span.end <= cursor)
                && visible(symbol, cursor)
        })
        .max_by_key(|symbol| (symbol.scope.start, symbol.span.start))?;
    let mut result = symbol.ty;
    for statement in &recovery.module.statements {
        statement.visit(&mut |statement| {
            if statement.span != symbol.span {
                return;
            }
            if let StatementKind::Bind {
                annotation, value, ..
            } = &statement.kind
            {
                result = match annotation {
                    Some(TypeExpr::Named(name, _)) => prelude::types()
                        .get(name.as_str())
                        .and_then(|entry| entry.definition.instantiate(Vec::new()).ok()),
                    _ => None,
                }
                .or_else(|| receiver_type(source, recovery, value, depth));
            }
        });
    }
    result
}

fn receiver_type(
    source: &str,
    recovery: &Recovery,
    expression: &Expr,
    depth: usize,
) -> Option<Type> {
    let depth = depth.checked_sub(1)?;
    match &expression.kind {
        ExprKind::Name(name) => binding_type(source, recovery, name, expression.span.start, depth),
        ExprKind::Call { callee, .. } => resolve_native_callee(source, recovery, callee, depth)
            .map(|(builtin, _)| builtin.result.clone()),
        ExprKind::String(_) | ExprKind::Template(_) => Some(Type::String),
        _ => None,
    }
}

pub(super) fn native_callee(
    source: &str,
    recovery: &Recovery,
    callee: &Expr,
) -> Option<(&'static prelude::Builtin, bool)> {
    resolve_native_callee(
        source,
        recovery,
        callee,
        crate::Limits::default().max_call_depth,
    )
}

fn resolve_native_callee(
    source: &str,
    recovery: &Recovery,
    callee: &Expr,
    depth: usize,
) -> Option<(&'static prelude::Builtin, bool)> {
    if let Some(builtin) = prelude::qualified_builtin(callee) {
        return Some((builtin, false));
    }
    match &callee.kind {
        ExprKind::Name(name) => prelude::builtin(name).map(|builtin| (builtin, false)),
        ExprKind::Member(base, method) => {
            let ty = receiver_type(source, recovery, base, depth)?;
            prelude::methods_for(&ty)
                .find(|entry| entry.name.rsplit('.').next() == Some(method))
                .map(|builtin| (builtin, true))
        }
        _ => None,
    }
}

fn member_receiver<'a>(source: &str, recovery: &'a Recovery, start: usize) -> Option<&'a Expr> {
    if let Some((range, receiver)) = &recovery.pending_member
        && range.contains(&start)
    {
        return Some(receiver);
    }
    let mut receiver = None;
    let mut visit = |expression: &'a Expr| {
        if let ExprKind::Member(base, _) = &expression.kind
            && expression.span.end > start
            && source
                .get(base.span.end..start)
                .is_some_and(|gap| gap.trim() == ".")
        {
            receiver = Some(base.as_ref());
        }
    };
    for statement in &recovery.module.statements {
        if contains(statement.span, start) {
            statement.visit_all_expressions(&mut visit);
        }
    }
    for call in &recovery.pending_calls {
        call.callee.visit(&mut visit);
        for (_, argument) in &call.arguments {
            argument.visit(&mut visit);
        }
    }
    receiver
}

pub(super) struct CallArgument<'a> {
    pub callee: &'a Expr,
    pub index: usize,
    pub name: Option<&'a str>,
    arguments: &'a [(Option<String>, Expr)],
    value: Span,
}

impl CallArgument<'_> {
    pub fn native_parameter<'a>(
        &self,
        builtin: &'a prelude::Builtin,
        receiver: bool,
    ) -> Option<&'a prelude::Parameter> {
        let mut parameters = builtin.parameters.iter().skip(usize::from(receiver));
        match self.name {
            Some(name) => parameters.find(|parameter| parameter.name == name),
            None => parameters.nth(self.index),
        }
    }
}

pub(super) fn call_argument_at<'a>(
    source: &str,
    recovery: &'a Recovery,
    cursor: usize,
    label: Option<&Highlight>,
) -> Option<CallArgument<'a>> {
    let mut call = None;
    let matches_label = |start: usize, value: Span, name: Option<&str>| {
        label.is_some_and(|label| {
            start <= label.start
                && label.end <= value.start
                && source.get(label.start..label.end) == name
        })
    };
    for statement in &recovery.module.statements {
        statement.visit_all_expressions(&mut |expr| {
            if let ExprKind::Call { callee, args, .. } = &expr.kind {
                let mut start = callee.span.end;
                for (index, (name, argument)) in args.iter().enumerate() {
                    let name = name.as_deref();
                    let value = argument.span;
                    if (label.is_none() && contains(value, cursor))
                        || matches_label(start, value, name)
                    {
                        call = Some(CallArgument {
                            callee,
                            index,
                            name,
                            arguments: args,
                            value,
                        });
                        break;
                    }
                    start = value.end;
                }
            }
        });
    }
    call.or_else(|| {
        recovery.pending_calls.iter().rev().find_map(|call| {
            let mut value = call.argument_span?;
            let name = call.argument_name.as_deref();
            let matches = if label.is_some() {
                matches_label(call.callee.span.end, value, name)
            } else {
                cursor >= value.start
            };
            if !matches {
                return None;
            }
            value.end = value.start.max(cursor);
            Some(CallArgument {
                callee: &call.callee,
                index: call.argument,
                name,
                arguments: &call.arguments,
                value,
            })
        })
    })
}

fn quoted_choices(
    source: &str,
    cursor: usize,
    span: Span,
    values: Vec<String>,
    automatic: bool,
) -> Option<Completion> {
    let rest = source.get(span.start..)?;
    let (replacement, prefix) =
        if let Some(quote) = rest.chars().next().filter(|c| matches!(c, '\'' | '"')) {
            let content = &rest[1..];
            let end = content
                .find([quote, '\n'])
                .map_or(source.len(), |index| span.start + 1 + index);
            let prefix = source.get(span.start + 1..cursor.min(end))?;
            let closed = source[end..].starts_with(quote);
            if cursor > end {
                return None;
            }
            (span.start..end + usize::from(closed), format!("\"{prefix}"))
        } else if !automatic
            && (span.start == span.end || source.get(span.start..span.end)?.trim().is_empty())
        {
            (span.start..span.end, String::new())
        } else {
            return None;
        };
    candidates(
        source,
        replacement,
        &prefix,
        CompletionKind::Constant,
        values.iter().map(|value| quote_string(value)),
    )
}

pub(super) enum ContextualCompletion {
    Exclusive(Option<Completion>),
    ArgumentNames(Completion),
}

pub(super) fn completion(
    source: &str,
    cursor: usize,
    identifier: Range<usize>,
    recovery: &Recovery,
    automatic: bool,
    in_literal: bool,
) -> Option<ContextualCompletion> {
    use ContextualCompletion::{ArgumentNames, Exclusive};
    if let Some(opening) = markup_opening_at(&recovery.markup, cursor) {
        if contains(opening.name_span, cursor) {
            let span = opening.name_span;
            let names = prelude::all_builtins()
                .filter(|entry| {
                    matches!(entry.result, Type::Element | Type::Animation)
                        && entry.name.starts_with(char::is_uppercase)
                        && !entry.name.contains('.')
                })
                .map(|entry| entry.name.to_owned());
            return Some(Exclusive(candidates(
                source,
                span.start..span.end,
                &source[span.start..cursor],
                CompletionKind::Element,
                names,
            )));
        }
        if let Some(span) = opening.closing.filter(|span| contains(*span, cursor)) {
            let name = if source[span.end..].starts_with('>') {
                opening.name.clone()
            } else {
                format!("{}>", opening.name)
            };
            return Some(Exclusive(candidates(
                source,
                span.start..span.end,
                &source[span.start..cursor],
                CompletionKind::Element,
                [name],
            )));
        }
        if let Some(attribute) = opening
            .attributes
            .iter()
            .find(|attribute| attribute.value.is_some_and(|span| contains(span, cursor)))
        {
            if let Some(parameter) = prelude::builtin(&opening.name)?
                .parameters
                .iter()
                .find(|parameter| parameter.name == attribute.name)
            {
                let span = attribute.value?;
                let values = static_values(&parameter.ty, false);
                if !values.is_empty() && source[span.start..].starts_with(['"', '\'']) {
                    return Some(Exclusive(quoted_choices(
                        source, cursor, span, values, automatic,
                    )));
                }
            }
        } else if let Some(span) = markup_attribute_span(opening, cursor) {
            let prefix = &source[span.start..cursor];
            if automatic && prefix.is_empty() {
                return Some(Exclusive(None));
            }
            let utilities = utility_completions(opening, span, prefix)
                .into_iter()
                .map(|item| item.token);
            let parameters = prelude::builtin(&opening.name)
                .into_iter()
                .flat_map(|builtin| &builtin.parameters)
                .filter(|parameter| {
                    opening
                        .attributes
                        .iter()
                        .filter(|attribute| attribute.span != span)
                        .all(|attribute| {
                            attribute.name != parameter.name
                                && (!attribute.utility
                                    || !utilities::conflicts(&attribute.name, parameter.name))
                        })
                })
                .map(|parameter| parameter.name.to_owned());
            return Some(Exclusive(candidates(
                source,
                span.start..span.end,
                prefix,
                CompletionKind::Keyword,
                utilities.chain(parameters),
            )));
        }
        if prelude::builtin(&opening.name)
            .is_some_and(|entry| matches!(entry.content, prelude::MarkupContent::Literal { .. }))
        {
            return Some(Exclusive(None));
        }
    }

    if let Some(argument) = call_argument_at(source, recovery, cursor, None) {
        let native = native_callee(source, recovery, argument.callee);
        let span = argument.value;
        if let Some((builtin, receiver)) = native
            && let Some(parameter) = argument.native_parameter(builtin, receiver)
        {
            let values = static_values(&parameter.ty, builtin.name == "Color");
            if !values.is_empty()
                && (source[span.start..].starts_with(['"', '\'']) || !automatic)
                && let Some(completion) = quoted_choices(source, cursor, span, values, automatic)
            {
                return Some(Exclusive(Some(completion)));
            }
        }
        if !in_literal
            && cursor > identifier.start
            && argument.name.is_none()
            && span.start == identifier.start
            && recovery.bare_call_arguments.contains(&identifier.start)
            && !argument
                .arguments
                .iter()
                .skip(argument.index + 1)
                .any(|(name, _)| name.is_none())
        {
            let parameters: Vec<&str> = if let Some((builtin, receiver)) = native {
                builtin
                    .parameters
                    .iter()
                    .skip(usize::from(receiver))
                    .map(|parameter| parameter.name)
                    .collect()
            } else if let Some(declaration) = local_callee(source, recovery, argument.callee)
                && let StatementKind::Function { parameters, .. } = &declaration.kind
            {
                parameters
                    .iter()
                    .map(|parameter| parameter.name.as_str())
                    .collect()
            } else {
                Vec::new()
            };
            let positional = argument
                .arguments
                .iter()
                .take(argument.index)
                .filter(|(name, _)| name.is_none())
                .count();
            let names = parameters.into_iter().skip(positional).filter(|name| {
                !argument
                    .arguments
                    .iter()
                    .any(|(used, _)| used.as_deref() == Some(*name))
            });
            if let Some(completion) = candidates(
                source,
                identifier.clone(),
                &source[identifier.start..cursor],
                CompletionKind::Keyword,
                names.map(|name| format!("{name}=")),
            ) {
                return Some(ArgumentNames(completion));
            }
        }
    }

    if !in_literal && let Some(base) = source[..identifier.start].trim_end().strip_suffix('.') {
        let base = base.trim_end();
        let name = &base[base
            .trim_end_matches(|c: char| c == '_' || c.is_alphanumeric())
            .len()..];
        let mut qualified = prelude::qualified_builtins(name).peekable();
        let ty = if qualified.peek().is_none() {
            let depth = crate::Limits::default().max_call_depth;
            let ty = match member_receiver(source, recovery, identifier.start) {
                Some(receiver) => receiver_type(source, recovery, receiver, depth),
                None => binding_type(source, recovery, name, cursor, depth),
            }?;
            Some(ty)
        } else {
            None
        };
        let names = qualified
            .chain(ty.iter().flat_map(prelude::methods_for))
            .map(|builtin| {
                builtin
                    .name
                    .rsplit('.')
                    .next()
                    .unwrap_or(builtin.name)
                    .to_owned()
            });
        let prefix = &source[identifier.start..cursor];
        return Some(Exclusive(candidates(
            source,
            identifier,
            prefix,
            CompletionKind::Function,
            names,
        )));
    }
    None
}
