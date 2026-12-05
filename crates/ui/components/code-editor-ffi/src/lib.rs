//! Native host adapter for the shared Ebi expression editor.
use ebi_editor::{EditorBuffer, PointerMove};
use nori::slider;
use panko::Vec2;
use std::{
    ops::{Deref, DerefMut, Range},
    time::Duration,
};

pub use ebi_editor::{Command, FindAction, FindFocus, FindOption, FindUpdate, KeyInput, Modifiers, Pointer};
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

#[cfg(feature = "copilot")]
pub mod copilot;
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
            && !editor.find_state().visible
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
    hover_pointer: Option<Pointer>,
    layout: Option<parley::Layout<panko::Color>>,
    layout_revision: u64,
    glyphs: paint::GlyphCache,
    width: f32,
    height: f32,
    dark: bool,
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
        Self {
            buffer: EditorBuffer::new(source, names),
            scroll: [0.0; 2],
            scroll_press: None,
            hover_pointer: None,
            layout: None,
            layout_revision: 0,
            glyphs: paint::GlyphCache::new(4 * 1024 * 1024, 256),
            width: 0.0,
            height: 0.0,
            dark: false,
        }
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
            self.hover_pointer = None;
        }
        let revision = self.buffer.revision();
        self.buffer.focus(focused);
        if self.buffer.revision() != revision {
            self.scroll = [0.0; 2];
        }
    }

    pub fn select_utf16(&mut self, anchor: usize, caret: usize) {
        self.buffer.select_utf16(anchor, caret);
        self.reveal_caret();
    }

    pub fn insert(&mut self, value: &str) {
        self.buffer.insert(value);
        self.reveal_caret();
    }

    pub fn write_clipboard<E>(
        &mut self,
        cut: bool,
        write: impl FnOnce(&str) -> Result<(), E>,
    ) -> Result<bool, E> {
        let written = self.buffer.write_clipboard(cut, write)?;
        if written && cut {
            self.reveal_caret();
        }
        Ok(written)
    }

    pub fn paste_clipboard(&mut self, value: &str) {
        self.buffer.paste_clipboard(value);
        self.reveal_caret();
    }

    pub fn type_text(&mut self, value: &str) {
        self.buffer.type_text(value);
        self.reveal_caret();
    }

    pub fn replace_utf16(&mut self, range: Option<Range<usize>>, value: &str) {
        self.buffer.replace_utf16(range, value);
        self.reveal_caret();
    }

    pub fn delete_around_utf16(&mut self, first: usize, last: usize) {
        self.buffer.delete_around_utf16(first, last);
        self.reveal_caret();
    }

    pub fn compose_utf16(
        &mut self,
        range: Option<Range<usize>>,
        value: &str,
        selection: Range<usize>,
    ) {
        self.buffer.compose_utf16(range, value, selection);
        self.reveal_caret();
    }

    pub fn command(&mut self, command: Command, extend: bool, by_word: bool) -> bool {
        let vertical = if matches!(command, Command::Up | Command::Down)
            && (extend || self.buffer.completion().is_none())
        {
            let rect = self.caret_rect();
            let direction = if matches!(command, Command::Up) {
                -1.0
            } else {
                1.0
            };
            let offset =
                self.offset_at_utf16(rect.left(), rect.center().y + direction * rect.height());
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
        let handled = self.buffer.shortcut(input);
        if handled {
            self.reveal_caret();
        }
        handled
    }

    pub fn find_action(&mut self, action: FindAction) -> Option<FindUpdate<'_>> {
        let focus = self.buffer.find_action(action)?;
        self.reveal_caret();
        Some(FindUpdate { state: self.find_state(), focus })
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
        self.hover_pointer = None;
        if pointer.touch {
            self.buffer.pointer_down(pointer);
            return;
        }
        let Pointer {
            x, y, modifiers, ..
        } = pointer;
        if !modifiers.shift && self.pointer_controls(x, y, true) {
            return;
        }
        if modifiers.control {
            pointer.glyph_offset = self.display_glyph_offset_at_utf16(x, y);
        }
        pointer.offset = self.offset_at_utf16(x, y);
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
            if let Some(scrollbar) = scrollbar
                && let slider::Action::Drag { target } = slider::action(scrollbar, Vec2::new(x, y))
            {
                let origin = target.unwrap_or(scrollbar.value);
                self.scroll[axis] = origin as f32;
                if drag {
                    self.scroll_press = Some((axis, [x, y][axis], origin));
                }
                return true;
            }
        }
        false
    }

    pub fn pointer_move(&mut self, mut pointer: Pointer) -> bool {
        let redraw_link = self
            .hover_pointer
            .is_some_and(|pointer| pointer.modifiers.control)
            || pointer.modifiers.control;
        self.hover_pointer = (!pointer.touch).then_some(pointer);
        if !pointer.touch {
            if let Some((axis, start, value)) = self.scroll_press {
                if let Some(scrollbar) = self.scrollbars()[axis]
                    && let Some(target) = slider::drag_target(
                        scrollbar,
                        value,
                        f64::from([pointer.x, pointer.y][axis] - start),
                    )
                {
                    self.scroll[axis] = target as f32;
                }
                return true;
            }
            pointer.offset = self.offset_at_utf16(pointer.x, pointer.y);
        }
        match self.buffer.pointer_move(pointer) {
            PointerMove::Scroll { dx, dy } => self.scroll(dx, dy),
            PointerMove::Selection => {
                self.hover_pointer = None;
                self.reveal_caret();
                true
            }
            PointerMove::Pending => true,
            PointerMove::Ignored => redraw_link,
        }
    }

    pub fn pointer_leave(&mut self) -> bool {
        self.hover_pointer
            .take()
            .is_some_and(|pointer| pointer.modifiers.control)
    }

    pub fn set_definition_control(&mut self, control: bool) -> bool {
        self.hover_pointer.as_mut().is_some_and(|pointer| {
            std::mem::replace(&mut pointer.modifiers.control, control) != control
        })
    }

    pub fn pointer_up(&mut self, mut pointer: Pointer) -> bool {
        self.scroll_press = None;
        if self.buffer.pointer_is_tap(pointer) && self.pointer_controls(pointer.x, pointer.y, false)
        {
            self.buffer.pointer_cancel(pointer);
            return true;
        }
        if pointer.touch {
            pointer.offset = self.offset_at_utf16(pointer.x, pointer.y);
        }
        let selected = self.buffer.pointer_up(pointer);
        if selected {
            self.reveal_caret();
        }
        selected
    }

    pub fn pointer_cancel(&mut self, pointer: Pointer) {
        self.scroll_press = None;
        self.hover_pointer = None;
        self.buffer.pointer_cancel(pointer);
    }

    pub fn pointer_long_press(&mut self, mut pointer: Pointer) -> bool {
        pointer.offset = self.offset_at_utf16(pointer.x, pointer.y);
        let selected = self.buffer.pointer_long_press(pointer);
        if selected {
            self.reveal_caret();
        }
        selected
    }

    pub fn scroll(&mut self, dx: f32, dy: f32) -> bool {
        let (viewport, content) = self.scroll_extents();
        let previous = self.scroll;
        for (axis, delta) in [dx, dy].into_iter().enumerate() {
            self.scroll[axis] =
                (self.scroll[axis] + delta).clamp(0.0, (content[axis] - viewport[axis]).max(0.0));
        }
        previous != self.scroll
    }
}
