//! The expression editor’s buffer, history, and completion state shared by native and web hosts.
use std::{
    borrow::Cow,
    collections::{HashMap, VecDeque},
    ops::Range,
};

pub use ebi_core::text::{byte_at_utf16, utf16_at_byte};
pub use ebi_lang::LintSeverity;
use ebi_lang::{
    core::code::Highlight,
    editing::{
        Completion, CompletionCandidate, CompletionScope, closing_delimiter, expression_completion,
        function_hover, parse_source,
    },
    formatter::{FormatOptions, format_editor_source, newline_edit, tag_indent_edit},
    parser::Recovery,
};
use unicode_segmentation::UnicodeSegmentation;

mod context;
mod display;
mod find;
mod pointer;
#[cfg(feature = "surface")]
pub mod surface;
pub use context::{CaretHighlights, GutterLine, ScopeGuide};
pub use display::DisplayText;
pub use find::{FindAction, FindControl, FindFocus, FindOption, FindState};
pub use pointer::{Modifiers, Pointer, PointerMove};

#[derive(Clone, serde::Deserialize)]
pub struct KeyInput {
    pub key: String,
    #[serde(flatten)]
    pub modifiers: Modifiers,
}

const MAX_UNDO: usize = 64;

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
            if !input.modifiers.control || input.modifiers.alt {
                return None;
            }
            match input.key.as_str() {
                "[" | "{" => Some(Self::Fold),
                "]" | "}" => Some(Self::Unfold),
                _ => None,
            }
        })
    }
}

#[derive(Clone)]
struct Text {
    source: String,
    anchor: usize,
    caret: usize,
}

pub(crate) struct Composition {
    before: Text,
    pub(crate) range: Range<usize>,
}

#[derive(Clone)]
pub struct DiagnosticMark {
    pub range: Range<usize>,
    pub(crate) bytes: Range<usize>,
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
            self.diagnostic.map(|m| m.message.as_str()),
            self.signature.as_deref(),
            Some(self.documentation),
        ]
        .into_iter()
        .flatten()
        .filter(|t| !t.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
    }
}

pub(crate) struct TextCore {
    #[cfg(feature = "surface")]
    pub(crate) identity: u64,
    single_line: bool,
    pub(crate) source: String,
    pub(crate) anchor: usize,
    pub(crate) caret: usize,
    undo: VecDeque<Text>,
    redo: Vec<Text>,
    pub(crate) composition: Option<Composition>,
    pub(crate) revision: u64,
    pub(crate) dirty: bool,
}

impl TextCore {
    pub(crate) fn new(source: String, single_line: bool) -> Self {
        Self {
            #[cfg(feature = "surface")]
            identity: {
                use std::sync::atomic::{AtomicU64, Ordering};
                static NEXT: AtomicU64 = AtomicU64::new(1);
                NEXT.fetch_add(1, Ordering::Relaxed)
            },
            single_line,
            source,
            anchor: 0,
            caret: 0,
            undo: VecDeque::new(),
            redo: Vec::new(),
            composition: None,
            revision: 0,
            dirty: false,
        }
    }

    fn snapshot(&self) -> Text {
        Text {
            source: self.source.clone(),
            anchor: self.anchor,
            caret: self.caret,
        }
    }

    fn restore(&mut self, text: Text) {
        (self.source, self.anchor, self.caret) = (text.source, text.anchor, text.caret);
        self.revision += 1;
    }

    pub(crate) fn selection(&self) -> Range<usize> {
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }
    pub(crate) fn selected_text(&self) -> &str {
        &self.source[self.selection()]
    }
    pub(crate) fn anchor_utf16(&self) -> usize {
        utf16_at_byte(&self.source, self.anchor)
    }
    pub(crate) fn caret_utf16(&self) -> usize {
        utf16_at_byte(&self.source, self.caret)
    }

    fn utf16_range(&self, range: Range<usize>) -> Range<usize> {
        utf16_at_byte(&self.source, range.start)..utf16_at_byte(&self.source, range.end)
    }

    fn byte_range(&self, range: Range<usize>) -> Range<usize> {
        let (a, b) = (
            byte_at_utf16(&self.source, range.start),
            byte_at_utf16(&self.source, range.end),
        );
        a.min(b)..a.max(b)
    }

    pub(crate) fn selection_utf16(&self) -> Range<usize> {
        self.utf16_range(self.selection())
    }

    pub(crate) fn composition_utf16(&self) -> Option<Range<usize>> {
        self.composition
            .as_ref()
            .map(|c| self.utf16_range(c.range.clone()))
    }

    pub(crate) fn set_caret(&mut self, caret: usize, extend: bool) {
        self.caret = caret;
        if !extend {
            self.anchor = caret;
        }
    }

    pub(crate) fn select_bytes(&mut self, anchor: usize, caret: usize) {
        (self.anchor, self.caret) = (anchor, caret);
    }

    pub(crate) fn move_utf16(&mut self, offset: usize, extend: bool) {
        self.set_caret(byte_at_utf16(&self.source, offset), extend);
    }

    pub(crate) fn select_utf16(&mut self, anchor: usize, caret: usize) {
        self.select_bytes(
            byte_at_utf16(&self.source, anchor),
            byte_at_utf16(&self.source, caret),
        );
    }

    fn resolve_edit<'a>(
        &mut self,
        range: Option<Range<usize>>,
        value: &'a str,
    ) -> (Cow<'a, str>, Range<usize>, Text) {
        let value = if self.single_line && value.contains(['\r', '\n']) {
            Cow::Owned(value.replace(['\r', '\n'], " "))
        } else {
            Cow::Borrowed(value)
        };
        let range = range.map(|r| self.byte_range(r)).unwrap_or_else(|| {
            self.composition
                .as_ref()
                .map_or_else(|| self.selection(), |c| c.range.clone())
        });
        let before = self
            .composition
            .take()
            .map_or_else(|| self.snapshot(), |c| c.before);
        (value, range, before)
    }

    fn replace_raw(&mut self, range: Range<usize>, value: &str) {
        self.caret = range.start + value.len();
        self.anchor = self.caret;
        self.source.replace_range(range, value);
        self.revision += 1;
    }

    fn record(&mut self, previous: Text) -> bool {
        if self.source == previous.source {
            return false;
        }
        if self.undo.len() >= MAX_UNDO {
            self.undo.pop_front();
        }
        self.undo.push_back(previous);
        self.redo.clear();
        self.dirty = true;
        true
    }

    pub(crate) fn replace_utf16(
        &mut self,
        range: Option<Range<usize>>,
        value: &str,
    ) -> (Range<usize>, usize, bool) {
        let (value, range, before) = self.resolve_edit(range, value);
        let (replaced, len) = (range.clone(), value.len());
        self.replace_raw(range, &value);
        (replaced, len, self.record(before))
    }

    #[cfg(feature = "surface")]
    pub(crate) fn insert(&mut self, value: &str) {
        self.replace_utf16(None, value);
    }

    pub(crate) fn compose_utf16(
        &mut self,
        range: Option<Range<usize>>,
        value: &str,
        selection: Range<usize>,
    ) -> (Range<usize>, usize) {
        let (value, range, before) = self.resolve_edit(range, value);
        let (replaced, len) = (range.clone(), value.len());
        self.replace_raw(range, &value);
        self.composition = Some(Composition {
            before,
            range: replaced.start..replaced.start + len,
        });
        self.select_bytes(
            replaced.start + byte_at_utf16(&value, selection.start),
            replaced.start + byte_at_utf16(&value, selection.end),
        );
        (replaced, len)
    }

    pub(crate) fn commit_composition(&mut self) -> bool {
        self.composition
            .take()
            .is_some_and(|state| self.record(state.before))
    }

    pub(crate) fn cancel_composition(&mut self) -> bool {
        let Some(state) = self.composition.take() else {
            return false;
        };
        self.restore(state.before);
        true
    }

    pub(crate) fn synchronize(&mut self, source: String) -> bool {
        if source == self.source {
            return false;
        }
        self.undo.clear();
        self.redo.clear();
        self.composition = None;
        self.restore(Text {
            source,
            anchor: 0,
            caret: 0,
        });
        true
    }

    fn undo_or_redo(&mut self, undo: bool) -> bool {
        let next = if undo {
            self.undo.pop_back()
        } else {
            self.redo.pop()
        };
        let Some(next) = next else { return false };
        let current = Text {
            source: std::mem::take(&mut self.source),
            anchor: self.anchor,
            caret: self.caret,
        };
        if undo {
            self.redo.push(current);
        } else {
            self.undo.push_back(current);
        }
        self.restore(next);
        self.dirty = true;
        true
    }

    fn neighbor(&self, forward: bool, by_word: bool) -> usize {
        let (cursor, source) = (self.caret, self.source.as_str());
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

    fn delete_range(&self, forward: bool, by_word: bool) -> Range<usize> {
        let range = self.selection();
        if range.is_empty() {
            let neighbor = self.neighbor(forward, by_word);
            range.start.min(neighbor)..range.start.max(neighbor)
        } else {
            range
        }
    }

    pub(crate) fn basic_command(&mut self, command: Command, extend: bool, by_word: bool) -> bool {
        use Command::*;
        self.commit_composition();
        match command {
            SelectAll => self.select_bytes(0, self.source.len()),
            Undo | Redo => {
                self.undo_or_redo(matches!(command, Undo));
            }
            Left | Right => {
                let (forward, sel) = (matches!(command, Right), self.selection());
                let caret = if !extend && !sel.is_empty() {
                    if forward { sel.end } else { sel.start }
                } else {
                    self.neighbor(forward, by_word)
                };
                self.set_caret(caret, extend);
            }
            Home | End => {
                let l = line_at(&self.source, self.caret);
                let edge = if matches!(command, Home) {
                    l.start
                } else {
                    l.end
                };
                self.set_caret(edge, extend);
            }
            Backspace | Delete => {
                let range = self.delete_range(matches!(command, Delete), by_word);
                let before = self.snapshot();
                self.replace_raw(range, "");
                self.record(before);
            }
            _ => return false,
        }
        true
    }
}

pub struct EditorBuffer {
    pub(crate) core: TextCore,
    word_wrap: bool,
    names: Vec<String>,
    completion: Option<Completion>,
    pub(crate) completion_scope: CompletionScope,
    selected: usize,
    focused: bool,
    parsed: Option<(Recovery, Vec<Highlight>)>,
    analysis: Option<display::SourceAnalysis>,
    context: Option<context::Context>,
    display: Option<DisplayText>,
    folds: Vec<Range<usize>>,
    find: find::Find,
    preview_error: Option<DiagnosticMark>,
    pending_source: Option<String>,
    pub(crate) pointer: pointer::PointerState,
}

macro_rules! forward_core {
    ($(pub fn $name:ident(&self) -> $ret:ty;)*) => {
        $(pub fn $name(&self) -> $ret { self.core.$name() })*
    };
}

impl EditorBuffer {
    pub fn new(source: String, names: Vec<String>) -> Self {
        Self {
            core: TextCore::new(source, false),
            word_wrap: true,
            names,
            completion: None,
            completion_scope: CompletionScope::Expression,
            selected: 0,
            focused: false,
            parsed: None,
            analysis: None,
            context: None,
            display: None,
            folds: Vec::new(),
            find: find::Find::default(),
            preview_error: None,
            pending_source: None,
            pointer: pointer::PointerState::default(),
        }
    }

    pub fn script(source: String) -> Self {
        Self {
            completion_scope: CompletionScope::Script,
            ..Self::new(source, Vec::new())
        }
    }

    pub fn source(&self) -> &str {
        &self.core.source
    }
    pub fn focused(&self) -> bool {
        self.focused
    }
    pub fn word_wrap(&self) -> bool {
        self.word_wrap
    }
    pub fn revision(&self) -> u64 {
        self.core.revision
    }
    pub fn caret_byte(&self) -> usize {
        self.core.caret
    }
    pub fn changed(&mut self) -> bool {
        std::mem::take(&mut self.core.dirty)
    }
    pub fn insert(&mut self, value: &str) {
        self.replace_utf16(None, value);
    }
    pub fn hover_display_utf16(&mut self, offset: usize) -> Option<Hover<'_>> {
        self.hover_at(offset, true)
    }

    forward_core! {
        pub fn anchor_utf16(&self) -> usize;
        pub fn caret_utf16(&self) -> usize;
        pub fn selected_text(&self) -> &str;
        pub fn selection_utf16(&self) -> Range<usize>;
        pub fn composition_utf16(&self) -> Option<Range<usize>>;
    }

    pub fn move_utf16(&mut self, offset: usize, extend: bool) {
        self.core.move_utf16(offset, extend);
        self.completion = None;
    }
    pub fn select_utf16(&mut self, anchor: usize, caret: usize) {
        self.core.select_utf16(anchor, caret);
        self.completion = None;
    }

    pub fn synchronize(&mut self, source: String) {
        if self.focused {
            self.pending_source = (source != self.core.source).then_some(source);
        } else if self.core.synchronize(source) {
            self.invalidate_syntax();
        }
    }

    pub fn focus(&mut self, focused: bool) {
        if !focused {
            self.commit_composition();
            self.completion = None;
            self.pointer.clear();
        }
        self.focused = focused;
        if !focused && let Some(source) = self.pending_source.take() {
            self.synchronize(source);
        }
    }

    pub fn display_line_ends<E>(
        &mut self,
        width: f64,
        measure: impl FnMut(&str) -> Result<f64, E>,
    ) -> Result<Vec<usize>, E> {
        let width = if self.word_wrap { width } else { f64::INFINITY };
        measure_rows(&self.display().text, width, measure)
    }

    pub fn write_clipboard<E>(
        &mut self,
        cut: bool,
        write: impl FnOnce(&str) -> Result<(), E>,
    ) -> Result<bool, E> {
        self.pointer.clear_press();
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
        if self.core.composition.is_some() {
            self.insert(value);
            return;
        }
        let selection = self.core.selection();
        let after = self.source()[selection.end..].chars().next();
        if character == '>' && selection.is_empty() {
            let before = self.core.snapshot();
            self.replace(selection, value);
            let mut cursor = self.core.caret;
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
            self.set_caret(self.core.caret + character.len_utf8(), false);
            return;
        }
        let Some(close) = closing_delimiter(character).filter(|_| {
            !selection.is_empty() || after.is_none_or(|a| a.is_whitespace() || ")]}".contains(a))
        }) else {
            self.insert(value);
            return;
        };
        let before = self.core.snapshot();
        let replacement = format!("{character}{}{close}", &self.source()[selection.clone()]);
        let (start, len) = (selection.start + character.len_utf8(), selection.len());
        self.replace(selection, &replacement);
        self.core.select_bytes(start, start + len);
        self.record(before);
        self.request_completion(true);
    }

    pub fn replace_utf16(&mut self, range: Option<Range<usize>>, value: &str) {
        let (replaced, len, recorded) = self.core.replace_utf16(range, value);
        self.after_replace(replaced, len);
        if recorded {
            self.pending_source = None;
        }
        self.request_completion(true);
    }

    pub fn compose_utf16(
        &mut self,
        range: Option<Range<usize>>,
        value: &str,
        selection: Range<usize>,
    ) {
        let (replaced, len) = self.core.compose_utf16(range, value, selection);
        self.after_replace(replaced, len);
        self.completion = None;
    }

    pub fn commit_composition(&mut self) {
        if self.core.commit_composition() {
            self.pending_source = None;
        }
    }

    pub fn cancel_composition(&mut self) {
        if self.core.cancel_composition() {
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
        self.pointer.clear_press();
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
        if matches!(command, Dismiss) && self.core.composition.is_some() {
            self.cancel_composition();
            return true;
        }
        self.commit_composition();
        match command {
            Find | FindNext | FindPrevious => {
                self.find_action(
                    FindAction::for_command(command, false, false, false).expect("find command"),
                );
            }
            Complete => self.request_completion(false),
            ToggleWordWrap => self.word_wrap = !self.word_wrap,
            Fold | Unfold => return self.fold(matches!(command, Fold)),
            Format => self.format_buffer(),
            Dismiss => return false,
            SelectAll | Home | End => {
                self.core.basic_command(command, extend, by_word);
                self.completion = None;
            }
            Undo | Redo => {
                let rev = self.core.revision;
                self.core.basic_command(command, extend, by_word);
                if self.core.revision != rev {
                    self.pending_source = None;
                    self.invalidate_syntax();
                }
                self.completion = None;
            }
            Left | Right => {
                let forward = matches!(command, Right);
                self.core.basic_command(command, extend, by_word);
                if let Some(f) = self.folds.iter().find(|f| f.contains(&self.core.caret)) {
                    self.core
                        .set_caret(if forward { f.end } else { f.start }, extend);
                }
                self.completion = None;
            }
            Up | Down => {
                if let Some(offset) = vertical {
                    self.move_utf16(offset, extend);
                }
            }
            Backspace | Delete => {
                let forward = matches!(command, Delete);
                let sel = self.core.selection();
                if sel.is_empty()
                    && self
                        .folds
                        .iter()
                        .any(|f| sel.start == if forward { f.start } else { f.end })
                {
                    return self.fold(false);
                }
                let mut range = self.core.delete_range(forward, by_word);
                if sel.is_empty()
                    && !forward
                    && !by_word
                    && let (Some(open), Some(close)) = (
                        self.source()[..sel.start].chars().next_back(),
                        self.source()[sel.start..].chars().next(),
                    )
                    && closing_delimiter(open) == Some(close)
                {
                    range.end += close.len_utf8();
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
            [self.core.anchor, self.core.caret],
            self.completion_scope == CompletionScope::Expression,
        ) else {
            return;
        };
        if formatted == self.source() {
            return;
        }
        let previous = self.core.snapshot();
        self.core.restore(Text {
            source: formatted,
            anchor,
            caret,
        });
        self.invalidate_syntax();
        self.completion = None;
        self.record(previous);
    }

    fn newline(&mut self) {
        self.parse_if_needed();
        let (recovery, highlights) = self.parsed.as_ref().expect("parsed editor source");
        let edit = newline_edit(
            self.source(),
            self.core.selection(),
            &recovery.markup,
            highlights,
            FormatOptions::EDITOR,
        );
        let before = self.core.snapshot();
        self.replace(edit.range, &edit.text);
        self.set_caret(edit.caret, false);
        self.record(before);
    }

    pub fn presentation(&mut self) -> (&str, &[Highlight], impl Iterator<Item = &DiagnosticMark>) {
        self.display();
        (
            &self.core.source,
            &self.parsed.as_ref().expect("editor syntax").1,
            self.display
                .as_ref()
                .expect("editor display")
                .diagnostics
                .iter()
                .chain(self.preview_error.iter()),
        )
    }

    pub fn set_preview_error(&mut self, error: Option<(Range<usize>, String)>) {
        self.preview_error = error.map(|(range, message)| {
            let bytes = diagnostic_range(self.source(), self.core.byte_range(range));
            DiagnosticMark {
                range: self.core.utf16_range(bytes.clone()),
                bytes,
                severity: LintSeverity::Error,
                message,
            }
        });
    }

    fn hover_at(&mut self, offset: usize, displayed: bool) -> Option<Hover<'_>> {
        if self.completion.is_some() || self.pointer.active() {
            return None;
        }
        let byte = if displayed {
            let display = self.display();
            let display_byte = display.display_utf16_to_byte(offset);
            if let Some(ty) = display.inlay_type_byte(display_byte) {
                return Some(Hover {
                    diagnostic: None,
                    signature: Some(ebi_lang::editing::type_display::expanded(ty)),
                    documentation: "",
                });
            }
            display.source_byte(display_byte)
        } else {
            byte_at_utf16(self.source(), offset)
        };
        self.display();
        let (recovery, highlights) = self.parsed.as_ref()?;
        let (signature, documentation) = function_hover(self.source(), recovery, highlights, byte)
            .map_or((None, ""), |(s, d)| (Some(s), d));
        let diagnostic = self
            .display
            .as_ref()?
            .diagnostics
            .iter()
            .chain(self.preview_error.iter())
            .filter(|mark| mark.bytes.contains(&byte))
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

    fn record(&mut self, previous: Text) {
        if self.core.record(previous) {
            self.pending_source = None;
        }
    }

    fn commit_replace(&mut self, range: Range<usize>, value: &str) {
        let before = self.core.snapshot();
        self.replace(range, value);
        self.record(before);
    }

    fn unfold_where(&mut self, keep: impl FnMut(&Range<usize>) -> bool) {
        let before = self.folds.len();
        self.folds.retain(keep);
        if self.folds.len() != before {
            self.display = None;
            self.core.revision += 1;
        }
    }

    fn after_replace(&mut self, range: Range<usize>, value_len: usize) {
        let mut folds = std::mem::take(&mut self.folds);
        folds.retain_mut(|fold| {
            if range.end <= fold.start {
                let shift = |o: usize| o - range.len() + value_len;
                *fold = shift(fold.start)..shift(fold.end);
                true
            } else {
                range.start >= fold.end
            }
        });
        self.invalidate_syntax();
        self.restore_folds(folds);
    }

    fn replace(&mut self, range: Range<usize>, value: &str) {
        self.core.replace_raw(range.clone(), value);
        self.after_replace(range, value.len());
    }

    fn invalidate_syntax(&mut self) {
        self.parsed = None;
        self.analysis = None;
        self.context = None;
        self.display = None;
        self.folds.clear();
        self.find.refresh(&self.core);
        self.preview_error = None;
        self.pointer.clear_press();
    }

    fn parse_if_needed(&mut self) {
        if self.parsed.is_none() {
            self.parsed = Some(parse_source(self.source()));
        }
    }

    fn set_caret(&mut self, caret: usize, extend: bool) {
        self.core.set_caret(caret, extend);
        self.completion = None;
    }

    fn select_bytes(&mut self, anchor: usize, caret: usize) {
        self.core.select_bytes(anchor, caret);
        self.completion = None;
    }

    fn request_completion(&mut self, automatic: bool) {
        self.selected = 0;
        self.parse_if_needed();
        self.completion = (self.core.composition.is_none() && self.core.selection().is_empty())
            .then(|| {
                expression_completion(
                    self.source(),
                    self.core.caret,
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
        let sel = self.core.selection();
        let src = self.source();
        let start = line_at(src, sel.start).start;
        let last = sel.end - usize::from(!sel.is_empty() && src[..sel.end].ends_with('\n'));
        let end = line_at(src, last).end;
        let lines: Vec<_> = src[start..end]
            .split('\n')
            .map(|line| {
                let body = line.trim_start_matches([' ', '\t']);
                (line, line.len() - body.len(), matches!(body, "" | "\r"))
            })
            .collect();
        let only_blank = lines.iter().all(|&(_, _, blank)| blank);
        let uncomment = !only_blank && lines.iter().all(|&(l, i, b)| b || l[i..].starts_with('#'));
        let cols = |b| if b == b'\t' { TAB_COLUMNS } else { 1 };
        let common = if uncomment {
            0
        } else {
            let min = lines
                .iter()
                .filter(|&&(_, _, blank)| only_blank || !blank)
                .map(|&(line, indent, _)| line[..indent].bytes().map(cols).sum::<usize>())
                .min()
                .unwrap_or(0);
            min - min % FormatOptions::EDITOR.indent_width
        };
        let (mut code, mut first, mut last) =
            (String::with_capacity(end - start), sel.start, sel.end);
        for (row, &(line, indent, blank)) in lines.iter().enumerate() {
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
                let mut width = 0;
                let offset = line[..indent]
                    .bytes()
                    .take_while(|&b| {
                        width += cols(b);
                        width <= common
                    })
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
            (first, last) = (track(first, true), track(last, sel.is_empty()));
            code.push_str(&line[..offset]);
            code.push_str(inserted);
            code.push_str(&line[offset + removed..]);
        }
        let before = self.core.snapshot();
        self.replace(start..end, &code);
        let (anchor, caret) = if before.anchor <= before.caret {
            (first, last)
        } else {
            (last, first)
        };
        self.select_bytes(anchor, caret);
        self.record(before);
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
    let start = source[..offset].rfind('\n').map_or(0, |i| i + 1);
    let end = source[offset..]
        .find('\n')
        .map_or(source.len(), |i| offset + i);
    start..end
}

pub(crate) fn is_word_char(ch: char) -> bool {
    ch == '_' || ch.is_alphanumeric()
}

fn identifier(grapheme: &str) -> bool {
    grapheme.chars().next().is_some_and(is_word_char)
}

fn diagnostic_range(source: &str, range: Range<usize>) -> Range<usize> {
    let mut start = source.floor_char_boundary(range.start);
    let mut end = source.floor_char_boundary(range.end).max(start);
    if start == end {
        if let Some(next) = source[start..].chars().next() {
            end += next.len_utf8();
        } else if let Some(prev) = source[..start].chars().next_back() {
            start -= prev.len_utf8();
        }
    }
    start..end
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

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
                .hover_at(source.rfind("score").unwrap() + 2, false)
                .unwrap()
                .signature
                .unwrap(),
            "fn score(amount: Number): Number"
        );
        assert!(
            editor
                .hover_at(source.find("wait").unwrap() + 1, false)
                .unwrap()
                .signature
                .unwrap()
                .contains("wait(duration")
        );
        assert_eq!(
            editor
                .hover_at(source.rfind("Center").unwrap(), false)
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
            let hover = editor.hover_at(source.find(at).unwrap(), false).unwrap();
            let signature = hover.signature.as_deref().unwrap();
            assert!(signature.starts_with(expected), "{signature}");
        }
    }

    #[test]
    fn hover_reports_diagnostics_at_utf16_offsets_and_clears_preview_errors_after_edits() {
        let source = "# 🌊\nlet badName = 1";
        let start = "# 🌊\nlet ".encode_utf16().count();
        let mut editor = EditorBuffer::script(source.into());
        let hover = editor.hover_at(start, false).unwrap();
        assert_eq!(hover.diagnostic.unwrap().severity, LintSeverity::Warning);
        editor.set_preview_error(Some((start + 6..start + 6, "Preview failed".into())));
        let hover = editor.hover_at(start + 6, false).unwrap();
        assert_eq!(hover.diagnostic.unwrap().message, "Preview failed");
        assert!(editor.hover_at(start + 7, false).is_none());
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
                candidates.iter().any(|c| c.name == expected),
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
                .position(|c| c.name == expected)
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
            .position(|c| c.name == "border-black")
            .unwrap();
        editor.accept_completion(index);
        assert_eq!(editor.source(), source.replace("border-bl", "border-black"));
    }
}
