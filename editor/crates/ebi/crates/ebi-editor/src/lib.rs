//! The expression editor’s buffer, history, and completion state shared by native and web hosts.
use std::{borrow::Cow, collections::HashMap, ops::Range, time::Duration};

pub use ebi_lang::LintSeverity;
use ebi_lang::{
    core::code::{Highlight, normalize_highlights},
    editing::{
        Completion, CompletionCandidate, CompletionScope, closing_delimiter, expression_completion,
        function_hover, parse_source, source_diagnostics,
    },
    formatter::{FormatOptions, format_editor_source, newline_edit, tag_indent_edit},
    parser::Recovery,
};
use unicode_segmentation::UnicodeSegmentation;

mod context;
mod display;
pub use display::DisplayText;
mod find;
pub use find::{FindAction, FindControl, FindFocus, FindOption, FindState};
mod pointer;
#[cfg(feature = "surface")]
pub mod surface;
pub use context::{CaretHighlights, GutterLine, ScopeGuide};
pub use pointer::{Modifiers, Pointer, PointerMove};

#[derive(serde::Deserialize)]
pub struct KeyInput {
    pub key: String,
    #[serde(flatten)]
    pub modifiers: Modifiers,
}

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
    Format,
    Undo,
    Redo,
    Complete,
    Dismiss,
    ToggleComment,
    ToggleWordWrap,
    Fold,
    Unfold,
    Find,
    FindNext,
    FindPrevious,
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
            "format" => Self::Format,
            "undo" => Self::Undo,
            "redo" => Self::Redo,
            "complete" => Self::Complete,
            "dismiss" => Self::Dismiss,
            "comment" => Self::ToggleComment,
            "toggle-wrap" => Self::ToggleWordWrap,
            _ => return None,
        })
    }

    pub fn from_key(input: &KeyInput) -> Option<Self> {
        find::shortcut(input).or_else(|| {
            (input.modifiers.control && !input.modifiers.alt).then(|| match input.key.as_str() {
                "[" | "{" => Some(Self::Fold),
                "]" | "}" => Some(Self::Unfold),
                _ => None,
            })?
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

pub struct Hover<'a> {
    pub diagnostic: Option<&'a DiagnosticMark>,
    pub signature: Option<String>,
    pub documentation: &'static str,
}

impl Hover<'_> {
    pub fn text(&self) -> String {
        [
            self.diagnostic.map(|mark| mark.message.as_str()),
            self.signature.as_deref(),
            Some(self.documentation),
        ]
        .into_iter()
        .flatten()
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
    }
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
    #[cfg(feature = "surface")]
    identity: u64,
    plain: bool,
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
    context: Option<context::Context>,
    presentation: Option<Presentation>,
    display: Option<DisplayText>,
    folds: Vec<Range<usize>>,
    find: find::Find,
    preview_error: Option<DiagnosticMark>,
    dirty: bool,
    pending_source: Option<String>,
    press: Option<Press>,
    mouse: Option<i32>,
    touch: Option<pointer::Touch>,
}

impl EditorBuffer {
    pub fn new(source: String, names: Vec<String>) -> Self {
        Self {
            #[cfg(feature = "surface")]
            identity: {
                use std::sync::atomic::{AtomicU64, Ordering};
                static NEXT: AtomicU64 = AtomicU64::new(1);
                NEXT.fetch_add(1, Ordering::Relaxed)
            },
            plain: false,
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
            context: None,
            presentation: None,
            display: None,
            folds: Vec::new(),
            find: find::Find::default(),
            preview_error: None,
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
            self.context = None;
            self.completion = None;
        }
    }

    pub fn source(&self) -> &str {
        &self.text.source
    }
    pub fn focused(&self) -> bool {
        self.focused
    }
    pub fn word_wrap(&self) -> bool {
        self.word_wrap
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn caret_byte(&self) -> usize {
        self.text.caret
    }
    pub fn anchor_utf16(&self) -> usize {
        utf16_at_byte(self.source(), self.text.anchor)
    }
    pub fn caret_utf16(&self) -> usize {
        utf16_at_byte(self.source(), self.caret_byte())
    }
    pub fn clamp_utf16(&self, offset: usize) -> usize {
        utf16_at_byte(self.source(), byte_at_utf16(self.source(), offset))
    }
    pub fn selected_text(&self) -> &str {
        &self.source()[self.text.selection()]
    }
    pub fn changed(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }
    pub fn insert(&mut self, value: &str) {
        self.replace_utf16(None, value);
    }
    pub fn move_utf16(&mut self, offset: usize, extend: bool) {
        self.set_caret(byte_at_utf16(self.source(), offset), extend);
    }
    pub fn hover_utf16(&mut self, offset: usize) -> Option<Hover<'_>> {
        self.hover_at(offset, false)
    }
    pub fn hover_display_utf16(&mut self, offset: usize) -> Option<Hover<'_>> {
        self.hover_at(offset, true)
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

    pub fn visual_line_ends<E>(
        &self,
        width: f64,
        measure: impl FnMut(&str) -> Result<f64, E>,
    ) -> Result<Vec<usize>, E> {
        measure_rows(
            self.source(),
            if self.word_wrap { width } else { f64::INFINITY },
            measure,
        )
    }

    pub fn display_line_ends<E>(
        &mut self,
        width: f64,
        measure: impl FnMut(&str) -> Result<f64, E>,
    ) -> Result<Vec<usize>, E> {
        let width = if self.word_wrap { width } else { f64::INFINITY };
        measure_rows(&self.display().text, width, measure)
    }

    pub fn caret_grapheme_utf16_len(&self) -> usize {
        self.source()[self.text.caret..]
            .graphemes(true)
            .next()
            .map_or(1, |v| v.encode_utf16().count())
    }

    fn utf16_range(&self, range: Range<usize>) -> Range<usize> {
        let s = self.source();
        utf16_at_byte(s, range.start)..utf16_at_byte(s, range.end)
    }

    pub fn selection_utf16(&self) -> Range<usize> {
        self.utf16_range(self.text.selection())
    }

    pub fn composition_utf16(&self) -> Option<Range<usize>> {
        self.composition
            .as_ref()
            .map(|c| self.utf16_range(c.range.clone()))
    }

    pub fn select_utf16(&mut self, anchor: usize, caret: usize) {
        self.set_caret(byte_at_utf16(self.source(), anchor), false);
        self.set_caret(byte_at_utf16(self.source(), caret), true);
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

    pub fn type_text(&mut self, value: &str) {
        let Some(character) = value.chars().next().filter(|c| c.len_utf8() == value.len()) else {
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
            let mut cursor = self.text.caret;
            self.parse_if_needed();
            let openings = &self.parsed.as_ref().expect("parsed editor source").0.markup;
            let opening = openings
                .iter()
                .rev()
                .find(|o| o.opening_end == Some(cursor));
            let closing = opening.filter(|o| !o.self_closing).and_then(|opening| {
                let mut parent = opening.parent;
                let mut needs_close = !opening
                    .closing
                    .is_some_and(|s| self.source()[s.start..s.end] == opening.name);
                while let Some(index) = parent {
                    let ancestor = &openings[index];
                    needs_close |= ancestor.name == opening.name && ancestor.closing.is_none();
                    parent = ancestor.parent;
                }
                needs_close.then(|| format!("</{}>", opening.name))
            });
            let indent = tag_indent_edit(self.source(), cursor, opening, openings)
                .map(|(r, s)| (r, s.to_owned()));
            if let Some(closing) = closing {
                self.replace(cursor..cursor, &closing);
            }
            if let Some((range, indent)) = indent {
                cursor = cursor - range.len() + indent.len();
                self.replace(range, &indent);
            }
            self.set_caret(cursor, false);
            self.record(before);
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
            !selection.is_empty() || after.is_none_or(|a| a.is_whitespace() || ")]}".contains(a))
        }) else {
            self.insert(value);
            return;
        };
        let before = self.text.clone();
        let replacement = format!("{character}{}{close}", &self.source()[selection.clone()]);
        let start = selection.start + character.len_utf8();
        let end = start + selection.len();
        self.replace(selection, &replacement);
        (self.text.anchor, self.text.caret) = (start, end);
        self.record(before);
        self.request_completion(true);
    }

    fn resolve_edit<'a>(
        &mut self,
        range: Option<Range<usize>>,
        value: &'a str,
    ) -> (Cow<'a, str>, Range<usize>, Text) {
        let value = self.input_line(value);
        let range = range.map(|r| self.byte_range(r)).unwrap_or_else(|| {
            self.composition
                .as_ref()
                .map_or_else(|| self.text.selection(), |c| c.range.clone())
        });
        let before = self
            .composition
            .take()
            .map_or_else(|| self.text.clone(), |c| c.before);
        (value, range, before)
    }

    pub fn replace_utf16(&mut self, range: Option<Range<usize>>, value: &str) {
        let (value, range, before) = self.resolve_edit(range, value);
        self.replace(range, &value);
        self.record(before);
        self.request_completion(true);
    }

    pub fn delete_around_utf16(&mut self, first: usize, last: usize) {
        let selected = self.selection_utf16();
        let (first, last) = (first.min(selected.start), last.max(selected.end));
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
        let (value, range, before) = self.resolve_edit(range, value);
        let start = range.start;
        self.replace(range, &value);
        self.composition = Some(Composition {
            before,
            range: start..start + value.len(),
        });
        self.text.anchor = start + byte_at_utf16(&value, selection.start);
        self.text.caret = start + byte_at_utf16(&value, selection.end);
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
        if let Some(choice) = &self.completion {
            match command {
                Up | Down if !extend => {
                    let count = choice.candidates.len().max(1);
                    self.selected =
                        (self.selected + if matches!(command, Up) { count - 1 } else { 1 }) % count;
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
            Find | FindNext | FindPrevious => {
                self.find_action(FindAction::from_command(command).expect("find command"));
            }
            Complete => self.request_completion(false),
            ToggleWordWrap => self.word_wrap = !self.word_wrap,
            Fold | Unfold => return self.fold(matches!(command, Fold)),
            Format => self.format_buffer(),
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
                let sel = self.text.selection();
                let caret = if !extend && !sel.is_empty() {
                    if forward { sel.end } else { sel.start }
                } else {
                    self.neighbor(forward, by_word)
                };
                let caret = self
                    .folds
                    .iter()
                    .find(|f| f.contains(&caret))
                    .map_or(caret, |f| if forward { f.end } else { f.start });
                self.set_caret(caret, extend);
            }
            Up | Down => {
                if let Some(offset) = vertical {
                    self.move_utf16(offset, extend);
                }
            }
            Home | End => {
                let line = line_at(self.source(), self.text.caret);
                self.set_caret(
                    if matches!(command, Home) {
                        line.start
                    } else {
                        line.end
                    },
                    extend,
                );
            }
            Backspace | Delete => {
                let mut range = self.text.selection();
                if range.is_empty() {
                    let forward = matches!(command, Delete);
                    if self
                        .folds
                        .iter()
                        .any(|f| range.start == if forward { f.start } else { f.end })
                    {
                        return self.fold(false);
                    }
                    let caret = range.start;
                    let neighbor = self.neighbor(forward, by_word);
                    range = caret.min(neighbor)..caret.max(neighbor);
                    if !self.plain
                        && !forward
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
                self.commit_replace(range, "");
                self.request_completion(true);
            }
            Newline => self.newline(),
            Tab => self.insert(&FormatOptions::EDITOR.indentation(1)),
            ToggleComment => self.toggle_comment(),
        }
        true
    }

    pub fn shortcut(&mut self, input: &KeyInput) -> bool {
        Command::from_key(input).is_some_and(|cmd| {
            self.command(cmd, false, false, None);
            true
        })
    }

    fn format_buffer(&mut self) {
        let Ok((formatted, [anchor, caret])) = format_editor_source(
            self.source(),
            [self.text.anchor, self.text.caret],
            self.completion_scope == CompletionScope::Expression,
        ) else {
            return;
        };
        if formatted == self.source() {
            return;
        }
        let previous = std::mem::replace(
            &mut self.text,
            Text {
                source: formatted,
                anchor,
                caret,
            },
        );
        self.invalidate_syntax();
        self.completion = None;
        self.record(previous);
    }

    fn newline(&mut self) {
        self.parse_if_needed();
        let (recovery, highlights) = self.parsed.as_ref().expect("parsed editor source");
        let edit = newline_edit(
            self.source(),
            self.text.selection(),
            &recovery.markup,
            highlights,
            FormatOptions::EDITOR,
        );
        let before = self.text.clone();
        self.replace(edit.range, &edit.text);
        self.set_caret(edit.caret, false);
        self.record(before);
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
            .filter(|p| {
                !extend
                    && !p.extend
                    && !p.dragged
                    && p.is_near(position)
                    && time
                        .checked_sub(p.time)
                        .is_some_and(|e| e <= MULTI_CLICK_INTERVAL)
            })
            .map_or(1, |p| p.count % 3 + 1);
        let offset = byte_at_utf16(self.source(), offset);
        if count == 1 {
            self.set_caret(offset, extend);
        } else {
            let range = self.pointer_unit(offset, count);
            self.select_bytes(range.start, range.end);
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
        self.select_bytes(anchor, caret);
    }

    pub fn pointer_hold(&mut self, offset: usize) {
        self.press = None;
        let offset = byte_at_utf16(self.source(), offset);
        let range = self.pointer_unit(offset, 2);
        self.select_bytes(range.start, range.end);
    }

    fn select_bytes(&mut self, anchor: usize, caret: usize) {
        self.set_caret(anchor, false);
        self.set_caret(caret, true);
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

    pub fn highlighted_source(&mut self) -> (&str, &[Highlight]) {
        self.parse_if_needed();
        (
            &self.text.source,
            &self.parsed.as_ref().expect("editor syntax").1,
        )
    }

    pub fn presentation(&mut self) -> (&str, &[Highlight], impl Iterator<Item = &DiagnosticMark>) {
        self.parse_if_needed();
        let source = &self.text.source;
        let (recovery, highlights) = self.parsed.as_ref().expect("editor syntax");
        let presentation = self.presentation.get_or_insert_with(|| {
            let (mut decorated, mut diagnostics) = (highlights.clone(), Vec::new());
            for issue in source_diagnostics(source, recovery) {
                let Range { start, end } =
                    diagnostic_range(source, issue.span.start..issue.span.end);
                if issue.is_unnecessary() {
                    let dim = |start, end| Highlight {
                        start,
                        end,
                        kind: "unused".into(),
                    };
                    decorated.push(dim(start, end));
                    let first = highlights.partition_point(|s| s.end <= start);
                    decorated.extend(
                        highlights[first..]
                            .iter()
                            .take_while(|s| s.start < end)
                            .map(|s| dim(s.start.max(start), s.end.min(end))),
                    );
                }
                diagnostics.push(DiagnosticMark {
                    range: utf16_at_byte(source, start)..utf16_at_byte(source, end),
                    severity: issue.severity,
                    message: issue.message,
                });
            }
            Presentation {
                highlights: normalize_highlights(&decorated, source),
                diagnostics,
            }
        });
        (
            source,
            &presentation.highlights,
            presentation
                .diagnostics
                .iter()
                .chain(self.preview_error.iter()),
        )
    }

    pub fn set_preview_error(&mut self, error: Option<(Range<usize>, String)>) {
        self.preview_error = error.map(|(range, message)| {
            let range = diagnostic_range(self.source(), self.byte_range(range));
            DiagnosticMark {
                range: self.utf16_range(range),
                severity: LintSeverity::Error,
                message,
            }
        });
    }

    fn hover_at(&mut self, mut offset: usize, displayed: bool) -> Option<Hover<'_>> {
        if self.completion.is_some() || self.mouse.is_some() || self.touch.is_some() {
            return None;
        }
        if displayed {
            let display = self.display();
            if let Some(ty) = display.inlay_type(offset) {
                return Some(Hover {
                    diagnostic: None,
                    signature: Some(ebi_lang::editing::type_display::expanded(ty)),
                    documentation: "",
                });
            }
            offset = display.source_offset(offset);
        }
        self.parse_if_needed();
        let (recovery, highlights) = self.parsed.as_ref()?;
        let (signature, documentation) = function_hover(
            self.source(),
            recovery,
            highlights,
            byte_at_utf16(self.source(), offset),
        )
        .map_or((None, ""), |(sig, docs)| (Some(sig), docs));
        let diagnostic = self
            .presentation()
            .2
            .filter(|mark| mark.range.contains(&offset))
            .min_by_key(|mark| match mark.severity {
                LintSeverity::Error => 0,
                LintSeverity::Warning => 1,
                LintSeverity::Unused => 2,
            });
        (signature.is_some() || diagnostic.is_some()).then_some(Hover {
            diagnostic,
            signature,
            documentation,
        })
    }

    pub fn completion(&self) -> Option<(&[CompletionCandidate], usize)> {
        self.completion
            .as_ref()
            .map(|c| (c.candidates.as_slice(), self.selected))
    }

    fn byte_range(&self, range: Range<usize>) -> Range<usize> {
        let (a, b) = (
            byte_at_utf16(self.source(), range.start),
            byte_at_utf16(self.source(), range.end),
        );
        a.min(b)..a.max(b)
    }

    fn input_line<'a>(&self, text: &'a str) -> Cow<'a, str> {
        if self.plain && text.contains(['\r', '\n']) {
            Cow::Owned(text.replace(['\r', '\n'], " "))
        } else {
            Cow::Borrowed(text)
        }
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

    fn commit_replace(&mut self, range: Range<usize>, value: &str) {
        let before = self.text.clone();
        self.replace(range, value);
        self.record(before);
    }

    pub(super) fn unfold_where(&mut self, keep: impl FnMut(&Range<usize>) -> bool) {
        let before = self.folds.len();
        self.folds.retain(keep);
        if self.folds.len() != before {
            self.display = None;
            self.revision += 1;
        }
    }

    fn replace(&mut self, range: Range<usize>, value: &str) {
        let mut folds = std::mem::take(&mut self.folds);
        folds.retain_mut(|fold| {
            if range.end <= fold.start {
                let shift = |o: usize| o - range.len() + value.len();
                *fold = shift(fold.start)..shift(fold.end);
                true
            } else {
                range.start >= fold.end
            }
        });
        self.text.caret = range.start + value.len();
        self.text.anchor = self.text.caret;
        self.text.source.replace_range(range, value);
        self.invalidate_syntax();
        self.restore_folds(folds);
    }

    fn invalidate_syntax(&mut self) {
        self.revision += 1;
        self.parsed = None;
        self.context = None;
        self.presentation = None;
        self.display = None;
        self.folds.clear();
        self.find.refresh(&self.text);
        self.preview_error = None;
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

    fn neighbor(&self, forward: bool, by_word: bool) -> usize {
        let (cursor, source) = (self.text.caret, self.source());
        match (by_word, forward) {
            (true, true) => source[cursor..]
                .grapheme_indices(true)
                .skip_while(|(_, p)| !identifier(p))
                .take_while(|(_, p)| identifier(p))
                .last()
                .map_or(source.len(), |(s, p)| cursor + s + p.len()),
            (true, false) => source[..cursor]
                .grapheme_indices(true)
                .rev()
                .skip_while(|(_, p)| !identifier(p))
                .take_while(|(_, p)| identifier(p))
                .last()
                .map_or(0, |(s, _)| s),
            (false, true) => source[cursor..]
                .graphemes(true)
                .next()
                .map_or(cursor, |g| cursor + g.len()),
            (false, false) => source[..cursor]
                .grapheme_indices(true)
                .next_back()
                .map_or(0, |(s, _)| s),
        }
    }

    fn request_completion(&mut self, automatic: bool) {
        if self.plain {
            return;
        }
        self.selected = 0;
        self.parse_if_needed();
        self.completion = (self.composition.is_none() && self.text.selection().is_empty())
            .then(|| {
                expression_completion(
                    self.source(),
                    self.text.caret,
                    self.names.iter().map(String::as_str),
                    automatic,
                    self.completion_scope,
                    self.parsed.as_ref().map(|(r, h)| (r, h.as_slice())),
                )
            })
            .flatten();
    }

    pub fn accept_completion(&mut self, index: usize) {
        let Some(completion) = self.completion.take() else {
            return;
        };
        let Some(candidate) = completion.candidates.get(index) else {
            return;
        };
        self.commit_replace(completion.replacement, &candidate.name);
    }

    fn toggle_comment(&mut self) {
        const PREFIX: &str = "# ";
        const TAB_COLUMNS: usize = 4;
        let selection = self.text.selection();
        let source = self.source();
        let start = line_at(source, selection.start).start;
        let last = selection.end
            - usize::from(!selection.is_empty() && source[..selection.end].ends_with('\n'));
        let end = line_at(source, last).end;
        let lines = source[start..end].split('\n').map(|line| {
            let body = line.trim_start_matches([' ', '\t']);
            (line, line.len() - body.len(), matches!(body, "" | "\r"))
        });
        let mut content = lines.clone().filter(|(_, _, blank)| !blank).peekable();
        let only_blank = content.peek().is_none();
        let uncomment =
            !only_blank && content.all(|(line, indent, _)| line[indent..].starts_with('#'));
        let indent_width = FormatOptions::EDITOR.indent_width;
        let columns = |byte| if byte == b'\t' { TAB_COLUMNS } else { 1 };
        let common_indent = if uncomment {
            0
        } else {
            let min = lines
                .clone()
                .filter(|(_, _, blank)| only_blank || !blank)
                .map(|(line, indent, _)| line[..indent].bytes().map(columns).sum::<usize>())
                .min()
                .unwrap_or(0);
            min - min % indent_width
        };
        let mut code = String::with_capacity(end - start);
        let (mut first, mut last) = (selection.start, selection.end);
        for (row, (line, indent, blank)) in lines.enumerate() {
            if row != 0 {
                code.push('\n');
            }
            if blank && !only_blank {
                code.push_str(line);
                continue;
            }
            let (offset, removed, inserted) = if uncomment {
                (
                    indent,
                    1 + usize::from(line[indent..].starts_with(PREFIX)),
                    "",
                )
            } else {
                let offset = line[..indent]
                    .bytes()
                    .scan(0, |col, b| {
                        *col += columns(b);
                        Some(*col)
                    })
                    .take_while(|&col| col <= common_indent)
                    .count();
                (offset, 0, PREFIX)
            };
            let at = start + code.len() + offset;
            let track = |o: usize, after: bool| {
                if o > at || o == at && after {
                    o - (o - at).min(removed) + inserted.len()
                } else {
                    o
                }
            };
            first = track(first, true);
            last = track(last, selection.is_empty());
            code.push_str(&line[..offset]);
            code.push_str(inserted);
            code.push_str(&line[offset + removed..]);
        }
        let before = self.text.clone();
        self.replace(start..end, &code);
        (self.text.anchor, self.text.caret) = if before.anchor <= before.caret {
            (first, last)
        } else {
            (last, first)
        };
        self.record(before);
        self.completion = None;
    }
}

fn measure_rows<E>(
    source: &str,
    width: f64,
    mut measure: impl FnMut(&str) -> Result<f64, E>,
) -> Result<Vec<usize>, E> {
    let (mut ends, mut widths, mut offset) = (Vec::new(), HashMap::new(), 0);
    for line in source.split('\n') {
        let (mut edges, mut x) = (vec![(offset, 0.0, false)], 0.0);
        for grapheme in line.graphemes(true) {
            let advance = match widths.entry(grapheme) {
                std::collections::hash_map::Entry::Occupied(e) => *e.get(),
                std::collections::hash_map::Entry::Vacant(e) => *e.insert(measure(grapheme)?),
            };
            x += advance;
            offset += grapheme.encode_utf16().count();
            edges.push((offset, x, grapheme.chars().all(char::is_whitespace)));
        }
        let (last, mut first) = (edges.len() - 1, 0);
        loop {
            let (mut next, mut word_end) = (first, first);
            while next < last && (next == first || edges[next + 1].1 - edges[first].1 <= width) {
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
    context::delimiter_pairs(source, highlights)
        .into_iter()
        .find(|[start, end]| start + 1 == offset || *end == offset)
        .map(|[start, end]| start + 1..end)
}

/// Convert a UTF-16 insertion offset to its containing UTF-8 boundary.
pub fn byte_at_utf16(text: &str, offset: usize) -> usize {
    let mut utf16 = 0;
    for (byte, character) in text.char_indices() {
        utf16 += character.len_utf16();
        if utf16 > offset {
            return byte;
        }
    }
    text.len()
}

fn diagnostic_range(source: &str, range: Range<usize>) -> Range<usize> {
    let mut start = source.floor_char_boundary(range.start);
    let mut end = source.floor_char_boundary(range.end).max(start);
    if start == end {
        if let Some(next) = source[start..].chars().next() {
            end += next.len_utf8();
        } else if let Some(previous) = source[..start].chars().next_back() {
            start -= previous.len_utf8();
        }
    }
    start..end
}

/// Measure the valid UTF-8 prefix up to a byte offset in UTF-16 units.
pub fn utf16_at_byte(text: &str, offset: usize) -> usize {
    text[..text.floor_char_boundary(offset)]
        .encode_utf16()
        .count()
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
        let source = "fn score(amount: Number): Number { return amount * 2 }\nlet x = score(5)\nwait(1s)\nlet alignment = Align. # center the element\n  Center";
        let mut editor = EditorBuffer::new(source.into(), Vec::new());
        assert_eq!(
            editor
                .hover_utf16(source.rfind("score").unwrap() + 2)
                .unwrap()
                .signature
                .unwrap(),
            "fn score(amount: Number): Number"
        );
        assert!(
            editor
                .hover_utf16(source.find("wait").unwrap() + 1)
                .unwrap()
                .signature
                .unwrap()
                .contains("wait(duration")
        );
        assert_eq!(
            editor
                .hover_utf16(source.rfind("Center").unwrap())
                .unwrap()
                .signature
                .as_deref(),
            Some("Align.Center")
        );
    }

    #[test]
    fn hover_describes_arguments_from_their_parameters() {
        let source = r#"fn score(amount: Number, bonus: Number = 1): Number { return amount + bonus }
fn Caption(message: String = ""): Element { return <Text text={message} /> }
let size = [16, 16]
let result = score(bonus = 2, amount = 5)
let callback = fn(input: Number): Number { return input }
let answer = callback(input = 5)
wait(1s)
<Image height={100%} src={ShaderTexture(size = size)} />
<Caption message="Hello" />"#;
        let mut editor = EditorBuffer::script(source.into());
        for (at, expected) in [
            ("bonus = 2", "bonus: Number (optional)"),
            ("amount = 5", "amount: Number"),
            ("input = 5", "input: Number"),
            ("1s)", "duration: Forever | Duration(m, s, ms)"),
            ("height={", "height: Length(pt) | Percent(%) (optional)"),
            ("size = size", "size: List<Number,2>"),
            ("message=\"Hello\"", "message: String (optional)"),
        ] {
            let hover = editor.hover_utf16(source.find(at).unwrap()).unwrap();
            let signature = hover.signature.as_deref().unwrap();
            assert!(signature.starts_with(expected), "{signature}");
        }
    }

    #[test]
    fn hover_reports_diagnostics_at_utf16_offsets_and_clears_preview_errors_after_edits() {
        let source = "# 🌊\nlet badName = 1";
        let start = "# 🌊\nlet ".encode_utf16().count();
        let mut editor = EditorBuffer::script(source.into());
        let hover = editor.hover_utf16(start).unwrap();
        assert_eq!(hover.diagnostic.unwrap().severity, LintSeverity::Warning);
        editor.set_preview_error(Some((start + 6..start + 6, "Preview failed".into())));
        let hover = editor.hover_utf16(start + 6).unwrap();
        assert_eq!(hover.diagnostic.unwrap().message, "Preview failed");
        assert!(editor.hover_utf16(start + 7).is_none());
        editor.replace_utf16(Some(start..start + 7), "example");
        assert!(
            editor
                .presentation()
                .2
                .all(|mark| mark.severity != LintSeverity::Error)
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
    fn formatting_uses_the_formatter_and_preserves_selection_and_undo() {
        let source = "let title=\"héllo\"";
        let mut editor = EditorBuffer::script(source.into());
        editor.select_utf16(12, 15);
        assert_eq!(editor.selected_text(), "éll");
        assert!(editor.command(Command::Format, false, false, None));
        assert_eq!(editor.source(), "let title = \"héllo\"\n");
        assert_eq!(editor.selected_text(), "éll");
        assert!(editor.changed());
        editor.command(Command::Format, false, false, None);
        assert!(!editor.changed());
        editor.command(Command::Undo, false, false, None);
        assert_eq!(editor.source(), source);
        assert_eq!(editor.selected_text(), "éll");
        editor.select_utf16(9, 4);
        editor.command(Command::Format, false, false, None);
        assert_eq!(editor.selected_text(), "title");
        assert!(editor.anchor_utf16() > editor.caret_utf16());

        let mut expression = EditorBuffer::new("time/1s".into(), Vec::new());
        expression.command(Command::from_action("format").unwrap(), false, false, None);
        assert_eq!(expression.source(), "time / 1s");
        let mut incomplete = EditorBuffer::script("<Box".into());
        assert!(incomplete.command(Command::Format, false, false, None));
        assert!(!incomplete.changed());
        assert_eq!(incomplete.source(), "<Box");
    }

    #[test]
    fn typing_markup_delimiters_aligns_them_with_their_own_openers() {
        for (source, expected) in [
            ("<Box\n  w-120\n  ", "<Box\n  w-120\n></Box>"),
            (
                "<Box>\n  <Text\n    font_size={24pt}\n    /|\n</Box>",
                "<Box>\n  <Text\n    font_size={24pt}\n  />\n</Box>",
            ),
            (
                "<Box>\n  <Box>\n    </Box|\n</Box>",
                "<Box>\n  <Box>\n  </Box>\n</Box>",
            ),
        ] {
            let cursor = source.find('|').unwrap_or(source.len());
            let mut editor = EditorBuffer::script(source.replace('|', ""));
            editor.select_utf16(cursor, cursor);
            editor.type_text(">");
            assert_eq!(editor.source(), expected);
            editor.command(Command::Undo, false, false, None);
            assert_eq!(editor.source(), source.replace('|', ""));
        }

        let source = "<Box>\n  <Text>Hello</Text></Box>";
        let mut editor = EditorBuffer::script(source.into());
        let cursor = source.rfind("</Box>").unwrap();
        editor.select_utf16(cursor, cursor);
        editor.command(Command::Newline, false, false, None);
        assert_eq!(editor.source(), "<Box>\n  <Text>Hello</Text>\n</Box>");
    }

    #[test]
    fn completion_uses_markup_utilities_and_registered_animation_choices() {
        for (source, expected) in [
            ("<Box bg-bl", "bg-blue3"),
            ("<Box bg-trans", "bg-transparent"),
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

    #[test]
    fn typing_a_dot_completes_methods_on_calls_and_chains() {
        for (source, input, expected) in [
            (r#"Color("blue1")"#, ".", "with_alpha"),
            (r#"Color("blue1")"#, ".", "alpha"),
            (r#"Color("blue1").alpha(50%)"#, ".", "mix"),
            (r#"Color("blue1").alpha(50%)"#, ".mi", "mix"),
            (
                "let blue = Color(\"blue1\")|\nlet factor = 0.5",
                ".",
                "with_alpha",
            ),
            (
                "let blue = Color(\"blue1\").alpha(50%)\nblue",
                ".wi",
                "with_alpha",
            ),
            ("Random(51)", ".", "choose"),
        ] {
            let (before, after) = source.split_once('|').unwrap_or((source, ""));
            let mut editor = EditorBuffer::script(format!("{before}{after}"));
            editor.move_utf16(before.encode_utf16().count(), false);
            editor.type_text(input);
            let (candidates, _) = editor
                .completion()
                .unwrap_or_else(|| panic!("no completions for {source}{input}"));
            let index = candidates
                .iter()
                .position(|candidate| candidate.name == expected)
                .unwrap_or_else(|| panic!("{source}{input}: missing {expected}"));
            editor.accept_completion(index);
            assert_eq!(editor.source(), format!("{before}.{expected}{after}"));
        }
    }

    #[test]
    fn typing_a_border_color_completes_the_utility_with_an_explicit_width() {
        let source = "<Text border_width={1pt} border-bl font_size={72pt}>Hello</Text>";
        let cursor = source.find(" font_size").unwrap();
        let mut editor = EditorBuffer::script(source.into());
        editor.move_utf16(cursor, false);
        editor.type_text("a");
        let (candidates, _) = editor.completion().unwrap();
        let index = candidates
            .iter()
            .position(|candidate| candidate.name == "border-black")
            .unwrap();
        editor.accept_completion(index);
        assert_eq!(editor.source(), source.replace("border-bl", "border-black"));
    }
}
