//! The focused editor owns its transient language UI. Hosts own the server and clipboard.
use super::*;
use crate::{
    TextField,
    lsp::{Action, Event, LanguageServer, Signature},
    text_entry::{Movement, TextEntry},
};
use ebi_editor::{
    LintSeverity,
    surface::{CompletionPopup, InputStamp},
};
use std::ops::Range;

#[derive(Clone, Copy)]
pub enum Tool {
    Definition,
    References,
    Rename,
    Fix,
    Format,
    FormatSelection,
    Suggest,
    Signature,
    NextProblem,
    PreviousProblem,
    Problems,
    Symbols,
    Line,
    Peek,
    Hover,
    SelectNext,
    Files,
}
pub const fn shortcut(mac: &'static str, other: &'static str) -> &'static str {
    if cfg!(target_os = "macos") {
        mac
    } else {
        other
    }
}

const TOOLS: &[(Tool, &str, &str)] = &[
    (Tool::Definition, "Go to Definition", "F12"),
    (
        Tool::References,
        "Find All References",
        shortcut("⇧F12", "Shift+F12"),
    ),
    (Tool::Rename, "Rename Symbol", "F2"),
    (Tool::Fix, "Quick Fix", shortcut("⌘.", "Ctrl+.")),
    (
        Tool::Format,
        "Format Document",
        shortcut("⇧⌥F", "Shift+Alt+F"),
    ),
    (
        Tool::Signature,
        "Parameter Hints",
        shortcut("⇧⌘Space", "Ctrl+Shift+Space"),
    ),
    (Tool::NextProblem, "Next Problem", "F8"),
    (
        Tool::Problems,
        "Show Problems",
        shortcut("⇧⌘M", "Ctrl+Shift+M"),
    ),
    (
        Tool::Symbols,
        "Go to Symbol",
        shortcut("⇧⌘O", "Ctrl+Shift+O"),
    ),
    (Tool::Line, "Go to Line", shortcut("⌃G", "Ctrl+G")),
    (Tool::Peek, "Peek Definition", shortcut("⌥F12", "Alt+F12")),
    (
        Tool::Hover,
        "Show Hover",
        shortcut("⌘K ⌘I", "Ctrl+K Ctrl+I"),
    ),
    (
        Tool::SelectNext,
        "Select Next Occurrence",
        shortcut("⌘D", "Ctrl+D"),
    ),
    (Tool::Files, "Go to File", shortcut("⌘P", "Ctrl+P")),
    (
        Tool::PreviousProblem,
        "Previous Problem",
        shortcut("⇧F8", "Shift+F8"),
    ),
    (
        Tool::FormatSelection,
        "Format Selection",
        shortcut("⌘K ⌘F", "Ctrl+K Ctrl+F"),
    ),
    (
        Tool::Suggest,
        "Trigger Suggest",
        shortcut("⌘I", "Ctrl+Space"),
    ),
];

struct Target {
    label: String,
    uri: String,
    range: Option<Range<usize>>,
}

enum Panel {
    Targets(Vec<Target>),
    Tools,
    Prompt(Tool, Box<TextEntry>),
    Fixes(Vec<String>),
    Locations(Vec<(String, Range<usize>)>),
    Message(String),
}

impl Panel {
    fn len(&self) -> usize {
        match self {
            Self::Tools => TOOLS.len(),
            Self::Locations(rows) => rows.len(),
            Self::Targets(rows) => rows.len(),
            Self::Fixes(rows) => rows.len(),
            _ => 1,
        }
    }
}

#[derive(Default)]
pub(super) struct Assistance {
    panel: Option<Panel>,
    stamp: Option<InputStamp>,
    pub(super) cycle: isize,
    pub(super) pinned: Option<usize>,
    pub(super) peek: Option<crate::lsp::Location>,
    pub(super) history: Option<bool>,
    target: Option<Target>,
    files: bool,
    cycle_file: Option<bool>,
    pub(super) chord: bool,
    pub(super) hints: hints::Hints,
    pub(super) bulb: Option<(Rect, InputStamp)>,
    pub(super) dismissed_hover: Option<Vec2>,
    pub(super) quick_fix: Option<(Rect, usize)>,
    filter: String,
    indices: Vec<usize>,
    selected: usize,
    popup: Option<CompletionPopup>,
    activate: bool,
    pub(super) connected: bool,
    dismiss: bool,
    request: Option<Action>,
    pub(super) signature: Option<Signature>,
}

impl Assistance {
    pub(super) fn dismissed(connected: bool) -> Self {
        Self {
            connected,
            dismiss: true,
            ..Default::default()
        }
    }

    pub(super) fn filtering(&self) -> bool {
        matches!(
            self.panel,
            Some(Panel::Tools | Panel::Fixes(_) | Panel::Locations(_) | Panel::Targets(_))
        )
    }

    /// Keyboard input, paste and committed IME text share one filter.
    pub(super) fn filter_input(&mut self, text: Option<&str>) -> bool {
        if !self.filtering() {
            return false;
        }
        let panel = self.panel.as_ref().unwrap();
        if let Some(text) = text {
            self.filter.extend(text.chars().filter(|c| !c.is_control()));
        } else {
            self.filter.pop();
        }
        let query = self.filter.to_lowercase();
        let mut filtered: Vec<_> = (0..panel.len())
            .filter_map(|i| {
                let name = match panel {
                    Panel::Tools => TOOLS[i].1,
                    Panel::Fixes(labels) => &labels[i],
                    Panel::Locations(rows) => &rows[i].0,
                    Panel::Targets(rows) => &rows[i].label,
                    _ => unreachable!(),
                };
                crate::lsp::match_rank(name, &query).map(|rank| (rank, i))
            })
            .collect();
        filtered.sort_unstable();
        self.indices = filtered.into_iter().map(|(_, i)| i).collect();
        self.selected = 0;
        self.popup = None;
        true
    }

    fn show(&mut self, editor: &Editor, mut panel: Panel) {
        // Filter the same line labels that are painted, without rescanning on every frame.
        if let Panel::Locations(rows) = &mut panel {
            let source = editor.source();
            let starts: Vec<_> = std::iter::once(0)
                .chain(source.match_indices('\n').map(|(i, _)| i + 1))
                .collect();
            for (label, range) in rows {
                let line = starts.partition_point(|&at| at <= range.start);
                let text = if label.is_empty() {
                    &source[starts[line - 1]..]
                } else {
                    label.as_str()
                };
                *label = format!(
                    "{line}    {}",
                    text.lines().next().unwrap_or_default().trim()
                );
            }
        }
        self.stamp = editor.input_stamp();
        self.pinned = None;
        self.peek = None;
        self.filter.clear();
        self.indices = (0..panel.len()).collect();
        self.panel = Some(panel);
        self.selected = 0;
        self.popup = None;
        self.activate = false;
    }
    fn invalidate(&mut self, editor: &Editor) {
        if self.stamp.is_some() && self.stamp != editor.input_stamp() {
            self.panel = None;
            self.popup = None;
            self.activate = false;
            self.request = None;
            self.target = None;
            self.stamp = None;
            self.pinned = None;
            self.peek = None;
        }
    }
    pub(super) fn contains(&self, point: Vec2) -> bool {
        self.popup.is_some_and(|p| p.bounds.contains(point))
            || self.hints.contains(point)
            || self.bulb.is_some_and(|(rect, _)| rect.contains(point))
    }
    pub(super) fn pointer(&mut self, point: Vec2, phase: TouchPhase) -> bool {
        if phase != TouchPhase::Begin {
            return false;
        }
        if let Some(p) = self.popup
            && p.bounds.contains(point)
        {
            if let Some(Panel::Prompt(_, entry)) = &mut self.panel {
                entry.press(p.rows, point, 1, false);
                entry.release();
            } else if p.rows.contains(point) && point.y < p.rows.bottom() {
                self.selected = p.first + ((point.y - p.rows.top()) / p.row_height) as usize;
                self.activate = true;
            }
            return true;
        }
        self.panel = None;
        self.popup = None;
        false
    }
}

impl CodeEditor {
    pub(super) fn popup_pointer(&mut self, input: PointerInput, phase: TouchPhase) -> bool {
        let point = input.sample.position;
        if phase == TouchPhase::Begin {
            self.assistance.chord = false;
            self.assistance.invalidate(&self.editor);
        }
        if phase == TouchPhase::Begin
            && let Some((rect, stamp)) = self.assistance.bulb
            && rect.contains(point)
            && Some(stamp) == self.editor.input_stamp()
        {
            self.run_tool(Tool::Fix);
            return true;
        }
        if phase == TouchPhase::Begin && self.assistance.hints.contains(point) {
            if let Some((rect, byte)) = self.assistance.quick_fix
                && rect.contains(point)
                && self.editor.source().is_char_boundary(byte)
            {
                self.go_to(byte..byte);
                self.run_tool(Tool::Fix);
            }
            return true;
        }
        if self.assistance.pointer(point, phase) {
            return true;
        }
        if phase == TouchPhase::Begin
            && input.modifiers.primary()
            && !input.modifiers.alt
            && self.assistance.connected
            && let Some(byte) = self.editor.source_glyph(point)
        {
            self.go_to(byte..byte);
            self.run_tool(Tool::Definition);
            return true;
        }
        false
    }

    pub(super) fn scroll_assistance(
        &mut self,
        point: Vec2,
        event: &nori_input::scroll::ScrollEvent,
        delta: f32,
    ) -> bool {
        let a = &mut self.assistance;
        if let Some(hint) = a.hints.at_mut(point) {
            if matches!(event, nori_input::scroll::ScrollEvent::Delta(_)) {
                hint.offset = (hint.offset + delta).clamp(0., hint.limit);
            }
            return true;
        }
        if let Some(p) = &mut a.popup
            && p.bounds.contains(point)
            && !a.indices.is_empty()
        {
            a.selected = scroll_choice(
                event,
                delta,
                &mut self.menu_scroll,
                p,
                a.selected,
                a.indices.len(),
            );
            return true;
        }
        false
    }

    /// Hosts may also use a toolbar button to expose the language commands.
    pub fn code_tools(&mut self) {
        self.focus(true);
        self.editor.dismiss_completion();
        self.assistance.dismiss = true;
        self.assistance.request = None;
        self.assistance.signature = None;
        self.assistance.show(&self.editor, Panel::Tools);
    }

    /// Clipboard and IME commands target the active rename or line-number field.
    pub fn prompt_entry(&mut self) -> Option<&mut TextEntry> {
        match &mut self.assistance.panel {
            Some(Panel::Prompt(_, entry)) => Some(entry),
            _ => None,
        }
    }

    fn go_to(&mut self, range: Range<usize>) {
        let src = self.editor.source();
        self.editor.select_utf16(
            utf16_at_byte(src, range.start),
            utf16_at_byte(src, range.end),
        );
    }

    /// Use the same language actions, titles and key equivalents as the palette.
    pub fn context_tools(&self) -> impl Iterator<Item = (Tool, &'static str, &'static str)> {
        let selection = !self.editor.selected_text().is_empty();
        TOOLS.iter().copied().filter(move |(tool, ..)| match tool {
            Tool::Definition | Tool::References | Tool::Rename | Tool::Fix | Tool::Hover => true,
            Tool::FormatSelection => selection,
            Tool::Format => !selection,
            _ => false,
        })
    }

    pub fn run_tool(&mut self, tool: Tool) {
        if !matches!(tool, Tool::Hover) {
            self.editor.dismiss_completion();
            self.assistance.signature = None;
            self.assistance.dismiss = true;
        }
        self.assistance.panel = None;
        self.assistance.popup = None;
        self.assistance.pinned = None;
        self.assistance.peek = None;
        self.assistance.stamp = self.editor.input_stamp();
        self.assistance.request = None;
        self.assistance.request = Some(match tool {
            Tool::Peek => Action::Peek,
            Tool::Symbols => Action::Symbols,
            Tool::Hover => {
                self.assistance.pinned = Some(self.editor.caret_word().start);
                return;
            }
            Tool::Definition => Action::Definition,
            Tool::References => Action::References,
            Tool::Fix => Action::QuickFixes,
            Tool::Format => Action::Format,
            Tool::FormatSelection => Action::FormatSelection,
            Tool::Suggest => {
                self.editor.command(Command::Complete, false, false);
                return;
            }
            Tool::Signature => Action::Signature,
            Tool::Rename | Tool::Line => {
                let mut entry = TextEntry::new(if matches!(tool, Tool::Rename) {
                    self.editor.source()[self.editor.caret_word()].to_owned()
                } else {
                    String::new()
                });
                entry.select_all();
                self.assistance
                    .show(&self.editor, Panel::Prompt(tool, Box::new(entry)));
                return;
            }
            Tool::NextProblem | Tool::PreviousProblem | Tool::Problems => {
                let at = self.editor.selection_bytes().start;
                let mut rows: Vec<_> = self
                    .editor
                    .diagnostics()
                    .map(|d| (d.message.clone(), d.bytes.clone()))
                    .collect();
                rows.sort_by_key(|(_, r)| r.start);
                if rows.is_empty() {
                    self.assistance
                        .show(&self.editor, Panel::Message("No problems found".into()));
                } else if matches!(tool, Tool::Problems) {
                    self.assistance.show(&self.editor, Panel::Locations(rows));
                } else {
                    let index = if matches!(tool, Tool::PreviousProblem) {
                        rows.iter()
                            .rposition(|(_, r)| r.start < at)
                            .unwrap_or(rows.len() - 1)
                    } else {
                        rows.iter().position(|(_, r)| r.start > at).unwrap_or(0)
                    };
                    let range = &rows[index].1;
                    self.go_to(range.clone());
                    self.assistance.stamp = self.editor.input_stamp();
                    self.assistance.pinned = Some(range.start);
                }
                return;
            }
            Tool::Files => {
                self.assistance.files = true;
                return;
            }
            Tool::SelectNext => {
                self.editor.select_next_occurrence();
                return;
            }
        });
    }

    fn accept_panel(&mut self) {
        let a = &mut self.assistance;
        a.popup = None;
        let Some(&i) = a.indices.get(a.selected) else {
            return;
        };
        match a.panel.take() {
            Some(Panel::Tools) => self.run_tool(TOOLS[i].0),
            Some(Panel::Targets(mut rows)) => a.target = Some(rows.swap_remove(i)),
            Some(Panel::Locations(rows)) => self.go_to(rows[i].1.clone()),
            Some(Panel::Fixes(_)) => a.request = Some(Action::QuickFix(i)),
            Some(Panel::Prompt(Tool::Line, entry)) => {
                let mut parts = entry.text().trim().split(':');
                let line = parts
                    .next()
                    .and_then(|v| v.parse::<usize>().ok())
                    .unwrap_or(0);
                let column = parts
                    .next()
                    .and_then(|v| v.parse::<usize>().ok())
                    .unwrap_or(1);
                let src = self.editor.source();
                if line == 0 {
                    return;
                }
                let start = if line == 1 {
                    0
                } else {
                    src.match_indices('\n')
                        .nth(line - 2)
                        .map_or(src.len(), |(i, _)| i + 1)
                };
                let row = src[start..].split('\n').next().unwrap();
                let at = start
                    + ebi_editor::byte_at_utf16(
                        row,
                        column.saturating_sub(1).min(row.encode_utf16().count()),
                    );
                self.go_to(at..at);
            }
            Some(Panel::Prompt(_, entry)) if !entry.text().trim().is_empty() => {
                a.request = Some(Action::Rename(entry.text().trim().to_owned()))
            }
            _ => {}
        }
    }

    /// Call before normal key dispatch on hosts using a language server.
    pub fn language_key(&mut self, key: KeyboardEvent, text: Option<&str>) -> bool {
        if key.state != KeyState::Pressed
            || self.editor.find_focused()
            || self.editor.composition_utf16().is_some()
        {
            return false;
        }
        let m = key.modifiers;
        let a = &mut self.assistance;
        a.invalidate(&self.editor);
        if key.key == Key::Tab && m.ctrl {
            a.cycle_file = Some(m.shift);
            return true;
        }
        if matches!(key.key, Key::Control | Key::Shift | Key::Alt) {
            return true;
        }
        if key.key == Key::Escape && (a.hints.hover.is_some() || a.pinned.is_some()) {
            a.pinned = None;
            a.hints.hover = None;
            a.dismissed_hover = self.hover.take().map(|(p, _)| p);
            return true;
        }
        if key.key == Key::Escape {
            if self.editor.completion().is_some() {
                self.editor.dismiss_completion();
                return true;
            }
            a.dismiss = true;
        }
        if std::mem::take(&mut a.chord) {
            match key.key {
                Key::Character('i' | 'I') if m.primary() => self.run_tool(Tool::Hover),
                Key::Character('f' | 'F') if m.primary() => self.run_tool(Tool::FormatSelection),
                _ => {
                    self.editor.chord(key);
                }
            }
            return true;
        }
        if m.primary()
            && !m.alt
            && matches!(key.key, Key::Character('c' | 'C' | 'x' | 'X' | 'v' | 'V'))
        {
            // The list has no text selection. Paste still goes through the host's commit path.
            return a.filtering() && !matches!(key.key, Key::Character('v' | 'V'));
        }
        if a.panel.is_none()
            && self.editor.completion().is_none()
            && m == Default::default()
            && a.signature.as_ref().is_some_and(|s| s.count > 1)
            && matches!(key.key, Key::ArrowUp | Key::ArrowDown)
        {
            a.cycle = if key.key == Key::ArrowUp { -1 } else { 1 };
            return true;
        }
        if key.key == Key::Escape
            && (a.panel.is_some()
                || a.peek.is_some()
                || (a.signature.is_some() && self.editor.completion().is_none()))
        {
            *a = Assistance::dismissed(a.connected);
            return true;
        }
        if !m.primary() && !m.alt && !m.ctrl {
            let typed = text.filter(|v| !v.is_empty() && !v.chars().any(char::is_control));
            if (key.key == Key::Backspace || typed.is_some()) && a.filter_input(typed) {
                return true;
            }
        }
        if let Some(panel) = &mut a.panel {
            let len = a.indices.len();
            if len == 0 {
                return true;
            }
            if !matches!(panel, Panel::Prompt(..))
                && let Some(next) = page_choice(key.key, a.popup, a.selected, len)
            {
                a.selected = next;
                return true;
            }
            match (key.key, panel) {
                (_, Panel::Message(_)) => {
                    a.panel = None;
                    a.popup = None;
                }
                (Key::Enter, _) => {
                    self.accept_panel();
                    return true;
                }
                (k, Panel::Prompt(_, entry)) => {
                    match k {
                        Key::Character('a' | 'A') if m.primary() => entry.select_all(),
                        Key::Character('z' | 'Z') if m.primary() => entry.undo(m.shift),
                        Key::ArrowLeft | Key::ArrowRight | Key::Home | Key::End => {
                            let dir = if matches!(k, Key::ArrowLeft | Key::Home) {
                                -1
                            } else {
                                1
                            };
                            entry.move_cursor(
                                if m.primary() || matches!(k, Key::Home | Key::End) {
                                    Movement::End(dir)
                                } else if m.alt {
                                    Movement::Word(dir)
                                } else {
                                    Movement::Character(dir)
                                },
                                m.shift,
                            );
                        }
                        Key::Backspace | Key::Delete => {
                            entry.delete(k == Key::Backspace, m.alt || m.primary())
                        }
                        _ if !m.primary()
                            && !m.meta
                            && let Some(s) = text.filter(|s| !s.chars().any(char::is_control)) =>
                        {
                            entry.insert(s)
                        }
                        _ => {}
                    }
                    return true;
                }
                (k @ (Key::ArrowUp | Key::ArrowDown), _) => {
                    a.selected = (a.selected + if k == Key::ArrowUp { len - 1 } else { 1 }) % len;
                    return true;
                }
                _ => {
                    a.panel = None;
                    a.popup = None;
                }
            }
        }
        let tool = match key.key {
            Key::Character('p' | 'P') if m.primary() && !m.shift => Tool::Files,
            Key::Function(1) => {
                self.code_tools();
                return true;
            }
            Key::Function(2) if !m.primary() => Tool::Rename,
            Key::Character('k' | 'K') if m.primary() && !m.shift && !m.alt => {
                a.chord = true;
                return true;
            }
            Key::Character('g' | 'G') if m.ctrl && !m.meta => Tool::Line,
            Key::Character('m' | 'M') if m.shift && m.primary() => Tool::Problems,
            Key::Character('o' | 'O') if m.shift && m.primary() => Tool::Symbols,
            Key::Function(8) if m.shift => Tool::PreviousProblem,
            Key::Function(12) if m.alt => Tool::Peek,
            Key::Function(8) => Tool::NextProblem,
            Key::Function(12) if m.shift => Tool::References,
            Key::Function(12) => Tool::Definition,
            Key::Character('.') if m.primary() => Tool::Fix,
            Key::Character('f' | 'F') if m.alt && m.shift => Tool::Format,
            Key::Space | Key::Character(' ') if (m.ctrl || m.primary()) && m.shift => {
                Tool::Signature
            }
            Key::Character('p' | 'P') if m.primary() && m.shift => {
                self.code_tools();
                return true;
            }
            _ => return false,
        };
        self.run_tool(tool);
        true
    }

    fn switch_document(&mut self, server: &mut LanguageServer, uri: &str) -> Result<(), String> {
        if uri != server.uri() {
            server.activate(&mut self.editor, uri)?;
            self.assistance = Assistance {
                connected: true,
                ..Default::default()
            };
            self.hover = None;
            self.menu_scroll = 0.;
            self.axes = None;
            self.blink.restart();
        }
        Ok(())
    }

    pub fn disconnect_lsp(&mut self, server: &mut LanguageServer) {
        server.disconnect();
        self.assistance = Default::default();
        self.hover = None;
        self.editor.dismiss_completion();
        self.editor.set_diagnostics(std::iter::empty());
    }

    /// Pump the server on redraws. All edits are bound to the synchronized revision.
    pub fn update_lsp(&mut self, server: &mut LanguageServer) -> Result<(), String> {
        self.assistance.connected = true;
        self.assistance.invalidate(&self.editor);
        let delta = std::mem::take(&mut self.assistance.cycle);
        if delta != 0 {
            self.assistance.signature = server.cycle_signature(delta);
        }
        if std::mem::take(&mut self.assistance.activate) {
            self.accept_panel()
        }
        if let Some(redo) = self.assistance.history.take() {
            match server.history(&mut self.editor, redo) {
                Ok(()) => self.editor.reveal_caret(),
                Err(message) => self.assistance.show(&self.editor, Panel::Message(message)),
            }
        }
        if std::mem::take(&mut self.assistance.files) {
            let rows = server
                .documents()
                .map(|uri| Target {
                    label: uri.rsplit('/').next().unwrap().to_owned(),
                    uri: uri.to_owned(),
                    range: None,
                })
                .collect();
            self.assistance.show(&self.editor, Panel::Targets(rows));
        }
        if let Some(backward) = self.assistance.cycle_file.take() {
            let next = if backward {
                server.documents().skip(1).last()
            } else {
                server.documents().nth(1)
            }
            .map(str::to_owned);
            if let Some(uri) = next {
                self.switch_document(server, &uri)?;
            }
        }
        if let Some(target) = self.assistance.target.take() {
            self.switch_document(server, &target.uri)?;
            if let Some(range) = target.range {
                self.go_to(range);
            }
        }
        if std::mem::take(&mut self.assistance.dismiss)
            || self.editor.find_focused()
            || !self.editor.focused()
        {
            server.dismiss_navigation()?;
            self.assistance.signature = None;
            server.dismiss_signature()
        }
        if let Some(action) = self.assistance.request.take()
            && let Err(message) = server.request(&self.editor, action)
        {
            self.assistance.show(&self.editor, Panel::Message(message));
        }
        let initial = self.editor.revision();
        server.update(&mut self.editor)?;
        while let Some(event) = server.take_event() {
            let panel = match event {
                Event::Diagnostics(marks) => {
                    self.editor.set_diagnostics(marks.into_iter().map(|d| {
                        (
                            d.range,
                            match d.severity {
                                1 => LintSeverity::Error,
                                2 => LintSeverity::Warning,
                                _ => LintSeverity::Unused,
                            },
                            d.message,
                        )
                    }));
                    continue;
                }
                Event::Signature(help) => {
                    self.assistance.signature = help;
                    continue;
                }
                Event::Locations(ranges) if ranges.is_empty() => {
                    Panel::Message("No locations in open files".into())
                }
                Event::Locations(mut ranges) if ranges.len() == 1 => {
                    let target = ranges.pop().unwrap();
                    self.switch_document(server, &target.uri)?;
                    self.go_to(target.range);
                    continue;
                }
                Event::Locations(ranges) if ranges.iter().all(|l| l.uri == server.uri()) => {
                    Panel::Locations(
                        ranges
                            .into_iter()
                            .map(|l| (String::new(), l.range))
                            .collect(),
                    )
                }
                Event::Locations(ranges) => Panel::Targets(
                    ranges
                        .into_iter()
                        .map(|l| {
                            let label = server.location_label(&l);
                            Target {
                                label,
                                uri: l.uri,
                                range: Some(l.range),
                            }
                        })
                        .collect(),
                ),
                Event::Symbols(rows) if rows.is_empty() => {
                    Panel::Message("No symbols found".into())
                }
                Event::Symbols(rows) => Panel::Locations(rows),
                Event::Peek(range) => {
                    self.assistance.peek = Some(range);
                    self.assistance.stamp = self.editor.input_stamp();
                    continue;
                }
                Event::QuickFixes(labels) if labels.is_empty() => {
                    Panel::Message("No quick fixes available".into())
                }
                Event::QuickFixes(labels) => Panel::Fixes(labels),
                Event::Workspace(edit) => match server.apply_workspace(&mut self.editor, edit) {
                    Ok(()) => break,
                    Err(e) => Panel::Message(e),
                },
                Event::Edits(edits) => {
                    if let Err(e) = self.editor.apply_edits(edits) {
                        Panel::Message(e)
                    } else {
                        break;
                    }
                }
                Event::Message(message) => Panel::Message(message),
            };
            self.assistance.show(&self.editor, panel);
        }
        if initial != self.editor.revision() {
            self.assistance.invalidate(&self.editor);
            self.editor.reveal_caret();
            server.update(&mut self.editor)?;
        }
        Ok(())
    }

    pub(super) fn draw_assistance<A: Copy + Eq + Hash>(
        &mut self,
        ui: &mut Frame<'_, A, ResolvedTheme>,
        bounds: Rect,
    ) -> bool {
        let a = &mut self.assistance;
        a.invalidate(&self.editor);
        let Some(panel) = &mut a.panel else {
            return false;
        };
        let style = popup_style(ui);
        let pad = style.padding;
        let font = FontId::body();
        let row = if matches!(panel, Panel::Prompt(..)) {
            style.row_height.max(32.)
        } else {
            style.row_height.max(font.line_height() + style.row_gap)
        };
        let header = if a.filter.is_empty() { 0. } else { row };
        let width = match panel {
            Panel::Prompt(..) => 260.,
            Panel::Tools => 310.,
            Panel::Fixes(labels) => {
                labels
                    .iter()
                    .map(|text| font.width(text))
                    .fold(style.minimum_width, f32::max)
                    .min(440.)
                    + 2. * (pad + style.row_padding)
            }
            _ => 440.,
        };
        let mut caret = self.editor.caret_rect();
        if matches!(panel, Panel::Fixes(_)) {
            caret.min.x = hints::MARKER_WIDTH * 0.5;
        }
        let room = self.editor.popup_room(caret, width).translated(bounds.min);
        let caret = caret.translated(bounds.min);
        let len = a.indices.len().max(1);
        let count = (((popup_height(room, caret) - pad * 2. - header) / row) as usize)
            .min(9)
            .min(len);
        if count == 0 || bounds.width() <= 2. * pad {
            a.popup = None;
            return true;
        }
        let first = first_choice(a.popup, a.selected, count, len);
        let popup = code_popup(
            room,
            caret,
            vec2(width, 2. * pad + row * count as f32 + header),
            false,
        );
        ui.menu_surface(popup, None, None, &style);
        let mut rows = crate::math::inset_xy(popup, pad, pad);
        if header > 0. {
            let label = crate::math::hbar(rows, rows.top(), header);
            ui.painter.draw_ellipsized(
                crate::math::inset_x(label, style.row_padding),
                &a.filter,
                font.semibold(),
                style.foreground,
            );
            rows.min.y += header;
        }
        if a.indices.is_empty() {
            ui.painter.draw_ellipsized(
                crate::math::inset_x(rows, style.row_padding),
                "No matches",
                font,
                style.foreground,
            );
        } else if let Panel::Prompt(tool, entry) = panel {
            let mut field = TextField::new(entry).font(FontId::monospace()).placeholder(
                if matches!(tool, Tool::Line) {
                    "Line or line:column"
                } else {
                    "New symbol name"
                },
            );
            field.focused = true;
            let content = field.text_bounds(rows, &ui.theme);
            ui.draw(field, rows);
            rows = content;
        } else {
            for i in first..first + count {
                let slot = crate::math::hbar(rows, rows.top() + row * (i - first) as f32, row);
                let mut area = crate::math::inset_x(slot, style.row_padding);
                let color = if matches!(panel, Panel::Message(_)) {
                    style.foreground
                } else {
                    menu_row(ui, &style, slot, i == a.selected)
                };
                let i = a.indices[i];
                let text = match panel {
                    Panel::Tools => {
                        let (_, title, shortcut) = TOOLS[i];
                        let mut hint = area;
                        hint.min.x = (area.right() - font.width(shortcut).ceil()).max(area.left());
                        ui.painter.draw_ellipsized(
                            hint,
                            shortcut,
                            font,
                            color.alpha_multiply(0.75),
                        );
                        area.max.x = hint.left() - style.row_padding;
                        title
                    }
                    Panel::Locations(rows) => &rows[i].0,
                    Panel::Targets(rows) => &rows[i].label,
                    Panel::Fixes(labels) => &labels[i],
                    Panel::Message(text) => text,
                    Panel::Prompt(..) => unreachable!(),
                };
                if area.width() > 0. {
                    ui.painter.draw_ellipsized(
                        area,
                        text.lines().next().unwrap_or_default(),
                        font,
                        color,
                    );
                }
            }
        }
        a.popup = Some(CompletionPopup {
            bounds: popup.translated(-bounds.min),
            rows: rows.translated(-bounds.min),
            first,
            row_height: row,
        });
        true
    }
}
