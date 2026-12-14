//! Native-markup completion uses the grammar's indexed source ranges and constructor metadata.
use super::{
    Item, KIND_CLASS, KIND_ENUM_MEMBER, KIND_PROPERTY, KIND_VALUE, completion_list,
    static_value_items,
};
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

fn value_completion(document: &Document, param: &prelude::Parameter, span: Span) -> Option<Value> {
    let braced = document.text[..span.start].trim_end().ends_with('{');
    let wrap = |v: &str| if braced { v.to_owned() } else { format!("{{{v}}}") };
    if let Type::Enum { name, variants } = &param.ty {
        return Some(completion_list(
            variants
                .iter()
                .filter(|(_, fields)| fields.is_empty())
                .map(|(variant, _)| {
                    let value = format!("{name}.{variant}");
                    Item::new(&value, KIND_ENUM_MEMBER)
                        .detail(param.ty.to_string())
                        .edit(document, span, wrap(&value))
                        .finish()
                })
                .collect(),
        ));
    }
    if param.ty == Type::Bool && !document.text[span.start..span.end].starts_with([''', '"']) {
        return Some(completion_list(
            ["true", "false"]
                .into_iter()
                .map(|v| Item::new(v, KIND_VALUE).edit(document, span, wrap(v)).finish())
                .collect(),
        ));
    }
    static_value_items(document, span, &param.ty, false)
}

pub(super) fn completion(
    document: &Document,
    syntax: &Syntax,
    offset: usize,
    snippets: bool,
) -> Option<Value> {
    let opening = markup_opening_at(&syntax.markup, offset)?;
    if opening.name_span.contains_end(offset) {
        let prefix = &document.text[opening.name_span.start..offset];
        let insert_body = snippets
            && opening.name_span.end == document.text.len()
            && opening.attributes.is_empty()
            && !opening.self_closing;
        return Some(completion_list(
            markup_tags()
                .iter()
                .filter(|(name, _)| name.starts_with(prefix))
                .map(|(name, builtin)| {
                    let body = matches!(builtin.content, prelude::MarkupContent::Literal { .. })
                        || builtin.parameters.iter().any(|p| matches!(p.name, "children" | "text"));
                    let text = if !insert_body {
                        (*name).to_owned()
                    } else if body {
                        format!("{name} $1>$0</{name}>")
                    } else {
                        format!("{name} $0/>")
                    };
                    Item::new(*name, KIND_CLASS)
                        .detail(super::native_signature(builtin, false).0)
                        .docs(super::docs::markdown(builtin.documentation))
                        .edit(document, opening.name_span, text)
                        .snippet(insert_body)
                        .finish()
                })
                .collect(),
        ));
    }
    if let Some(span) = opening.closing.filter(|s| s.contains_end(offset)) {
        let prefix = &document.text[span.start..offset];
        let items = opening
            .name
            .starts_with(prefix)
            .then(|| {
                let tail = if document.text[span.end..].starts_with('>') { "" } else { ">" };
                Item::new(&opening.name, KIND_CLASS)
                    .detail("Close the innermost native element")
                    .edit(document, span, format!("{}{tail}", opening.name))
                    .finish()
            })
            .into_iter()
            .collect();
        return Some(completion_list(items));
    }
    if !opening.span.contains_end(offset) {
        return is_literal_markup(&opening.name).then(|| completion_list(vec![]));
    }
    if let Some((param, span)) = markup_attribute_value(opening, offset) {
        return value_completion(document, param, span);
    }
    let (_, span) = attribute_position(syntax, offset)?;
    let prefix = &document.text[span.start..offset];
    let mut items: Vec<_> = utility_completions(opening, span, prefix)
        .into_iter()
        .map(|u| {
            Item::new(&u.token, KIND_ENUM_MEMBER)
                .detail(u.detail())
                .docs(Some(u.markdown()))
                .edit(document, span, u.token)
                .finish()
        })
        .collect();
    let snippet = snippets && !document.text[span.end..].trim_start().starts_with('=');
    items.extend(markup_parameters(opening, span, prefix).into_iter().map(|p| {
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
        Item::new(p.name, KIND_PROPERTY)
            .detail(p.ty.to_string())
            .edit(document, span, text)
            .snippet(snippet)
            .finish()
    }));
    Some(completion_list(items))
}
