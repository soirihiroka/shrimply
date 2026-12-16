//! Translate LSP completion ranges and snippet stops into UTF-8 editor edits.
use ebi_editor::CompletionEdit;
use ebi_lsp::TextDocument;
use serde_json::{Value, json};
use std::ops::Range;

/// Local snippets use the same insertion grammar as server completions.
pub struct Snippet {
    pub prefix: &'static str,
    pub detail: &'static str,
    pub body: &'static str,
}

pub const TYPESCRIPT_SNIPPETS: &[Snippet] = &[
    Snippet {
        prefix: "log",
        detail: "Log a value",
        body: "console.log(${1:value});$0",
    },
    Snippet {
        prefix: "fn",
        detail: "Function declaration",
        body: "function ${1:name}(${2:arg}: ${3:string}) {\n  $0\n}",
    },
    Snippet {
        prefix: "fori",
        detail: "Indexed loop",
        body: "for (let ${1:i} = 0; $1 < ${2:items}.length; $1++) {\n  $0\n}",
    },
    Snippet {
        prefix: "forof",
        detail: "Iterate over a collection",
        body: "for (const ${1:item} of ${2:items}) {\n  $0\n}",
    },
    Snippet {
        prefix: "accessor",
        detail: "Variable with a getter",
        body: "let ${1:${TM_SELECTED_TEXT:count}} = ${2:0};\nfunction get${1/(.*)/${1:/capitalize}/}() {\n  return $1;\n}\n$0",
    },
    Snippet {
        prefix: "interface",
        detail: "Interface declaration",
        body: "interface ${1:Name} {\n  ${2:key}: ${3|string,number,boolean|};\n  $0\n}",
    },
];

// Preserve provider order within each group. Exact names and prefixes come
// before interior and non-contiguous matches such as "frt" for "frameRate".
pub(crate) fn match_rank(name: &str, query: &str) -> Option<u8> {
    if query.is_empty() {
        return Some(0);
    }
    let lower = name.to_lowercase();
    if lower == query {
        return Some(0);
    }
    if lower.starts_with(query) {
        return Some(1);
    }
    if lower.contains(query) {
        return Some(2);
    }
    let mut letters = lower.chars();
    query
        .chars()
        .all(|c| letters.any(|letter| letter == c))
        .then_some(3)
}

pub(super) struct Item {
    pub(super) matched: usize,
    pub(super) kind: u64,
    pub(super) detail: Box<str>,
    pub(super) documentation: Option<Box<str>>,
    pub(super) resolve: Option<Value>,
    pub(super) edit: CompletionEdit,
}

pub(super) fn byte_range(doc: &TextDocument, range: &Value) -> Option<Range<usize>> {
    let start = doc.offset(&range["start"]).ok()?;
    let end = doc.offset(&range["end"]).ok()?;
    (start <= end).then_some(start..end)
}

pub(super) fn edits(doc: &TextDocument, items: &Value) -> Option<Vec<(Range<usize>, String)>> {
    items
        .as_array()?
        .iter()
        .map(|edit| {
            Some((
                byte_range(doc, &edit["range"])?,
                edit["newText"].as_str()?.to_owned(),
            ))
        })
        .collect()
}

fn detail(item: &Value) -> &str {
    item["detail"]
        .as_str()
        .or_else(|| item["labelDetails"]["detail"].as_str())
        .or_else(|| item["labelDetails"]["description"].as_str())
        .unwrap_or_default()
}

impl Item {
    pub(super) fn resolved(&mut self, result: Value, doc: &TextDocument) {
        let detail = detail(&result);
        if !detail.is_empty() {
            self.detail = detail.into();
        }
        if let Some(docs) = super::documentation(&result["documentation"]) {
            self.documentation = Some(docs);
        }
        if let Some(extra) = edits(doc, &result["additionalTextEdits"])
            && !extra.is_empty()
        {
            self.edit.additional = extra;
            self.edit.requires_import = false;
        } else if self.edit.requires_import {
            self.detail = "Import edits unavailable".into();
        }
    }

    fn parse(
        item: Value,
        doc: &TextDocument,
        prefix: &Range<usize>,
        uri: &str,
        resolve: bool,
    ) -> Option<Self> {
        let edit = &item["textEdit"];
        let (range, body) = if edit.is_null() {
            (
                prefix.clone(),
                item["insertText"]
                    .as_str()
                    .or_else(|| item["label"].as_str())?,
            )
        } else {
            let range = edit
                .get("replace")
                .or_else(|| edit.get("range"))
                .unwrap_or(&edit["insert"]);
            (byte_range(doc, range)?, edit["newText"].as_str()?)
        };
        if !(range.start..=range.end).contains(&prefix.end) {
            return None;
        }
        let additional = if let Some(extra) = item.get("additionalTextEdits") {
            edits(doc, extra)?
        } else {
            Vec::new()
        };
        if additional.is_empty() && !item["command"].is_null() {
            return None;
        }
        let data = &item["data"];
        let needs_import = additional.is_empty()
            && (data["tsJs"]["source"].is_string()
                || data["source"].is_string()
                || data["moduleSpecifier"].is_string());
        if needs_import && !resolve {
            return None;
        }
        let mut edit = if item["insertTextFormat"] == 2 {
            CompletionEdit::snippet(range, body, &doc.text, uri)?
        } else {
            CompletionEdit::new(range, body.to_owned())
        };
        edit.additional = additional;
        edit.requires_import = needs_import;
        let detail = detail(&item);
        let documentation = super::documentation(&item["documentation"]);
        let lazy = resolve && (needs_import || detail.is_empty() || documentation.is_none());
        Some(Self {
            matched: 0,
            kind: item["kind"].as_u64().unwrap_or_default(),
            detail: detail.into(),
            documentation,
            resolve: lazy.then_some(item),
            edit,
        })
    }
}

pub(super) fn suggestions(
    mut result: Value,
    doc: &TextDocument,
    range: Range<usize>,
    resolve: bool,
    snippets: &[Snippet],
    uri: &str,
) -> (Vec<String>, Vec<Item>) {
    let prefix = doc.text[range.clone()].to_lowercase();
    if let Some(items) = result.get_mut("items") {
        result = items.take();
    }
    let mut matches = Vec::new();
    // Keep member access and empty-prefix results under the server's control.
    let local = !prefix.is_empty() && !doc.text[..range.start].trim_end().ends_with('.');
    let templates = snippets
        .iter()
        .filter(|s| local && s.prefix.starts_with(&prefix))
        .map(|s| {
            let item = json!({
                "label": s.prefix, "detail": s.detail, "kind": 15,
                "insertTextFormat": 2, "insertText": s.body
            });
            (item, false)
        });
    let server = match result {
        Value::Array(items) => items,
        _ => vec![],
    };
    for (item, resolve) in templates.chain(server.into_iter().map(|item| (item, resolve))) {
        let Some(label) = item["label"].as_str() else {
            continue;
        };
        let filter = item["filterText"].as_str().unwrap_or(label);
        let Some(rank) = match_rank(filter, &prefix) else {
            continue;
        };
        if label.is_empty() || label.contains(['\r', '\n']) {
            continue;
        }
        let starts_with = if filter == label {
            rank <= 1
        } else {
            label.to_lowercase().starts_with(&prefix)
        };
        let name = label.to_owned();
        if let Some(mut entry) = Item::parse(item, doc, &range, uri, resolve) {
            if starts_with {
                entry.matched = range.len();
            }
            matches.push((rank, name, entry));
        }
    }
    matches.sort_by_key(|item| item.0);
    let mut seen = std::collections::HashSet::new();
    matches
        .into_iter()
        .filter_map(|(_, name, item)| {
            seen.insert((name.clone(), item.detail.clone()))
                .then_some((name, item))
        })
        .unzip()
}
