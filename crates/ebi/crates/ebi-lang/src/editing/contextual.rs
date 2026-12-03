use super::{Completion, CompletionCandidate, CompletionKind, collect_symbols, visible};
use crate::{
    ast::{Expr, ExprKind, StatementKind, TypeExpr},
    core::{Color, Easing, Span, Type, template::quote_string},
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
pub fn static_values(ty: &Type, parameter: &str, color_constructor: bool) -> Vec<String> {
    if parameter == "ease" {
        return Easing::names().map(str::to_owned).collect();
    }
    if color_constructor || ty.accepts(&Type::Color) && !ty.accepts(&Type::String) {
        return Color::names().map(str::to_ascii_lowercase).collect();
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

fn receiver_type(source: &str, recovery: &Recovery, name: &str, cursor: usize) -> Option<Type> {
    let symbol = collect_symbols(&recovery.module, None, source.len())
        .into_iter()
        .filter(|symbol| symbol.name == name && visible(symbol, cursor))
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
                .or_else(|| match &value.kind {
                    ExprKind::Call { callee, .. } => prelude::builtin(&callee.qualified_name()?)
                        .map(|builtin| builtin.result.clone()),
                    ExprKind::String(_) | ExprKind::Template(_) => Some(Type::String),
                    _ => None,
                });
            }
        });
    }
    result
}

pub(super) fn native_callee(
    source: &str,
    recovery: &Recovery,
    callee: &Expr,
) -> Option<(&'static prelude::Builtin, bool)> {
    match &callee.kind {
        ExprKind::Name(name) => prelude::builtin(name).map(|builtin| (builtin, false)),
        ExprKind::Member(base, method) => {
            let ExprKind::Name(name) = &base.kind else {
                return None;
            };
            let ty = receiver_type(source, recovery, name, base.span.start)?;
            prelude::methods_for(&ty)
                .find(|entry| entry.name.rsplit('.').next() == Some(method))
                .map(|builtin| (builtin, true))
        }
        _ => None,
    }
}

pub(crate) fn easing_literal_error(parameter: &str, expression: &Expr) -> Option<String> {
    if parameter == "ease"
        && let ExprKind::String(easing) = &expression.kind
    {
        return Easing::parse(easing).err();
    }
    None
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

pub(super) fn completion(
    source: &str,
    cursor: usize,
    identifier: Range<usize>,
    recovery: &Recovery,
    automatic: bool,
    in_literal: bool,
) -> Option<Option<Completion>> {
    if let Some(opening) = markup_opening_at(&recovery.markup, cursor) {
        if contains(opening.name_span, cursor) {
            let span = opening.name_span;
            let names = prelude::all_builtins()
                .filter(|entry| {
                    matches!(
                        entry.result,
                        Type::Element | Type::Animation | Type::VoxelLayout
                    ) && entry.name.starts_with(char::is_uppercase)
                        && !entry.name.contains('.')
                })
                .map(|entry| entry.name.to_owned());
            return Some(candidates(
                source,
                span.start..span.end,
                &source[span.start..cursor],
                CompletionKind::Element,
                names,
            ));
        }
        if let Some(span) = opening.closing.filter(|span| contains(*span, cursor)) {
            let name = if source[span.end..].starts_with('>') {
                opening.name.clone()
            } else {
                format!("{}>", opening.name)
            };
            return Some(candidates(
                source,
                span.start..span.end,
                &source[span.start..cursor],
                CompletionKind::Element,
                [name],
            ));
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
                let values = static_values(&parameter.ty, parameter.name, false);
                if !values.is_empty() && source[span.start..].starts_with(['"', '\'']) {
                    return Some(quoted_choices(source, cursor, span, values, automatic));
                }
            }
        } else if let Some(span) = markup_attribute_span(opening, cursor) {
            let prefix = &source[span.start..cursor];
            if automatic && prefix.is_empty() {
                return Some(None);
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
            return Some(candidates(
                source,
                span.start..span.end,
                prefix,
                CompletionKind::Keyword,
                utilities.chain(parameters),
            ));
        }
        if prelude::builtin(&opening.name)
            .is_some_and(|entry| matches!(entry.content, prelude::MarkupContent::Literal { .. }))
        {
            return Some(None);
        }
    }

    let mut call = None;
    for statement in &recovery.module.statements {
        statement.visit_all_expressions(&mut |expr| {
            if let ExprKind::Call { callee, args, .. } = &expr.kind {
                for (index, (name, argument)) in args.iter().enumerate() {
                    if contains(argument.span, cursor) {
                        call = Some((callee.as_ref(), index, name.as_deref(), argument.span));
                    }
                }
            }
        });
    }
    let call = call.or_else(|| {
        recovery.pending_calls.iter().rev().find_map(|call| {
            let mut span = call.argument_span?;
            if cursor < span.start {
                return None;
            }
            span.end = cursor;
            Some((
                &call.callee,
                call.argument,
                call.argument_name.as_deref(),
                span,
            ))
        })
    });
    if let Some((callee, index, name, span)) = call
        && let Some((builtin, receiver)) = native_callee(source, recovery, callee)
    {
        let mut parameters = builtin.parameters.iter().skip(usize::from(receiver));
        if let Some(parameter) = match name {
            Some(name) => parameters.find(|parameter| parameter.name == name),
            None => parameters.nth(index),
        } {
            let values = static_values(&parameter.ty, parameter.name, builtin.name == "Color");
            if !values.is_empty()
                && (source[span.start..].starts_with(['"', '\'']) || !automatic)
                && let Some(completion) = quoted_choices(source, cursor, span, values, automatic)
            {
                return Some(Some(completion));
            }
        }
    }

    if !in_literal && let Some(base) = source[..identifier.start].trim_end().strip_suffix('.') {
        let base = base.trim_end();
        let name = &base[base
            .trim_end_matches(|c: char| c == '_' || c.is_alphanumeric())
            .len()..];
        let ty = receiver_type(source, recovery, name, cursor)?;
        let names = prelude::methods_for(&ty).map(|builtin| {
            builtin
                .name
                .rsplit('.')
                .next()
                .unwrap_or(builtin.name)
                .to_owned()
        });
        let prefix = &source[identifier.start..cursor];
        return Some(candidates(
            source,
            identifier,
            prefix,
            CompletionKind::Function,
            names,
        ));
    }
    None
}
