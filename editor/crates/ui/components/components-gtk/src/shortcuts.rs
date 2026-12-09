use gtk::{gdk, glib::translate::IntoGlib};
use shrimply_preferences_core::shortcuts::{self, Chord, Modifiers};

pub fn chord(key: gdk::Key, state: gdk::ModifierType) -> Option<Chord> {
    use gdk::{Key, ModifierType as Mask};
    let key = match key {
        Key::BackSpace => '\u{8}',
        Key::Delete | Key::KP_Delete => '\u{7f}',
        Key::Up | Key::KP_Up => shortcuts::UP,
        Key::Down | Key::KP_Down => shortcuts::DOWN,
        Key::Left | Key::KP_Left => shortcuts::LEFT,
        Key::Right | Key::KP_Right => shortcuts::RIGHT,
        Key::Home | Key::KP_Home => shortcuts::HOME,
        Key::End | Key::KP_End => shortcuts::END,
        Key::Page_Up | Key::KP_Page_Up => shortcuts::PAGE_UP,
        Key::Page_Down | Key::KP_Page_Down => shortcuts::PAGE_DOWN,
        key if (Key::F1.into_glib()..=Key::F24.into_glib()).contains(&key.into_glib()) => {
            char::from_u32(shortcuts::F1 as u32 + key.into_glib() - Key::F1.into_glib())?
        }
        _ => key.to_unicode()?,
    };
    Chord::new(
        key,
        Modifiers {
            primary: state.contains(Mask::CONTROL_MASK),
            secondary: state.intersects(Mask::SUPER_MASK | Mask::META_MASK | Mask::HYPER_MASK),
            alt: state.contains(Mask::ALT_MASK),
            shift: state.contains(Mask::SHIFT_MASK),
        },
    )
}
