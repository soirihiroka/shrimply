//! Shared Ika surface for the Ebi editor.
use crate::{
    Command, EditorBuffer, FindAction, FindControl, FindFocus, KeyInput, Modifiers, Pointer,
    PointerMove,
};
use nori::{scrollbar::Indicator, slider};
use panko::Vec2;
use std::{
    ops::{Deref, DerefMut, Range},
    time::{Duration, Instant},
};

#[derive(Clone, Copy)]
pub enum PixelOrder {
    Rgba,
    Bgra,
}

pub struct BitmapStyle<'a> {
    pub dark: bool,
    pub order: PixelOrder,
    pub inline: Option<&'a str>,
}

#[derive(Clone, Copy)]
pub struct Gutter {
    pub line_numbers: bool,
    pub fold_controls: bool,
}

mod paint;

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
            && editor.selection_utf16().is_empty()
            && editor.composition_utf16().is_none()
            && editor.source().len() <= 16 * 1024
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
    scroll_press: Option<(usize, f32, f64)>,
    indicators: [Indicator; 2],
    animate_indicators: bool,
    selection_drag: Option<(Pointer, Instant)>,
    hover_pointer: Option<Pointer>,
    layout: Option<parley::Layout<panko::Color>>,
    layout_revision: u64,
    gutter: Gutter,
    gutter_width: f32,
    glyphs: paint::GlyphCache,
    width: f32,
    height: f32,
    surface_height: f32,
    dark: bool,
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
            animate_indicators: true,
            selection_drag: None,
            hover_pointer: None,
            layout: None,
            layout_revision: 0,
            gutter: Gutter {
                line_numbers: true,
                fold_controls: true,
            },
            gutter_width: 0.0,
            glyphs: paint::GlyphCache::new(4 * 1024 * 1024, 256),
            width: 0.0,
            height: 0.0,
            surface_height: 0.0,
            dark: false,
            find_focus: false,
            find_drag: false,
            find_press: false,
        }
    }

    pub fn set_gutter(&mut self, gutter: Gutter) {
        self.gutter = gutter;
        self.layout = None;
    }

    pub fn set_scroll_animations(&mut self, enabled: bool) {
        self.animate_indicators = enabled;
    }

    pub fn synchronize(&mut self, source: String) {
        let revision = self.buffer.revision();
        self.buffer.synchronize(source);
        if self.buffer.revision() != revision {
            self.scroll = [0.0; 2];
        }
    }

    pub fn focus(&mut self, focused: bool) {
        self.scroll_press = None;
        if !focused {
            self.selection_drag = None;
            self.hover_pointer = None;
            self.find_drag = false;
            self.find_press = false;
            self.edit_input(EditorBuffer::commit_composition);
        }
        let revision = self.buffer.revision();
        self.buffer.focus(focused);
        if self.buffer.revision() != revision {
            self.scroll = [0.0; 2];
        }
    }

    pub fn select_utf16(&mut self, anchor: usize, caret: usize) {
        self.edit_input(|buffer| buffer.select_utf16(anchor, caret));
        self.reveal_caret();
    }

    pub fn insert(&mut self, value: &str) {
        self.edit_input(|buffer| buffer.insert(value));
        self.reveal_caret();
    }

    pub fn write_clipboard<E>(
        &mut self,
        cut: bool,
        write: impl FnOnce(&str) -> Result<(), E>,
    ) -> Result<bool, E> {
        let written = self.edit_input(|buffer| buffer.write_clipboard(cut, write))?;
        if written && cut {
            self.reveal_caret();
        }
        Ok(written)
    }

    pub fn paste_clipboard(&mut self, value: &str) {
        if self.find_focus {
            self.edit_input(|buffer| buffer.insert(value));
        } else {
            self.buffer.paste_clipboard(value);
        }
        self.reveal_caret();
    }

    pub fn type_text(&mut self, value: &str) {
        if self.find_focus {
            self.insert(value);
            return;
        }
        self.buffer.type_text(value);
        self.reveal_caret();
    }

    pub fn replace_utf16(&mut self, range: Option<Range<usize>>, value: &str) {
        self.edit_input(|buffer| buffer.replace_utf16(range, value));
        self.reveal_caret();
    }

    pub fn delete_around_utf16(&mut self, first: usize, last: usize) {
        self.edit_input(|buffer| buffer.delete_around_utf16(first, last));
        self.reveal_caret();
    }

    pub fn compose_utf16(
        &mut self,
        range: Option<Range<usize>>,
        value: &str,
        selection: Range<usize>,
    ) {
        self.edit_input(|buffer| buffer.compose_utf16(range, value, selection));
        self.reveal_caret();
    }

    pub fn command(&mut self, command: Command, extend: bool, by_word: bool) -> bool {
        use Command::*;
        if matches!(command, Dismiss) && self.composition_utf16().is_some() {
            self.cancel_composition();
            return true;
        }
        let find = FindAction::from_command(command).or_else(|| match command {
            Dismiss if self.buffer.find_visible() => Some(FindAction::Close),
            Newline if self.find_focus => Some(if extend {
                FindAction::Previous
            } else {
                FindAction::Next
            }),
            _ => None,
        });
        if let Some(find) = find {
            return self.find_action(find);
        }
        if self.find_focus {
            return match command {
                Left | Right | Home | End | SelectAll | Backspace | Delete | Undo | Redo => {
                    self.edit_input(|buffer| buffer.command(command, extend, by_word, None))
                }
                Up => self.find_action(FindAction::Previous),
                Down => self.find_action(FindAction::Next),
                Tab => {
                    self.set_find_focus(false);
                    true
                }
                _ => false,
            };
        }
        let vertical = if matches!(command, Command::Up | Command::Down)
            && (extend || self.buffer.completion().is_none())
        {
            let rect = self.code_caret_rect();
            let direction = if matches!(command, Command::Up) {
                -1.0
            } else {
                1.0
            };
            let offset =
                self.code_offset_at_utf16(rect.left(), rect.center().y + direction * rect.height());
            (offset != self.buffer.caret_utf16()).then_some(offset)
        } else {
            None
        };
        let handled = self.buffer.command(command, extend, by_word, vertical);
        if handled {
            if matches!(command, Command::ToggleWordWrap) {
                self.layout = None;
            }
            self.reveal_caret();
        }
        handled
    }

    pub fn shortcut(&mut self, input: &KeyInput) -> bool {
        if matches!(input.key.as_str(), "Escape" | "Esc" | "\u{1b}")
            && self.composition_utf16().is_some()
        {
            return self.command(Command::Dismiss, false, false);
        }
        self.find_action(FindAction::Key {
            input: KeyInput {
                key: input.key.clone(),
                modifiers: input.modifiers,
            },
            in_field: self.find_focus,
        }) || (!self.find_focus && self.buffer.shortcut(input) && {
            self.reveal_caret();
            true
        })
    }

    fn find_action(&mut self, action: FindAction) -> bool {
        let Some(focus) = self.buffer.find_action(action) else {
            return false;
        };
        match focus {
            FindFocus::Query => {
                self.set_find_focus(true);
                self.edit_input(|field| field.command(Command::SelectAll, false, false, None));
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
            self.edit_input(EditorBuffer::commit_composition);
            self.find_focus = focus;
        }
    }

    fn input(&self) -> &EditorBuffer {
        if self.find_focus {
            self.buffer.find_input().expect("active find input")
        } else {
            &self.buffer
        }
    }

    fn edit_input<T>(&mut self, edit: impl FnOnce(&mut EditorBuffer) -> T) -> T {
        if self.find_focus {
            self.buffer.edit_find_input(edit)
        } else {
            edit(&mut self.buffer)
        }
    }

    pub fn input_text(&self) -> &str {
        self.input().source()
    }

    pub fn anchor_utf16(&self) -> usize {
        self.input().anchor_utf16()
    }
    pub fn caret_utf16(&self) -> usize {
        self.input().caret_utf16()
    }
    pub fn selection_utf16(&self) -> Range<usize> {
        self.input().selection_utf16()
    }
    pub fn composition_utf16(&self) -> Option<Range<usize>> {
        self.input().composition_utf16()
    }
    pub fn selected_text(&self) -> &str {
        self.input().selected_text()
    }
    pub fn begin_composition(&mut self, range: Range<usize>) {
        self.edit_input(|buffer| buffer.begin_composition(range));
    }
    pub fn commit_composition(&mut self) {
        self.edit_input(EditorBuffer::commit_composition);
    }
    pub fn cancel_composition(&mut self) {
        self.edit_input(EditorBuffer::cancel_composition);
    }

    fn find_panel_height(&self) -> f32 {
        if self.buffer.find_visible() {
            EditorBuffer::FIND_PANEL_HEIGHT as f32
        } else {
            0.
        }
    }

    fn find_pointer_down(&mut self, pointer: Pointer) -> bool {
        if !self.buffer.find_visible() || pointer.y >= self.find_panel_height() {
            self.set_find_focus(false);
            return false;
        }
        self.find_press = true;
        let state = self.buffer.find_state();
        if let Some(control) = self.find_hit(pointer.x, pointer.y) {
            if matches!(control, FindControl::Query) {
                self.set_find_focus(true);
                self.find_drag = true;
                let offset = self.find_offset(pointer.x);
                self.edit_input(|field| field.move_utf16(offset, pointer.modifiers.shift));
            } else if control.enabled(&state)
                && let Some(action) = control.action()
            {
                self.find_action(action);
            }
        }
        true
    }

    fn find_hit(&self, x: f32, y: f32) -> Option<FindControl> {
        let [x, y] = [f64::from(x), f64::from(y)];
        self.buffer
            .find_panel(self.width.into())
            .into_iter()
            .find_map(|(control, [left, top, width, height])| {
                ((left..left + width).contains(&x) && (top..top + height).contains(&y))
                    .then_some(control)
            })
    }

    pub fn pointer_press_at(&mut self, x: f32, y: f32, time: Duration, extend: bool) {
        self.pointer_down(Pointer {
            x,
            y,
            time: time.as_secs_f64() * 1000.0,
            modifiers: Modifiers {
                shift: extend,
                ..Modifiers::default()
            },
            ..Pointer::default()
        });
    }

    pub fn pointer_drag_at(&mut self, x: f32, y: f32) {
        self.pointer_move(Pointer {
            x,
            y,
            ..Pointer::default()
        });
    }

    pub fn pointer_down(&mut self, mut pointer: Pointer) {
        self.scroll_press = None;
        self.selection_drag = None;
        self.hover_pointer = None;
        if self.find_pointer_down(pointer) {
            return;
        }
        pointer.y -= self.find_panel_height();
        if pointer.touch {
            self.buffer.pointer_down(pointer);
            return;
        }
        let Pointer {
            x, y, modifiers, ..
        } = pointer;
        self.show_indicators(None);
        if !modifiers.shift && self.pointer_controls(x, y, true) {
            return;
        }
        if modifiers.control {
            pointer.glyph_offset = self.display_glyph_offset_at_utf16(x, y);
        }
        pointer.offset = self.code_offset_at_utf16(x, y);
        self.buffer.pointer_down(pointer);
        self.reveal_caret();
    }

    fn pointer_controls(&mut self, x: f32, y: f32, drag: bool) -> bool {
        if let Some(index) = self.completion_at(x, y) {
            self.buffer.accept_completion(index);
            self.reveal_caret();
            return true;
        }
        for (axis, scrollbar) in self.scrollbars().into_iter().enumerate() {
            if let Some(mut scrollbar) = scrollbar {
                scrollbar.state.expansion = 1.0;
                let slider::Action::Drag { target } = slider::action(scrollbar, Vec2::new(x, y))
                else {
                    continue;
                };
                let origin = target.unwrap_or(scrollbar.value);
                let mut delta = [0.; 2];
                delta[axis] = origin as f32 - self.scroll[axis];
                self.scroll(delta[0], delta[1]);
                if drag {
                    self.scroll_press = Some((axis, [x, y][axis], origin));
                }
                return true;
            }
        }
        if let Some((number, _)) = self.gutter_fold_at(x, y) {
            self.buffer.press = None;
            self.buffer.toggle_fold_at_line(number);
            self.scroll(0.0, 0.0);
            return true;
        }
        false
    }

    pub fn pointer_move(&mut self, mut pointer: Pointer) -> bool {
        if self.find_drag {
            let offset = self.find_offset(pointer.x);
            self.edit_input(|field| field.move_utf16(offset, true));
            return true;
        }
        if self.find_press
            || (pointer.y < self.find_panel_height()
                && self.buffer.mouse != Some(pointer.id)
                && self.scroll_press.is_none())
        {
            return self.pointer_leave();
        }
        pointer.y -= self.find_panel_height();
        let redraw_link = self
            .hover_pointer
            .is_some_and(|pointer| pointer.modifiers.control)
            || pointer.modifiers.control;
        let previous_hover =
            std::mem::replace(&mut self.hover_pointer, (!pointer.touch).then_some(pointer));
        if !pointer.touch {
            if let Some((axis, start, value)) = self.scroll_press {
                if let Some(scrollbar) = self.scrollbars()[axis]
                    && let Some(target) = slider::drag_target(
                        scrollbar,
                        value,
                        f64::from([pointer.x, pointer.y][axis] - start),
                    )
                {
                    let mut delta = [0.; 2];
                    delta[axis] = target as f32 - self.scroll[axis];
                    self.scroll(delta[0], delta[1]);
                }
                return true;
            }
            let redraw_scrollbar = self.show_indicators(previous_hover);
            if self.buffer.mouse != Some(pointer.id) {
                return redraw_link || redraw_scrollbar;
            }
            let [left, top, right, bottom] = self.selection_viewport();
            let outside =
                pointer.x < left || pointer.x > right || pointer.y < top || pointer.y > bottom;
            self.selection_drag = outside.then(|| {
                (
                    pointer,
                    self.selection_drag
                        .map_or_else(Instant::now, |(_, last)| last),
                )
            });
            self.update_selection_drag(pointer);
            if !outside {
                self.reveal_caret();
            }
            self.hover_pointer = None;
            return true;
        }
        match self.buffer.pointer_move(pointer) {
            PointerMove::Scroll { dx, dy } => self.scroll(dx, dy),
            PointerMove::Pending => true,
            _ => false,
        }
    }

    pub fn pointer_leave(&mut self) -> bool {
        self.hover_pointer.take().is_some()
    }

    pub fn set_definition_control(&mut self, control: bool) -> bool {
        self.hover_pointer.as_mut().is_some_and(|pointer| {
            std::mem::replace(&mut pointer.modifiers.control, control) != control
        })
    }

    pub fn pointer_up(&mut self, mut pointer: Pointer) -> bool {
        self.find_drag = false;
        if std::mem::take(&mut self.find_press) {
            return true;
        }
        pointer.y -= self.find_panel_height();
        if !pointer.touch && self.buffer.mouse == Some(pointer.id) {
            self.selection_drag = None;
            self.update_selection_drag(pointer);
        }
        if self.scroll_press.take().is_some() {
            self.hover_pointer = (!pointer.touch).then_some(pointer);
        }
        if self.buffer.pointer_is_tap(pointer) && self.pointer_controls(pointer.x, pointer.y, false)
        {
            self.buffer.pointer_cancel(pointer);
            return false;
        }
        if pointer.touch {
            pointer.offset = self.code_offset_at_utf16(pointer.x, pointer.y);
        }
        let selected = self.buffer.pointer_up(pointer);
        if selected {
            self.reveal_caret();
        }
        selected
    }

    pub fn pointer_cancel(&mut self, pointer: Pointer) {
        self.find_press = false;
        self.find_drag = false;
        self.scroll_press = None;
        self.hover_pointer = None;
        if !pointer.touch && self.buffer.mouse == Some(pointer.id) {
            self.selection_drag = None;
        }
        self.buffer.pointer_cancel(pointer);
    }

    pub fn pointer_long_press(&mut self, mut pointer: Pointer) -> bool {
        if pointer.y < self.find_panel_height() {
            return false;
        }
        pointer.y -= self.find_panel_height();
        pointer.offset = self.code_offset_at_utf16(pointer.x, pointer.y);
        let selected = self.buffer.pointer_long_press(pointer);
        if selected {
            self.reveal_caret();
        }
        selected
    }

    pub fn scroll(&mut self, dx: f32, dy: f32) -> bool {
        let (viewport, content) = self.scroll_extents();
        let previous = self.scroll;
        let now = Instant::now();
        for (axis, delta) in [dx, dy].into_iter().enumerate() {
            self.scroll[axis] =
                (self.scroll[axis] + delta).clamp(0.0, (content[axis] - viewport[axis]).max(0.0));
            if self.scroll[axis] != previous[axis] {
                self.indicators[axis].reveal(now, true);
            }
        }
        previous != self.scroll
    }

    fn show_indicators(&mut self, previous: Option<Pointer>) -> bool {
        let now = Instant::now();
        let bars = self.scrollbars();
        let mut redraw = false;
        for (bar, indicator) in bars.iter().zip(&mut self.indicators) {
            if let Some(bar) = bar {
                let hit = |pointer| scrollbar_hover(*bar, pointer);
                redraw |= indicator.reveal(now, false) || hit(previous) != hit(self.hover_pointer);
            }
        }
        redraw
    }

    fn selection_viewport(&mut self) -> [f32; 4] {
        let (viewport, _) = self.scroll_extents();
        [
            self.gutter_width.min(viewport[0]),
            0.,
            viewport[0],
            viewport[1],
        ]
    }

    fn update_selection_drag(&mut self, pointer: Pointer) {
        let [left, top, right, bottom] = self.selection_viewport();
        let offset =
            self.code_offset_at_utf16(pointer.x.clamp(left, right), pointer.y.clamp(top, bottom));
        self.buffer.pointer_move(Pointer { offset, ..pointer });
    }

    /// Advances native editor motion and returns whether to repaint and schedule another frame.
    pub fn tick(&mut self) -> (bool, bool) {
        let now = Instant::now();
        let mut redraw = false;
        if let Some((pointer, last)) = self.selection_drag {
            let elapsed = now - last;
            let [dx, dy] = ebi_core::math::scroll::selection_drag_delta(
                [pointer.x, pointer.y],
                self.selection_viewport(),
                elapsed,
            );
            if self.scroll(dx, dy) {
                self.selection_drag = Some((pointer, now));
                self.update_selection_drag(Pointer {
                    autoscroll: true,
                    ..pointer
                });
                redraw = true;
            } else if !elapsed.is_zero() {
                self.selection_drag = None;
            }
        }
        let bars = self.scrollbars();
        let mut pending = self.selection_drag.is_some();
        for (axis, (bar, indicator)) in bars.into_iter().zip(&mut self.indicators).enumerate() {
            let Some(bar) = bar else {
                *indicator = Indicator::default();
                continue;
            };
            let active = self.scroll_press.is_some_and(|(owner, _, _)| owner == axis);
            let (hover, thumb) = scrollbar_hover(bar, self.hover_pointer);
            let (changed, more) =
                indicator.advance(now, active || hover, thumb, active, self.animate_indicators);
            redraw |= changed;
            pending |= more;
        }
        (redraw, pending)
    }

    fn is_script(&self) -> bool {
        self.buffer.completion_scope == crate::CompletionScope::Script
    }

    pub fn scrollbar_at(&mut self, x: f32, y: f32) -> bool {
        self.scrollbar_hit(Vec2::new(x, y - self.find_panel_height()))
    }

    fn scrollbar_hit(&mut self, point: Vec2) -> bool {
        self.scroll_press.is_some()
            || self
                .scrollbars()
                .into_iter()
                .flatten()
                .any(|bar| slider::hit_test(bar, point))
    }
}

fn scrollbar_hover(bar: nori::scrollbar::Scrollbar, pointer: Option<Pointer>) -> (bool, bool) {
    let Some(pointer) = pointer else {
        return (false, false);
    };
    let point = Vec2::new(pointer.x, pointer.y);
    let over = slider::hit_test(bar, point);
    let thumb =
        over && nori::scrollbar::metrics(bar).is_some_and(|m| m.thumb.expand(4.).contains(point));
    (over, thumb)
}
