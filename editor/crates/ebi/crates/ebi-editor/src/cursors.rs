//! Source-byte selections. The most recently added cursor is primary.
use super::{Cow, EditorBuffer, Range, TextCore, byte_at_utf16, pointer::code_word};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct Selection {
    pub anchor: usize,
    pub caret: usize,
}

impl Selection {
    pub fn range(self) -> Range<usize> {
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }

    fn overlaps(self, other: Self) -> bool {
        let (a, b) = (self.range(), other.range());
        a.start < b.end && b.start < a.end || a.start == b.start || a.end == b.end
    }
}

impl TextCore {
    pub(super) fn primary(&self) -> Selection {
        Selection {
            anchor: self.anchor,
            caret: self.caret,
        }
    }

    pub(super) fn selections(&self) -> impl Iterator<Item = Selection> + '_ {
        self.secondary.iter().copied().chain([self.primary()])
    }

    // Moving two cursors to the same place must never insert twice. Adjacent
    // nonempty selections, however, are distinct (e.g. "aa" in "aaaa").
    pub(super) fn normalize(&mut self) {
        let primary = self.primary();
        self.secondary.push(primary);
        self.secondary.sort_unstable_by_key(|s| s.range().start);
        self.secondary.dedup_by(|next, prev| {
            if !next.overlaps(*prev) {
                return false;
            }
            let (a, b) = (prev.range(), next.range());
            let (start, end) = (a.start.min(b.start), a.end.max(b.end));
            let direction = if *next == primary { *next } else { *prev };
            (prev.anchor, prev.caret) = if direction.anchor > direction.caret {
                (end, start)
            } else {
                (start, end)
            };
            true
        });
        let index = self
            .secondary
            .iter()
            .position(|s| s.overlaps(primary))
            .unwrap();
        let active = self.secondary.remove(index);
        self.anchor = active.anchor;
        self.caret = active.caret;
    }

    pub(super) fn clipboard_text(&self) -> Cow<'_, str> {
        if self.secondary.is_empty() {
            return Cow::Borrowed(self.selected_text());
        }
        let mut ranges: Vec<_> = self.selections().map(Selection::range).collect();
        ranges.sort_unstable_by_key(|r| r.start);
        if ranges.iter().all(Range::is_empty) {
            return Cow::Borrowed("");
        }
        Cow::Owned(
            ranges
                .into_iter()
                .map(|range| &self.source[range])
                .collect::<Vec<_>>()
                .join("\n"),
        )
    }
}

impl EditorBuffer {
    pub(super) fn select_many(&mut self, mut cursors: Vec<Selection>) {
        let Some(primary) = cursors.pop() else { return };
        self.external.snippet = Default::default();
        self.dismiss_completion();
        self.core.select_bytes(primary.anchor, primary.caret);
        self.core.secondary = cursors;
        self.core.normalize();
    }

    pub fn has_secondary(&self) -> bool {
        !self.core.secondary.is_empty()
    }

    pub fn add_caret_utf16(&mut self, offset: usize) {
        self.commit_composition();
        self.external.snippet = Default::default();
        self.completion = None;
        let byte = byte_at_utf16(self.source(), offset);
        let next = Selection {
            anchor: byte,
            caret: byte,
        };
        let core = &mut self.core;
        if let Some(i) = core.secondary.iter().position(|s| s.overlaps(next)) {
            core.secondary.remove(i);
        } else if core.primary().overlaps(next) {
            if let Some(active) = core.secondary.pop() {
                (core.anchor, core.caret) = (active.anchor, active.caret);
            }
        } else {
            core.secondary.push(core.primary());
            (core.anchor, core.caret) = (byte, byte);
        }
    }

    pub fn select_next_occurrence(&mut self) -> bool {
        self.commit_composition();
        self.external.snippet = Default::default();
        self.completion = None;
        let primary = self.core.primary();
        let selected = primary.range();
        let range = if selected.is_empty() {
            let word = code_word(self.source(), primary.caret);
            if word.is_empty() {
                return false;
            }
            word
        } else {
            let needle = self.selected_text();
            let next = [selected.end..self.source().len(), 0..selected.start]
                .into_iter()
                .flat_map(|region| {
                    self.source()[region.clone()]
                        .match_indices(needle)
                        .map(move |(i, _)| region.start + i)
                })
                .find(|&start| {
                    let candidate = Selection {
                        anchor: start,
                        caret: start + needle.len(),
                    };
                    !self.core.secondary.iter().any(|s| s.overlaps(candidate))
                });
            let Some(start) = next else {
                return false;
            };
            let range = start..start + needle.len();
            self.core.secondary.push(primary);
            range
        };
        self.unfold_where(|f| f.end <= range.start || f.start >= range.end);
        (self.core.anchor, self.core.caret) = (range.start, range.end);
        self.core.normalize();
        true
    }
}

/// Selection after an edit, relative to the start of the replacement.
pub(super) struct Edit<'a> {
    pub range: Range<usize>,
    pub text: Cow<'a, str>,
    pub selected: Range<usize>,
}

impl<'a> Edit<'a> {
    pub(super) fn insert(range: Range<usize>, text: &'a str) -> Self {
        Self {
            range,
            text: Cow::Borrowed(text),
            selected: text.len()..text.len(),
        }
    }
}

impl EditorBuffer {
    /// Resolve every edit against the same source and build the result in one
    /// pass. The entire previous document moves into history as one undo step.
    pub(super) fn edit_many<'a>(&mut self, mut edit: impl FnMut(&Self) -> Edit<'a>) {
        let active = self.core.primary();
        let mut selections: Vec<_> = self.core.selections().collect();
        selections.sort_unstable_by_key(|s| s.range().start);
        let mut edits: Vec<(Edit<'_>, bool)> = Vec::with_capacity(selections.len());
        for selection in selections {
            (self.core.anchor, self.core.caret) = (selection.anchor, selection.caret);
            let mut next = edit(self);
            let mut primary = selection == active;
            // A word deletion can span several earlier cursors.
            while edits
                .last()
                .is_some_and(|(prev, _)| next.range.start < prev.range.end)
            {
                let (prev, was_primary) = edits.pop().unwrap();
                next.range.start = prev.range.start.min(next.range.start);
                next.range.end = prev.range.end.max(next.range.end);
                primary |= was_primary;
            }
            edits.push((next, primary));
        }
        (self.core.anchor, self.core.caret) = (active.anchor, active.caret);
        for (edit, _) in edits.iter().rev() {
            self.update_folds(&edit.range, edit.text.len());
        }
        let folds = std::mem::take(&mut self.folds);
        let before = self.core.take_text();
        self.core.source.reserve(before.source.len());
        let mut end = 0;
        for (edit, primary) in edits {
            self.core
                .source
                .push_str(&before.source[end..edit.range.start]);
            let start = self.core.source.len();
            self.core.source.push_str(&edit.text);
            end = edit.range.end;
            let anchor = start + edit.selected.start;
            let caret = start + edit.selected.end;
            if primary {
                (self.core.anchor, self.core.caret) = (anchor, caret);
            } else {
                self.core.secondary.push(Selection { anchor, caret });
            }
        }
        self.core.source.push_str(&before.source[end..]);
        self.core.revision += 1;
        self.core.normalize();
        self.invalidate_syntax();
        self.restore_folds(folds);
        self.record(before);
    }

    pub(super) fn insert_many(&mut self, value: &str) {
        let lines = value.split('\n');
        let distribute = lines.clone().count() == self.core.secondary.len() + 1;
        let mut lines = lines;
        let value = self.core.normalized_input(value);
        self.edit_many(|buffer| {
            let text = if distribute {
                lines.next().unwrap().trim_end_matches('\r')
            } else {
                value.as_ref()
            };
            Edit::insert(buffer.core.selection(), text)
        });
    }
}
