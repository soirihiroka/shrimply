//! The expression editor’s buffer, history, and completion state shared by native and web hosts.
use std::{collections::HashMap, ops::Range, time::Duration};

pub use ebi_lang::LintSeverity;
use ebi_lang::{
    core::code::{Highlight, normalize_highlights},
    editing::{
        Completion, CompletionCandidate, CompletionScope, expression_completion, function_hover,
        markup_opening_at, non_code, parse_source, source_diagnostics,
    },
    parser::Recovery,
};
use unicode_segmentation::UnicodeSegmentation;

mod pointer;
pub use pointer::{Pointer, PointerMove};

const INDENT: &str = "  ";
const MAX_UNDO: usize = 64;
const MULTI_CLICK_INTERVAL: Duration = Duration::from_millis(500);
const POINTER_SLOP: f32 = 5.0;

#[derive(Clone, Copy, Debug)]
pub enum Command {
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    Backspace,
    Delete,
    Newline,
    Tab,
    SelectAll,
    Undo,
    Redo,
    Complete,
    Dismiss,
    ToggleComment,
    ToggleWordWrap,
}

impl Command {
    pub fn from_action(action: &str) -> Option<Self> {
        Some(match action {
            "left" => Self::Left,
            "right" => Self::Right,
            "up" => Self::Up,
            "down" => Self::Down,
            "home" => Self::Home,
            "end" => Self::End,
            "backspace" => Self::Backspace,
            "delete" => Self::Delete,
            "newline" => Self::Newline,
            "tab" => Self::Tab,
            "all" => Self::SelectAll,
            "undo" => Self::Undo,
            "redo" => Self::Redo,
            "complete" => Self::Complete,
            "dismiss" => Self::Dismiss,
            "comment" => Self::ToggleComment,
            "toggle-wrap" => Self::ToggleWordWrap,
            _ => return None,
        })
    }
}

#[derive(Clone)]
struct Text {
    source: String,
    anchor: usize,
    caret: usize,
}

impl Text {
    fn selection(&self) -> Range<usize> {
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }
}

struct Composition {
    before: Text,
    range: Range<usize>,
}

#[derive(Clone, Copy)]
struct Press {
    position: [f32; 2],
    time: Duration,
    count: u8,
    initial: [usize; 2],
    dragged: bool,
    extend: bool,
}

#[derive(Clone)]
pub struct DiagnosticMark {
    pub range: Range<usize>,
    pub severity: LintSeverity,
    pub message: String,
}

struct Presentation {
    highlights: Vec<Highlight>,
    diagnostics: Vec<DiagnosticMark>,
}

impl Press {
    fn is_near(self, [x, y]: [f32; 2]) -> bool {
        (x - self.position[0]).abs() <= POINTER_SLOP && (y - self.position[1]).abs() <= POINTER_SLOP
    }
}

pub struct EditorBuffer {
    word_wrap: bool,
    text: Text,
    names: Vec<String>,
    completion: Option<Completion>,
    completion_scope: CompletionScope,
    selected: usize,
    undo: Vec<Text>,
    redo: Vec<Text>,
    composition: Option<Composition>,
    focused: bool,
    revision: u64,
    parsed: Option<(Recovery, Vec<Highlight>)>,
    presentation: Option<Presentation>,
    dirty: bool,
    pending_source: Option<String>,
    press: Option<Press>,
    mouse: Option<i32>,
    touch: Option<pointer::Touch>,
}

impl EditorBuffer {
    pub fn new(source: String, names: Vec<String>) -> Self {
        Self {
            word_wrap: true,
            text: Text {
                source,
                anchor: 0,
                caret: 0,
            },
            names,
            completion: None,
            completion_scope: CompletionScope::Expression,
            selected: 0,
            undo: Vec::new(),
            redo: Vec::new(),
            composition: None,
            focused: false,
            revision: 0,
            parsed: None,
            presentation: None,
            dirty: false,
            pending_source: None,
            press: None,
            mouse: None,
            touch: None,
        }
    }

    pub fn script(source: String) -> Self {
        Self {
            completion_scope: CompletionScope::Script,
            ..Self::new(source, Vec::new())
        }
    }

    pub fn set_names(&mut self, names: Vec<String>) {
        if self.names != names {
            self.names = names;
            self.completion = None;
        }
    }

    pub fn source(&self) -> &str {
        &self.text.source
    }
    pub fn focused(&self) -> bool {
        self.focused
    }

    pub fn synchronize(&mut self, source: String) {
        if self.focused {
            self.pending_source = (source != self.text.source).then_some(source);
        } else if source != self.text.source {
            self.text = Text {
                source,
                anchor: 0,
                caret: 0,
            };
            self.undo.clear();
            self.redo.clear();
            self.invalidate_syntax();
        }
    }

    pub fn changed(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }

    pub fn focus(&mut self, focused: bool) {
        if !focused {
            self.commit_composition();
            self.completion = None;
            self.press = None;
            self.mouse = None;
            self.touch = None;
        }
        self.focused = focused;
        if !focused && let Some(source) = self.pending_source.take() {
            self.synchronize(source);
        }
    }

    pub fn word_wrap(&self) -> bool {
        self.word_wrap
    }

    pub fn anchor_utf16(&self) -> usize {
        utf16_at_byte(self.source(), self.text.anchor)
    }
    pub fn caret_utf16(&self) -> usize {
        utf16_at_byte(self.source(), self.text.caret)
    }

    pub fn clamp_utf16(&self, offset: usize) -> usize {
        utf16_at_byte(self.source(), byte_at_utf16(self.source(), offset))
    }

    /// Find soft-wrapped row ends using the host's glyph advances. Offsets are UTF-16.
    pub fn visual_line_ends<E>(
        &self,
        width: f64,
        mut measure: impl FnMut(&str) -> Result<f64, E>,
    ) -> Result<Vec<usize>, E> {
        let width = if self.word_wrap { width } else { f64::INFINITY };
        let mut ends = Vec::new();
        let mut widths = HashMap::new();
        let mut offset = 0;
        for line in self.source().split('\n') {
            let mut edges = vec![(offset, 0.0, false)];
            let mut x = 0.0;
            for grapheme in line.graphemes(true) {
                let advance = match widths.entry(grapheme) {
                    std::collections::hash_map::Entry::Occupied(entry) => *entry.get(),
                    std::collections::hash_map::Entry::Vacant(entry) => {
                        *entry.insert(measure(grapheme)?)
                    }
                };
                x += advance;
                offset += grapheme.encode_utf16().count();
                edges.push((offset, x, grapheme.chars().all(char::is_whitespace)));
            }
            let last = edges.len() - 1;
            let mut first = 0;
            loop {
                let mut next = first;
                let mut word_end = first;
                while next < last && (next == first || edges[next + 1].1 - edges[first].1 <= width)
                {
                    next += 1;
                    if edges[next].2 {
                        word_end = next;
                    }
                }
                if next < last && word_end > first {
                    next = word_end;
                }
                ends.push(edges[next].0);
                if next == last {
                    break;
                }
                first = next;
            }
            offset += 1;
        }
        Ok(ends)
    }

    pub fn caret_grapheme_utf16_len(&self) -> usize {
        self.source()[self.text.caret..]
            .graphemes(true)
            .next()
            .map_or(1, |value| value.encode_utf16().count())
    }

    pub fn selection_utf16(&self) -> Range<usize> {
        let source = self.source();
        let range = self.text.selection();
        utf16_at_byte(source, range.start)..utf16_at_byte(source, range.end)
    }

    pub fn composition_utf16(&self) -> Option<Range<usize>> {
        self.composition.as_ref().map(|composition| {
            utf16_at_byte(self.source(), composition.range.start)
                ..utf16_at_byte(self.source(), composition.range.end)
        })
    }

    pub fn select_utf16(&mut self, anchor: usize, caret: usize) {
        self.set_caret(byte_at_utf16(self.source(), anchor), false);
        self.set_caret(byte_at_utf16(self.source(), caret), true);
    }

    pub fn selected_text(&self) -> &str {
        &self.source()[self.text.selection()]
    }

    pub fn write_clipboard<E>(
        &mut self,
        cut: bool,
        write: impl FnOnce(&str) -> Result<(), E>,
    ) -> Result<bool, E> {
        self.press = None;
        let text = self.selected_text();
        if text.is_empty() {
            return Ok(false);
        }
        write(text)?;
        if cut {
            self.replace_utf16(Some(self.selection_utf16()), "");
        }
        Ok(true)
    }

    pub fn paste_clipboard(&mut self, text: &str) {
        if self.focused && !text.is_empty() {
            self.insert(text);
        }
    }

    pub fn insert(&mut self, value: &str) {
        self.replace_utf16(None, value);
    }

    pub fn type_text(&mut self, value: &str) {
        let Some(character) = value
            .chars()
            .next()
            .filter(|character| character.len_utf8() == value.len())
        else {
            self.insert(value);
            return;
        };
        if self.composition.is_some() {
            self.insert(value);
            return;
        }
        let selection = self.text.selection();
        let after = self.source()[selection.end..].chars().next();
        if character == '>' && selection.is_empty() {
            let before = self.text.clone();
            self.replace(selection, value);
            let cursor = self.text.caret;
            self.parse_if_needed();
            let openings = &self.parsed.as_ref().expect("parsed editor source").0.markup;
            let closing = openings
                .iter()
                .rev()
                .find(|opening| opening.opening_end == Some(cursor) && !opening.self_closing)
                .and_then(|opening| {
                    let mut parent = opening.parent;
                    let mut needs_close = !opening
                        .closing
                        .is_some_and(|span| self.source()[span.start..span.end] == opening.name);
                    while let Some(index) = parent {
                        let ancestor = &openings[index];
                        needs_close |= ancestor.name == opening.name && ancestor.closing.is_none();
                        parent = ancestor.parent;
                    }
                    needs_close.then(|| format!("</{}>", opening.name))
                });
            if let Some(closing) = closing {
                self.replace(cursor..cursor, &closing);
                self.text.anchor = cursor;
                self.text.caret = cursor;
            }
            self.record(before);
            self.completion = None;
            return;
        }
        if selection.is_empty()
            && matches!(character, ')' | ']' | '}' | '\'' | '"')
            && after == Some(character)
        {
            self.set_caret(self.text.caret + character.len_utf8(), false);
            return;
        }
        let Some(close) = closing_delimiter(character).filter(|_| {
            !selection.is_empty()
                || after.is_none_or(|after| after.is_whitespace() || ")]}".contains(after))
        }) else {
            self.insert(value);
            return;
        };
        let before = self.text.clone();
        let replacement = format!("{character}{}{close}", &self.source()[selection.clone()]);
        let start = selection.start + character.len_utf8();
        let end = start + selection.len();
        self.replace(selection, &replacement);
        self.text.anchor = start;
        self.text.caret = end;
        self.record(before);
        self.request_completion(true);
    }

    pub fn replace_utf16(&mut self, range: Option<Range<usize>>, value: &str) {
        let range = range
            .map(|range| self.byte_range(range))
            .unwrap_or_else(|| {
                self.composition
                    .as_ref()
                    .map(|state| state.range.clone())
                    .unwrap_or_else(|| self.text.selection())
            });
        let before = self
            .composition
            .take()
            .map_or_else(|| self.text.clone(), |state| state.before);
        self.replace(range, value);
        self.record(before);
        self.request_completion(true);
    }

    pub fn delete_around_utf16(&mut self, first: usize, last: usize) {
        let selected = self.selection_utf16();
        let first = first.min(selected.start);
        let last = last.max(selected.end);
        if first == selected.start && last == selected.end {
            return;
        }
        let preserved = self.selected_text().to_owned();
        self.replace_utf16(Some(first..last), &preserved);
        self.select_utf16(first, first + preserved.encode_utf16().count());
    }

    pub fn compose_utf16(
        &mut self,
        range: Option<Range<usize>>,
        value: &str,
        selection: Range<usize>,
    ) {
        let range = range
            .map(|range| self.byte_range(range))
            .unwrap_or_else(|| {
                self.composition
                    .as_ref()
                    .map(|state| state.range.clone())
                    .unwrap_or_else(|| self.text.selection())
            });
        let before = self
            .composition
            .take()
            .map_or_else(|| self.text.clone(), |state| state.before);
        let start = range.start;
        self.replace(range, value);
        self.composition = Some(Composition {
            before,
            range: start..start + value.len(),
        });
        self.text.anchor = start + byte_at_utf16(value, selection.start);
        self.text.caret = start + byte_at_utf16(value, selection.end);
        self.completion = None;
    }

    pub fn begin_composition(&mut self, range: Range<usize>) {
        self.commit_composition();
        self.composition = Some(Composition {
            before: self.text.clone(),
            range: self.byte_range(range),
        });
        self.completion = None;
    }

    pub fn commit_composition(&mut self) {
        if let Some(state) = self.composition.take() {
            self.record(state.before);
        }
    }

    pub fn cancel_composition(&mut self) {
        if let Some(state) = self.composition.take() {
            self.text = state.before;
            self.invalidate_syntax();
        }
    }

    pub fn command(
        &mut self,
        command: Command,
        extend: bool,
        by_word: bool,
        vertical: Option<usize>,
    ) -> bool {
        self.press = None;
        use Command::*;
        if self.completion.is_some() {
            match command {
                Up | Down if !extend => {
                    let count = self
                        .completion
                        .as_ref()
                        .map_or(1, |choice| choice.candidates.len());
                    self.selected = if matches!(command, Up) {
                        (self.selected + count - 1) % count
                    } else {
                        (self.selected + 1) % count
                    };
                    return true;
                }
                Newline | Tab if !extend => {
                    self.accept_completion(self.selected);
                    return true;
                }
                Dismiss => {
                    self.completion = None;
                    return true;
                }
                _ => {}
            }
        }
        if matches!(command, Dismiss) && self.composition.is_some() {
            self.cancel_composition();
            return true;
        }
        self.commit_composition();
        match command {
            Complete => self.request_completion(false),
            ToggleWordWrap => self.word_wrap = !self.word_wrap,
            Dismiss => return false,
            SelectAll => {
                self.text.anchor = 0;
                self.set_caret(self.source().len(), true);
            }
            Undo | Redo => {
                let (from, to) = if matches!(command, Undo) {
                    (&mut self.undo, &mut self.redo)
                } else {
                    (&mut self.redo, &mut self.undo)
                };
                if let Some(text) = from.pop() {
                    to.push(std::mem::replace(&mut self.text, text));
                    self.dirty = true;
                    self.pending_source = None;
                    self.invalidate_syntax();
                }
                self.completion = None;
            }
            Left | Right => {
                let forward = matches!(command, Right);
                let selection = self.text.selection();
                let caret = if !extend && !selection.is_empty() {
                    if forward {
                        selection.end
                    } else {
                        selection.start
                    }
                } else {
                    self.neighbor(forward, by_word)
                };
                self.set_caret(caret, extend);
            }
            Up | Down => {
                if let Some(offset) = vertical {
                    self.move_utf16(offset, extend);
                }
            }
            Home | End => {
                let line = self.line();
                let caret = if matches!(command, Home) {
                    line.start
                } else {
                    line.end
                };
                self.set_caret(caret, extend);
            }
            Backspace | Delete => {
                let mut range = self.text.selection();
                if range.is_empty() {
                    let neighbor = self.neighbor(matches!(command, Delete), by_word);
                    let caret = range.start;
                    range = caret.min(neighbor)..caret.max(neighbor);
                    if matches!(command, Backspace)
                        && !by_word
                        && let (Some(open), Some(close)) = (
                            self.source()[..caret].chars().next_back(),
                            self.source()[caret..].chars().next(),
                        )
                        && closing_delimiter(open) == Some(close)
                    {
                        range.end += close.len_utf8();
                    }
                }
                let before = self.text.clone();
                self.replace(range, "");
                self.record(before);
                self.request_completion(true);
            }
            Newline => self.newline(),
            Tab => self.insert(INDENT),
            ToggleComment => self.toggle_comment(),
        }
        true
    }

    fn newline(&mut self) {
        self.parse_if_needed();
        let (recovery, highlights) = self.parsed.as_ref().expect("parsed editor source");
        let selection = self.text.selection();
        let source = self.source();
        let head = &source[line_at(source, selection.start).start..selection.start];
        let tail = source[selection.end..].trim_start_matches([' ', '\t']);
        let indent = &head[..head.len() - head.trim_start_matches([' ', '\t']).len()];
        let end = selection.start - (head.len() - head.trim_end_matches([' ', '\t']).len());
        let opening = end
            .checked_sub(1)
            .and_then(|offset| markup_opening_at(&recovery.markup, offset));
        let after_tag = opening.filter(|tag| !tag.self_closing && tag.opening_end == Some(end));
        let in_first_tag_line = opening.is_some_and(|tag| {
            tag.span.end >= end && !source[tag.element_span.start..end].contains('\n')
        });
        let delimiter = head.trim_end().chars().next_back().filter(|character| {
            "([{".contains(*character)
                && end
                    .checked_sub(1)
                    .is_some_and(|offset| !non_code(highlights, offset))
        });
        let base_indent = after_tag.map_or(indent, |tag| {
            let line = line_at(source, tag.element_span.start);
            let line = &source[line.start..tag.element_span.start];
            &line[..line.len() - line.trim_start_matches([' ', '\t']).len()]
        });
        let extra = if after_tag.is_some() || in_first_tag_line || delimiter.is_some() {
            INDENT
        } else {
            ""
        };
        let mut value = format!("\n{base_indent}{extra}");
        let caret = selection.start + value.len();
        let split_pair = selection.is_empty()
            && (delimiter
                .and_then(closing_delimiter)
                .is_some_and(|close| tail.starts_with(close))
                || after_tag.is_some_and(|tag| {
                    tail.strip_prefix("</")
                        .and_then(|tail| tail.strip_prefix(&tag.name))
                        .is_some_and(|tail| tail.starts_with('>'))
                }));
        let mut range = selection;
        if split_pair {
            value.push('\n');
            value.push_str(base_indent);
            range.end = source.len() - tail.len();
        }
        let before = self.text.clone();
        self.replace(range, &value);
        self.set_caret(caret, false);
        self.record(before);
    }

    pub fn move_utf16(&mut self, offset: usize, extend: bool) {
        self.set_caret(byte_at_utf16(self.source(), offset), extend);
    }

    pub fn pointer_press(
        &mut self,
        offset: usize,
        position: [f32; 2],
        time: Duration,
        extend: bool,
    ) {
        let count = self
            .press
            .filter(|previous| {
                !extend
                    && !previous.extend
                    && !previous.dragged
                    && previous.is_near(position)
                    && time
                        .checked_sub(previous.time)
                        .is_some_and(|elapsed| elapsed <= MULTI_CLICK_INTERVAL)
            })
            .map_or(1, |previous| previous.count % 3 + 1);
        let offset = byte_at_utf16(self.source(), offset);
        if count == 1 {
            self.set_caret(offset, extend);
        } else {
            let range = self.pointer_unit(offset, count);
            self.set_caret(range.start, false);
            self.set_caret(range.end, true);
        }
        self.press = Some(Press {
            position,
            time,
            count,
            initial: [self.text.anchor, self.text.caret],
            dragged: false,
            extend,
        });
    }

    pub fn pointer_drag(&mut self, offset: usize, position: [f32; 2]) {
        let Some(mut press) = self.press else {
            self.move_utf16(offset, true);
            return;
        };
        if !press.dragged && press.is_near(position) {
            return;
        }
        press.dragged = true;
        self.press = Some(press);
        let offset = byte_at_utf16(self.source(), offset);
        if press.count == 1 {
            self.set_caret(offset, true);
            return;
        }
        let range = self.pointer_unit(offset, press.count);
        let [start, end] = press.initial;
        let (anchor, caret) = if offset < start {
            (end, range.start)
        } else {
            (start, end.max(range.end))
        };
        self.set_caret(anchor, false);
        self.set_caret(caret, true);
    }

    pub fn pointer_hold(&mut self, offset: usize) {
        self.press = None;
        let offset = byte_at_utf16(self.source(), offset);
        let range = self.pointer_unit(offset, 2);
        self.set_caret(range.start, false);
        self.set_caret(range.end, true);
    }

    fn pointer_unit(&mut self, offset: usize, count: u8) -> Range<usize> {
        if count == 3 {
            let mut line = line_at(self.source(), offset);
            line.end += usize::from(line.end < self.source().len());
            line
        } else {
            let (source, highlights) = self.highlighted_source();
            delimiter_contents(source, highlights, offset)
                .unwrap_or_else(|| code_word(source, offset))
        }
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn highlighted_source(&mut self) -> (&str, &[Highlight]) {
        self.parse_if_needed();
        (
            &self.text.source,
            &self.parsed.as_ref().expect("editor syntax").1,
        )
    }

    pub fn presentation(&mut self) -> (&str, &[Highlight], &[DiagnosticMark]) {
        self.parse_if_needed();
        let source = &self.text.source;
        let (recovery, highlights) = self.parsed.as_ref().expect("editor syntax");
        let presentation = self.presentation.get_or_insert_with(|| {
            let mut decorated = highlights.clone();
            let mut markers = Vec::new();
            for issue in source_diagnostics(source, recovery) {
                let mut start = source.floor_char_boundary(issue.span.start);
                let mut end = source.floor_char_boundary(issue.span.end).max(start);
                if start == end {
                    if let Some(next) = source[start..].chars().next() {
                        end += next.len_utf8();
                    } else if let Some(previous) = source[..start].chars().next_back() {
                        start -= previous.len_utf8();
                    }
                }
                if issue.is_unnecessary() {
                    let dim = |start, end| Highlight {
                        start,
                        end,
                        kind: "unused".into(),
                    };
                    decorated.push(dim(start, end));
                    let first = highlights.partition_point(|span| span.end <= start);
                    decorated.extend(
                        highlights[first..]
                            .iter()
                            .take_while(|span| span.start < end)
                            .map(|span| dim(span.start.max(start), span.end.min(end))),
                    );
                }
                markers.push(DiagnosticMark {
                    range: utf16_at_byte(source, start)..utf16_at_byte(source, end),
                    severity: issue.severity,
                    message: issue.message,
                });
            }
            Presentation {
                highlights: normalize_highlights(&decorated, source),
                diagnostics: markers,
            }
        });
        (source, &presentation.highlights, &presentation.diagnostics)
    }

    pub fn hover_utf16(&mut self, offset: usize) -> Option<(String, &'static str)> {
        self.parse_if_needed();
        let (recovery, highlights) = self.parsed.as_ref()?;
        function_hover(
            self.source(),
            &recovery.module,
            highlights,
            byte_at_utf16(self.source(), offset),
        )
    }

    pub fn completion(&self) -> Option<(&[CompletionCandidate], usize)> {
        self.completion
            .as_ref()
            .map(|choice| (choice.candidates.as_slice(), self.selected))
    }

    fn byte_range(&self, range: Range<usize>) -> Range<usize> {
        let a = byte_at_utf16(self.source(), range.start);
        let b = byte_at_utf16(self.source(), range.end);
        a.min(b)..a.max(b)
    }

    fn record(&mut self, previous: Text) {
        if self.source() == previous.source {
            return;
        }
        if self.undo.len() >= MAX_UNDO {
            self.undo.remove(0);
        }
        self.undo.push(previous);
        self.redo.clear();
        self.pending_source = None;
        self.dirty = true;
    }

    fn replace(&mut self, range: Range<usize>, value: &str) {
        self.text.caret = range.start + value.len();
        self.text.anchor = self.text.caret;
        self.text.source.replace_range(range, value);
        self.invalidate_syntax();
    }

    fn invalidate_syntax(&mut self) {
        self.revision += 1;
        self.parsed = None;
        self.presentation = None;
        self.press = None;
    }

    fn parse_if_needed(&mut self) {
        if self.parsed.is_none() {
            self.parsed = Some(parse_source(self.source()));
        }
    }

    fn set_caret(&mut self, caret: usize, extend: bool) {
        self.text.caret = caret;
        if !extend {
            self.text.anchor = caret;
        }
        self.completion = None;
    }

    fn line(&self) -> Range<usize> {
        line_at(self.source(), self.text.caret)
    }

    fn neighbor(&self, forward: bool, by_word: bool) -> usize {
        let cursor = self.text.caret;
        let source = self.source();
        if by_word {
            if forward {
                source[cursor..]
                    .grapheme_indices(true)
                    .skip_while(|(_, part)| !identifier(part))
                    .take_while(|(_, part)| identifier(part))
                    .last()
                    .map_or(source.len(), |(start, part)| cursor + start + part.len())
            } else {
                source[..cursor]
                    .grapheme_indices(true)
                    .rev()
                    .skip_while(|(_, part)| !identifier(part))
                    .take_while(|(_, part)| identifier(part))
                    .last()
                    .map_or(0, |(start, _)| start)
            }
        } else if forward {
            source[cursor..]
                .graphemes(true)
                .next()
                .map_or(cursor, |grapheme| cursor + grapheme.len())
        } else {
            source[..cursor]
                .grapheme_indices(true)
                .next_back()
                .map_or(0, |(start, _)| start)
        }
    }

    fn request_completion(&mut self, automatic: bool) {
        self.selected = 0;
        self.parse_if_needed();
        self.completion = if self.composition.is_none() && self.text.selection().is_empty() {
            expression_completion(
                self.source(),
                self.text.caret,
                self.names.iter().map(String::as_str),
                automatic,
                self.completion_scope,
                self.parsed
                    .as_ref()
                    .map(|(recovery, highlights)| (recovery, highlights.as_slice())),
            )
        } else {
            None
        };
    }

    pub fn accept_completion(&mut self, index: usize) {
        let Some(completion) = self.completion.take() else {
            return;
        };
        let Some(candidate) = completion.candidates.get(index) else {
            return;
        };
        let before = self.text.clone();
        self.replace(completion.replacement, &candidate.name);
        self.record(before);
    }

    fn toggle_comment(&mut self) {
        let selection = self.text.selection();
        let start = self.source()[..selection.start]
            .rfind('\n')
            .map_or(0, |start| start + 1);
        let end = if !selection.is_empty() && self.source()[..selection.end].ends_with('\n') {
            selection.end - 1
        } else {
            self.source()[selection.end..]
                .find('\n')
                .map_or(self.source().len(), |end| selection.end + end)
        };
        let lines = self.source()[start..end].split('\n');
        let uncomment = lines
            .clone()
            .filter(|line| !line.trim().is_empty())
            .all(|line| line.trim_start().starts_with('#'));
        let code = lines
            .map(|line| {
                let body = line.trim_start();
                let indent = &line[..line.len() - body.len()];
                if body.is_empty() {
                    line.to_owned()
                } else if uncomment {
                    format!(
                        "{indent}{}",
                        body.strip_prefix("# ")
                            .or_else(|| body.strip_prefix('#'))
                            .unwrap_or(body)
                    )
                } else {
                    format!("{indent}# {body}")
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        let before = self.text.clone();
        self.replace(start..end, &code);
        if !selection.is_empty() {
            self.text.anchor = start;
        }
        self.record(before);
        self.completion = None;
    }
}

fn line_at(source: &str, offset: usize) -> Range<usize> {
    let start = source[..offset].rfind('\n').map_or(0, |index| index + 1);
    let end = source[offset..]
        .find('\n')
        .map_or(source.len(), |index| offset + index);
    start..end
}

fn identifier(grapheme: &str) -> bool {
    grapheme
        .chars()
        .next()
        .is_some_and(|ch| ch == '_' || ch.is_alphanumeric())
}

fn code_word(source: &str, offset: usize) -> Range<usize> {
    let before = source[..offset].grapheme_indices(true).rev();
    let after = source[offset..].graphemes(true);
    if let Some(next) = after.clone().next()
        && !identifier(next)
        && !next.chars().all(char::is_whitespace)
    {
        return offset..offset + next.len();
    }
    let start = before
        .take_while(|(_, part)| identifier(part))
        .last()
        .map_or(offset, |(start, _)| start);
    let end = offset
        + after
            .take_while(|part| identifier(part))
            .map(str::len)
            .sum::<usize>();
    start..end
}

fn delimiter_contents(
    source: &str,
    highlights: &[Highlight],
    offset: usize,
) -> Option<Range<usize>> {
    let bytes = source.as_bytes();
    let before = offset.checked_sub(1).and_then(|at| bytes.get(at)).copied();
    let after = bytes.get(offset).copied();
    if matches!(before, Some(b'\'' | b'"')) || matches!(after, Some(b'\'' | b'"')) {
        for span in highlights.iter().filter(|span| {
            span.kind.as_ref() == "string" && span.start <= offset && offset <= span.end
        }) {
            let value = &source[span.start..span.end];
            let Some(quote) = value.find(['\'', '"']) else {
                continue;
            };
            let rest = &value[quote..];
            let length = if rest.starts_with("\"\"\"") || rest.starts_with("'''") {
                3
            } else {
                1
            };
            if rest.len() < length * 2 || !rest.ends_with(&rest[..length]) {
                continue;
            }
            let range = span.start + quote + length..span.end - length;
            if offset == range.start || offset == range.end {
                return Some(range);
            }
        }
    }
    if !matches!(before, Some(b'(' | b'[' | b'{')) && !matches!(after, Some(b')' | b']' | b'}')) {
        return None;
    }
    let mut openings = Vec::new();
    let mut spans = highlights.iter().peekable();
    for (index, ch) in source.char_indices() {
        if !matches!(ch, '(' | '[' | '{' | ')' | ']' | '}') {
            continue;
        }
        while spans.peek().is_some_and(|span| span.end <= index) {
            spans.next();
        }
        if spans.peek().is_some_and(|span| {
            span.start <= index && matches!(span.kind.as_ref(), "string" | "comment")
        }) {
            continue;
        }
        if let Some(close) = closing_delimiter(ch) {
            openings.push((index, close));
        } else if let Some((start, expected)) = openings.pop() {
            if ch != expected {
                openings.clear();
            } else if start + 1 == offset || index == offset {
                return Some(start + 1..index);
            }
        }
    }
    None
}

fn closing_delimiter(open: char) -> Option<char> {
    match open {
        '(' => Some(')'),
        '[' => Some(']'),
        '{' => Some('}'),
        '\'' | '"' => Some(open),
        _ => None,
    }
}

fn byte_at_utf16(text: &str, offset: usize) -> usize {
    let mut utf16 = 0;
    for (byte, character) in text.char_indices() {
        utf16 += character.len_utf16();
        if utf16 > offset {
            return byte;
        }
    }
    text.len()
}

fn utf16_at_byte(text: &str, offset: usize) -> usize {
    text[..offset].encode_utf16().count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn press_sequence_selects_code_words_then_the_line() {
        let mut editor = EditorBuffer::new("obj.member_name(1, 2)\nnext".into(), Vec::new());
        editor.pointer_press(8, [10., 10.], Duration::ZERO, false);
        editor.pointer_press(8, [11., 10.], Duration::from_millis(60), false);
        assert_eq!(editor.selected_text(), "member_name");
        editor.pointer_press(8, [10., 11.], Duration::from_millis(130), false);
        assert_eq!(editor.selected_text(), "obj.member_name(1, 2)\n");
        editor.pointer_press(8, [10., 11.], Duration::from_millis(800), false);
        assert_eq!(editor.selected_text(), "");
        editor.pointer_hold(3);
        assert_eq!(editor.selected_text(), ".");
    }

    #[test]
    fn double_click_near_a_delimiter_selects_its_contents() {
        let source = "paint([1, 2], \"a)b\")";
        let mut editor = EditorBuffer::new(source.into(), Vec::new());
        editor.pointer_hold(6);
        assert_eq!(editor.selected_text(), "[1, 2], \"a)b\"");
        editor.pointer_hold(7);
        assert_eq!(editor.selected_text(), "1, 2");
        editor.pointer_hold(source.find('"').unwrap() + 1);
        assert_eq!(editor.selected_text(), "a)b");
    }

    #[test]
    fn dragging_a_code_word_extends_by_whole_words() {
        let mut editor = EditorBuffer::new("first.middle_word.last".into(), Vec::new());
        editor.pointer_press(8, [50., 0.], Duration::ZERO, false);
        editor.pointer_press(8, [50., 0.], Duration::from_millis(50), false);
        editor.pointer_drag(1, [10., 0.]);
        assert_eq!(editor.selected_text(), "first.middle_word");
        editor.pointer_drag(20, [110., 0.]);
        assert_eq!(editor.selected_text(), "middle_word.last");
    }

    #[test]
    fn failed_clipboard_write_preserves_selection_and_source() {
        let mut editor = EditorBuffer::new("let label = 1".into(), Vec::new());
        editor.focus(true);
        editor.select_utf16(4, 9);
        assert_eq!(
            editor.write_clipboard(true, |_| Err("unavailable")),
            Err("unavailable")
        );
        assert_eq!(editor.selected_text(), "label");
        assert_eq!(
            editor.write_clipboard(true, |text| {
                assert_eq!(text, "label");
                Ok::<_, ()>(())
            }),
            Ok(true)
        );
        assert_eq!(editor.source(), "let  = 1");
        editor.paste_clipboard("result");
        assert_eq!(editor.source(), "let result = 1");
    }

    #[test]
    fn hover_uses_the_builtin_and_local_declaration_signatures() {
        let source =
            "fn score(amount: Number): Number { return amount * 2 }\nlet x = score(5)\nwait(1s)";
        let mut editor = EditorBuffer::new(source.into(), Vec::new());
        assert_eq!(
            editor
                .hover_utf16(source.rfind("score").unwrap() + 2)
                .unwrap()
                .0,
            "fn score(amount: Number): Number"
        );
        assert!(
            editor
                .hover_utf16(source.find("wait").unwrap() + 1)
                .unwrap()
                .0
                .contains("wait(duration")
        );
    }

    #[test]
    fn completion_and_ime_edits_share_the_buffer_and_undo_history() {
        let mut editor = EditorBuffer::new("duratno".into(), vec!["duration".into()]);
        editor.select_utf16(5, 5);
        editor.command(Command::Complete, false, false, None);
        editor.command(Command::Tab, false, false, None);
        assert_eq!(editor.source(), "duration");
        assert!(editor.changed());
        editor.select_utf16(0, 8);
        editor.compose_utf16(None, "😀", 2..2);
        assert_eq!(editor.selection_utf16(), 2..2);
        assert!(!editor.changed());
        editor.replace_utf16(None, "猫");
        assert!(editor.changed());
        assert_eq!(editor.source(), "猫");
        editor.command(Command::Undo, false, false, None);
        assert_eq!(editor.source(), "duration");
    }

    #[test]
    fn typing_pairs_and_indents_a_ebi_block() {
        let mut editor = EditorBuffer::new("if true ".into(), Vec::new());
        editor.select_utf16(8, 8);
        editor.type_text("{");
        assert_eq!(editor.source(), "if true {}");
        editor.command(Command::Newline, false, false, None);
        assert_eq!(editor.source(), "if true {\n  \n}");
        assert_eq!(editor.selection_utf16(), 12..12);
    }

    #[test]
    fn remote_source_waits_until_focus_leaves_unless_local_typing_wins() {
        let mut editor = EditorBuffer::new("time".into(), Vec::new());
        editor.focus(true);
        editor.synchronize("duration".into());
        assert_eq!(editor.source(), "time");
        editor.focus(false);
        assert_eq!(editor.source(), "duration");
        assert!(!editor.changed());
        editor.focus(true);
        editor.synchronize("fps".into());
        editor.insert("local_");
        editor.focus(false);
        assert_eq!(editor.source(), "local_duration");
    }

    #[test]
    fn cancelling_composition_preserves_selected_text() {
        let mut editor = EditorBuffer::new("offset".into(), Vec::new());
        editor.select_utf16(1, 5);
        editor.compose_utf16(None, "x", 1..1);
        editor.cancel_composition();
        assert_eq!(editor.source(), "offset");
        assert_eq!(editor.selection_utf16(), 1..5);
        assert!(!editor.changed());
    }

    #[test]
    fn markup_typing_completes_tags_and_indents_children() {
        let mut editor = EditorBuffer::script("let title = <Text font_size={24pt}".into());
        let end = editor.source().encode_utf16().count();
        editor.select_utf16(end, end);
        editor.type_text(">");
        assert_eq!(
            editor.source(),
            "let title = <Text font_size={24pt}></Text>"
        );
        editor.command(Command::Newline, false, false, None);
        assert_eq!(
            editor.source(),
            "let title = <Text font_size={24pt}>\n  \n</Text>"
        );
        assert_eq!(editor.caret_utf16(), end + 4);
        editor.command(Command::Undo, false, false, None);
        editor.command(Command::Undo, false, false, None);
        assert_eq!(editor.source(), "let title = <Text font_size={24pt}");
        let mut editor = EditorBuffer::script("<Box><Box</Box>".into());
        editor.select_utf16(9, 9);
        editor.type_text(">");
        assert_eq!(editor.source(), "<Box><Box></Box></Box>");
    }

    #[test]
    fn completion_uses_markup_utilities_and_registered_animation_choices() {
        for (source, expected) in [
            ("<Box bg-bl", "bg-blue3"),
            ("<Text fill=\"bl", "\"blue3\""),
            ("Color(\"bl", "\"blue3\""),
            (
                "mut level = 0\nanimate(level, to=1, duration=1s, ease=\"sm",
                "\"smooth\"",
            ),
            ("let title = <Text>Hello</Text>\ntitle.scale_", "scale_to"),
        ] {
            let mut editor = EditorBuffer::script(source.into());
            let end = source.encode_utf16().count();
            editor.move_utf16(end, false);
            editor.command(Command::Complete, false, false, None);
            let (candidates, _) = editor
                .completion()
                .unwrap_or_else(|| panic!("no completions for {source}"));
            assert!(
                candidates
                    .iter()
                    .any(|candidate| candidate.name == expected),
                "{source}: missing {expected}"
            );
        }
    }
}
