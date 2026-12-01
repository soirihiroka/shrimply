//! Bounded source transformations shared by the timeline's code edits.
mod vim;

use super::*;
use ebi_core::code::{Document, MAX_CODE_BYTES};
use std::ops::Range as Bytes;

pub(super) fn compile_regex(
    pattern: &str,
    multiline: bool,
    context: &mut Context<'_>,
) -> Result<regex::Regex, String> {
    context.charge_work(pattern.len())?;
    regex::RegexBuilder::new(pattern)
        .multi_line(multiline)
        .crlf(multiline)
        .size_limit(context.limits.data.max_bytes)
        .dfa_size_limit(context.limits.data.max_bytes)
        .build()
        .map_err(|error| {
            let kind = if multiline { "substitution" } else { "range" };
            format!("invalid {kind} regex: {error}")
        })
}

pub(super) fn substitute(
    document: &Document,
    args: &imbl::OrdMap<String, Value>,
    owner: &str,
    context: &mut Context<'_>,
) -> Result<Document, String> {
    let pattern = args
        .get("pattern")
        .ok_or("substitute requires a pattern")?
        .string()?;
    let replacement = args
        .get("replacement")
        .ok_or("substitute requires a replacement")?
        .string()?;
    let all = args
        .get("all")
        .map(Value::boolean)
        .transpose()?
        .unwrap_or(false);
    let bounds =
        patch_edit::selected_bytes(document, args, owner)?.unwrap_or(0..document.text.len());
    let source = &document.text[bounds.clone()];
    // Match line anchors and treat CRLF as a single line break.
    let regex = compile_regex(pattern, true, context)?;
    let mut output = String::new();
    let mut end = 0;
    let mut matches = regex.captures_iter(source);
    let capacity = MAX_CODE_BYTES - (document.text.len() - source.len());
    loop {
        context.charge_work(
            pattern
                .len()
                .max(1)
                .saturating_mul(source.len() - end)
                .max(1),
        )?;
        let Some(captures) = matches.next() else {
            if end == 0 && output.is_empty() {
                return Ok(document.clone());
            }
            break;
        };
        let matched = captures.get(0).expect("capture zero is the entire match");
        append(
            &mut output,
            &source[end..matched.start()],
            capacity,
            context,
        )?;
        expand(&mut output, replacement, &captures, capacity, context)?;
        end = matched.end();
        if !all {
            break;
        }
    }
    append(&mut output, &source[end..], capacity, context)?;
    patch_edit::replace(document, bounds, &output)
}

fn append(
    output: &mut String,
    text: &str,
    capacity: usize,
    context: &mut Context<'_>,
) -> Result<(), String> {
    if text.len() > capacity - output.len() {
        return Err("edited source exceeds the code byte budget".into());
    }
    context.charge_work(text.len())?;
    output.push_str(text);
    Ok(())
}

fn expand(
    output: &mut String,
    mut replacement: &str,
    captures: &regex::Captures<'_>,
    capacity: usize,
    context: &mut Context<'_>,
) -> Result<(), String> {
    context.charge_work(replacement.len())?;
    let last_brace = replacement
        .rfind('}')
        .map_or(usize::MAX, |at| replacement.len() - at);
    while let Some((prefix, rest)) = replacement.split_once('$') {
        append(output, prefix, capacity, context)?;
        if let Some(after) = rest.strip_prefix('$') {
            append(output, "$", capacity, context)?;
            replacement = after;
            continue;
        }
        let capture = if let Some(braced) = rest.strip_prefix('{') {
            (braced.len() >= last_brace)
                .then(|| braced.split_once('}'))
                .flatten()
        } else {
            let end = rest
                .find(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_'))
                .unwrap_or(rest.len());
            (end > 0).then(|| rest.split_at(end))
        };
        if let Some((name, after)) = capture {
            let matched = if let Ok(index) = name.parse::<usize>() {
                captures.get(index)
            } else {
                captures.name(name)
            };
            if let Some(matched) = matched {
                append(output, matched.as_str(), capacity, context)?;
            }
            replacement = after;
        } else {
            append(output, "$", capacity, context)?;
            replacement = rest;
        }
    }
    append(output, replacement, capacity, context)
}

pub(super) fn vim(
    document: &Document,
    args: &imbl::OrdMap<String, Value>,
    owner: &str,
    context: &mut Context<'_>,
) -> Result<(Document, Option<Bytes<usize>>), String> {
    let keys = args.get("keys").ok_or("vim requires keys")?.string()?;
    let cursor =
        patch_edit::selected_bytes(document, args, owner)?.map_or(0, |bounds| bounds.start);
    let (text, selection) = vim::edit(&document.text, cursor, keys, context)?;
    let document = if text == *document.text {
        document.clone()
    } else {
        Document::source_shared(&document.path, text.into(), document.language)?
    };
    Ok((document, selection))
}
