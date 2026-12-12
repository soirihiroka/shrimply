//! GtkScale's visual and logical key bindings for non-inverted ranges.
use winit::keyboard::{Key, NamedKey};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SliderMove {
    Start,
    End,
    Step(i32),
    Page(i32),
}

impl SliderMove {
    pub fn from_key(key: &Key, control: bool, vertical: bool) -> Option<Self> {
        use NamedKey::*;
        // An upward movement increases a horizontal scale. Vertical
        // ranges increase downward, and Right always means increase.
        let up = if vertical { -1 } else { 1 };
        let step = match key {
            Key::Named(Home) => return Some(Self::Start),
            Key::Named(End) => return Some(Self::End),
            Key::Named(PageUp) => return Some(Self::Page(if control { -1 } else { up })),
            Key::Named(PageDown) => return Some(Self::Page(if control { 1 } else { -up })),
            Key::Named(ArrowLeft) => -1,
            Key::Named(ArrowRight) => 1,
            Key::Named(ArrowUp) => up,
            Key::Named(ArrowDown) => -up,
            Key::Character(ch) if ch == "+" => 1,
            Key::Character(ch) if ch == "-" => -1,
            _ => return None,
        };
        Some(if control {
            Self::Page(step)
        } else {
            Self::Step(step)
        })
    }
}
