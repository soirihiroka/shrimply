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
    let animation = features::animation_at(workspace, uri, position);
    let Some(span) = input
        .as_ref()
        .map(|i| i.span)
        .or_else(|| animation.as_ref().map(|a| a.span))
    else {
        return;
    };
    let document = &workspace.documents[uri];
    let saved = || {
        std::fs::read_to_string(&document.path).ok().as_deref()
            == Some(document.document.text.as_str())
    };
    let detail = if !saved() {
        "Save this document to inspect its values and animation sizes in the editor.".into()
    } else {
        match query(&document.path).and_then(|runtime| {
            saved().then_some(runtime).ok_or_else(|| {
                "Source changed during inspection; save the document and retry".into()
            })
        }) {
            Err(error) => format!("Runtime values unavailable: {error}"),
            Ok(mut runtime) => serde_json::from_value::<Vec<Context>>(runtime["contexts"].take())
                .unwrap_or_default()
                .into_iter()
                .filter_map(|ctx| {
                    let root = ctx.state.source.as_deref().and_then(|p| Path::new(p).parent());
                    let matches_source = |source: &str| {
                        root.is_some_and(|r| {
                            r.join(source).canonicalize().ok().as_ref() == Some(&document.path)
                        })
                    };
                    let mut sections = Vec::new();
                    if let Some(input) = &input
                        && let Some(param) = ctx.state.parameters.iter().find(|p| {
                            p.name == input.name
                                && p.span["start"].as_u64() == Some(input.span.start as u64)
                                && p.span["end"].as_u64() == Some(input.span.end as u64)
                                && p.source.as_deref().is_some_and(matches_source)
                        })
                    {
                        let value = param.value.to_string();
                        let mut display: String = value.chars().take(MAX_VALUE_CHARACTERS).collect();
                        if display.len() < value.len() {
                            display.push('…');
                        }
                        sections.push(format!("Resolved value:
```json
{display}
```"));
                    }
                    if let Some(animation) = &animation {
                        let receipts: Vec<_> = ctx
                            .state
                            .temporal_layout
                            .into_iter()
                            .filter_map(|v| serde_json::from_value::<Receipt>(v).ok())
                            .filter(|r| {
                                r.origin.as_ref().is_some_and(|o| {
                                    matches_source(&o.location.source) && animation.matches(o)
                                })
                            })
                            .collect();
                        sections.extend(features::animation_sizes(receipts.iter()));
                    }
                    if sections.is_empty() {
                        return None;
                    }
                    let body = match ctx.state.error {
                        Some(error) => format!("Runtime preparation error: {error}"),
                        None => sections.join("

"),
                    };
                    Some(format!(
                        "Runtime — {}

Project: `{}`; clip: `{}`

{body}",
                        ctx.label,
                        ctx.project,
                        ctx.state.address["item_id"].as_str().unwrap_or_default(),
                    ))
                })
                .collect::<Vec<_>>()
                .join("

"),
        }
    };
    features::append_hover(hover, &document.document, span, detail);
}
