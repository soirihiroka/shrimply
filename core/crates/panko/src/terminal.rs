//! Terminal cursor shapes and indexed colors.
use crate::code_theme::CodePalette;

crate::choices::choices!(CursorStyle {
    #[default]
    Block => "block", "Block",
    Bar => "bar", "Bar",
    Underline => "underline", "Underline",
});

impl CodePalette {
    /// Resolve a standard 256-color terminal index (0..16 palette, 16..232 cube, 232..256 gray).
    pub fn indexed(&self, index: u8) -> [u8; 3] {
        match index {
            0..=15 => self.ansi[usize::from(index)],
            16..=231 => {
                let i = index - 16;
                let r = i / 36;
                let g = (i % 36) / 6;
                let b = i % 6;
                let level = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
                [level(r), level(g), level(b)]
            }
            232..=255 => {
                let v = 8 + (index - 232) * 10;
                [v, v, v]
            }
        }
    }
}
