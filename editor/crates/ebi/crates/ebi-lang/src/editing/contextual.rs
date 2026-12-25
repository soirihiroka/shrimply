use super::{
    Completion, CompletionCandidate, CompletionKind, builtin_in, builtin_short_name,
    collect_symbols, find_statement, local_callee, visible,
};
use crate::{
    ast::{Expr, ExprKind, StatementKind, TypeExpr},
    core::{Color, Span, Type, code::Highlight, template::quote_string},
    parser::{MarkupOpening, Recovery},
    prelude, utilities,
};
use std::{collections::BTreeMap, ops::Range, sync::OnceLock};

pub fn is_literal_markup(name: &str) -> bool {
    prelude::builtin(name)
        .is_some_and(|builtin| matches!(builtin.content, prelude::MarkupContent::Literal { .. }))
}

pub fn markup_tags() -> &'static BTreeMap<&'static str, &'static prelude::Builtin> {
    static TAGS: OnceLock<BTreeMap<&'static str, &'static prelude::Builtin>> = OnceLock::new();
    TAGS.get_or_init(|| {
        prelude::all_builtins()
            .filter(|entry| {
                matches!(entry.result, Type::Element | Type::Animation)
                    && entry.name.starts_with(char::is_uppercase)
                    && !entry.name.contains('.')
            })
            .map(|entry| (entry.name, entry))
            .collect()
    })
}

pub fn markup_attribute_value(
    opening: &MarkupOpening,
    offset: usize,
) -> Option<(&'static prelude::Parameter, Span)> {
    let attribute = opening
        .attributes
        .iter()
        .find(|attr| attr.value.is_some_and(|span| span.contains_end(offset)))?;
    let parameter = prelude::builtin(&opening.name)?
        .parameters
        .iter()
        .find(|param| param.name == attribute.name)?;
    Some((parameter, attribute.value?))
}

pub fn markup_parameters(
    opening: &MarkupOpening,
    span: Span,
    prefix: &str,
) -> Vec<&'static prelude::Parameter> {
    let Some(builtin) = prelude::builtin(&opening.name) else {
        return Vec::new();
    };
    builtin
        .parameters
        .iter()
        .filter(|parameter| {
            parameter.name.starts_with(prefix)
                && opening
                    .attributes
                    .iter()
                    .filter(|attribute| attribute.span != span)
                    .all(|attribute| {
                        attribute.name != parameter.name
                            && (!attribute.utility
                                || !utilities::conflicts(&attribute.name, parameter.name))
                    })
        })
        .collect()
}

pub fn markup_opening_at(openings: &[MarkupOpening], offset: usize) -> Option<&MarkupOpening> {
    let mut index = openings
        .partition_point(|opening| opening.name_span.start <= offset)
        .checked_sub(1)?;
    loop {
        let opening = &openings[index];
        if opening.element_span.contains_end(offset)
            && (opening.name_span.contains_end(offset)
                || opening.span.contains_end(offset)
                || opening
                    .closing
                    .is_some_and(|span| span.contains_end(offset))
                || is_literal_markup(&opening.name))
        {
            return Some(opening);
        }
        index = opening.parent?;
    }
}

pub fn markup_attribute_span(opening: &MarkupOpening, offset: usize) -> Option<Span> {
    if !opening.span.contains_end(offset)
        || opening.attributes.iter().any(|attribute| {
            attribute
                .value
                .is_some_and(|span| span.contains_end(offset))
        })
    {
        return None;
    }
    Some(
        opening
            .attributes
            .iter()
            .find(|attribute| attribute.span.contains_end(offset))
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
    interface: Option<&crate::expression::Interface>,
) -> Option<Type> {
    let Some(symbol) = collect_symbols(&recovery.module, None, source.len())
        .into_iter()
        .filter(|symbol| {
            symbol.name == name
                && (symbol.forward || symbol.span.end <= cursor)
                && visible(symbol, cursor)
        })
        .max_by_key(|symbol| (symbol.scope.start, symbol.span.start))
    else {
        return interface.and_then(|i| i.inputs.get(name).cloned());
    };
    let Some(statement) = find_statement(recovery, |s| s.span == symbol.span) else {
        return symbol.ty;
    };
    if let StatementKind::Bind {
        annotation, value, ..
    } = &statement.kind
    {
        match annotation {
            Some(TypeExpr::Named(name, _)) => prelude::types()
                .get(name.as_str())
                .and_then(|entry| entry.definition.instantiate(Vec::new()).ok()),
            _ => None,
        }
        .or_else(|| receiver_type(source, recovery, value, depth, interface))
    } else {
        symbol.ty
    }
}

fn receiver_type(
    source: &str,
    recovery: &Recovery,
    expression: &Expr,
    depth: usize,
    interface: Option<&crate::expression::Interface>,
) -> Option<Type> {
    let depth = depth.checked_sub(1)?;
    match &expression.kind {
        ExprKind::Name(name) => binding_type(
            source,
            recovery,
            name,
            expression.span.start,
            depth,
            interface,
        ),
        ExprKind::Call { callee, .. } => {
            resolve_native_callee(source, recovery, callee, depth, interface)
                .map(|(builtin, _)| builtin.result.clone())
        }
        ExprKind::String(_) | ExprKind::Template(_) => Some(Type::String),
        _ => None,
    }
}

pub(super) fn native_callee<'a>(
    source: &str,
    recovery: &Recovery,
    callee: &Expr,
    interface: Option<&'a crate::expression::Interface>,
) -> Option<(&'a prelude::Builtin, bool)> {
    resolve_native_callee(
        source,
        recovery,
        callee,
        crate::Limits::default().max_call_depth,
        interface,
    )
}

fn resolve_native_callee<'a>(
    source: &str,
    recovery: &Recovery,
    callee: &Expr,
    depth: usize,
    interface: Option<&'a crate::expression::Interface>,
) -> Option<(&'a prelude::Builtin, bool)> {
    if let Some(builtin) = prelude::qualified_builtin(callee)
        .filter(|b| interface.is_none() || crate::expression::allows_builtin(b))
    {
        return Some((builtin, false));
    }
    match &callee.kind {
        ExprKind::Name(name) => builtin_in(name, interface).map(|builtin| (builtin, false)),
        ExprKind::Member(base, method) => {
            let ty = receiver_type(source, recovery, base, depth, interface)?;
            prelude::methods_for(&ty)
                .filter(|b| interface.is_none() || crate::expression::allows_builtin(b))
                .find(|entry| builtin_short_name(entry) == method)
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
        if statement.span.contains_end(start) {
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
                    if (label.is_none() && value.contains_end(cursor))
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
    interface: Option<&crate::expression::Interface>,
) -> Option<ContextualCompletion> {
    use ContextualCompletion::{ArgumentNames, Exclusive};
    if let Some(opening) = markup_opening_at(&recovery.markup, cursor) {
        if opening.name_span.contains_end(cursor) {
            let span = opening.name_span;
            return Some(Exclusive(candidates(
                source,
                span.start..span.end,
                &source[span.start..cursor],
                CompletionKind::Element,
                markup_tags().keys().map(|name| (*name).to_owned()),
            )));
        }
        if let Some(span) = opening.closing.filter(|span| span.contains_end(cursor)) {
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
        if let Some((parameter, span)) = markup_attribute_value(opening, cursor) {
            let values = static_values(&parameter.ty, false);
            if !values.is_empty() && source[span.start..].starts_with(['"', '\'']) {
                return Some(Exclusive(quoted_choices(
                    source, cursor, span, values, automatic,
                )));
            }
        } else if let Some(span) = markup_attribute_span(opening, cursor) {
            let prefix = &source[span.start..cursor];
            if automatic && prefix.is_empty() {
                return Some(Exclusive(None));
            }
            let utilities = utility_completions(opening, span, prefix)
                .into_iter()
                .map(|item| item.token);
            let parameters = markup_parameters(opening, span, prefix)
                .into_iter()
                .map(|parameter| parameter.name.to_owned());
            return Some(Exclusive(candidates(
                source,
                span.start..span.end,
                prefix,
                CompletionKind::Keyword,
                utilities.chain(parameters),
            )));
        }
        if is_literal_markup(&opening.name) {
            return Some(Exclusive(None));
        }
    }

    if let Some(argument) = call_argument_at(source, recovery, cursor, None) {
        let native = native_callee(source, recovery, argument.callee, interface);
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
        let mut qualified = prelude::qualified_builtins(name)
            .filter(|b| interface.is_none() || crate::expression::allows_builtin(b))
            .peekable();
        let ty = if qualified.peek().is_none() {
            let depth = crate::Limits::default().max_call_depth;
            let ty = match member_receiver(source, recovery, identifier.start) {
                Some(receiver) => receiver_type(source, recovery, receiver, depth, interface),
                None => binding_type(source, recovery, name, cursor, depth, interface),
            }?;
            Some(ty)
        } else {
            None
        };
        let names = qualified
            .chain(
                ty.iter()
                    .flat_map(prelude::methods_for)
                    .filter(|b| interface.is_none() || crate::expression::allows_builtin(b)),
            )
            .map(|builtin| builtin_short_name(builtin).to_owned());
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
