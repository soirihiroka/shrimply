//! Native-markup completion uses the grammar's indexed source ranges and constructor metadata.
use super::{completion_list, contains, contains_end, static_value_items};
use crate::{text::Document, workspace::Syntax};
use ebi_lang::{
    core::{Span, Type},
    editing::{markup_attribute_span, markup_opening_at, utility_completions},
    parser::{MarkupAttribute, MarkupOpening},
    prelude,
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::OnceLock,
};

pub(super) fn non_code(syntax: &Syntax, offset: usize) -> bool {
    ebi_lang::editing::non_code(&syntax.highlights, offset)
}

pub(super) fn native_tag_at(
    syntax: &Syntax,
    offset: usize,
) -> Option<(&'static prelude::Builtin, Span)> {
    let opening = markup_opening_at(&syntax.markup, offset)?;
    let span = [Some(opening.name_span), opening.closing]
        .into_iter()
        .flatten()
        .find(|&s| contains(s, offset))?;
    Some((tags().get(opening.name.as_str()).copied()?, span))
}

pub(super) fn attribute_position(syntax: &Syntax, offset: usize) -> Option<(&MarkupOpening, Span)> {
    let opening = markup_opening_at(&syntax.markup, offset)?;
    (!non_code(syntax, offset))
        .then(|| Some((opening, markup_attribute_span(opening, offset)?)))
        .flatten()
}

fn tags() -> &'static BTreeMap<&'static str, &'static prelude::Builtin> {
    static TAGS: OnceLock<BTreeMap<&'static str, &'static prelude::Builtin>> = OnceLock::new();
    TAGS.get_or_init(|| {
        prelude::all_builtins()
            .filter(|b| {
                matches!(b.result, Type::Element | Type::Animation)
                    && b.name.chars().next().is_some_and(char::is_uppercase)
                    && !b.name.contains('.')
            })
            .map(|b| (b.name, b))
            .collect()
    })
}

fn value_completion(
    document: &Document,
    opening: &MarkupOpening,
    attribute: &MarkupAttribute,
    offset: usize,
) -> Option<Value> {
    let param = prelude::builtin(&opening.name)?
        .parameters
        .iter()
        .find(|p| p.name == attribute.name)?;
    let span = attribute.value.filter(|&s| contains_end(s, offset))?;
    let braced = document.text[..span.start].trim_end().ends_with('{');
    let wrap = |v: &str| {
        if braced {
            v.to_owned()
        } else {
            format!("{{{v}}}")
        }
    };
    if let Type::Enum { name, variants } = &param.ty {
        return Some(completion_list(
            variants
                .iter()
                .filter(|(_, fields)| fields.is_empty())
                .map(|(variant, _)| {
                    let value = format!("{name}.{variant}");
                    json!({"label":value,"kind":20,"detail":param.ty.to_string(),"textEdit":{"range":document.range(span),"newText":wrap(&value)}})
                })
                .collect(),
        ));
    }
    if param.ty == Type::Bool && !document.text[span.start..span.end].starts_with(['\'', '"']) {
        return Some(completion_list(
            ["true", "false"]
                .into_iter()
                .map(|v| json!({"label":v,"kind":12,"textEdit":{"range":document.range(span),"newText":wrap(v)}}))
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
    if contains_end(opening.name_span, offset) {
        let prefix = &document.text[opening.name_span.start..offset];
        let insert_body = snippets
            && opening.name_span.end == document.text.len()
            && opening.attributes.is_empty()
            && !opening.self_closing;
        return Some(completion_list(
            tags()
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
                    let mut item = super::with_docs(
                        json!({"label":name,"kind":7,"detail":super::native_signature(builtin,false).0,"textEdit":{"range":document.range(opening.name_span),"newText":text}}),
                        super::docs::markdown(builtin.documentation),
                    );
                    if insert_body {
                        item["insertTextFormat"] = json!(2);
                    }
                    item
                })
                .collect(),
        ));
    }
    if let Some(span) = opening.closing.filter(|&s| contains_end(s, offset)) {
        let prefix = &document.text[span.start..offset];
        let items = opening
            .name
            .starts_with(prefix)
            .then(|| {
                let tail = if document.text[span.end..].starts_with('>') { "" } else { ">" };
                json!({"label":opening.name,"kind":7,"detail":"Close the innermost native element","textEdit":{"range":document.range(span),"newText":format!("{}{tail}",opening.name)}})
            })
            .into_iter()
            .collect();
        return Some(completion_list(items));
    }
    if !contains_end(opening.span, offset) {
        return matches!(
            prelude::builtin(&opening.name).map(|b| b.content),
            Some(prelude::MarkupContent::Literal { .. })
        )
        .then(|| completion_list(vec![]));
    }
    if let Some(attr) = opening
        .attributes
        .iter()
        .find(|a| a.value.is_some_and(|s| contains_end(s, offset)))
    {
        return value_completion(document, opening, attr, offset);
    }
    let (_, span) = attribute_position(syntax, offset)?;
    let prefix = &document.text[span.start..offset];
    let used: Vec<_> = opening
        .attributes
        .iter()
        .filter(|a| a.span != span)
        .collect();
    let explicit: BTreeSet<_> = used
        .iter()
        .filter(|a| !a.utility)
        .map(|a| a.name.as_str())
        .collect();
    let mut items: Vec<_> = utility_completions(opening, span, prefix)
        .into_iter()
        .map(|u| json!({"label":u.token,"kind":20,"detail":u.detail(),"documentation":super::markdown(u.markdown()),"textEdit":{"range":document.range(span),"newText":u.token}}))
        .collect();
    if let Some(builtin) = prelude::builtin(&opening.name) {
        let snippet = snippets && !document.text[span.end..].trim_start().starts_with('=');
        items.extend(
            builtin
                .parameters
                .iter()
                .filter(|p| {
                    p.name.starts_with(prefix)
                        && !explicit.contains(p.name)
                        && !used.iter().any(|a| a.utility && ebi_lang::utilities::conflicts(&a.name, p.name))
                })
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
                    let mut item = json!({"label":p.name,"kind":10,"detail":p.ty.to_string(),"textEdit":{"range":document.range(span),"newText":text}});
                    if snippet {
                        item["insertTextFormat"] = json!(2);
                    }
                    item
                }),
        );
    }
    Some(completion_list(items))
}
