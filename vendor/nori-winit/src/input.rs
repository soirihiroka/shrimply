//! Translate window-system input at the boundary of Nori.
use nori_input::{Cursor, Key, KeyState, KeyboardEvent, Modifiers, PointerButton};
use winit::{
    event::MouseButton,
    keyboard::{Key as WindowKey, KeyCode, ModifiersState, NamedKey, PhysicalKey},
    window::CursorIcon,
};

pub fn modifiers(state: ModifiersState) -> Modifiers {
    Modifiers {
        ctrl: state.control_key(),
        shift: state.shift_key(),
        alt: state.alt_key(),
        meta: state.super_key(),
    }
}

pub fn pointer_button(button: MouseButton) -> Option<PointerButton> {
    Some(match button {
        MouseButton::Left => PointerButton::Primary,
        MouseButton::Middle => PointerButton::Middle,
        MouseButton::Right => PointerButton::Secondary,
        _ => return None,
    })
}

pub fn keyboard_event(
    key: &WindowKey,
    pressed: bool,
    repeat: bool,
    modifiers: Modifiers,
) -> KeyboardEvent {
    let key = match key {
        WindowKey::Named(named) => match named {
            NamedKey::ArrowLeft => Key::ArrowLeft,
            NamedKey::ArrowRight => Key::ArrowRight,
            NamedKey::ArrowUp => Key::ArrowUp,
            NamedKey::ArrowDown => Key::ArrowDown,
            NamedKey::Home => Key::Home,
            NamedKey::End => Key::End,
            NamedKey::PageUp => Key::PageUp,
            NamedKey::PageDown => Key::PageDown,
            NamedKey::Backspace => Key::Backspace,
            NamedKey::Delete => Key::Delete,
            NamedKey::Escape => Key::Escape,
            NamedKey::BrowserBack => Key::BrowserBack,
            NamedKey::Enter => Key::Enter,
            NamedKey::Space => Key::Space,
            NamedKey::Tab => Key::Tab,
            NamedKey::Control => Key::Control,
            NamedKey::Shift => Key::Shift,
            NamedKey::Alt => Key::Alt,
            k if (NamedKey::F1..=NamedKey::F24).contains(k) => {
                Key::Function((*k as u32 - NamedKey::F1 as u32 + 1) as u8)
            }
            _ => Key::Unknown,
        },
        WindowKey::Character(text) => Key::character(text),
        _ => Key::Unknown,
    };
    KeyboardEvent {
        key,
        physical_digit: None,
        modifiers,
        repeat,
        state: if pressed {
            KeyState::Pressed
        } else {
            KeyState::Released
        },
    }
}

pub fn physical_digit(key: PhysicalKey) -> Option<u8> {
    let PhysicalKey::Code(code) = key else {
        return None;
    };
    Some(match code {
        KeyCode::Digit0 => 0,
        KeyCode::Digit1 => 1,
        KeyCode::Digit2 => 2,
        KeyCode::Digit3 => 3,
        KeyCode::Digit4 => 4,
        KeyCode::Digit5 => 5,
        KeyCode::Digit6 => 6,
        KeyCode::Digit7 => 7,
        KeyCode::Digit8 => 8,
        KeyCode::Digit9 => 9,
        _ => return None,
    })
}

pub fn cursor_icon(cursor: Cursor, fallback: CursorIcon) -> CursorIcon {
    match cursor {
        Cursor::Pointer => CursorIcon::Pointer,
        Cursor::Crosshair => CursorIcon::Crosshair,
        Cursor::Move => CursorIcon::Move,
        Cursor::Grab => CursorIcon::Grab,
        Cursor::Grabbing => CursorIcon::Grabbing,
        Cursor::Text => CursorIcon::Text,
        Cursor::ResizeHorizontal => CursorIcon::EwResize,
        Cursor::ResizeVertical => CursorIcon::NsResize,
        Cursor::ResizeDiagonalDown => CursorIcon::NwseResize,
        Cursor::ResizeDiagonalUp => CursorIcon::NeswResize,
        Cursor::Default | Cursor::Hidden => fallback,
    }
}
