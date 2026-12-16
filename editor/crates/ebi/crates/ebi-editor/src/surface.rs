//! Shared Ika surface for the Ebi editor.
use crate::{
    Command, EditorBuffer, FindAction, FindControl, FindFocus, PointerHit, PointerMove, TextCore,
};
use nori::{scrollbar::Indicator, slider};
use nori_input::{Key, KeyboardEvent, PointerEvent, PointerInput, PointerTool};
use panko::Vec2;
use std::ops::{Deref, DerefMut, Range};
use web_time::Instant;

mod paint;

/// Identity and edit position of the active document or find field.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct InputStamp {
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
            && editor.buffer.core.selection().is_empty()
            && editor.buffer.core.composition.is_none()
            && (after.is_empty() || after.starts_with(['\r', '\n'])))
        .then(|| Self {
            revision: editor.revision(),
            caret,
        })
    }
}

pub struct Editor {
    buffer: EditorBuffer,
    scroll: [f32; 2],
    scroll_press: Option<(usize, f32, slider::Drag)>,
    indicators: [Indicator; 2],
    selection_drag: Option<(PointerInput, Instant)>,
    hover_pointer: Option<PointerInput>,
    layout: Option<parley::Layout<panko::Color>>,
    layout_revision: u64,
    gutter_width: f32,
    width: f32,
    height: f32,
    surface_height: f32,
    palette: nori_theme::Colors,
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

    fn with_buffer(buffer: EditorBuffer) -> Self {
        Self {
            buffer,
            scroll: [0.0; 2],
            scroll_press: None,
            indicators: Default::default(),
            selection_drag: None,
            hover_pointer: None,
            layout: None,
            layout_revision: 0,
            gutter_width: 0.0,
            width: 0.0,
            height: 0.0,
            surface_height: 0.0,
            palette: nori_theme::Colors::new(false),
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
            self.scroll = [0.0; 2];
        }
    }

    pub fn synchronize(&mut self, source: String) {
        self.reset_scroll_if_changed(|b| b.synchronize(source));
    }

    fn clear_pointer(&mut self) {
        self.scroll_press = None;
        self.hover_pointer = None;
        self.selection_drag = None;
        self.find_drag = false;
        self.find_press = false;
    }

    pub fn focus(&mut self, focused: bool) {
        if focused {
            self.scroll_press = None;
        } else {
            self.clear_pointer();
            self.active_composition(true);
        }
        self.reset_scroll_if_changed(|b| b.focus(focused));
    }

    pub fn input_stamp(&self) -> Option<InputStamp> {
        let c = self.active_core();
        c.composition.is_none().then_some(InputStamp {
            id: c.identity,
            revision: c.revision,
            anchor: c.anchor,
            caret: c.caret,
        })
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
        if matches!(command, Dismiss) && self.composition_utf16().is_some() {
            self.cancel_composition();
            return true;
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
                    self.set_find_focus(false);
                    true
                }
                _ => false,
            };
        }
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
        let handled = self.buffer.command(command, extend, by_word, vertical);
        if handled {
            if matches!(command, ToggleWordWrap) {
                self.layout = None;
            }
            self.reveal_caret();
        }
        handled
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
        } else {
            0.
        }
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
        let hit = self
            .buffer
            .find_panel_layout(self.width.into())
            .into_iter()
            .flatten()
            .find_map(|(c, [l, t, w, h])| {
                ((l..l + w).contains(&x) && (t..t + h).contains(&y)).then_some(c)
            });
        if let Some(control) = hit {
            if matches!(control, FindControl::Query) {
                self.set_find_focus(true);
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
            PointerEvent::Begin(input) => self.pointer_down(input),
            PointerEvent::Hover(input) | PointerEvent::Samples { input, .. } => {
                return self.pointer_move(input);
            }
            PointerEvent::End(input) => self.pointer_up(input),
            PointerEvent::Cancel => {
                self.clear_pointer();
                self.buffer.pointer.clear();
            }
            PointerEvent::Leave => return self.pointer_leave(),
            PointerEvent::Scroll { delta, .. } => return self.scroll(delta.x, delta.y),
        }
        true
    }

    fn pointer_down(&mut self, mut pointer: PointerInput) {
        self.clear_pointer();
        if self.find_pointer_down(pointer) {
            return;
        }
        pointer.sample.position.y -= self.find_panel_height();
        let mut hit = PointerHit {
            input: pointer,
            ..Default::default()
        };
        let mouse = pointer.tool != PointerTool::Touch;
        if mouse {
            let point = pointer.sample.position;
            self.show_indicators(None);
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

    fn scroll_axis(&mut self, axis: usize, target: f32) {
        let mut delta = [0.; 2];
        delta[axis] = target - self.scroll[axis];
        self.scroll(delta[0], delta[1]);
    }

    fn pointer_controls(&mut self, x: f32, y: f32, drag: bool) -> bool {
        if let Some(index) = self.completion_at(x, y) {
            self.buffer.accept_completion(index);
            self.reveal_caret();
            return true;
        }
        for (axis, bar) in self.scrollbars().into_iter().enumerate() {
            if let Some(press) = bar.and_then(|b| slider::Drag::begin(b, Vec2::new(x, y))) {
                self.scroll_axis(axis, press.source as f32);
                if drag {
                    self.scroll_press = Some((axis, [x, y][axis], press));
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
            if let Some((axis, start, press)) = self.scroll_press {
                self.scroll_axis(axis, press.target(f64::from(point[axis] - start)) as f32);
                return true;
            }
            let redraw_scrollbar = self.show_indicators(previous_hover);
            if self.buffer.pointer.mouse.is_none() {
                return redraw_link || redraw_scrollbar;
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
            PointerMove::Scroll { dx, dy } => self.scroll(dx, dy),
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
        if self.scroll_press.take().is_some() {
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
        let (viewport, content) = self.scroll_extents();
        let (previous, now) = (self.scroll, Instant::now());
        for (axis, delta) in [dx, dy].into_iter().enumerate() {
            self.scroll[axis] =
                (self.scroll[axis] + delta).clamp(0.0, (content[axis] - viewport[axis]).max(0.0));
            if self.scroll[axis] != previous[axis] {
                self.indicators[axis].reveal(now, true);
            }
        }
        previous != self.scroll
    }

    fn show_indicators(&mut self, previous: Option<PointerInput>) -> bool {
        let (now, bars, mut redraw) = (Instant::now(), self.scrollbars(), false);
        for (bar, indicator) in bars.iter().zip(&mut self.indicators) {
            if let Some(bar) = bar {
                let hit = |p| scrollbar_hover(*bar, p);
                redraw |= indicator.reveal(now, false) || hit(previous) != hit(self.hover_pointer);
            }
        }
        redraw
    }

    fn selection_viewport(&mut self) -> [f32; 4] {
        let (vp, _) = self.scroll_extents();
        [self.gutter_width.min(vp[0]), 0., vp[0], vp[1]]
    }

    fn update_selection_drag(&mut self, pointer: PointerInput, autoscroll: bool) {
        let point = pointer.sample.position;
        let [l, t, r, b] = self.selection_viewport();
        let offset = self.code_offset_at_utf16(point.x.clamp(l, r), point.y.clamp(t, b));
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
        let (bars, mut pending) = (self.scrollbars(), self.selection_drag.is_some());
        for (axis, (bar, indicator)) in bars.into_iter().zip(&mut self.indicators).enumerate() {
            let Some(bar) = bar else {
                *indicator = Indicator::default();
                continue;
            };
            let active = self.scroll_press.is_some_and(|(owner, _, _)| owner == axis);
            let (hover, thumb) = scrollbar_hover(bar, self.hover_pointer);
            let (_, more) = indicator.advance(now, active || hover, thumb, active, true);
            pending |= more;
        }
        pending
    }

    fn is_script(&self) -> bool {
        self.buffer.completion_scope == crate::CompletionScope::Script
    }
}

fn scrollbar_hover(bar: nori::scrollbar::Scrollbar, pointer: Option<PointerInput>) -> (bool, bool) {
    slider::hover(bar, pointer.map(|p| p.sample.position))
}
