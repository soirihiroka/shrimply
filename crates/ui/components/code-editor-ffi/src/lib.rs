//! Native host adapter for the shared Ebi expression editor.
use ebi_editor::EditorBuffer;
use shrimply_components_skia::{Vec2, slider};
use std::{
    ops::{Deref, DerefMut, Range},
    time::Duration,
};

pub use ebi_editor::Command;
pub use skia_safe::ColorType;

mod paint;

pub struct Editor {
    buffer: EditorBuffer,
    scroll: [f32; 2],
    scroll_press: Option<(usize, f32, f64)>,
    layout: Option<skia_safe::textlayout::Paragraph>,
    layout_revision: u64,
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
            layout: None,
            layout_revision: 0,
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
            Some(self.offset_at_utf16(rect.left, rect.center_y() + direction * rect.height()))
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

    pub fn pointer_hold_at(&mut self, x: f32, y: f32) {
        self.scroll_press = None;
        let offset = self.offset_at_utf16(x, y);
        self.buffer.pointer_hold(offset);
        self.reveal_caret();
    }

    pub fn pointer_press_at(&mut self, x: f32, y: f32, time: Duration, extend: bool) {
        self.scroll_press = None;
        if !extend && let Some(index) = self.completion_at(x, y) {
            self.buffer.accept_completion(index);
            self.reveal_caret();
            return;
        }
        if !extend {
            let point = [x, y];
            for (axis, scrollbar) in self.scrollbars().into_iter().enumerate() {
                if let Some(scrollbar) = scrollbar
                    && let slider::Action::Drag { target } =
                        slider::action(scrollbar, Vec2::new(x, y))
                {
                    let origin = target.unwrap_or(scrollbar.value);
                    self.scroll[axis] = origin as f32;
                    self.scroll_press = Some((axis, point[axis], origin));
                    return;
                }
            }
        }
        let offset = self.offset_at_utf16(x, y);
        self.buffer.pointer_press(offset, [x, y], time, extend);
        self.reveal_caret();
    }

    pub fn pointer_drag_at(&mut self, x: f32, y: f32) {
        if let Some((axis, start, value)) = self.scroll_press {
            if let Some(scrollbar) = self.scrollbars()[axis]
                && let Some(target) =
                    slider::drag_target(scrollbar, value, f64::from([x, y][axis] - start))
            {
                self.scroll[axis] = target as f32;
            }
            return;
        }
        let offset = self.offset_at_utf16(x, y);
        self.buffer.pointer_drag(offset, [x, y]);
        self.reveal_caret();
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
