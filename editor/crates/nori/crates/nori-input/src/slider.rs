//! GtkScale's visual and logical key bindings for non-inverted ranges.
use crate::{Key, KeyboardEvent};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SliderMove {
    Start,
    End,
    Step(i32),
    Page(i32),
}

impl SliderMove {
    pub fn from_key(event: KeyboardEvent, vertical: bool) -> Option<Self> {
        let control = event.modifiers.ctrl;
        // An upward movement increases a horizontal scale. Vertical
        // ranges increase downward, and Right always means increase.
        let up = if vertical { -1 } else { 1 };
        let step = match event.key {
            Key::Home => return Some(Self::Start),
            Key::End => return Some(Self::End),
            Key::PageUp => return Some(Self::Page(if control { -1 } else { up })),
            Key::PageDown => return Some(Self::Page(if control { 1 } else { -up })),
            Key::ArrowLeft => -1,
            Key::ArrowRight => 1,
            Key::ArrowUp => up,
            Key::ArrowDown => -up,
            Key::Character('+') => 1,
            Key::Character('-') => -1,
            _ => return None,
        };
        Some(if control {
            Self::Page(step)
        } else {
            Self::Step(step)
        })
    }
}
