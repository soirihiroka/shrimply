//! Code editing commands that need the surface layout or operate on whole lines.
use super::{Command, Editor, Key, KeyboardEvent, Language};
use crate::{
    FormatOptions,
    cursors::{Edit, Selection},
    line_at, selected_lines,
};
use nori_input::{KeyState, shortcut::ShortcutStyle};

#[derive(Clone, Copy)]
pub(super) enum Lines {
    Move(bool),
    Duplicate(bool),
    Insert(bool),
    Delete,
    Join,
    Indent(bool),
}

#[derive(Default)]
pub(super) struct CursorHistory {
    revision: u64,
    entries: std::collections::VecDeque<Box<[Selection]>>,
}

impl Editor {
    pub(super) fn remember_cursors(&mut self) {
        let revision = self.buffer.revision();
        let history = &mut self.cursor_history;
        if history.revision != revision {
            history.revision = revision;
            history.entries.clear();
        }
        if history
            .entries
            .back()
            .is_some_and(|last| self.buffer.core.selections().eq(last.iter().copied()))
        {
            return;
        }
        if history.entries.len() == crate::MAX_UNDO {
            history.entries.pop_front();
        }
        history
            .entries
            .push_back(self.buffer.core.selections().collect());
    }

    fn undo_cursor(&mut self, shrink: bool) {
        if self.cursor_history.revision != self.buffer.revision() {
            return;
        }
        let current = self.buffer.core.selection();
        while let Some(cursors) = self.cursor_history.entries.back() {
            let previous = cursors.last().unwrap().range();
            if shrink && (previous.start < current.start || previous.end > current.end) {
                return;
            }
            let cursors = self.cursor_history.entries.pop_back().unwrap().into_vec();
            if self.buffer.core.selections().eq(cursors.iter().copied()) {
                continue;
            }
            self.buffer.select_many(cursors);
            break;
        }
    }

    /// Second keystroke of a Primary+K sequence recognized by the host.
    pub fn chord(&mut self, input: KeyboardEvent) -> bool {
        if self.find_focus || input.state != KeyState::Pressed || self.composition_utf16().is_some()
        {
            return false;
        }
        let Key::Character(c) = input.key else {
            return false;
        };
        let c = c.to_ascii_lowercase();
        match c {
            '0' | 'j' | '[' | ']' => self
                .buffer
                .fold_all(matches!(c, '0' | '['), matches!(c, '[' | ']')),
            'd' => {
                let previous = self.buffer.core.primary();
                if self.select_next_occurrence() {
                    self.buffer.core.secondary.retain(|s| *s != previous);
                }
            }
            'c' | 'u' => {
                self.buffer.line_comment(Some(c.eq_ignore_ascii_case(&'u')));
            }
            'x' => {
                let mut start = 0;
                let mut edits = Vec::new();
                for row in self.source().split('\n') {
                    let line = row.strip_suffix('\r').unwrap_or(row);
                    let end = line.trim_end_matches([' ', '\t']).len();
                    if end < line.len() {
                        edits.push((start + end..start + line.len(), String::new()));
                    }
                    start += row.len() + 1;
                }
                self.buffer.apply_edits(edits).expect("trailing whitespace");
            }
            _ => return false,
        }
        self.reveal_caret();
        true
    }

    /// Handle editor-specific bindings before the host's normal text dispatch.
    pub fn editing_shortcut(&mut self, input: KeyboardEvent) -> bool {
        if input.state != KeyState::Pressed || self.composition_utf16().is_some() {
            return false;
        }
        use Key::*;
        let m = input.modifiers;
        if self.find_focus {
            if input.key == Enter && m.alt && !m.primary() {
                self.remember_cursors();
                self.buffer.select_find_matches();
                return self.find_action(crate::FindAction::Close);
            }
            return false;
        }
        if self.column_shortcut(input) {
            return true;
        }
        let primary = m.primary() && !m.alt;
        let apple = ShortcutStyle::CURRENT == ShortcutStyle::Apple;
        let key = input.key;
        let down = key == ArrowDown;
        if primary
            && (matches!(key, Character('l' | 'L')) && !m.shift
                || matches!(key, Character('\\' | '|')) && m.shift)
        {
            self.remember_cursors();
        }
        match key {
            Character('u' | 'U') if primary && !m.shift => self.undo_cursor(false),
            ArrowLeft | ArrowRight if m.shift && (apple && m.ctrl && m.meta || !apple && m.alt) => {
                if key == ArrowRight {
                    self.remember_cursors();
                    self.move_cursors(|editor| editor.expand_selection());
                } else {
                    self.undo_cursor(true);
                }
            }
            Character('i' | 'I') if m.shift && m.alt && !m.primary() => self.line_end_cursors(),
            Character('a' | 'A') if m.shift && m.alt && !m.primary() => self.block_comment(),
            Function(2) if primary => self.select_occurrences(),
            ArrowLeft | ArrowRight if apple && primary => {
                return self.command(
                    if key == ArrowLeft {
                        Command::Home
                    } else {
                        Command::End
                    },
                    m.shift,
                    false,
                );
            }
            ArrowLeft | ArrowRight | Backspace | Delete if apple && m.alt && !m.primary() => {
                let command = match key {
                    ArrowLeft => Command::Left,
                    ArrowRight => Command::Right,
                    Backspace => Command::Backspace,
                    _ => Command::Delete,
                };
                return self.command(command, m.shift, true);
            }
            ArrowUp | ArrowDown if apple && primary => self.document_edge(down, m.shift),
            Home | End if primary => self.document_edge(key == End, m.shift),
            PageUp | PageDown if apple && !m.alt && (m.primary() || m.ctrl) => {
                let step = if m.primary() {
                    self.height
                } else {
                    self.code_caret_rect().height()
                };
                self.scroll(0., if key == PageUp { -step } else { step });
                return true;
            }
            PageUp | PageDown if !m.primary() && !m.alt => {
                self.remember_cursors();
                self.move_cursors(|e| {
                    let rect = e.code_caret_rect();
                    let step = (e.height - rect.height()).max(rect.height());
                    let y = rect.center().y + if key == PageUp { -step } else { step };
                    let offset = e.code_offset_at_utf16(rect.left(), y);
                    e.buffer.move_utf16(offset, m.shift);
                });
            }
            ArrowUp | ArrowDown if m.alt && m.primary() => {
                self.remember_cursors();
                let rect = self.code_caret_rect();
                let y = rect.center().y + if down { rect.height() } else { -rect.height() };
                let offset = self.code_offset_at_utf16(rect.left(), y);
                let byte = crate::byte_at_utf16(self.source(), offset);
                if self
                    .buffer
                    .core
                    .selections()
                    .all(|s| !s.range().contains(&byte) && s.range().end != byte)
                {
                    self.buffer.add_caret_utf16(offset);
                }
            }
            ArrowUp | ArrowDown if m.alt => self.change_lines(if m.shift {
                Lines::Duplicate(down)
            } else {
                Lines::Move(down)
            }),
            Enter if primary => self.change_lines(Lines::Insert(!m.shift)),
            Character('k' | 'K') if primary && m.shift => self.change_lines(Lines::Delete),
            Character('j' | 'J') if m.ctrl && !m.alt && (apple || m.shift) => {
                self.change_lines(Lines::Join)
            }
            Character('[' | ']' | '{' | '}') if m.primary() => {
                let right = matches!(key, Character(']' | '}'));
                if m.alt || !apple && m.shift {
                    return self.command(
                        if right {
                            Command::Unfold
                        } else {
                            Command::Fold
                        },
                        false,
                        false,
                    );
                }
                self.change_lines(Lines::Indent(right));
            }
            Tab if !m.primary()
                && !m.alt
                && self.buffer.completion().is_none()
                && (m.shift
                    || self
                        .buffer
                        .core
                        .selections()
                        .any(|s| self.source()[s.range()].contains('\n'))) =>
            {
                if !self.buffer.snippet_command(Command::Tab, m.shift) {
                    self.change_lines(Lines::Indent(!m.shift));
                }
            }
            Character('l' | 'L') if primary && m.shift => self.select_occurrences(),
            Character('l' | 'L') if primary => self.move_cursors(|e| {
                let selection = e.buffer.core.selection();
                let source = e.source();
                let start = line_at(source, selection.start).start;
                let end = (line_at(source, selection.end).end + 1).min(source.len());
                e.buffer.select_bytes(start, end);
            }),
            Character('\\' | '|') if primary && m.shift => self.move_cursors(|e| {
                e.buffer.context();
                if let Some([open, close]) = e.buffer.resolve_highlights().brackets {
                    let target = if e.buffer.core.caret >= close.start {
                        open.start
                    } else {
                        close.start
                    };
                    e.buffer.set_caret(target, false);
                }
            }),
            _ => return false,
        }
        self.reveal_caret();
        true
    }

    fn expand_selection(&mut self) {
        let range = self.buffer.core.selection();
        let source = self.source();
        let candidates = [
            crate::pointer::code_word(source, range.start),
            selected_lines(source, range.clone()),
            0..source.len(),
        ];
        if let Some(next) = self
            .buffer
            .context()
            .code_brackets()
            .iter()
            .flat_map(|[open, close]| [open.end..close.start, open.start..close.end])
            .chain(candidates)
            .filter(|r| r.start <= range.start && r.end >= range.end && *r != range)
            .min_by_key(|r| r.len())
        {
            self.buffer.select_bytes(next.start, next.end);
        }
    }

    fn line_end_cursors(&mut self) {
        self.remember_cursors();
        let source = self.source();
        let mut cursors = Vec::new();
        for selection in self.buffer.core.selections() {
            let rows = selected_lines(source, selection.range());
            let mut start = rows.start;
            for line in source[rows].split('\n') {
                let caret = start + line.strip_suffix('\r').unwrap_or(line).len();
                cursors.push(Selection {
                    anchor: caret,
                    caret,
                });
                start += line.len() + 1;
            }
        }
        self.buffer.select_many(cursors);
    }

    fn block_comment(&mut self) {
        if !matches!(
            self.buffer.language,
            Language::TypeScript
                | Language::JavaScript
                | Language::Tsx
                | Language::Rust
                | Language::C
                | Language::Cpp
                | Language::Sql
        ) {
            self.buffer.line_comment(None);
            return;
        }
        self.buffer.edit_many(|b| {
            let range = b.core.selection();
            let value = &b.source()[range.clone()];
            let (text, selected) =
                if let Some(inner) = value.strip_prefix("/*").and_then(|v| v.strip_suffix("*/")) {
                    let inner = inner.strip_prefix(' ').unwrap_or(inner);
                    let inner = inner.strip_suffix(' ').unwrap_or(inner);
                    (inner.to_owned(), 0..inner.len())
                } else {
                    let text = format!("/* {value} */");
                    let selected = if range.is_empty() {
                        3..3
                    } else {
                        0..text.len()
                    };
                    (text, selected)
                };
            Edit {
                range,
                text: text.into(),
                selected,
            }
        });
    }

    fn document_edge(&mut self, end: bool, extend: bool) {
        self.remember_cursors();
        self.buffer
            .set_caret(if end { self.buffer.source().len() } else { 0 }, extend);
    }

    fn select_occurrences(&mut self) {
        self.remember_cursors();
        if self.buffer.core.selection().is_empty() && !self.buffer.select_next_occurrence() {
            return;
        }
        let selected = self.buffer.core.selection();
        let needle = &self.source()[selected.clone()];
        let matches = self
            .source()
            .match_indices(needle)
            .filter(|(o, _)| o + needle.len() <= selected.start || *o >= selected.end)
            .map(|(anchor, s)| Selection {
                anchor,
                caret: anchor + s.len(),
            })
            .chain([self.buffer.core.primary()])
            .collect();
        self.buffer.unfold_where(|_| false);
        self.buffer.select_many(matches);
    }

    /// Group touching lines before rotating them, so adjacent cursors cannot
    /// overwrite one another. Map every cursor through the same transaction.
    pub(super) fn change_lines(&mut self, operation: Lines) {
        if self.buffer.core.single_line {
            return;
        }
        let source = self.source();
        let mut selections: Vec<_> = self.buffer.core.selections().enumerate().collect();
        selections.sort_unstable_by_key(|(_, s)| s.range().start);
        let mut edits = Vec::new();
        let rows_for = |selection: Selection| {
            let mut rows = selected_lines(source, selection.range());
            if matches!(operation, Lines::Join)
                && !source[rows.clone()].contains('\n')
                && rows.end < source.len()
            {
                rows.end = line_at(source, rows.end + 1).end;
            }
            rows
        };
        let mut delta = 0isize;
        let mut remaining = selections.as_mut_slice();
        while let Some((_, s)) = remaining.first() {
            let mut rows = rows_for(*s);
            let mut n = 1;
            for (_, next) in &remaining[1..] {
                let next = rows_for(*next);
                let adjacent = matches!(
                    operation,
                    Lines::Move(_) | Lines::Duplicate(_) | Lines::Delete
                );
                if next.start > rows.end + usize::from(adjacent) {
                    break;
                }
                rows.end = rows.end.max(next.end);
                n += 1;
            }
            let (group, rest) = remaining.split_at_mut(n);
            remaining = rest;
            // Keep the CR paired with its LF when a block changes places with
            // the last line, which may not have any terminator.
            let cr = usize::from(rows.end < source.len() && source[..rows.end].ends_with('\r'));
            let separator =
                if cr != 0 || rows.end == source.len() && source[..rows.start].ends_with("\r\n") {
                    "\r\n"
                } else {
                    "\n"
                };
            rows.end -= cr;
            let block = &source[rows.clone()];
            let block_end = rows.end;
            let mut moved_ending = None;
            let mut shift = delta;
            let mut collapse = None;
            let text = match operation {
                Lines::Move(down) => {
                    if down && rows.end + cr < source.len() {
                        let next = line_at(source, rows.end + cr + 1);
                        let mut adjacent = &source[next.clone()];
                        let terminated = next.end < source.len();
                        if terminated {
                            adjacent = adjacent.strip_suffix('\r').unwrap_or(adjacent);
                        }
                        rows.end = next.start + adjacent.len();
                        moved_ending = Some(next.end - rows.end + usize::from(terminated));
                        shift += (adjacent.len() + separator.len()) as isize;
                        format!("{adjacent}{separator}{block}")
                    } else if !down && rows.start > 0 {
                        let prev = line_at(source, rows.start - 1);
                        rows.start = prev.start;
                        shift -= (prev.len() + 1) as isize;
                        let adjacent = &source[prev];
                        let separator = if adjacent.ends_with('\r') {
                            "\r\n"
                        } else {
                            "\n"
                        };
                        moved_ending = Some(separator.len());
                        format!(
                            "{block}{separator}{}",
                            adjacent.strip_suffix('\r').unwrap_or(adjacent)
                        )
                    } else {
                        block.to_owned()
                    }
                }
                Lines::Duplicate(down) => {
                    if down {
                        shift += (block.len() + separator.len()) as isize;
                    }
                    format!("{block}{separator}{block}")
                }
                Lines::Insert(below) => {
                    let prefix =
                        &block[..block.len() - block.trim_start_matches([' ', '\t']).len()];
                    let at = if below { rows.end } else { rows.start };
                    rows = at..at;
                    collapse = Some(at + prefix.len() + if below { separator.len() } else { 0 });
                    if below {
                        format!("{separator}{prefix}")
                    } else {
                        format!("{prefix}{separator}")
                    }
                }
                Lines::Delete => {
                    if rows.end + cr < source.len() {
                        rows.end += 1 + cr;
                    } else {
                        rows.end = source.len();
                        rows.start = rows.start.saturating_sub(separator.len());
                    }
                    collapse = Some(rows.start);
                    String::new()
                }
                Lines::Join => {
                    let mut lines = block.lines();
                    let mut text = lines.next().unwrap_or_default().trim_end().to_owned();
                    collapse = Some(rows.start + text.len());
                    for line in lines {
                        if !text.is_empty() && !line.trim_start().is_empty() {
                            text.push(' ');
                        }
                        text.push_str(line.trim_start());
                    }
                    text
                }
                Lines::Indent(indent) => {
                    let unit = FormatOptions::default().indentation(1);
                    let mut text = String::new();
                    for (i, line) in block.split('\n').enumerate() {
                        if i != 0 {
                            text.push('\n');
                        }
                        let at = rows.start + text.len();
                        let (removed, added) = if indent {
                            (0, unit.as_str())
                        } else if line.starts_with('\t') {
                            (1, "")
                        } else {
                            (
                                line.bytes()
                                    .take(unit.len())
                                    .take_while(|&c| c == b' ')
                                    .count(),
                                "",
                            )
                        };
                        for (_, s) in &mut *group {
                            for o in [&mut s.anchor, &mut s.caret] {
                                if *o >= at {
                                    *o = o.saturating_sub(removed).max(at) + added.len();
                                }
                            }
                        }
                        text.push_str(added);
                        text.push_str(&line[removed..]);
                    }
                    text
                }
            };
            let limit = (source.len().saturating_add_signed(delta) - rows.len()) + text.len();
            for (_, s) in group {
                for o in [&mut s.anchor, &mut s.caret] {
                    // A whole-line selection includes the following separator,
                    // which belongs to the destination row (LF, CRLF or EOF).
                    if let Some(len) = moved_ending
                        && *o > block_end
                    {
                        *o = if *o == block_end + cr + 1 {
                            block_end + len
                        } else {
                            block_end
                        };
                    }
                    *o = collapse
                        .unwrap_or(*o)
                        .saturating_add_signed(shift)
                        .min(limit);
                }
            }
            if text != source[rows.clone()] {
                delta += text.len() as isize - rows.len() as isize;
                edits.push((rows, text));
            }
        }
        self.buffer.apply_edits(edits).expect("disjoint line edits");
        selections.sort_unstable_by_key(|s| s.0);
        let source = self.source();
        let cursors = selections
            .into_iter()
            .map(|(_, s)| Selection {
                anchor: source.floor_char_boundary(s.anchor),
                caret: source.floor_char_boundary(s.caret),
            })
            .collect();
        self.buffer.select_many(cursors);
    }
}
