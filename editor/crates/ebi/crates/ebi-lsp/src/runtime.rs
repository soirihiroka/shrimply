//! Runtime values and animation sizes describe saved project clips.
use crate::{RuntimeQuery, features, workspace::Workspace};
use ebi_lang::core::plan::Receipt;
use serde_json::Value;
use std::path::Path;

const MAX_VALUE_CHARACTERS: usize = 1024;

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
        std::fs::read_to_string(&document.path)
            .ok()
            .is_some_and(|s| s == document.document.text)
    };
    let mut detail = String::new();
    if !saved() {
        detail.push_str(
            "Save this document to inspect its values and animation sizes in the editor.",
        );
    } else {
        match query(&document.path).and_then(|runtime| {
            saved().then_some(runtime).ok_or_else(|| {
                "Source changed during inspection; save the document and retry".into()
            })
        }) {
            Err(error) => detail = format!("Runtime values unavailable: {error}"),
            Ok(runtime) => {
                for context in runtime["contexts"].as_array().into_iter().flatten() {
                    let state = &context["state"];
                    let root = state["source"].as_str().and_then(|p| Path::new(p).parent());
                    let matches_source = |source: &str| {
                        root.is_some_and(|r| {
                            r.join(source).canonicalize().ok().as_ref() == Some(&document.path)
                        })
                    };
                    let mut sections = Vec::new();
                    if let Some(input) = &input
                        && let Some(param) = state["parameters"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .find(|p| {
                                p["name"].as_str() == Some(&input.name)
                                    && p["span"]["start"].as_u64() == Some(input.span.start as u64)
                                    && p["span"]["end"].as_u64() == Some(input.span.end as u64)
                                    && p["source"].as_str().is_some_and(matches_source)
                            })
                    {
                        let value = param["value"].to_string();
                        let mut display: String =
                            value.chars().take(MAX_VALUE_CHARACTERS).collect();
                        if display.len() < value.len() {
                            display.push('…');
                        }
                        sections.push(format!("Resolved value:\n```json\n{display}\n```"));
                    }
                    if let Some(animation) = &animation {
                        let receipts: Vec<_> = state["temporal_layout"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(|v| serde_json::from_value::<Receipt>(v.clone()).ok())
                            .filter(|r| {
                                r.origin.as_ref().is_some_and(|o| {
                                    matches_source(&o.location.source) && animation.matches(o)
                                })
                            })
                            .collect();
                        sections.extend(features::animation_sizes(receipts.iter()));
                    }
                    if sections.is_empty() {
                        continue;
                    }
                    if let Some(error) = state["error"].as_str() {
                        sections = vec![format!("Runtime preparation error: {error}")];
                    }
                    if !detail.is_empty() {
                        detail.push_str("\n\n");
                    }
                    detail.push_str(&format!(
                        "Runtime — {}\n\nProject: `{}`; clip: `{}`\n\n{}",
                        context["label"].as_str().unwrap_or_default(),
                        context["project"].as_str().unwrap_or_default(),
                        state["address"]["item_id"].as_str().unwrap_or_default(),
                        sections.join("\n\n")
                    ));
                }
            }
        }
    }
    features::append_hover(hover, &document.document, span, detail);
}
