//! Shared Ika surface for the Ebi editor.
pub use crate::CompletionTrigger;
use crate::{
    Command, EditorBuffer, FindAction, FindControl, FindFocus, PointerHit, PointerMove, TextCore,
};
pub use ebi_core::code::Language;
use nori::slider;
use nori::virtual_list::VirtualList;
use nori_input::scroll::{ScrollEvent, ScrollInput};
use nori_input::{Key, KeyboardEvent, PointerEvent, PointerInput, PointerTool};
use nori_theme::Theme as _;
use panko::Vec2;
use panko_geometry::Rect;
use std::ops::{Deref, DerefMut, Range};
use web_time::Instant;

mod column;
mod editing;
mod math;
mod paint;
pub use math::{code_popup, first_choice};
pub use paint::Signature;

/// Identity and edit position of the active document or find field.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct InputStamp {
    secondary: u64,
    id: u64,
    revision: u64,
    anchor: usize,
    caret: usize,
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub struct InlineSnapshot {
    pub revision: u64,
    pub caret: usize,
}

impl InlineSnapshot {
    pub fn capture(editor: &Editor) -> Option<Self> {
        let caret = editor.caret_byte();
        let after = &editor.source()[caret..];
        (editor.focused()
            && !editor.find_visible()
            && !editor.has_secondary()
            && editor.buffer.core.selection().is_empty()
            && editor.buffer.core.composition.is_none()
            && (after.is_empty() || after.starts_with(['\r', '\n'])))
        .then(|| Self {
            revision: editor.revision(),
            caret,
        })
    }
}

/// Local hit geometry for the host-rendered completions.
#[derive(Clone, Copy)]
pub struct CompletionPopup {
    pub bounds: Rect,
    pub rows: Rect,
    pub first: usize,
    pub row_height: f32,
}

pub struct Editor {
    buffer: EditorBuffer,
    cursor_history: editing::CursorHistory,
    pub scroll_axes: [VirtualList; 2],
    pub completion_popup: Option<CompletionPopup>,
    scroll_press: Option<(usize, f32)>,
    indicators: [slider::Lifecycle; 2],
    selection_drag: Option<(PointerInput, Instant)>,
    column: Option<column::Column>,
    hover_pointer: Option<PointerInput>,
    layout: Option<parley::Layout<panko::Color>>,
    layout_revision: u64,
    signature: Option<Signature>,
    gutter_width: f32,
    width: f32,
    height: f32,
    surface_height: f32,
    theme: nori_theme::ResolvedTheme,
    font_size: f32,
    find_focus: bool,
    find_drag: bool,
    find_press: bool,
}

impl Deref for Editor {
    type Target = EditorBuffer;
    fn deref(&self) -> &EditorBuffer {
        &self.buffer
    }
}
impl DerefMut for Editor {
    fn deref_mut(&mut self) -> &mut EditorBuffer {
        &mut self.buffer
    }
}

macro_rules! forward_active {
    ($(pub fn $name:ident(&self) -> $ret:ty;)*) => {
        $(pub fn $name(&self) -> $ret { self.active_core().$name() })*
    };
}

macro_rules! edit_active {
    ($(pub fn $name:ident(&mut self $(, $arg:ident: $ty:ty)*) => $find:ident, $code:ident;)*) => {
        $(pub fn $name(&mut self $(, $arg: $ty)*) {
            if self.find_focus {
                self.buffer.edit_find_field(|f| { f.$find($($arg),*); });
            } else {
                self.buffer.$code($($arg),*);
            }
            self.reveal_caret();
        })*
    };
}

impl Editor {
    pub fn new(source: String, names: Vec<String>) -> Self {
        Self::with_buffer(EditorBuffer::new(source, names))
    }
    pub fn script(source: String) -> Self {
        Self::with_buffer(EditorBuffer::script(source))
    }

    /// Use Tree-sitter syntax and host-provided completion for a non-Ebi buffer.
    pub fn external(source: String, language: Language) -> Self {
        assert_ne!(language, Language::Ebi, "use Editor::script for Ebi");
        Self::with_buffer(EditorBuffer {
            language,
            ..EditorBuffer::script(source)
        })
    }

    fn with_buffer(buffer: EditorBuffer) -> Self {
        Self {
            buffer,
            cursor_history: Default::default(),
            scroll_axes: Default::default(),
            completion_popup: None,
            scroll_press: None,
            indicators: Default::default(),
            selection_drag: None,
            column: None,
            hover_pointer: None,
            layout: None,
            layout_revision: 0,
            signature: None,
            gutter_width: 0.0,
            width: 0.0,
            height: 0.0,
            surface_height: 0.0,
            theme: nori_theme::ResolvedTheme::new(nori_theme::Style::Adwaita, false),
            font_size: 13.,
            find_focus: false,
            find_drag: false,
            find_press: false,
        }
    }

    fn active_core(&self) -> &TextCore {
        if self.find_focus {
            self.buffer.find_field()
        } else {
            &self.buffer.core
        }
    }

    fn active_composition(&mut self, commit: bool) {
        if self.find_focus {
            self.buffer.edit_find_field(|f| {
                if commit {
                    f.commit_composition()
                } else {
                    f.cancel_composition()
                }
            });
        } else if commit {
            self.buffer.commit_composition();
        } else {
            self.buffer.cancel_composition();
        }
    }

    fn reset_scroll_if_changed(&mut self, update: impl FnOnce(&mut EditorBuffer)) {
        let rev = self.buffer.revision();
        update(&mut self.buffer);
        if self.buffer.revision() != rev {
            self.scroll_axes.iter_mut().for_each(VirtualList::reset);
        }
    }

    pub fn synchronize(&mut self, source: String) {
        self.reset_scroll_if_changed(|b| b.synchronize(source));
    }

    fn clear_pointer(&mut self) {
        self.end_bar_drag();
        self.hover_pointer = None;
        self.column = None;
        self.selection_drag = None;
        self.find_drag = false;
        self.find_press = false;
    }

    pub fn focus(&mut self, focused: bool) {
        if focused {
            self.end_bar_drag();
        } else {
            self.clear_pointer();
            self.active_composition(true);
        }
        self.reset_scroll_if_changed(|b| b.focus(focused));
    }

    pub fn input_stamp(&self) -> Option<InputStamp> {
        let c = self.active_core();
        c.composition.is_none().then_some(InputStamp {
            secondary: if c.secondary.is_empty() {
                0
            } else {
                use std::hash::{DefaultHasher, Hash, Hasher};
                let mut h = DefaultHasher::new();
                c.secondary.hash(&mut h);
                h.finish()
            },
            id: c.identity,
            revision: c.revision,
            anchor: c.anchor,
            caret: c.caret,
        })
    }

    pub fn clipboard_text(&self) -> std::borrow::Cow<'_, str> {
        let core = self.active_core();
        if self.copy_lines() {
            let mut lines: Vec<_> = core
                .selections()
                .map(|s| crate::line_at(&core.source, s.caret))
                .collect();
            lines.sort_unstable_by_key(|line| line.start);
            lines.dedup();
            let mut text = String::new();
            for line in lines {
                let final_line = line.end == core.source.len();
                text.push_str(&core.source[line]);
                if final_line && core.source.contains("\r\n") {
                    text.push('\r');
                }
                text.push('\n');
            }
            return text.into();
        }
        core.clipboard_text()
    }

    fn copy_lines(&self) -> bool {
        self.is_script()
            && !self.find_focus
            && self.buffer.core.selections().all(|s| s.anchor == s.caret)
    }

    /// Called only after the host has copied clipboard_text successfully.
    pub fn cut_selection(&mut self) {
        if self.copy_lines() {
            self.change_lines(editing::Lines::Delete);
            self.reveal_caret();
        } else {
            self.insert("");
        }
    }

    pub fn select_next_occurrence(&mut self) -> bool {
        if self.find_focus {
            return false;
        }
        self.remember_cursors();
        if !self.buffer.select_next_occurrence() {
            return false;
        }
        self.reveal_caret();
        true
    }

    pub fn input_text(&self) -> &str {
        &self.active_core().source
    }
    pub fn commit_composition(&mut self) {
        self.active_composition(true);
    }

    pub fn cancel_composition(&mut self) {
        self.active_composition(false);
    }

    forward_active! {
        pub fn anchor_utf16(&self) -> usize;
        pub fn caret_utf16(&self) -> usize;
        pub fn selection_utf16(&self) -> Range<usize>;
        pub fn composition_utf16(&self) -> Option<Range<usize>>;
        pub fn selected_text(&self) -> &str;
    }

    edit_active! {
        pub fn select_utf16(&mut self, anchor: usize, caret: usize) => select_utf16, select_utf16;
        pub fn insert(&mut self, value: &str) => insert, insert;
        pub fn replace_utf16(&mut self, range: Option<Range<usize>>, value: &str) => replace_utf16, replace_utf16;
        pub fn compose_utf16(&mut self, range: Option<Range<usize>>, value: &str, selection: Range<usize>) => compose_utf16, compose_utf16;
        pub fn type_text(&mut self, value: &str) => insert, type_text;
    }

    pub fn command(&mut self, command: Command, extend: bool, by_word: bool) -> bool {
        use Command::*;
        self.column = None;
        if matches!(command, Dismiss) && self.composition_utf16().is_some() {
            self.cancel_composition();
            return true;
        }
        if self.find_focus && self.buffer.find.replace_focus && matches!(command, Newline) {
            return self.find_action(FindAction::Replace { all: false });
        }
        if let Some(find) =
            FindAction::for_command(command, self.buffer.find_visible(), self.find_focus, extend)
        {
            return self.find_action(find);
        }
        if self.find_focus {
            return match command {
                Left | Right | Home | End | SelectAll | Backspace | Delete | Undo | Redo => self
                    .buffer
                    .edit_find_field(|f| f.basic_command(command, extend, by_word)),
                Up => self.find_action(FindAction::Previous),
                Down => self.find_action(FindAction::Next),
                Tab => {
                    if self.buffer.find.replace_visible && self.buffer.find.replace_focus == extend
                    {
                        self.focus_find_field(!extend);
                        self.buffer
                            .edit_find_field(|f| f.select_bytes(0, f.source.len()));
                    } else {
                        self.set_find_focus(false);
                    }
                    true
                }
                _ => false,
            };
        }
        if matches!(
            command,
            Left | Right | Up | Down | Home | End | SelectAll | Dismiss
        ) {
            self.remember_cursors();
        }
        let handled = if self.buffer.has_secondary()
            && matches!(command, Left | Right | Up | Down | Home | End)
        {
            self.move_cursors(|editor| {
                editor.code_command(command, extend, by_word);
            });
            true
        } else {
            self.code_command(command, extend, by_word)
        };
        if handled && !matches!(command, Dismiss) {
            if matches!(command, ToggleWordWrap) {
                self.layout = None;
            }
            self.reveal_caret();
        }
        handled
    }

    fn move_cursors(&mut self, mut operation: impl FnMut(&mut Self)) {
        // Use the same layout and folded-line navigation for every cursor,
        // scrolling to the primary caret only after all have moved.
        let mut cursors = std::mem::take(&mut self.buffer.core.secondary);
        let primary = self.buffer.core.primary();
        for cursor in &mut cursors {
            self.buffer.core.select_bytes(cursor.anchor, cursor.caret);
            operation(self);
            *cursor = self.buffer.core.primary();
        }
        self.buffer.core.select_bytes(primary.anchor, primary.caret);
        operation(self);
        self.buffer.core.secondary = cursors;
        self.buffer.core.normalize();
    }

    fn code_command(&mut self, command: Command, extend: bool, by_word: bool) -> bool {
        use Command::*;
        let vertical = (matches!(command, Up | Down)
            && (extend || self.buffer.completion().is_none()))
        .then(|| {
            let rect = self.code_caret_rect();
            let dir = if matches!(command, Up) { -1.0 } else { 1.0 };
            let offset =
                self.code_offset_at_utf16(rect.left(), rect.center().y + dir * rect.height());
            (offset != self.buffer.caret_utf16()).then_some(offset)
        })
        .flatten();
        self.buffer.command(command, extend, by_word, vertical)
    }

    pub fn shortcut(&mut self, input: KeyboardEvent) -> bool {
        if input.key == Key::Escape && self.composition_utf16().is_some() {
            return self.command(Command::Dismiss, false, false);
        }
        self.find_action(FindAction::Key {
            input,
            in_field: self.find_focus,
        }) || (!self.find_focus && self.buffer.shortcut(input) && {
            self.reveal_caret();
            true
        })
    }

    pub fn find_focused(&self) -> bool {
        self.find_focus
    }

    pub fn find_action(&mut self, action: FindAction) -> bool {
        let Some(focus) = self.buffer.find_action(action) else {
            return false;
        };
        match focus {
            FindFocus::Query => {
                self.set_find_focus(true);
                self.buffer
                    .edit_find_field(|f| f.select_bytes(0, f.source.len()));
            }
            FindFocus::Editor => self.set_find_focus(false),
            FindFocus::Unchanged => {}
        }
        let height = (self.surface_height - self.find_panel_height()).max(0.);
        if self.height != height && self.is_script() {
            self.layout = None;
        }
        self.height = height;
        self.reveal_caret();
        true
    }

    fn set_find_focus(&mut self, focus: bool) {
        if focus != self.find_focus {
            self.active_composition(true);
            self.find_focus = focus;
        }
    }

    fn find_panel_height(&self) -> f32 {
        if self.buffer.find_visible() {
            EditorBuffer::FIND_PANEL_HEIGHT as f32
                * if self.buffer.find.replace_visible {
                    2.
                } else {
                    1.
                }
        } else {
            0.
        }
    }

    fn focus_find_field(&mut self, replacement: bool) {
        if self.find_focus && self.buffer.find.replace_focus != replacement {
            self.active_composition(true);
        }
        self.buffer.find.replace_focus = replacement;
        self.set_find_focus(true);
    }

    fn find_controls(&self) -> impl Iterator<Item = (FindControl, [f64; 4])> {
        let first = self.buffer.find_panel_layout(self.width.into());
        let second = first
            .filter(|_| self.buffer.find.replace_visible)
            .map(|row| {
                let [x, y, _, h] = row[0].1;
                let y = y + EditorBuffer::FIND_PANEL_HEIGHT;
                let width = (f64::from(self.width) - 2. * x - 6.).max(0.);
                let action = (width / 4.).min(90.);
                let field = width - 2. * action;
                let left = x + field + 3.;
                [
                    (FindControl::Replacement, [x, y, field, h]),
                    (FindControl::Replace, [left, y, action, h]),
                    (FindControl::ReplaceAll, [left + action + 3., y, action, h]),
                ]
            });
        first
            .into_iter()
            .flatten()
            .chain(second.into_iter().flatten())
    }

    fn find_pointer_down(&mut self, pointer: PointerInput) -> bool {
        let point = pointer.sample.position;
        if !self.buffer.find_visible() || point.y >= self.find_panel_height() {
            self.set_find_focus(false);
            return false;
        }
        self.find_press = true;
        let state = self.buffer.find_state();
        let [x, y] = [f64::from(point.x), f64::from(point.y)];
        let hit = self.find_controls().find_map(|(c, [l, t, w, h])| {
            ((l..l + w).contains(&x) && (t..t + h).contains(&y)).then_some(c)
        });
        if let Some(control) = hit {
            if matches!(control, FindControl::Query | FindControl::Replacement) {
                self.focus_find_field(matches!(control, FindControl::Replacement));
                self.find_drag = true;
                let byte = self.find_offset_byte(point.x);
                self.buffer
                    .edit_find_field(|f| f.set_caret(byte, pointer.modifiers.shift));
            } else if control.enabled(&state)
                && let Some(action) = control.action()
            {
                self.find_action(action);
            }
        }
        true
    }

    pub fn pointer_event(&mut self, event: PointerEvent<'_>) -> bool {
        match event {
            PointerEvent::Begin(input) => {
                if input.tool == PointerTool::Touch {
                    self.scroll_event(&ScrollEvent::Begin, Vec2::ZERO);
                }
                self.pointer_down(input)
            }
            PointerEvent::Hover(input) | PointerEvent::Samples { input, .. } => {
                return self.pointer_move(input);
            }
            PointerEvent::End(input) => {
                if input.tool == PointerTool::Touch {
                    self.scroll_event(&ScrollEvent::End { cancelled: false }, Vec2::ZERO);
                }
                self.pointer_up(input)
            }
            PointerEvent::Cancel => {
                self.scroll_event(&ScrollEvent::End { cancelled: true }, Vec2::ZERO);
                self.clear_pointer();
                self.buffer.pointer.clear();
            }
            PointerEvent::Leave => return self.pointer_leave(),
            PointerEvent::Scroll { delta, .. } => {
                return self.scroll_event(&ScrollEvent::Delta(ScrollInput::Wheel), delta);
            }
        }
        true
    }

    fn pointer_down(&mut self, mut pointer: PointerInput) {
        self.clear_pointer();
        if self.find_pointer_down(pointer) {
            return;
        }
        self.remember_cursors();
        pointer.sample.position.y -= self.find_panel_height();
        let mut hit = PointerHit {
            input: pointer,
            ..Default::default()
        };
        let mouse = pointer.tool != PointerTool::Touch;
        if mouse {
            let point = pointer.sample.position;

            if pointer.modifiers.alt
                && pointer.modifiers.shift
                && !pointer.modifiers.primary()
                && self.is_script()
            {
                self.buffer.pointer.clear();
                self.buffer.pointer.mouse = Some(hit.id);
                let start = point - self.code_origin();
                self.select_column(start, start);
                return;
            }
            if !pointer.modifiers.shift && self.pointer_controls(point.x, point.y, true) {
                return;
            }
            if pointer.modifiers.primary() {
                hit.glyph_offset = self.display_glyph_offset_at_utf16(point.x, point.y);
            }
            hit.offset = self.code_offset_at_utf16(point.x, point.y);
        }
        self.buffer.pointer_down(hit);
        if mouse {
            self.reveal_caret();
        }
    }

    fn end_bar_drag(&mut self) {
        if let Some((axis, _)) = self.scroll_press.take() {
            self.indicators[axis].end_drag();
        }
    }

    fn pointer_controls(&mut self, x: f32, y: f32, drag: bool) -> bool {
        let point = Vec2::new(x, y + self.find_panel_height());
        if let Some(menu) = self.completion_popup
            && self.buffer.completion().is_some()
            && menu.bounds.contains(point)
        {
            if menu.rows.contains(point) && point.y < menu.rows.bottom() {
                let index = menu.first + ((point.y - menu.rows.top()) / menu.row_height) as usize;
                self.buffer.accept_completion(index);
                self.reveal_caret();
            }
            return true;
        }
        for (axis, bar) in self.scrollbars().into_iter().enumerate() {
            let Some(bar) = bar else {
                continue;
            };
            if self.indicators[axis].begin(bar, Vec2::new(x, y), |value| {
                self.scroll_axes[axis].set_offset(value as f32);
            }) == slider::Begin::Drag
            {
                self.buffer.completion = None;
                if drag {
                    self.scroll_press = Some((axis, [x, y][axis]));
                } else {
                    self.indicators[axis].end_drag();
                }
                return true;
            }
        }
        if let Some((number, _)) = self.gutter_fold_at(x, y) {
            self.buffer.pointer.clear_press();
            self.buffer.toggle_fold_at_line(number);
            self.scroll(0.0, 0.0);
            return true;
        }
        false
    }

    fn pointer_move(&mut self, mut pointer: PointerInput) -> bool {
        if self.find_drag {
            let byte = self.find_offset_byte(pointer.sample.position.x);
            self.buffer.edit_find_field(|f| f.set_caret(byte, true));
            return true;
        }
        if self.find_press
            || (pointer.sample.position.y < self.find_panel_height()
                && self.buffer.pointer.mouse.is_none()
                && self.scroll_press.is_none())
        {
            return self.pointer_leave();
        }
        pointer.sample.position.y -= self.find_panel_height();
        let point = pointer.sample.position;
        let mouse = pointer.tool != PointerTool::Touch;
        let redraw_link = self.hover_pointer.is_some_and(|p| p.modifiers.primary())
            || pointer.modifiers.primary();
        let previous_hover = std::mem::replace(&mut self.hover_pointer, mouse.then_some(pointer));
        if mouse {
            if let Some((axis, start)) = self.scroll_press {
                self.indicators[axis].drag_by(f64::from(point[axis] - start), |value| {
                    self.scroll_axes[axis].set_offset(value as f32);
                });
                return true;
            }

            if self.buffer.pointer.mouse.is_none() {
                return redraw_link
                    || self.buffer.completion().is_some()
                    || self.scrollbars().into_iter().flatten().any(|bar| {
                        slider::hit_test(bar, point)
                            != previous_hover
                                .is_some_and(|p| slider::hit_test(bar, p.sample.position))
                    });
            }
            let [l, t, r, b] = self.selection_viewport();
            let outside = point.x < l || point.x > r || point.y < t || point.y > b;
            self.selection_drag = outside.then(|| {
                (
                    pointer,
                    self.selection_drag
                        .map_or_else(Instant::now, |(_, last)| last),
                )
            });
            self.update_selection_drag(pointer, false);
            if !outside {
                self.reveal_caret();
            }
            self.hover_pointer = None;
            return true;
        }
        match self.buffer.pointer_move(PointerHit {
            input: pointer,
            ..Default::default()
        }) {
            PointerMove::Scroll { dx, dy } => {
                self.scroll_event(&ScrollEvent::Delta(ScrollInput::Gesture), Vec2::new(dx, dy))
            }
            PointerMove::Pending => true,
            _ => false,
        }
    }

    fn pointer_leave(&mut self) -> bool {
        self.hover_pointer.take().is_some()
    }

    fn pointer_up(&mut self, mut pointer: PointerInput) {
        self.find_drag = false;
        if std::mem::take(&mut self.find_press) {
            return;
        }
        pointer.sample.position.y -= self.find_panel_height();
        let point = pointer.sample.position;
        let mouse = pointer.tool != PointerTool::Touch;
        if mouse && self.buffer.pointer.mouse.is_some() {
            self.selection_drag = None;
            self.update_selection_drag(pointer, false);
        }
        if self.scroll_press.is_some() {
            self.end_bar_drag();
            self.hover_pointer = mouse.then_some(pointer);
        }
        let mut hit = PointerHit {
            input: pointer,
            ..Default::default()
        };
        if self.buffer.pointer_is_tap(hit) && self.pointer_controls(point.x, point.y, false) {
            self.buffer.pointer_cancel(hit);
            return;
        }
        if !mouse {
            hit.offset = self.code_offset_at_utf16(point.x, point.y);
        }
        if self.buffer.pointer_up(hit) {
            self.reveal_caret();
        }
    }

    fn scroll(&mut self, dx: f32, dy: f32) -> bool {
        self.pan(Vec2::new(dx, dy), None)
    }

    pub fn scroll_event(&mut self, event: &ScrollEvent, delta: Vec2) -> bool {
        if let ScrollEvent::Delta(source) = *event {
            return self.pan(delta, Some(source));
        }
        let mut changed = false;
        for (i, list) in self.scroll_axes.iter_mut().enumerate() {
            changed |= list.overscroll() != 0.;
            match *event {
                ScrollEvent::Begin => list.catch_scroll(),
                ScrollEvent::End { cancelled } => {
                    list.release(cancelled, delta[i]);
                }
                ScrollEvent::EndMomentum => list.end_momentum(),
                ScrollEvent::Delta(_) => unreachable!(),
            }
        }
        changed
    }

    fn pan(&mut self, delta: Vec2, source: Option<ScrollInput>) -> bool {
        let (viewport, content) = self.scroll_extents();
        let behavior = self.theme.scroll_behavior();
        let mut moved = false;
        for (i, list) in self.scroll_axes.iter_mut().enumerate() {
            let before = list.offset;
            list.set_extent(content[i], viewport[i]);
            list.bounce_when_short = i == 1;
            if delta[i].is_finite() && delta[i] != 0. {
                if let Some(source) = source {
                    if i == 1 || list.limit() > 0. {
                        list.scroll_view(delta[i], behavior, source, false);
                        moved |= list.overscroll() != 0.;
                    }
                } else {
                    list.set_offset(list.offset + delta[i]);
                }
            }
            if list.offset != before {
                self.indicators[i].reveal();
                moved = true;
            }
        }
        if moved && source.is_some() {
            self.buffer.completion = None;
        }
        moved
    }

    fn selection_viewport(&mut self) -> [f32; 4] {
        let (vp, _) = self.scroll_extents();
        [self.gutter_width.min(vp[0]), 0., vp[0], vp[1]]
    }

    fn update_selection_drag(&mut self, pointer: PointerInput, autoscroll: bool) {
        let point = pointer.sample.position;
        let [l, t, r, b] = self.selection_viewport();
        let point = point.clamp(Vec2::new(l, t), Vec2::new(r, b));
        if let Some(column) = self.column {
            self.select_column(column.anchor, point - self.code_origin());
            return;
        }
        let offset = self.code_offset_at_utf16(point.x, point.y);
        self.buffer.pointer_move(PointerHit {
            input: pointer,
            offset,
            autoscroll,
            ..Default::default()
        });
    }

    fn tick(&mut self) -> bool {
        let now = Instant::now();
        if let Some((pointer, last)) = self.selection_drag {
            let elapsed = now - last;
            let [dx, dy] = ebi_core::math::scroll::selection_drag_delta(
                pointer.sample.position.to_array(),
                self.selection_viewport(),
                elapsed,
            );
            if self.scroll(dx, dy) {
                self.selection_drag = Some((pointer, now));
                self.update_selection_drag(pointer, true);
            } else if !elapsed.is_zero() {
                self.selection_drag = None;
            }
        }
        self.selection_drag.is_some()
    }

    fn is_script(&self) -> bool {
        self.buffer.completion_scope == crate::CompletionScope::Script
    }
}
