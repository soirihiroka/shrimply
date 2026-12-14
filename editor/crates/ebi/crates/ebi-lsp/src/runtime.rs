//! Runtime values and animation sizes describe saved project clips.
use crate::{RuntimeQuery, features, workspace::Workspace};
use ebi_lang::core::plan::Receipt;
use serde::Deserialize;
use serde_json::Value;
use std::path::Path;

const MAX_VALUE_CHARACTERS: usize = 1024;

#[derive(Default, Deserialize)]
#[serde(default)]
struct Context {
    label: String,
    project: String,
    state: State,
}
#[derive(Default, Deserialize)]
#[serde(default)]
struct State {
    source: Option<String>,
    error: Option<String>,
    address: Value,
    parameters: Vec<Parameter>,
    temporal_layout: Vec<Value>,
}
#[derive(Default, Deserialize)]
#[serde(default)]
struct Parameter {
    name: String,
    source: Option<String>,
    span: Value,
    value: Value,
}

pub(crate) fn hover(
    workspace: &Workspace,
    uri: &str,
    position: &Value,
    hover: &mut Value,
    query: RuntimeQuery<'_>,
) {
    let input = features::reflected_at(workspace, uri, position);
    let anim = features::animation_at(workspace, uri, position);
    let Some(span) = input
        .as_ref()
        .map(|i| i.span)
        .or_else(|| anim.as_ref().map(|a| a.span))
    else {
        return;
    };
    let doc = &workspace.documents[uri];
    let saved =
        || std::fs::read_to_string(&doc.path).ok().as_deref() == Some(doc.document.text.as_str());
    let mut finish = |detail| features::append_hover(hover, &doc.document, span, detail);
    if !saved() {
        return finish(
            "Save this document to inspect its values and animation sizes in the editor.".into(),
        );
    }
    let mut rt = match query(&doc.path) {
        Ok(rt) if saved() => rt,
        Ok(_) => return finish("Runtime values unavailable: Source changed during inspection; save the document and retry".into()),
        Err(e) => return finish(format!("Runtime values unavailable: {e}")),
    };
    let contexts: Vec<Context> = serde_json::from_value(rt["contexts"].take()).unwrap_or_default();
    let mut details = Vec::new();
    for Context {
        label,
        project,
        state,
    } in contexts
    {
        let root = state.source.as_deref().and_then(|p| Path::new(p).parent());
        let same = |src: &str| {
            root.is_some_and(|r| r.join(src).canonicalize().ok().as_ref() == Some(&doc.path))
        };
        let mut sections = Vec::new();
        if let Some(input) = &input
            && let Some(p) = state.parameters.iter().find(|p| {
                p.name == input.name
                    && p.span["start"].as_u64() == Some(input.span.start as u64)
                    && p.span["end"].as_u64() == Some(input.span.end as u64)
                    && p.source.as_deref().is_some_and(same)
            })
        {
            let value = p.value.to_string();
            let mut display: String = value.chars().take(MAX_VALUE_CHARACTERS).collect();
            if display.len() < value.len() {
                display.push('…');
            }
            sections.push(format!("Resolved value:\n```json\n{display}\n```"));
        }
        if let Some(anim) = &anim {
            let receipts: Vec<Receipt> = state
                .temporal_layout
                .into_iter()
                .filter_map(|v| serde_json::from_value(v).ok())
                .collect();
            sections.extend(features::animation_sizes(receipts.iter().filter(|r| {
                r.origin
                    .as_ref()
                    .is_some_and(|o| same(&o.location.source) && anim.matches(o))
            })));
        }
        if sections.is_empty() {
            continue;
        }
        let body = state.error.map_or_else(
            || sections.join("\n\n"),
            |e| format!("Runtime preparation error: {e}"),
        );
        let clip = state.address["item_id"].as_str().unwrap_or_default();
        details.push(format!(
            "Runtime — {label}\n\nProject: `{project}`; clip: `{clip}`\n\n{body}"
        ));
    }
    finish(details.join("\n\n"));
}
