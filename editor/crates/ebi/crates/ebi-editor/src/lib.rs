//! The expression editor’s buffer, history, and completion state shared by native and web hosts.
use std::{
    borrow::Cow,
    collections::{HashMap, VecDeque},
    ops::Range,
    sync::Arc,
};

use cursors::Edit;
use ebi_core::code::Language;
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
use nori_input::{Key, KeyboardEvent};
use unicode_segmentation::UnicodeSegmentation;

mod context;
mod cursors;
mod display;
mod external;
pub use external::CompletionEdit;
mod find;
mod pointer;
#[cfg(feature = "surface")]
pub mod surface;
pub mod web;
pub use context::{CaretHighlights, GutterLine, ScopeGuide};
pub use display::DisplayText;
pub use find::{FindAction, FindControl, FindFocus, FindOption, FindState};
pub use pointer::{PointerHit, PointerMove};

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
    fn from_key(input: KeyboardEvent) -> Option<Self> {
        find::shortcut(input).or_else(|| {
            if !input.modifiers.primary() || input.modifiers.alt {
                return None;
            }
            match input.key {
                Key::Character('[' | '{') => Some(Self::Fold),
                Key::Character(']' | '}') => Some(Self::Unfold),
                _ => None,
            }
        })
    }
}

#[derive(Clone)]
struct Text {
    group: Option<Arc<[String]>>,
    source: String,
    anchor: usize,
    caret: usize,
    secondary: Vec<cursors::Selection>,
}

pub(crate) struct Composition {
    before: Text,
    pub(crate) range: Range<usize>,
}

#[derive(Clone)]
pub struct DiagnosticMark {
    pub range: Range<usize>,
    pub bytes: Range<usize>,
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
    secondary: Vec<cursors::Selection>,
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
            secondary: Vec::new(),
            undo: VecDeque::new(),
            redo: Vec::new(),
            composition: None,
            revision: 0,
            dirty: false,
        }
    }

    fn snapshot(&self) -> Text {
        Text {
            group: None,
            source: self.source.clone(),
            anchor: self.anchor,
            caret: self.caret,
            secondary: self.secondary.clone(),
        }
    }

    fn restore(&mut self, text: Text) {
        (self.source, self.anchor, self.caret) = (text.source, text.anchor, text.caret);
        self.secondary = text.secondary;
        self.revision += 1;
    }

    pub(crate) fn selection(&self) -> Range<usize> {
        self.primary().range()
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
        self.secondary.clear();
        self.caret = caret;
        if !extend {
            self.anchor = caret;
        }
    }

    pub(crate) fn select_bytes(&mut self, anchor: usize, caret: usize) {
        self.secondary.clear();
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

    fn normalized_input<'a>(&self, value: &'a str) -> Cow<'a, str> {
        if self.single_line && value.contains(['\r', '\n']) {
            Cow::Owned(value.replace(['\r', '\n'], " "))
        } else {
            Cow::Borrowed(value)
        }
    }

    fn resolve_edit<'a>(
        &mut self,
        range: Option<Range<usize>>,
        value: &'a str,
    ) -> (Cow<'a, str>, Range<usize>, Text) {
        let value = self.normalized_input(value);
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
        self.secondary.clear();
        self.caret = range.start + value.len();
        self.anchor = self.caret;
        self.source.replace_range(range, value);
        self.revision += 1;
    }

    fn record(&mut self, previous: Text) -> bool {
        // Even a net-zero participant needs the same undo boundary as its peers.
        if previous.group.is_none() && self.source == previous.source {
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
            group: None,
            source,
            anchor: 0,
            caret: 0,
            secondary: Vec::new(),
        });
        true
    }

    fn take_text(&mut self) -> Text {
        Text {
            group: None,
            source: std::mem::take(&mut self.source),
            anchor: self.anchor,
            caret: self.caret,
            secondary: std::mem::take(&mut self.secondary),
        }
    }

    fn undo_or_redo(&mut self, undo: bool) -> bool {
        let next = if undo {
            self.undo.pop_back()
        } else {
            self.redo.pop()
        };
        let Some(next) = next else { return false };
        let mut current = self.take_text();
        current.group = next.group.clone();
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompletionTrigger {
    Automatic,
    Manual,
}

enum CompletionState {
    Pending(CompletionTrigger),
    InFlight,
    Ready(Completion),
}

struct Syntax {
    ebi: Option<Recovery>,
    highlights: Vec<Highlight>,
}

impl Syntax {
    fn markup(&self) -> &[ebi_lang::parser::MarkupOpening] {
        self.ebi.as_ref().map_or(&[], |r| r.markup.as_slice())
    }
}

pub struct EditorBuffer {
    pub(crate) core: TextCore,
    word_wrap: bool,
    names: Vec<String>,
    language: Language,
    completion: Option<CompletionState>,
    pub(crate) completion_scope: CompletionScope,
    selected: usize,
    focused: bool,
    parsed: Option<Syntax>,
    analysis: Option<display::SourceAnalysis>,
    context: Option<context::Context>,
    display: Option<DisplayText>,
    folds: Vec<Range<usize>>,
    find: find::Find,
    external: external::External,
    preview_error: Option<DiagnosticMark>,
    pending_source: Option<String>,
    pub(crate) pointer: pointer::SelectionGesture,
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
            language: Language::Ebi,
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
            external: Default::default(),
            preview_error: None,
            pending_source: None,
            pointer: pointer::SelectionGesture::default(),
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
    pub fn selection_bytes(&self) -> Range<usize> {
        self.core.selection()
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
        let text = self.core.clipboard_text();
        if text.is_empty() {
            return Ok(false);
        }
        write(&text)?;
        if cut {
            self.insert("");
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
        if self.has_secondary() {
            self.edit_many(|buffer| buffer.typed_edit(character, value));
            return;
        }
        if self.language == Language::Ebi && character == '>' && selection.is_empty() {
            let before = self.core.snapshot();
            self.replace(selection, value);
            let mut cursor = self.core.caret;
            self.parse_if_needed();
            let openings = self.parsed.as_ref().expect("editor syntax").markup();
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
        let edit = self.typed_edit(character, value);
        let start = edit.range.start;
        if self.source()[edit.range.clone()] == *edit.text {
            self.set_caret(start + edit.selected.end, false);
            return;
        }
        self.commit_replace(edit.range, &edit.text);
        self.core
            .select_bytes(start + edit.selected.start, start + edit.selected.end);
        self.request_completion(true);
    }

    fn typed_edit<'a>(&self, character: char, value: &'a str) -> Edit<'a> {
        let selection = self.core.selection();
        let after = self.source()[selection.end..].chars().next();
        if selection.is_empty()
            && matches!(character, ')' | ']' | '}' | '\'' | '"')
            && after == Some(character)
        {
            return Edit::insert(selection.start..selection.end + value.len(), value);
        }
        let Some(close) = closing_delimiter(character).filter(|_| {
            !selection.is_empty() || after.is_none_or(|a| a.is_whitespace() || ")]}".contains(a))
        }) else {
            return Edit::insert(selection, value);
        };
        Edit {
            selected: value.len()..value.len() + selection.len(),
            range: selection,
            text: Cow::Owned(format!("{character}{}{close}", self.selected_text())),
        }
    }

    pub fn replace_utf16(&mut self, range: Option<Range<usize>>, value: &str) {
        if self.has_secondary() && range.is_none() {
            self.insert_many(value);
            return;
        }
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
        if matches!(command, Dismiss) && self.completion.take().is_some() {
            return true;
        }
        if self.snippet_command(command, extend) {
            return true;
        }
        if let Some(CompletionState::Ready(choice)) = &self.completion {
            match command {
                Up | Down if !extend => {
                    let count = choice.candidates.len().max(1);
                    self.select_completion(
                        (self.selected + if matches!(command, Up) { count - 1 } else { 1 }) % count,
                    );
                    return true;
                }
                Newline | Tab if !extend => {
                    self.accept_completion(self.selected);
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
            Format if self.language == Language::Ebi => self.format_buffer(),
            Format => return false,
            Dismiss if self.has_secondary() => self.core.secondary.clear(),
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
                if self.has_secondary() {
                    self.edit_many(|buffer| Edit::insert(buffer.deletion(forward, by_word), ""));
                    return true;
                }
                let range = self.deletion(forward, by_word);
                self.commit_replace(range, "");
                self.request_completion(true);
            }
            Newline => self.newline(),
            Tab => self.insert(&FormatOptions::EDITOR.indentation(1)),
            ToggleComment => return self.line_comment(None),
        }
        true
    }

    pub fn shortcut(&mut self, input: KeyboardEvent) -> bool {
        Command::from_key(input).is_some_and(|cmd| {
            self.command(cmd, false, false, None);
            true
        })
    }

    fn deletion(&self, forward: bool, by_word: bool) -> Range<usize> {
        let sel = self.core.selection();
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
        range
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
            group: None,
            source: formatted,
            anchor,
            caret,
            secondary: Vec::new(),
        });
        self.invalidate_syntax();
        self.record(previous);
    }

    fn newline(&mut self) {
        self.parse_if_needed();
        if self.has_secondary() {
            self.edit_many(|buffer| {
                let edit = buffer.newline_at_cursor();
                let caret = edit.caret - edit.range.start;
                Edit {
                    range: edit.range,
                    text: Cow::Owned(edit.text),
                    selected: caret..caret,
                }
            });
            return;
        }
        let edit = self.newline_at_cursor();
        self.commit_replace(edit.range, &edit.text);
        self.set_caret(edit.caret, false);
    }

    fn newline_at_cursor(&self) -> ebi_lang::formatter::NewlineEdit {
        let syntax = self.parsed.as_ref().expect("parsed editor source");
        newline_edit(
            self.source(),
            self.core.selection(),
            syntax.markup(),
            &syntax.highlights,
            FormatOptions::EDITOR,
        )
    }

    pub fn diagnostics(&mut self) -> impl Iterator<Item = &DiagnosticMark> {
        self.display();
        self.cached_diagnostics()
    }

    fn cached_diagnostics(&self) -> impl Iterator<Item = &DiagnosticMark> {
        self.display
            .as_ref()
            .expect("editor display")
            .diagnostics
            .iter()
            .chain(self.preview_error.iter())
            .chain(self.external.diagnostics.iter())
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
        if self.completion().is_some() || self.pointer.active() {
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
        let syntax = self.parsed.as_ref()?;
        let (signature, documentation) = syntax
            .ebi
            .as_ref()
            .and_then(|r| function_hover(self.source(), r, &syntax.highlights, byte))
            .map_or((None, ""), |(s, d)| (Some(s), d));
        let diagnostic = self
            .cached_diagnostics()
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

    pub fn dismiss_completion(&mut self) {
        self.completion = None;
        self.set_completion_edits(Vec::new());
    }

    pub fn select_completion(&mut self, index: usize) {
        if let Some((choices, _)) = self.completion()
            && index < choices.len()
        {
            self.selected = index;
            self.external.deferred = None;
        }
    }

    pub fn completion(&self) -> Option<(&[CompletionCandidate], usize)> {
        let CompletionState::Ready(c) = self.completion.as_ref()? else {
            return None;
        };
        Some((&c.candidates, self.selected))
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

    fn update_folds(&mut self, range: &Range<usize>, value_len: usize) {
        self.folds.retain_mut(|fold| {
            if range.end <= fold.start {
                let shift = |o: usize| o - range.len() + value_len;
                *fold = shift(fold.start)..shift(fold.end);
                true
            } else {
                range.start >= fold.end
            }
        });
    }

    fn after_replace(&mut self, range: Range<usize>, value_len: usize) {
        self.update_folds(&range, value_len);
        let mut snippet = std::mem::take(&mut self.external.snippet);
        snippet.adjust(self, &range, value_len);
        let folds = std::mem::take(&mut self.folds);
        self.invalidate_syntax();
        self.external.snippet = snippet;
        self.restore_folds(folds);
    }

    fn replace(&mut self, range: Range<usize>, value: &str) {
        self.core.replace_raw(range.clone(), value);
        self.after_replace(range, value.len());
    }

    fn invalidate_syntax(&mut self) {
        self.completion = None;
        self.parsed = None;
        self.analysis = None;
        self.context = None;
        self.display = None;
        self.folds.clear();
        self.find.refresh(&self.core);
        self.external = Default::default();
        self.preview_error = None;
        self.pointer.clear_press();
    }

    fn parse_if_needed(&mut self) {
        if self.parsed.is_some() {
            return;
        }
        self.parsed = Some(self.syntax(self.source(), "editor"));
    }

    fn syntax(&self, source: &str, _scope: &str) -> Syntax {
        #[cfg(feature = "surface")]
        if self.language != Language::Ebi {
            use ebi_core::code::{Document, normalize_highlights};
            let path = format!("{_scope}-{}", self.core.identity);
            let highlights = Document::source_shared(&path, source.into(), self.language)
                .and_then(ebi_data::code::parse)
                .map(|doc| normalize_highlights(&doc.highlights, source))
                // Syntax limits must not prevent editing a large or incomplete document.
                .unwrap_or_default();
            return Syntax {
                ebi: None,
                highlights,
            };
        }
        let (recovery, highlights) = parse_source(source);
        Syntax {
            ebi: Some(recovery),
            highlights,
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
        self.completion = None;
        self.selected = 0;
        if self.has_secondary()
            || self.core.composition.is_some()
            || !self.core.selection().is_empty()
        {
            return;
        }
        if self.language != Language::Ebi {
            let trigger = if automatic {
                if !self.source()[..self.core.caret]
                    .ends_with(|c: char| c.is_alphanumeric() || matches!(c, '_' | '$' | '.' | ':'))
                {
                    return;
                }
                CompletionTrigger::Automatic
            } else {
                CompletionTrigger::Manual
            };
            self.completion = Some(CompletionState::Pending(trigger));
            return;
        }
        self.parse_if_needed();
        let syntax = self.parsed.as_ref().expect("editor syntax");
        self.completion = expression_completion(
            self.source(),
            self.core.caret,
            self.names.iter().map(String::as_str),
            automatic,
            self.completion_scope,
            syntax
                .ebi
                .as_ref()
                .map(|r| (r, syntax.highlights.as_slice())),
        )
        .map(CompletionState::Ready);
    }

    /// Take this input position's request once. Moving, editing, or dismissing
    /// cancels it, even if the response is already on its way.
    pub fn take_completion_request(&mut self) -> Option<CompletionTrigger> {
        let Some(CompletionState::Pending(trigger)) = self.completion else {
            return None;
        };
        self.completion = Some(CompletionState::InFlight);
        Some(trigger)
    }

    /// The host must discard superseded responses. The replacement is in UTF-8 bytes.
    pub fn set_completions(&mut self, replacement: Range<usize>, choices: Vec<String>) -> bool {
        if !matches!(self.completion, Some(CompletionState::InFlight)) {
            return false;
        }
        self.completion = None;
        if choices.is_empty()
            || self.source().get(replacement.clone()).is_none()
            || !(replacement.start..=replacement.end).contains(&self.core.caret)
        {
            return false;
        }
        self.set_completion_edits(Vec::new());
        self.completion = Some(CompletionState::Ready(Completion {
            replacement,
            candidates: choices
                .into_iter()
                .map(|name| CompletionCandidate {
                    name,
                    kind: ebi_lang::editing::CompletionKind::Variable,
                })
                .collect(),
        }));
        true
    }

    pub fn accept_completion(&mut self, index: usize) {
        if self.completion().is_some() && self.accept_external(index) {
            return;
        }
        let Some(CompletionState::Ready(completion)) = self.completion.take() else {
            return;
        };
        let Some(candidate) = completion.candidates.get(index) else {
            return;
        };
        self.commit_replace(completion.replacement, &candidate.name);
    }

    fn line_comment(&mut self, remove: Option<bool>) -> bool {
        let prefix = match self.language {
            Language::Ebi | Language::Python | Language::Bash | Language::Yaml | Language::Toml => {
                "# "
            }
            Language::Sql => "-- ",
            Language::Json | Language::Auto | Language::Plain => return false,
            _ => "// ",
        };

        let marker = prefix.trim_end();
        const TAB_COLUMNS: usize = 4;
        let src = self.source();
        let mut lines: Vec<_> = self
            .core
            .selections()
            .flat_map(|sel| {
                let r = selected_lines(src, sel.range());
                let mut pos = r.start;
                src[r].split('\n').map(move |line| {
                    let start = pos;
                    pos += line.len() + 1;
                    let body = line.trim_start_matches([' ', '\t']);
                    (
                        start,
                        line,
                        line.len() - body.len(),
                        matches!(body, "" | "\r"),
                    )
                })
            })
            .collect();
        lines.sort_unstable_by_key(|row| row.0);
        lines.dedup_by_key(|row| row.0);
        let only_blank = lines.iter().all(|&(_, _, _, blank)| blank);
        let uncomment = remove.unwrap_or_else(|| {
            !only_blank
                && lines
                    .iter()
                    .all(|&(_, l, i, b)| b || l[i..].starts_with(marker))
        });
        let cols = |b| if b == b'\t' { TAB_COLUMNS } else { 1 };
        let common = if uncomment {
            0
        } else {
            let min = lines
                .iter()
                .filter(|&&(_, _, _, blank)| only_blank || !blank)
                .map(|&(_, line, indent, _)| line[..indent].bytes().map(cols).sum::<usize>())
                .min()
                .unwrap_or(0);
            min - min % FormatOptions::EDITOR.indent_width
        };
        let mut edits = Vec::new();
        for (start, line, indent, blank) in lines {
            if blank && !only_blank || uncomment && !line[indent..].starts_with(marker) {
                continue;
            }
            let (offset, removed, inserted) = if uncomment {
                (
                    indent,
                    marker.len() + usize::from(line[indent..].starts_with(prefix)),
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
                (offset, 0, prefix)
            };
            let at = start + offset;
            edits.push((at..at + removed, inserted.to_owned()));
        }
        self.apply_edits(edits).expect("disjoint comment markers");
        true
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

fn selected_lines(source: &str, range: Range<usize>) -> Range<usize> {
    let last = range.end - usize::from(!range.is_empty() && source[..range.end].ends_with('\n'));
    line_at(source, range.start).start..line_at(source, last).end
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
                .diagnostics()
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
        expression.command(crate::web::command("format").unwrap(), false, false, None);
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
