use objc2_app_kit::{NSEvent, NSEventModifierFlags as Flags, NSMenuItem};
use objc2_foundation::NSString;
use shrimply_editor_state::preferences::shortcuts::{Chord, Command, Keymap, Modifiers, Platform};

pub(super) fn chord(event: &NSEvent) -> Option<Chord> {
    let key = event.charactersIgnoringModifiers()?.to_string();
    let mut chars = key.chars();
    let key = match chars.next()? {
        '\u{7f}' => '\u{8}', // Mac Delete is backspace; Forward Delete uses an AppKit function key.
        '\u{f728}' => '\u{7f}',
        key => key,
    };
    if chars.next().is_some() {
        return None;
    }
    let flags = event.modifierFlags();
    Chord::new(
        key,
        Modifiers {
            primary: flags.contains(Flags::Command),
            secondary: flags.contains(Flags::Control),
            alt: flags.contains(Flags::Option),
            shift: flags.contains(Flags::Shift),
        },
    )
}

pub(super) fn update_menu_item(item: &NSMenuItem, command: Command, keymap: &Keymap) {
    let binding = keymap.bindings(command, Platform::AppKit).next();
    let mut mask = Flags::empty();
    let key = binding.map_or_else(String::new, |binding| {
        let m = binding.modifiers;
        mask.set(Flags::Command, m.primary);
        mask.set(Flags::Control, m.secondary);
        mask.set(Flags::Option, m.alt);
        mask.set(Flags::Shift, m.shift);
        match binding.key {
            '\u{8}' => '\u{7f}',
            '\u{7f}' => '\u{f728}',
            key => key,
        }
        .to_string()
    });
    item.setKeyEquivalent(&NSString::from_str(&key));
    item.setKeyEquivalentModifierMask(mask);
}
