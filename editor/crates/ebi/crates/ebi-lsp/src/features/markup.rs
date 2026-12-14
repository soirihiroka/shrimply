//! Native-markup completion uses the grammar's indexed source ranges and constructor metadata.
use super::{Kind, completion_list, edit_item, item, static_value_items};
use crate::{text::Document, workspace::Syntax};
use ebi_lang::{
    core::{Span, Type},
    editing::{
        is_literal_markup, markup_attribute_span, markup_attribute_value, markup_opening_at,
        markup_parameters, markup_tags, non_code, utility_completions,
    },
    parser::MarkupOpening,
    prelude,
};
use serde_json::Value;

pub(super) fn native_tag_at(
    syntax: &Syntax,
    offset: usize,
) -> Option<(&'static prelude::Builtin, Span)> {
    let opening = markup_opening_at(&syntax.markup, offset)?;
    let span = [Some(opening.name_span), opening.closing]
        .into_iter()
        .flatten()
        .find(|s| s.contains(offset))?;
    Some((markup_tags().get(opening.name.as_str()).copied()?, span))
}

pub(super) fn attribute_position(syntax: &Syntax, offset: usize) -> Option<(&MarkupOpening, Span)> {
    let opening = markup_opening_at(&syntax.markup, offset)?;
    (!non_code(&syntax.highlights, offset))
        .then(|| markup_attribute_span(opening, offset).map(|span| (opening, span)))
        .flatten()
}

fn value_completion(doc: &Document, param: &prelude::Parameter, span: Span) -> Option<Value> {
    let braced = doc.text[..span.start].trim_end().ends_with('{');
    let wrap = |v: &str| {
        if braced {
            v.to_owned()
        } else {
            format!("{{{v}}}")
        }
    };
    if let Type::Enum { name, variants } = &param.ty {
        let (detail, range) = (param.ty.to_string(), doc.range(span));
        return Some(completion_list(
            variants
                .iter()
                .filter(|(_, fields)| fields.is_empty())
                .map(|(variant, _)| {
                    let v = format!("{name}.{variant}");
                    edit_item(item(&v, Kind::Enum, &detail, None), &range, wrap(&v), false)
                })
                .collect(),
        ));
    }
    if param.ty == Type::Bool && !doc.text[span.start..span.end].starts_with(['\'', '"']) {
        let range = doc.range(span);
        return Some(completion_list(
            ["true", "false"]
                .into_iter()
                .map(|v| edit_item(item(v, Kind::Val, "", None), &range, wrap(v), false))
                .collect(),
        ));
    }
    static_value_items(doc, span, &param.ty, false)
}

pub(super) fn completion(
    doc: &Document,
    syntax: &Syntax,
    offset: usize,
    snippets: bool,
) -> Option<Value> {
    let opening = markup_opening_at(&syntax.markup, offset)?;
    if opening.name_span.contains_end(offset) {
        let prefix = &doc.text[opening.name_span.start..offset];
        let range = doc.range(opening.name_span);
        let insert_body = snippets
            && opening.name_span.end == doc.text.len()
            && opening.attributes.is_empty()
            && !opening.self_closing;
        return Some(completion_list(
            markup_tags()
                .iter()
                .filter(|(name, _)| name.starts_with(prefix))
                .map(|(name, b)| {
                    let body = matches!(b.content, prelude::MarkupContent::Literal { .. })
                        || b.parameters
                            .iter()
                            .any(|p| matches!(p.name, "children" | "text"));
                    let text = if !insert_body {
                        (*name).to_owned()
                    } else if body {
                        format!("{name} $1>$0</{name}>")
                    } else {
                        format!("{name} $0/>")
                    };
                    let base = item(
                        *name,
                        Kind::Class,
                        super::native_signature(b, false).0,
                        super::docs::markdown(b.documentation),
                    );
                    edit_item(base, &range, text, insert_body)
                })
                .collect(),
        ));
    }
    if let Some(span) = opening.closing.filter(|s| s.contains_end(offset)) {
        let items = opening
            .name
            .starts_with(&doc.text[span.start..offset])
            .then(|| {
                let tail = if doc.text[span.end..].starts_with('>') {
                    ""
                } else {
                    ">"
                };
                let base = item(
                    &opening.name,
                    Kind::Class,
                    "Close the innermost native element",
                    None,
                );
                edit_item(
                    base,
                    &doc.range(span),
                    format!("{}{tail}", opening.name),
                    false,
                )
            })
            .into_iter()
            .collect();
        return Some(completion_list(items));
    }
    if !opening.span.contains_end(offset) {
        return is_literal_markup(&opening.name).then(|| completion_list(vec![]));
    }
    if let Some((param, span)) = markup_attribute_value(opening, offset) {
        return value_completion(doc, param, span);
    }
    let (_, span) = attribute_position(syntax, offset)?;
    let (prefix, range) = (&doc.text[span.start..offset], doc.range(span));
    let mut items: Vec<_> = utility_completions(opening, span, prefix)
        .into_iter()
        .map(|u| {
            let base = item(&u.token, Kind::Enum, u.detail(), Some(u.markdown()));
            edit_item(base, &range, u.token, false)
        })
        .collect();
    let snippet = snippets && !doc.text[span.end..].trim_start().starts_with('=');
    items.extend(
        markup_parameters(opening, span, prefix)
            .into_iter()
            .map(|p| {
                let text = if !snippet {
                    p.name.to_owned()
                } else if !p.ty.string_literal_choices().is_empty()
                    || p.ty == Type::String
                    || p.ty.accepts(&Type::Color) && !p.ty.accepts(&Type::String)
                {
                    format!("{}=\"$1\"$0", p.name)
                } else {
                    format!("{}={{$1}}$0", p.name)
                };
                edit_item(
                    item(p.name, Kind::Prop, p.ty.to_string(), None),
                    &range,
                    text,
                    snippet,
                )
            }),
    );
    Some(completion_list(items))
}
