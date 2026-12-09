use shrimply_editor_state::preferences::shortcuts::{self, Chord, Modifiers};

pub fn chord(key: u32, flags: u32) -> Option<Chord> {
    // Qt maps Command to ControlModifier and Control to MetaModifier on macOS.
    const SHIFT: u32 = 0x0200_0000;
    const CONTROL: u32 = 0x0400_0000;
    const ALT: u32 = 0x0800_0000;
    const META: u32 = 0x1000_0000;
    const F1: u32 = 0x0100_0030;
    const F24: u32 = F1 + 23;
    let key = match key {
        0x0100_0003 => '\u{8}',  // Qt::Key_Backspace
        0x0100_0007 => '\u{7f}', // Qt::Key_Delete
        0x0100_0010 => shortcuts::HOME,
        0x0100_0011 => shortcuts::END,
        0x0100_0012 => shortcuts::LEFT,
        0x0100_0013 => shortcuts::UP,
        0x0100_0014 => shortcuts::RIGHT,
        0x0100_0015 => shortcuts::DOWN,
        0x0100_0016 => shortcuts::PAGE_UP,
        0x0100_0017 => shortcuts::PAGE_DOWN,
        F1..=F24 => char::from_u32(shortcuts::F1 as u32 + key - F1)?,
        other => char::from_u32(other)?,
    };
    Chord::new(
        key,
        Modifiers {
            primary: flags & CONTROL != 0,
            secondary: flags & META != 0,
            alt: flags & ALT != 0,
            shift: flags & SHIFT != 0,
        },
    )
}

pub fn sequence(chord: Chord) -> String {
    let mut sequence = String::new();
    let m = chord.modifiers;
    for (enabled, name) in [
        (m.primary, "Ctrl+"),
        (m.secondary, "Meta+"),
        (m.alt, "Alt+"),
        (m.shift, "Shift+"),
    ] {
        if enabled {
            sequence.push_str(name);
        }
    }
    sequence.push_str(&match chord.key {
        shortcuts::PAGE_UP => "PgUp".into(),
        shortcuts::PAGE_DOWN => "PgDown".into(),
        _ => chord.key_label(),
    });
    sequence
}
