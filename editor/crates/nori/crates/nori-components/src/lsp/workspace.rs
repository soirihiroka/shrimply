//! The host supplies every editable buffer. Server replies never cause filesystem access.
use super::*;
use ebi_editor::{Command, EditorBuffer};
use std::sync::Arc;

pub struct Location {
    pub uri: String,
    pub range: Range<usize>,
}

pub struct WorkspaceEdit {
    changes: Vec<FileEdit>,
}

struct FileEdit {
    uri: String,
    version: i64,
    edits: Vec<(Range<usize>, String)>,
}

pub(super) struct Document {
    pub uri: String,
    pub doc: TextDocument,
    pub revision: Option<u64>,
    pub diagnostics: Vec<Value>,
}

impl Document {
    pub fn new(uri: &str) -> Self {
        Self {
            uri: uri.to_owned(),
            doc: TextDocument::new(String::new(), 0),
            revision: None,
            diagnostics: Vec::new(),
        }
    }

    pub fn sync(
        &mut self,
        editor: &Editor,
        transport: Option<&Transport>,
        capabilities: &Value,
        language: &str,
    ) -> Result<bool, String> {
        if self.revision == Some(editor.revision()) {
            return Ok(false);
        }
        if self.revision.is_some() && self.doc.text == editor.source() {
            // Folding changes the display revision without changing the document.
            self.revision = Some(editor.revision());
            return Ok(false);
        }
        if let Some(transport) = transport {
            if self.revision.is_none() {
                LanguageServer::open(transport, &self.uri, language, editor.source())?;
            } else {
                // Full replacement with a range also works with incremental servers.
                let mut change = json!({"text":editor.source()});
                if capabilities["textDocumentSync"]["change"] == 2
                    || capabilities["textDocumentSync"] == 2
                {
                    change["range"] = json!({"start":self.doc.position(0),"end":self.doc.position(self.doc.text.len())});
                }
                transport.send(json!({"jsonrpc":"2.0","method":"textDocument/didChange","params":{
                "textDocument":{"uri":self.uri,"version":self.doc.version+1},"contentChanges":[change]
            }}))?;
            }
        }
        self.revision = Some(editor.revision());
        self.doc = TextDocument::new(editor.source().to_owned(), self.doc.version + 1);
        Ok(true)
    }
}

impl LanguageServer {
    pub fn uri(&self) -> &str {
        &self.current.uri
    }

    fn document(&self, uri: &str) -> Option<&Document> {
        std::iter::once(&self.current)
            .chain(self.others.iter().map(|(d, _)| d))
            .find(|d| d.uri == uri)
    }

    pub fn source(&self, uri: &str) -> Option<&str> {
        Some(&self.document(uri)?.doc.text)
    }

    /// Register an editable sibling in the same language, retaining its own view and history.
    pub fn add_document(&mut self, uri: &str, mut editor: Editor) -> Result<(), String> {
        if self.document(uri).is_some() {
            return Err("Document is already open".into());
        }
        editor.focus(false);
        let mut doc = Document::new(uri);
        doc.sync(
            &editor,
            self.transport.as_ref(),
            &self.capabilities,
            &self.language,
        )?;
        self.others.push((doc, editor));
        Ok(())
    }

    pub fn documents(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.uri()).chain(self.others.iter().map(|(d, _)| d.uri.as_str()))
    }

    pub(crate) fn activate(&mut self, editor: &mut Editor, uri: &str) -> Result<(), String> {
        if self.uri() == uri {
            return Ok(());
        }
        let index = self
            .others
            .iter()
            .position(|(doc, _)| doc.uri == uri)
            .ok_or("Document is not open")?;
        let focused = editor.focused();
        editor.focus(false);
        self.sync(editor)?;
        self.cancel(|_| true)?;
        let (doc, other) = &mut self.others[index];
        std::mem::swap(editor, other);
        std::mem::swap(&mut self.current, doc);
        self.others.rotate_left(index + 1);
        editor.focus(focused);
        self.clear_assistance();
        self.last_caret = editor.caret_byte();
        self.publish_current();
        Ok(())
    }

    pub(crate) fn location_label(&self, location: &Location) -> String {
        let doc = &self.document(&location.uri).unwrap().doc;
        let pos = location.range.start;
        let line = doc.position(pos)["line"].as_u64().unwrap() + 1;
        let start = doc.text[..pos].rfind('\n').map_or(0, |i| i + 1);
        let text = doc.text[start..].lines().next().unwrap_or_default().trim();
        format!(
            "{}:{line}    {text}",
            location.uri.rsplit('/').next().unwrap()
        )
    }

    pub(super) fn location(&self, value: &Value) -> Option<Location> {
        let (uri, range) = if let Some(uri) = value["uri"].as_str() {
            (uri, &value["range"])
        } else {
            (value["targetUri"].as_str()?, &value["targetSelectionRange"])
        };
        Some(Location {
            uri: uri.to_owned(),
            range: byte_range(&self.document(uri)?.doc, range)?,
        })
    }

    // Reject resource operations, unopened files, duplicate targets and stale versions
    // before touching any editor, including the active one.
    pub(super) fn workspace_edits(&self, workspace: &Value) -> Result<WorkspaceEdit, String> {
        let mut changes: Vec<FileEdit> = Vec::new();
        let mut add = |uri: &str, version: &Value, values: &Value| -> Result<(), String> {
            let doc = &self
                .document(uri)
                .ok_or("Edit targets a file that is not open")?
                .doc;
            if (!version.is_null() && version.as_i64() != Some(doc.version))
                || changes.iter().any(|c| c.uri == uri)
            {
                return Err("Conflicting document versions".into());
            }
            let mut edits = edits(doc, values).ok_or("Invalid text edits")?;
            EditorBuffer::validate_edits(&doc.text, &mut edits)?;
            edits.retain(|(r, text)| doc.text[r.clone()] != *text);
            if !edits.is_empty() {
                changes.push(FileEdit {
                    uri: uri.to_owned(),
                    version: doc.version,
                    edits,
                });
            }
            Ok(())
        };
        if let Some(list) = workspace["documentChanges"].as_array() {
            for change in list {
                let doc = &change["textDocument"];
                add(
                    doc["uri"]
                        .as_str()
                        .ok_or("File operations are not supported")?,
                    &doc["version"],
                    &change["edits"],
                )?;
            }
        } else if let Some(map) = workspace["changes"].as_object() {
            for (uri, values) in map {
                add(uri, &Value::Null, values)?;
            }
        } else {
            return Err("No text edits returned".into());
        }
        Ok(WorkspaceEdit { changes })
    }

    fn buffers<'a>(
        &'a mut self,
        editor: &'a mut Editor,
    ) -> impl Iterator<Item = (&'a Document, &'a mut Editor)> {
        std::iter::once((&self.current, editor))
            .chain(self.others.iter_mut().map(|(d, e)| (&*d, e)))
    }

    pub fn apply_workspace(
        &mut self,
        editor: &mut Editor,
        mut edit: WorkspaceEdit,
    ) -> Result<(), String> {
        let group: Option<Arc<[String]>> =
            (edit.changes.len() > 1).then(|| edit.changes.iter().map(|c| c.uri.clone()).collect());
        for (doc, buffer) in self.buffers(editor) {
            if let Some(file) = edit.changes.iter().find(|c| c.uri == doc.uri)
                && (doc.doc.version != file.version || buffer.source() != doc.doc.text)
            {
                return Err("The document changed before the edit could be applied".into());
            }
        }
        for (doc, buffer) in self.buffers(editor) {
            if let Some(i) = edit.changes.iter().position(|c| c.uri == doc.uri) {
                buffer.apply_grouped_edits(edit.changes.swap_remove(i).edits, group.clone())?;
            }
        }
        self.sync_others()
    }

    pub(crate) fn history(&mut self, editor: &mut Editor, redo: bool) -> Result<(), String> {
        let group = editor
            .history_group(redo)
            .ok_or("Edit history changed")?
            .clone();
        for (doc, buffer) in self.buffers(editor) {
            if group.contains(&doc.uri)
                && !buffer
                    .history_group(redo)
                    .is_some_and(|g| Arc::ptr_eq(g, &group))
            {
                return Err(format!(
                    "Conflicting edits in {}",
                    doc.uri.rsplit('/').next().unwrap()
                ));
            }
        }
        for (doc, buffer) in self.buffers(editor) {
            if group.contains(&doc.uri) {
                // A hidden editor may have left focus in its find field.
                EditorBuffer::command(
                    buffer,
                    if redo { Command::Redo } else { Command::Undo },
                    false,
                    false,
                    None,
                );
            }
        }
        self.sync_others()
    }

    fn sync_others(&mut self) -> Result<(), String> {
        for (doc, buffer) in &mut self.others {
            if doc.sync(
                buffer,
                self.transport.as_ref(),
                &self.capabilities,
                &self.language,
            )? {
                doc.diagnostics.clear();
            }
        }
        Ok(())
    }
}
