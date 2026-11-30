//! One editable expression buffer, renderer, and completion interaction for every host.
use std::ops::Range;

use sanim_lang::{
    core::code::Highlight,
    editing::{Completion, expression_completion, parse_source},
    parser::Recovery,
};
use unicode_segmentation::UnicodeSegmentation;

pub use skia_safe::ColorType;

mod paint;
use paint::Layout;

const INDENT: &str = "  ";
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
    Undo,
    Redo,
    Complete,
    Dismiss,
    ToggleComment,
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

pub struct Editor {
    text: Text,
    names: Vec<String>,
    completion: Option<Completion>,
    selected: usize,
    undo: Vec<Text>,
    redo: Vec<Text>,
    composition: Option<Composition>,
    focused: bool,
    scroll: f32,
    layout: Option<Layout>,
    parsed: Option<(Recovery, Vec<Highlight>)>,
    width: f32,
    height: f32,
    dark: bool,
    dirty: bool,
    pending_source: Option<String>,
}

impl Editor {
    pub fn new(source: String, names: Vec<String>) -> Self {
        Self {
            text: Text {
                source,
                anchor: 0,
                caret: 0,
            },
            names,
            completion: None,
            selected: 0,
            undo: Vec::new(),
            redo: Vec::new(),
            composition: None,
            focused: false,
            scroll: 0.0,
            layout: None,
            parsed: None,
            width: 0.0,
            height: 0.0,
            dark: false,
            dirty: false,
            pending_source: None,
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
            self.invalidate_layout();
            self.scroll = 0.0;
        }
    }

    pub fn changed(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }

    pub fn focus(&mut self, focused: bool) {
        if !focused {
            self.commit_composition();
            self.completion = None;
        }
        self.focused = focused;
        if !focused && let Some(source) = self.pending_source.take() {
            self.synchronize(source);
        }
    }

    pub fn anchor_utf16(&self) -> usize {
        utf16_at_byte(self.source(), self.text.anchor)
    }
    pub fn caret_utf16(&self) -> usize {
        utf16_at_byte(self.source(), self.text.caret)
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
        self.completion = None;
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
        self.reveal_caret();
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
            self.invalidate_layout();
        }
    }

    pub fn command(&mut self, command: Command, extend: bool, by_word: bool) -> bool {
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
                    self.invalidate_layout();
                    self.reveal_caret();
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
                let rect = self.caret_rect();
                let step = if matches!(command, Up) {
                    -rect.height()
                } else {
                    rect.height()
                };
                let caret = self.offset_at(rect.left, rect.center_y() + step);
                self.set_caret(caret, extend);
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
            Newline => {
                let line = self.line();
                let head = &self.source()[line.start..self.text.caret];
                let indent = head.len() - head.trim_start_matches([' ', '\t']).len();
                let indent = &head[..indent];
                let mut value = format!("\n{indent}");
                let open = head
                    .trim_end()
                    .chars()
                    .next_back()
                    .filter(|ch| "([{".contains(*ch));
                if open.is_some() {
                    value.push_str(INDENT);
                }
                let caret = self.text.caret + value.len();
                let closing = self.source()[self.text.caret..].chars().next();
                let split_pair = self.text.selection().is_empty()
                    && open
                        .and_then(closing_delimiter)
                        .is_some_and(|close| Some(close) == closing);
                if split_pair {
                    value.push('\n');
                    value.push_str(indent);
                }
                self.insert(&value);
                if split_pair {
                    self.set_caret(caret, false);
                }
            }
            Tab => self.insert(INDENT),
            ToggleComment => self.toggle_comment(),
        }
        true
    }

    pub fn offset_at_utf16(&mut self, x: f32, y: f32) -> usize {
        let byte = self.offset_at(x, y);
        utf16_at_byte(self.source(), byte)
    }

    pub fn select_word_at(&mut self, x: f32, y: f32) {
        let offset = self.offset_at(x, y);
        let word = self
            .source()
            .unicode_word_indices()
            .find_map(|(start, word)| {
                let end = start + word.len();
                (start <= offset && offset <= end).then_some(start..end)
            })
            .unwrap_or(offset..offset);
        self.text.anchor = word.start;
        self.set_caret(word.end, true);
    }

    pub fn pointer(&mut self, x: f32, y: f32, extend: bool) {
        if !extend && let Some(index) = self.completion_at(x, y) {
            self.accept_completion(index);
        } else {
            let caret = self.offset_at(x, y);
            self.set_caret(caret, extend);
        }
    }

    pub fn scroll(&mut self, delta: f32) -> bool {
        let height = self.layout().paragraph.height();
        let previous = self.scroll;
        self.scroll =
            (self.scroll + delta).clamp(0.0, (height + paint::INSET * 2.0 - self.height).max(0.0));
        previous != self.scroll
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
        self.invalidate_layout();
        self.reveal_caret();
    }

    fn invalidate_layout(&mut self) {
        self.layout = None;
        self.parsed = None;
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
        self.reveal_caret();
    }

    fn line(&self) -> Range<usize> {
        let cursor = self.text.caret;
        let start = self.source()[..cursor]
            .rfind('\n')
            .map_or(0, |start| start + 1);
        let end = self.source()[cursor..]
            .find('\n')
            .map_or(self.source().len(), |end| cursor + end);
        start..end
    }

    fn neighbor(&self, forward: bool, by_word: bool) -> usize {
        let cursor = self.text.caret;
        let source = self.source();
        if by_word {
            if forward {
                source
                    .unicode_word_indices()
                    .find_map(|(start, word)| {
                        let end = start + word.len();
                        (end > cursor).then_some(end)
                    })
                    .unwrap_or(source.len())
            } else {
                source
                    .unicode_word_indices()
                    .take_while(|(start, _)| *start < cursor)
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
                self.parsed
                    .as_ref()
                    .map(|(recovery, highlights)| (recovery, highlights.as_slice())),
            )
        } else {
            None
        };
    }

    fn accept_completion(&mut self, index: usize) {
        let Some(completion) = self.completion.take() else {
            return;
        };
        let Some(name) = completion.candidates.get(index) else {
            return;
        };
        let before = self.text.clone();
        self.replace(completion.replacement, name);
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
    fn completion_and_ime_edits_share_the_buffer_and_undo_history() {
        let mut editor = Editor::new("duratno".into(), vec!["duration".into()]);
        editor.select_utf16(5, 5);
        editor.command(Command::Complete, false, false);
        editor.command(Command::Tab, false, false);
        assert_eq!(editor.source(), "duration");
        assert!(editor.changed());
        editor.select_utf16(0, 8);
        editor.compose_utf16(None, "😀", 2..2);
        assert_eq!(editor.selection_utf16(), 2..2);
        assert!(!editor.changed());
        editor.replace_utf16(None, "猫");
        assert!(editor.changed());
        assert_eq!(editor.source(), "猫");
        editor.command(Command::Undo, false, false);
        assert_eq!(editor.source(), "duration");
    }

    #[test]
    fn typing_pairs_and_indents_a_sanim_block() {
        let mut editor = Editor::new("if true ".into(), Vec::new());
        editor.select_utf16(8, 8);
        editor.type_text("{");
        assert_eq!(editor.source(), "if true {}");
        editor.command(Command::Newline, false, false);
        assert_eq!(editor.source(), "if true {\n  \n}");
        assert_eq!(editor.selection_utf16(), 12..12);
    }

    #[test]
    fn remote_source_waits_until_focus_leaves_unless_local_typing_wins() {
        let mut editor = Editor::new("time".into(), Vec::new());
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
        let mut editor = Editor::new("offset".into(), Vec::new());
        editor.select_utf16(1, 5);
        editor.compose_utf16(None, "x", 1..1);
        editor.cancel_composition();
        assert_eq!(editor.source(), "offset");
        assert_eq!(editor.selection_utf16(), 1..5);
        assert!(!editor.changed());
    }
}
