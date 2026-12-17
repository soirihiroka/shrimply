//! Shared input events and gesture state. Headless providers need no window host.

use panko_geometry::{Rect, Vec2};
use web_time::Instant;

#[cfg(feature = "dispatch")]
mod dispatch;
#[cfg(feature = "dispatch")]
pub use dispatch::*;
pub mod drag;
mod math;
pub mod pointer;
#[cfg(feature = "dispatch")]
pub mod scroll;
pub mod shortcut;
mod slider;
mod touch;

pub use math::{Slider, SliderDrag, touch_dragged};
pub use pointer::{
    Cursor, CursorUpdate, PointerButton, PointerDrag, PointerEvent, PointerInput, PointerSample,
    PointerState, PointerTool, ScrollUnit,
};
pub use slider::SliderMove;
pub use touch::*;

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize), serde(default))]
pub struct Modifiers {
    pub shift: bool,
    #[cfg_attr(feature = "serde", serde(rename = "control"))]
    pub ctrl: bool,
    pub alt: bool,
    pub meta: bool,
}

impl Modifiers {
    /// The platform shortcut modifier. Keep raw Control available for tool gestures.
    pub fn primary(self) -> bool {
        if shortcut::ShortcutStyle::CURRENT == shortcut::ShortcutStyle::Apple {
            self.meta
        } else {
            self.ctrl
        }
    }

    pub fn secondary(&self) -> bool {
        if shortcut::ShortcutStyle::CURRENT == shortcut::ShortcutStyle::Apple {
            self.ctrl
        } else {
            self.meta
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum Key {
    Character(char),
    ArrowLeft,
    ArrowRight,
    ArrowUp,
    ArrowDown,
    Home,
    End,
    PageUp,
    PageDown,
    Function(u8),
    Backspace,
    Delete,
    Escape,
    BrowserBack,
    Enter,
    Space,
    Tab,
    Control,
    Shift,
    Alt,
    #[default]
    Unknown,
}

impl Key {
    pub fn character(text: &str) -> Self {
        let mut chars = text.chars();
        match (chars.next(), chars.next()) {
            (Some(c), None) => Self::Character(c),
            _ => Self::Unknown,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum KeyState {
    #[default]
    Pressed,
    Released,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct KeyboardEvent {
    pub key: Key,
    pub physical_digit: Option<u8>,
    pub state: KeyState,
    pub repeat: bool,
    pub modifiers: Modifiers,
}

pub enum Event<'a> {
    Pointer(PointerEvent<'a>),
    Keyboard(KeyboardEvent),
    Touch(&'a [TouchChange]),
    Transform(TransformGesture),
}

impl<'a> From<PointerEvent<'a>> for Event<'a> {
    fn from(event: PointerEvent<'a>) -> Self {
        Self::Pointer(event)
    }
}
