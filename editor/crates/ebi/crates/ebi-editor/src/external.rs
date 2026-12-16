//! Byte-based language service edits. Protocol position conversion belongs to the host.
use super::*;

mod snippet;
use snippet::Field;

#[derive(Clone, Debug)]
pub struct CompletionEdit {
    pub range: Range<usize>,
    pub text: String,
    pub additional: Vec<(Range<usize>, String)>,
    /// Tab stops in traversal order, ending with the exit position. Each
    /// group lists its primary and linked byte ranges relative to the insertion.
    stops: Vec<Vec<Field>>,
    pub requires_import: bool,
}

impl CompletionEdit {
    pub fn new(range: Range<usize>, text: String) -> Self {
        Self {
            range,
            text,
            additional: vec![],
            stops: vec![],
            requires_import: false,
        }
    }
}

#[derive(Default)]
pub(super) struct External {
    pub diagnostics: Vec<DiagnosticMark>,
    edits: Vec<CompletionEdit>,
    pub(super) deferred: Option<usize>,
    pub snippet: Snippet,
}

#[derive(Default)]
pub(super) struct Snippet {
    stops: Vec<Vec<Field>>,
    current: usize,
}

impl Snippet {
    // The primary change has already been applied. Mirror it within the same
    // undo transaction, before the editor refreshes syntax, folds and search.
    pub fn adjust(&mut self, editor: &mut EditorBuffer, change: &Range<usize>, len: usize) {
        let Some(group) = self.stops.get(self.current) else {
            return;
        };
        let first = &group[0].range;
        if change.start < first.start || change.end > first.end {
            self.stops.clear();
            return;
        }
        let mut delta = len as isize - change.len() as isize;
        let mut index = self.current;
        loop {
            let group = &self.stops[index];
            let first = &group[0].range;
            let end = first.end.checked_add_signed(delta).unwrap();
            let value = &editor.source()[first.start..end];
            // A transformed mirror can grow or shrink independently of its source.
            // Accumulate each shift before touching any of the linked fields.
            let mut shift = vec![0, delta];
            let mut replacements = Vec::with_capacity(group.len() - 1);
            let mut bytes = 0;
            for field in &group[1..] {
                let Some(text) = field.render(value) else {
                    self.stops.clear();
                    return;
                };
                bytes += text.len();
                if bytes > snippet::MAX_BYTES {
                    self.stops.clear();
                    return;
                }
                shift
                    .push(shift.last().unwrap() + text.len() as isize - field.range.len() as isize);
                replacements.push(text);
            }
            let exit = self.stops.len() - 1;
            let (before, rest) = self.stops.split_at_mut(index);
            let (active, after) = rest.split_first_mut().unwrap();
            let mut parent = None;
            let first = &active[0].range;
            for (i, fields) in before
                .iter_mut()
                .enumerate()
                .chain((index + 1..).zip(after))
            {
                if index == self.current
                    && i > index
                    && i != exit
                    && fields.first().is_some_and(|inner| {
                        inner.depth > active[0].depth
                            && first.start <= inner.range.start
                            && inner.range.end <= first.end
                    })
                {
                    // An edit to the outer placeholder supersedes its nested stops.
                    fields.clear();
                    continue;
                }
                for field in fields {
                    let r = &mut field.range;
                    if i < index
                        && field.depth < active[0].depth
                        && r.start <= first.start
                        && first.end <= r.end
                    {
                        // A change to an inner stop affects mirrors of its enclosing
                        // default. Recompute those after all inner edits land.
                        let count = active.partition_point(|f| f.range.end <= r.end);
                        r.end = r.end.checked_add_signed(shift[count]).unwrap();
                        parent = Some(i);
                        continue;
                    }
                    if index != self.current && first.start <= r.start && r.end <= first.end {
                        continue;
                    }
                    let preceding = active.partition_point(|field| field.range.end <= r.start);
                    if active
                        .get(preceding)
                        .is_some_and(|field| field.range.start < r.end)
                    {
                        // The user replaced an enclosing placeholder.
                        self.stops.clear();
                        return;
                    }
                    *r = r.start.checked_add_signed(shift[preceding]).unwrap()
                        ..r.end.checked_add_signed(shift[preceding]).unwrap();
                }
            }
            for (field, text) in active[1..].iter().zip(replacements).rev() {
                let start = field.range.start.checked_add_signed(delta).unwrap();
                let range = start..start + field.range.len();
                editor.update_folds(&range, text.len());
                editor.core.source.replace_range(range, &text);
            }
            for (i, field) in active.iter_mut().enumerate() {
                let r = &mut field.range;
                r.start = r.start.checked_add_signed(shift[i]).unwrap();
                r.end = r.end.checked_add_signed(shift[i + 1]).unwrap();
            }
            let Some(next) = parent else {
                break;
            };
            index = next;
            delta = 0;
        }
        self.stops.retain(|fields| !fields.is_empty());
    }
}

impl EditorBuffer {
    pub fn caret_word(&self) -> Range<usize> {
        let source = self.source();
        let at = self.caret_byte();
        let start = if source[at..].starts_with(is_word_char) {
            at
        } else {
            source[..at]
                .char_indices()
                .next_back()
                .map_or(at, |(i, _)| i)
        };
        pointer::code_word(source, start)
    }

    pub fn set_diagnostics(
        &mut self,
        marks: impl Iterator<Item = (Range<usize>, LintSeverity, String)>,
    ) {
        self.external.diagnostics = marks
            .filter_map(|(range, severity, message)| {
                self.source().get(range.clone())?;
                let bytes = diagnostic_range(self.source(), range);
                Some(DiagnosticMark {
                    range: self.core.utf16_range(bytes.clone()),
                    bytes,
                    severity,
                    message,
                })
            })
            .collect();
    }

    pub fn diagnostic_at(&self, byte: usize) -> Option<&DiagnosticMark> {
        self.external
            .diagnostics
            .iter()
            .find(|mark| mark.bytes.contains(&byte))
    }

    pub fn set_completion_edits(&mut self, edits: Vec<CompletionEdit>) {
        self.external.edits = edits;
        self.external.deferred = None;
    }

    pub fn set_completion_edit(&mut self, index: usize, edit: CompletionEdit) {
        if let Some(slot) = self.external.edits.get_mut(index) {
            *slot = edit;
            if self.external.deferred == Some(index)
                && self.selected == index
                && !slot.requires_import
            {
                self.accept_completion(index);
            }
        }
    }

    /// The same allocation identifies a single undo step across participating documents.
    pub fn history_group(&self, redo: bool) -> Option<&Arc<[String]>> {
        if redo {
            self.core.redo.last()
        } else {
            self.core.undo.back()
        }?
        .group
        .as_ref()
    }

    pub fn validate_edits(
        source: &str,
        edits: &mut [(Range<usize>, String)],
    ) -> Result<(), String> {
        edits.sort_by_key(|(r, _)| (r.start, r.end));
        let mut end = 0;
        for (range, _) in edits {
            if range.start < end || source.get(range.clone()).is_none() {
                return Err("Overlapping or invalid document edits".into());
            }
            end = range.end;
        }
        Ok(())
    }

    pub fn apply_edits(&mut self, edits: Vec<(Range<usize>, String)>) -> Result<(), String> {
        self.apply_grouped_edits(edits, None)
    }

    pub fn apply_grouped_edits(
        &mut self,
        mut edits: Vec<(Range<usize>, String)>,
        group: Option<Arc<[String]>>,
    ) -> Result<(), String> {
        if edits.is_empty() {
            return Ok(());
        }
        Self::validate_edits(self.source(), &mut edits)?;
        // Build once in source order, and remap each selection through the same edit list.
        let mut cursors: Vec<_> = self.core.selections().collect();
        let mut before = self.core.take_text();
        before.group = group;
        let mut from = 0;
        let mut positions = Vec::with_capacity(edits.len());
        self.core.source.reserve(before.source.len());
        for (r, value) in &edits {
            self.core.source.push_str(&before.source[from..r.start]);
            self.core.source.push_str(value);
            positions.push(self.core.source.len());
            from = r.end;
        }
        self.core.source.push_str(&before.source[from..]);
        self.core.revision += 1;
        let map = |offset: usize| {
            let Some(i) = edits
                .partition_point(|(r, _)| r.start <= offset)
                .checked_sub(1)
            else {
                return offset;
            };
            let (r, text) = &edits[i];
            if offset >= r.end {
                positions[i] + (offset - r.end)
            } else {
                positions[i] - text.len()
                    + text.floor_char_boundary((offset - r.start).min(text.len()))
            }
        };
        for cursor in &mut cursors {
            cursor.anchor = map(cursor.anchor);
            cursor.caret = map(cursor.caret);
        }
        self.select_many(cursors);
        self.invalidate_syntax();
        self.record(before);
        Ok(())
    }

    pub(super) fn accept_external(&mut self, index: usize) -> bool {
        let Some(edit) = self.external.edits.get(index) else {
            return false;
        };
        if edit.requires_import {
            self.selected = index;
            self.external.deferred = Some(index);
            return true;
        }
        let CompletionEdit {
            range,
            text,
            mut additional,
            mut stops,
            ..
        } = self.external.edits.swap_remove(index);
        self.dismiss_completion();
        if self.source().get(range.clone()).is_none()
            || stops
                .iter()
                .flatten()
                .any(|field| text.get(field.range.clone()).is_none())
        {
            return true;
        }
        let mut base = range.start;
        let len = text.len();
        if additional.is_empty() {
            self.commit_replace(range, &text);
        } else {
            for (r, s) in &additional {
                if r.end <= range.start {
                    let Some(offset) = base.checked_sub(r.len()) else {
                        return true;
                    };
                    base = offset + s.len();
                }
            }
            additional.push((range, text));
            if self.apply_edits(additional).is_err() {
                return true;
            }
        }
        for field in stops.iter_mut().flatten() {
            let r = &mut field.range;
            *r = base + r.start..base + r.end;
        }
        let end = base + len;
        let selection = stops
            .first()
            .map(|group| group[0].range.clone())
            .unwrap_or(end..end);
        self.core.select_bytes(selection.start, selection.end);
        if stops.len() > 1 {
            self.external.snippet = Snippet { stops, current: 0 };
        }
        true
    }

    pub(super) fn snippet_command(&mut self, command: Command, backward: bool) -> bool {
        let snippet = &mut self.external.snippet;
        let Some(active) = snippet
            .stops
            .get(snippet.current)
            .and_then(|group| group.first())
            .map(|field| &field.range)
        else {
            return false;
        };
        let selection = self.core.selection();
        if selection.start < active.start
            || selection.end > active.end
            || matches!(command, Command::Dismiss)
        {
            snippet.stops.clear();
            return matches!(command, Command::Dismiss);
        }
        if !matches!(command, Command::Tab) {
            return false;
        }
        snippet.current = if backward {
            snippet.current.saturating_sub(1)
        } else {
            snippet.current + 1
        };
        let range = &snippet.stops[snippet.current][0].range;
        self.core.select_bytes(range.start, range.end);
        if snippet.current + 1 == snippet.stops.len() {
            snippet.stops.clear();
        }
        self.dismiss_completion();
        true
    }
}
