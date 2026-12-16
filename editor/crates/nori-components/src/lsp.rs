//! Stdio LSP editing for in-memory documents explicitly opened by the host.
mod completions;
mod transport;
mod workspace;
use workspace::Document;
pub use workspace::{Location, WorkspaceEdit};

pub(crate) use completions::match_rank;
use completions::{Item, byte_range, edits, suggestions};
pub use completions::{Snippet, TYPESCRIPT_SNIPPETS};
use ebi_editor::{
    byte_at_utf16,
    surface::{Editor, InputStamp},
};
use ebi_lsp::TextDocument;
use serde_json::{Value, json};
use std::{collections::VecDeque, ops::Range, process::Command, sync::Arc, time::Instant};
use transport::Transport;

/// The UI requests operations against the active editor's current caret.
pub enum Action {
    Signature,
    Definition,
    Peek,
    Symbols,
    References,
    Rename(String),
    QuickFixes,
    QuickFix(usize),
    Format,
    FormatSelection,
}

/// All offsets exposed to the host are UTF-8 byte offsets.
pub struct Diagnostic {
    pub range: Range<usize>,
    pub severity: u64,
    pub message: String,
}

pub struct Signature {
    pub label: String,
    pub active: Option<Range<usize>>,
    pub documentation: String,
    /// Zero-based overload position in the language server's response.
    pub index: usize,
    pub count: usize,
}

pub enum Event {
    Diagnostics(Vec<Diagnostic>),
    Signature(Option<Signature>),
    Locations(Vec<Location>),
    Peek(Location),
    Workspace(WorkspaceEdit),
    Symbols(Vec<(String, Range<usize>)>),
    QuickFixes(Vec<String>),
    Edits(Vec<(Range<usize>, String)>),
    Message(String),
}

enum Query {
    Completion(InputStamp, Instant),
    Detail(usize, InputStamp),
    Hover,
    Signature,
    Locations {
        peek: bool,
    },
    Symbols,
    QuickFixes {
        preview: bool,
        stamp: Option<InputStamp>,
    },
    Edit(Edit),
}

enum Edit {
    Rename,
    ResolveFix,
    Format,
    FormatSelection {
        range: Range<usize>,
        scratch: Option<String>,
    },
}

impl Query {
    fn close_scratch(&self, transport: &Transport) -> Result<(), String> {
        if let Self::Edit(Edit::FormatSelection {
            scratch: Some(uri), ..
        }) = self
        {
            transport.send(json!({"jsonrpc":"2.0","method":"textDocument/didClose",
                "params":{"textDocument":{"uri":uri}}
            }))?;
        }
        Ok(())
    }
}

#[derive(Default)]
struct QuickFixes {
    // A diagnostics refresh can replace the preview while the picker is open.
    available: Arc<[Value]>,
    displayed: Arc<[Value]>,
    stamp: Option<InputStamp>,
}

/// Keep one server alongside each editor. Drop it to stop the child process.
pub struct LanguageServer {
    transport: Option<Transport>,
    current: Document,
    others: Vec<(Document, Editor)>,
    language: String,
    capabilities: Value,
    id: u64,
    pending: Vec<(u64, Query)>,
    events: VecDeque<Event>,
    fixes: QuickFixes,
    last_caret: usize,
    signature: bool,
    overloads: Value,
    chosen_overload: Option<usize>,
    hovered: Option<(InputStamp, usize)>,
    hint: Option<(Box<str>, Box<str>)>,
    items: Vec<Item>,
    snippets: &'static [Snippet],
}

impl LanguageServer {
    /// The wake callback should schedule a frame on the UI thread.
    pub fn start(
        command: &mut Command,
        uri: &str,
        language_id: &str,
        initialization_options: Value,
        wake: impl Fn() + Send + 'static,
    ) -> std::io::Result<Self> {
        Ok(Self {
            transport: Some(Transport::start(command, initialization_options, wake)?),
            current: Document::new(uri),
            others: Vec::new(),
            language: language_id.to_owned(),
            capabilities: Value::Null,
            id: 0,
            pending: Vec::new(),
            events: VecDeque::new(),
            fixes: QuickFixes::default(),
            last_caret: 0,
            signature: false,
            overloads: Value::Null,
            chosen_overload: None,
            hovered: None,
            hint: None,
            items: Vec::new(),
            snippets: &[],
        })
    }

    pub fn with_snippets(mut self, snippets: &'static [Snippet]) -> Self {
        self.snippets = snippets;
        self
    }

    fn open(transport: &Transport, uri: &str, language: &str, text: &str) -> Result<(), String> {
        transport.send(json!({"jsonrpc":"2.0","method":"textDocument/didOpen",
            "params":{"textDocument":{"uri":uri,"languageId":language,"version":1,"text":text}}
        }))
    }

    fn cancel(&mut self, matches: impl Fn(&Query) -> bool) -> Result<(), String> {
        let Some(transport) = &self.transport else {
            return Ok(());
        };
        for (id, query) in self.pending.extract_if(.., |(_, query)| matches(query)) {
            transport
                .send(json!({"jsonrpc":"2.0","method":"$/cancelRequest","params":{"id":id}}))?;
            query.close_scratch(transport)?;
        }
        Ok(())
    }

    fn sync(&mut self, editor: &Editor) -> Result<(), String> {
        let caret = editor.caret_byte();
        if self.last_caret != caret {
            self.last_caret = caret;
            self.fixes = QuickFixes::default();
            self.dismiss_navigation()?;
            self.cancel(|q| {
                matches!(
                    q,
                    Query::Edit(Edit::ResolveFix | Edit::Rename | Edit::FormatSelection { .. })
                        | Query::Detail(..)
                )
            })?;
        }
        if !self.current.sync(
            editor,
            self.transport.as_ref(),
            &self.capabilities,
            &self.language,
        )? {
            return Ok(());
        }
        self.cancel(|_| true)?;
        self.fixes = QuickFixes::default();
        self.hovered = None;
        self.hint = None;
        self.events.clear();
        if !self.current.diagnostics.is_empty() {
            self.current.diagnostics.clear();
            self.events.push_back(Event::Diagnostics(Vec::new()));
        }
        Ok(())
    }

    fn clear_assistance(&mut self) {
        self.events.clear();
        self.fixes = QuickFixes::default();
        self.items.clear();
        self.hovered = None;
        self.hint = None;
        self.dismiss_signature();
    }

    pub fn online(&self) -> bool {
        self.transport.is_some()
    }

    /// Stop language services while preserving every unsaved document and undo stack.
    pub(crate) fn disconnect(&mut self) {
        self.transport = None;
        self.pending.clear();
        self.clear_assistance();
        self.current.diagnostics.clear();
        for (doc, _) in &mut self.others {
            doc.diagnostics.clear();
        }
    }

    pub fn pending_since(&self) -> Option<Instant> {
        self.pending.iter().find_map(|(_, q)| match q {
            Query::Completion(_, at) => Some(*at),
            _ => None,
        })
    }

    pub fn completion_info(&self, index: usize) -> Option<(u64, &str)> {
        self.items
            .get(index)
            .map(|item| (item.kind, item.detail.as_ref()))
    }

    pub fn completion_prefix(&self, index: usize) -> usize {
        self.items.get(index).map_or(0, |item| item.matched)
    }

    pub fn completion_documentation(&self, index: usize) -> Option<&str> {
        self.items.get(index)?.documentation.as_deref()
    }

    pub fn take_event(&mut self) -> Option<Event> {
        self.events.pop_front()
    }

    pub fn dismiss_signature(&mut self) {
        self.signature = false;
        self.overloads = Value::Null;
        self.chosen_overload = None;
        self.pending.retain(|(_, q)| !matches!(q, Query::Signature));
        self.events.retain(|e| !matches!(e, Event::Signature(_)));
    }

    /// Step through cached overloads without a server round trip.
    pub fn cycle_signature(&mut self, delta: isize) -> Option<Signature> {
        let count = self.overloads["signatures"].as_array()?.len();
        if count == 0 {
            return None;
        }
        let current = self
            .chosen_overload
            .unwrap_or_else(|| active_overload(&self.overloads, count));
        self.chosen_overload = Some((current + delta.rem_euclid(count as isize) as usize) % count);
        signature(&self.overloads, self.chosen_overload)
    }

    fn send(&mut self, query: Query, method: &str, params: Value) -> Result<(), String> {
        // Keep only the current generation of each independent operation.
        self.cancel(|q| std::mem::discriminant(q) == std::mem::discriminant(&query))?;
        self.id += 1;
        self.transport
            .as_ref()
            .ok_or("Language server offline")?
            .send(json!({"jsonrpc":"2.0","id":self.id,"method":method,"params":params}))?;
        self.pending.push((self.id, query));
        Ok(())
    }

    fn position(&self, byte: usize) -> Value {
        json!({"textDocument":{"uri":self.current.uri},"position":self.current.doc.position(byte)})
    }

    pub(crate) fn dismiss_navigation(&mut self) -> Result<(), String> {
        self.events.retain(|e| {
            !matches!(
                e,
                Event::Locations(_) | Event::Peek(_) | Event::QuickFixes(_) | Event::Symbols(_)
            )
        });
        self.cancel(|q| {
            matches!(
                q,
                Query::Locations { .. }
                    | Query::Symbols
                    | Query::QuickFixes { .. }
                    | Query::Completion(..)
            )
        })
    }

    pub(crate) fn has_fixes(&self, editor: &Editor) -> bool {
        !self.fixes.available.is_empty()
            && self.fixes.stamp.is_some()
            && self.fixes.stamp == editor.input_stamp()
    }

    fn show_fixes(&mut self) {
        self.fixes.displayed = self.fixes.available.clone();
        self.events.push_back(Event::QuickFixes(
            self.fixes
                .displayed
                .iter()
                .map(|a| a["title"].as_str().unwrap().to_owned())
                .collect(),
        ));
    }

    fn request_fixes(&mut self, editor: &Editor, preview: bool) -> Result<(), String> {
        let stamp = editor.input_stamp();
        let mut range = editor.selection_bytes();
        let doc = &self.current.doc;
        if range.is_empty() {
            // Include diagnostics elsewhere on the active line, including at EOL.
            range.start = doc.text[..range.start].rfind('\n').map_or(0, |i| i + 1);
            range.end = doc.text[range.end..]
                .find('\n')
                .map_or(doc.text.len(), |i| range.end + i);
        }
        let matching: Vec<_> = self
            .current
            .diagnostics
            .iter()
            .filter(|d| {
                byte_range(doc, &d["range"])
                    .is_some_and(|r| r.start <= range.end && range.start <= r.end)
            })
            .collect();
        if preview && matching.is_empty() {
            self.fixes.stamp = stamp;
            self.fixes.available = Arc::default();
            return Ok(());
        }
        let params = json!({"textDocument":{"uri":self.current.uri},
            "range":{"start":doc.position(range.start),"end":doc.position(range.end)},
            "context":{"diagnostics":matching,"only":["quickfix"]}
        });
        self.send(
            Query::QuickFixes { preview, stamp },
            "textDocument/codeAction",
            params,
        )
    }

    pub fn request(&mut self, editor: &Editor, action: Action) -> Result<(), String> {
        self.sync(editor)?;
        if matches!(
            action,
            Action::Rename(_) | Action::QuickFix(_) | Action::Format | Action::FormatSelection
        ) {
            // A workspace edit invalidates every other transaction based on
            // that version, including a deferred auto-import and local fixes.
            self.cancel(|q| {
                matches!(
                    q,
                    Query::Edit(_)
                        | Query::Detail(..)
                        | Query::Completion(..)
                        | Query::QuickFixes { .. }
                )
            })?;
            self.events.retain(|e| {
                !matches!(
                    e,
                    Event::Workspace(_) | Event::Edits(_) | Event::QuickFixes(_)
                )
            });
        }
        let byte = editor.caret_byte();
        let mut params = self.position(byte);
        let (query, method) = match action {
            Action::Signature => {
                self.signature = true;
                (Query::Signature, "textDocument/signatureHelp")
            }
            Action::Definition | Action::Peek => (
                Query::Locations {
                    peek: matches!(action, Action::Peek),
                },
                "textDocument/definition",
            ),
            Action::Symbols => {
                params = json!({"textDocument":{"uri":self.current.uri}});
                (Query::Symbols, "textDocument/documentSymbol")
            }
            Action::References => {
                params["context"] = json!({"includeDeclaration":true});
                (Query::Locations { peek: false }, "textDocument/references")
            }
            Action::Rename(name) => {
                params["newName"] = json!(name);
                (Query::Edit(Edit::Rename), "textDocument/rename")
            }
            Action::Format | Action::FormatSelection => {
                params = json!({"textDocument":{"uri":self.current.uri},"options":{"tabSize":2,"insertSpaces":true}});
                let mut method = "textDocument/formatting";
                let edit = if matches!(action, Action::FormatSelection) {
                    let range = editor.selection_bytes();
                    if self.current.doc.text[range.clone()].trim().is_empty() {
                        return Err("Select code to format".into());
                    }
                    let provider = &self.capabilities["documentRangeFormattingProvider"];
                    let scratch = if provider.is_object() || provider.as_bool() == Some(true) {
                        params["range"] = json!({"start":self.current.doc.position(range.start),"end":self.current.doc.position(range.end)});
                        method = "textDocument/rangeFormatting";
                        None
                    } else {
                        // Deno supports document formatting only. Never submit
                        // the full document for a selection formatting request.
                        let extension = self
                            .current
                            .uri
                            .rsplit_once('.')
                            .map_or(self.language.as_str(), |(_, ext)| ext);
                        let uri = format!("untitled:///nori-selection-{}.{extension}", self.id + 1);
                        Self::open(
                            self.transport.as_ref().ok_or("Language server offline")?,
                            &uri,
                            &self.language,
                            &self.current.doc.text[range.clone()],
                        )?;
                        params["textDocument"]["uri"] = json!(uri);
                        Some(uri)
                    };
                    Edit::FormatSelection { range, scratch }
                } else {
                    Edit::Format
                };
                (Query::Edit(edit), method)
            }
            Action::QuickFixes => {
                if self.has_fixes(editor) {
                    self.show_fixes();
                    return Ok(());
                }
                return self.request_fixes(editor, false);
            }
            Action::QuickFix(index) => {
                let fix = self
                    .fixes
                    .displayed
                    .get(index)
                    .ok_or("Quick fix is no longer available")?;
                if let Some(edit) = fix.get("edit").filter(|value| value.is_object()) {
                    let edits = self.workspace_edits(edit)?;
                    self.events.push_back(Event::Workspace(edits));
                    return Ok(());
                }
                params = fix.clone();
                (Query::Edit(Edit::ResolveFix), "codeAction/resolve")
            }
        };
        self.send(query, method, params)
    }

    /// Call after update with a resting pointer's source byte or None to dismiss.
    pub fn hover(&mut self, editor: &Editor, byte: Option<usize>) -> Result<Option<&str>, String> {
        if !self.online() {
            return Ok(None);
        }
        let target = editor
            .input_stamp()
            .zip(byte)
            .filter(|&(_, at)| editor.focused() && self.current.doc.text.is_char_boundary(at));
        if target != self.hovered {
            self.hovered = target;
            self.hint = None;
            self.pending.retain(|(_, q)| !matches!(q, Query::Hover));
            if let Some((_, at)) = target {
                self.send(Query::Hover, "textDocument/hover", self.position(at))?;
            }
        }
        Ok(self.hover_info().map(|(heading, _)| heading))
    }

    pub fn hover_info(&self) -> Option<(&str, &str)> {
        let (heading, body) = self.hint.as_ref()?;
        Some((heading, body))
    }

    /// Synchronize edits, invalidate old generations and consume replies before painting.
    pub fn update(&mut self, editor: &mut Editor) -> Result<(), String> {
        let version = self.current.doc.version;
        let moved = editor.caret_byte() != self.last_caret;
        self.sync(editor)?;
        if !self.online() {
            return Ok(());
        }
        let changed = version > 0 && self.current.doc.version != version;
        let byte = editor.caret_byte();
        if editor.focused() && !editor.find_focused() && editor.composition_utf16().is_none() {
            if editor.take_completion_request().is_some()
                && let Some(stamp) = editor.input_stamp()
            {
                self.send(
                    Query::Completion(stamp, Instant::now()),
                    "textDocument/completion",
                    self.position(byte),
                )?;
            }
            if (changed && self.current.doc.text[..byte].ends_with(['(', ',']))
                || (self.signature && (changed || moved))
            {
                self.request(editor, Action::Signature)?;
            }
        }
        let selected = editor.completion().map(|(_, i)| i);
        let stamp = editor.input_stamp().filter(|_| editor.focused());
        self.cancel(|q| {
            matches!(q, Query::Detail(index, input)
            if Some(*index) != selected || Some(*input) != stamp)
        })?;
        while let Ok(message) = self.transport.as_ref().unwrap().replies.try_recv() {
            let mut message = message?;
            if message["method"] == "textDocument/publishDiagnostics" {
                self.publish(editor, message["params"].take())?;
                continue;
            }
            let Some(id) = message["id"].as_u64() else {
                continue;
            };
            if id == 0 {
                self.capabilities = message["result"]["capabilities"].take();
                continue;
            }
            let Some(index) = self.pending.iter().position(|(n, _)| *n == id) else {
                continue;
            };
            let query = self.pending.swap_remove(index).1;
            query.close_scratch(self.transport.as_ref().unwrap())?;
            if let Some(error) = message.get("error")
                && !matches!(
                    query,
                    Query::Completion(..)
                        | Query::Hover
                        | Query::Detail(..)
                        | Query::Signature
                        | Query::QuickFixes { preview: true, .. }
                )
            {
                self.events.push_back(Event::Message(
                    error["message"]
                        .as_str()
                        .unwrap_or("Language server request failed")
                        .to_owned(),
                ));
                continue;
            }
            if let Err(error) = self.receive(editor, query, message["result"].take()) {
                self.events.push_back(Event::Message(error));
            }
        }
        if let Some((_, selected)) = editor.completion() {
            if let Some(stamp) = stamp
                && !self
                    .pending
                    .iter()
                    .any(|(_, q)| matches!(q, Query::Detail(..) | Query::Edit(_)))
                && !self.events.iter().any(|e| matches!(e, Event::Edits(_)))
                && let Some(item) = self
                    .items
                    .get(selected)
                    .and_then(|item| item.resolve.clone())
            {
                self.send(
                    Query::Detail(selected, stamp),
                    "completionItem/resolve",
                    item,
                )?;
            }
        } else {
            self.items.clear();
        }
        if stamp.is_some()
            && self.fixes.stamp != stamp
            && !editor.find_focused()
            && !self.current.diagnostics.is_empty()
            && !self.capabilities["codeActionProvider"].is_null()
            && self.capabilities["codeActionProvider"] != false
            && !self
                .pending
                .iter()
                .any(|(_, q)| matches!(q, Query::QuickFixes { .. } | Query::Edit(_)))
        {
            self.request_fixes(editor, true)?;
        }
        Ok(())
    }

    fn publish(&mut self, editor: &Editor, mut params: Value) -> Result<(), String> {
        let Some(doc) = std::iter::once(&mut self.current)
            .chain(self.others.iter_mut().map(|(doc, _)| doc))
            .find(|doc| params["uri"] == doc.uri)
        else {
            return Ok(());
        };
        if params["version"]
            .as_i64()
            .is_some_and(|v| v != doc.doc.version)
        {
            return Ok(());
        }
        let Value::Array(diagnostics) = params["diagnostics"].take() else {
            return Ok(());
        };
        if doc.diagnostics == diagnostics {
            return Ok(());
        }
        doc.diagnostics = diagnostics;
        if params["uri"] == self.current.uri {
            let reopen = self
                .pending
                .iter()
                .any(|(_, q)| matches!(q, Query::QuickFixes { preview: false, .. }));
            self.cancel(|q| matches!(q, Query::QuickFixes { .. }))?;
            self.fixes.stamp = None;
            self.publish_current();
            if reopen {
                self.request_fixes(editor, false)?;
            }
        }
        Ok(())
    }

    fn publish_current(&mut self) {
        let marks = self
            .current
            .diagnostics
            .iter()
            .filter_map(|d| {
                Some(Diagnostic {
                    range: byte_range(&self.current.doc, &d["range"])?,
                    severity: d["severity"].as_u64().unwrap_or(1),
                    message: d["message"].as_str()?.to_owned(),
                })
            })
            .collect();
        self.events.push_back(Event::Diagnostics(marks));
    }

    fn receive(&mut self, editor: &mut Editor, query: Query, result: Value) -> Result<(), String> {
        let event = match query {
            Query::Hover => {
                self.hint = hover_text(&result["contents"]);
                return Ok(());
            }
            Query::Completion(stamp, _) => {
                if editor.focused() && editor.input_stamp() == Some(stamp) {
                    let byte = editor.caret_byte();
                    let prefix = self.current.doc.text[..byte]
                        .rsplit(|c: char| !c.is_alphanumeric() && c != '_' && c != '$')
                        .next()
                        .unwrap();
                    let range = byte - prefix.len()..byte;
                    let (choices, items) = suggestions(
                        result,
                        &self.current.doc,
                        range.clone(),
                        self.capabilities["completionProvider"]["resolveProvider"] == true,
                        self.snippets,
                        &self.current.uri,
                    );
                    if editor.set_completions(range, choices) {
                        self.items = items;
                        editor.set_completion_edits(
                            self.items.iter().map(|i| i.edit.clone()).collect(),
                        );
                    }
                }
                return Ok(());
            }
            Query::Detail(index, _) => {
                if let Some(item) = self.items.get_mut(index) {
                    item.resolve = None;
                    item.resolved(result, &self.current.doc);
                    if item.edit.requires_import {
                        return Err("The language server did not provide an import edit".into());
                    }
                    editor.set_completion_edit(index, item.edit.clone());
                    // Resolving an import may commit a deferred Tab on this frame.
                    self.sync(editor)?;
                }
                return Ok(());
            }
            Query::Signature => {
                // Keep a manual choice while typing arguments to the same overload.
                self.chosen_overload = self.chosen_overload.filter(|&index| {
                    let next = &result["signatures"][index]["label"];
                    next.is_string() && *next == self.overloads["signatures"][index]["label"]
                });
                let signature = signature(&result, self.chosen_overload);
                self.signature = signature.is_some();
                self.overloads = result;
                Event::Signature(signature)
            }
            Query::Locations { peek } => {
                let locations = result
                    .as_array()
                    .map_or(std::slice::from_ref(&result), Vec::as_slice);
                let mut ranges = locations.iter().filter_map(|loc| self.location(loc));
                if peek {
                    Event::Peek(ranges.next().ok_or("No definition in open files")?)
                } else {
                    Event::Locations(ranges.collect())
                }
            }
            Query::Symbols => {
                let mut symbols = Vec::new();
                self.symbols(&result, &mut symbols);
                symbols.sort_by_key(|(_, range)| range.start);
                Event::Symbols(symbols)
            }
            Query::QuickFixes { preview, stamp } => {
                if stamp != editor.input_stamp() {
                    return Ok(());
                }
                self.fixes.stamp = stamp;
                let mut fixes = match result {
                    Value::Array(items) => items,
                    _ => Vec::new(),
                };
                fixes.retain(|fix| {
                    fix["title"].is_string()
                        && fix["disabled"].is_null()
                        && (fix["edit"].is_object()
                            || (!fix["data"].is_null()
                                && self.capabilities["codeActionProvider"]["resolveProvider"]
                                    == true))
                });
                self.fixes.available = fixes.into();
                if !preview {
                    self.show_fixes();
                }
                return Ok(());
            }
            Query::Edit(Edit::Rename) => Event::Workspace(self.workspace_edits(&result)?),
            Query::Edit(Edit::ResolveFix) => {
                Event::Workspace(self.workspace_edits(&result["edit"])?)
            }
            Query::Edit(Edit::Format) => Event::Edits(if result.is_null() {
                Vec::new()
            } else {
                edits(&self.current.doc, &result).ok_or("Invalid formatting edits")?
            }),
            Query::Edit(Edit::FormatSelection { range, scratch }) => {
                if range != editor.selection_bytes() || result.as_array().is_some_and(Vec::is_empty)
                {
                    return Ok(());
                }
                if scratch.is_some() {
                    let replacement = formatted_selection(&self.current.doc.text, &range, &result)?;
                    if replacement == self.current.doc.text[range.clone()] {
                        return Ok(());
                    }
                    Event::Edits(vec![(range, replacement)])
                } else {
                    let changes = edits(&self.current.doc, &result)
                        .ok_or("Unable to format this selection")?;
                    if changes
                        .iter()
                        .any(|(r, _)| r.start < range.start || r.end > range.end)
                    {
                        return Err("The formatter requested changes outside the selection".into());
                    }
                    Event::Edits(changes)
                }
            }
        };
        self.events.push_back(event);
        Ok(())
    }

    fn symbols(&self, list: &Value, output: &mut Vec<(String, Range<usize>)>) {
        let Some(entries) = list.as_array() else {
            return;
        };
        for entry in entries {
            let range = if let Some(loc) = entry.get("location") {
                self.location(loc)
                    .filter(|l| l.uri == self.current.uri)
                    .map(|l| l.range)
            } else {
                byte_range(
                    &self.current.doc,
                    entry.get("selectionRange").unwrap_or(&entry["range"]),
                )
            };
            if let (Some(name), Some(range)) = (entry["name"].as_str(), range) {
                output.push((name.to_owned(), range));
            }
            self.symbols(&entry["children"], output);
        }
    }
}

// Scratch responses are indexed against the selected text. Restore its surrounding
// whitespace and base indentation without changing either neighboring line.
fn formatted_selection(
    source: &str,
    range: &Range<usize>,
    result: &Value,
) -> Result<String, String> {
    let selected = &source[range.clone()];
    let mut doc = TextDocument::new(selected.to_owned(), 1);
    let mut changes = edits(&doc, result).ok_or("Select a complete code fragment to format")?;
    ebi_editor::EditorBuffer::validate_edits(&doc.text, &mut changes)?;
    for (r, text) in changes.into_iter().rev() {
        doc.text.replace_range(r, &text);
    }
    let leading = selected.len() - selected.trim_start().len();
    let trailing = selected.trim_end().len();
    let line = source[..range.start + leading]
        .rsplit(['\n', '\r'])
        .next()
        .unwrap();
    let base = &line[..line.len() - line.trim_start_matches([' ', '\t']).len()];
    let mut body = doc.text.trim();
    if body.is_empty() {
        return Err("The formatter returned an empty fragment".into());
    }
    if !selected[..trailing].ends_with(';')
        && (!line.trim().is_empty()
            || !source[range.start + trailing..]
                .split(['\n', '\r'])
                .next()
                .unwrap()
                .trim()
                .is_empty())
    {
        body = body.strip_suffix(';').unwrap_or(body);
    }
    let mut replacement = selected[..leading].to_owned();
    let newline = if selected.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    for (i, part) in body.lines().enumerate() {
        if i > 0 {
            replacement.push_str(newline);
            if !part.is_empty() {
                replacement.push_str(base);
            }
        }
        replacement.push_str(part);
    }
    replacement.push_str(&selected[trailing..]);
    Ok(replacement)
}

fn active_overload(result: &Value, count: usize) -> usize {
    result["activeSignature"]
        .as_u64()
        .map(|i| i as usize)
        .filter(|&i| i < count)
        .unwrap_or_default()
}

fn signature(result: &Value, chosen: Option<usize>) -> Option<Signature> {
    let signatures = result["signatures"].as_array()?;
    let index = chosen.unwrap_or_else(|| active_overload(result, signatures.len()));
    let entry = signatures.get(index)?;
    let label = entry["label"].as_str()?;
    let parameter = entry["activeParameter"]
        .as_u64()
        .or_else(|| result["activeParameter"].as_u64())
        .unwrap_or_default() as usize;
    let active = &entry["parameters"][parameter];
    let range = match &active["label"] {
        Value::Array(offsets) if offsets.len() == 2 => {
            let start = byte_at_utf16(label, offsets[0].as_u64()? as usize);
            let end = byte_at_utf16(label, offsets[1].as_u64()? as usize);
            (start < end).then_some(start..end)
        }
        Value::String(part) => label.find(part).map(|start| start..start + part.len()),
        _ => None,
    };
    let documentation = documentation(&active["documentation"])
        .or_else(|| documentation(&entry["documentation"]))
        .unwrap_or_default();
    Some(Signature {
        label: label.to_owned(),
        active: range,
        documentation: documentation.into(),
        index,
        count: signatures.len(),
    })
}

fn content(value: &Value) -> Option<&str> {
    let text = value.as_str().or_else(|| value["value"].as_str())?.trim();
    (!text.is_empty()).then_some(text)
}

fn documentation(value: &Value) -> Option<Box<str>> {
    let text = content(value)?;
    Some(if value["kind"] == "plaintext" {
        text.into()
    } else {
        plain(text).into_boxed_str()
    })
}

// Render the text of code blocks, inline code and JSDoc tags in native labels.
fn plain(text: &str) -> String {
    let mut output = String::new();
    let mut fenced = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") || line.trim_start().starts_with("~~~") {
            fenced = !fenced;
            continue;
        }
        if !output.is_empty() {
            output.push('\n');
        }
        if fenced {
            output.push_str(line);
        } else {
            let line = line.trim().trim_start_matches("# ");
            if let Some((tag, body)) = line.strip_prefix("*@").and_then(|v| v.split_once('*')) {
                output.push('@');
                output.push_str(tag);
                output.extend(body.chars().filter(|&c| c != '`'));
            } else {
                output.push_str(&line.replace('`', "").replace("**", ""));
            }
        }
    }
    output
}

// LSP permits MarkupContent, MarkedString and MarkedString[]. Keep a leading
// code block intact for syntax highlighting and return the prose separately.
fn hover_text(contents: &Value) -> Option<(Box<str>, Box<str>)> {
    let parts = contents
        .as_array()
        .map_or(std::slice::from_ref(contents), Vec::as_slice);
    let mut values = parts.iter().filter_map(content);
    let first = values.next()?;
    let (heading, body) = if first.starts_with("```") || first.starts_with("~~~") {
        first.split_once('\n')?.1.split_once(&first[..3])?
    } else {
        first.split_once("\n\n").unwrap_or((first, ""))
    };
    let mut docs = plain(body.trim());
    for part in values {
        if !docs.is_empty() {
            docs.push_str("\n\n");
        }
        docs.push_str(&plain(part));
    }
    Some((heading.trim().into(), docs.into_boxed_str()))
}
