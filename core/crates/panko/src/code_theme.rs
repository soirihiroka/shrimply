//! Shared code editor and terminal color schemes.
use crate::Color;

include!(concat!(env!("OUT_DIR"), "/code_themes.rs"));

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CodePalette {
    pub fg: [u8; 3],
    pub bg: [u8; 3],
    pub ansi: [[u8; 3]; 16],
}

impl CodePalette {
    pub fn fg_color(&self) -> Color {
        rgb(self.fg)
    }

    pub fn bg_color(&self) -> Color {
        rgb(self.bg)
    }
}

pub const fn rgb([r, g, b]: [u8; 3]) -> Color {
    Color::from_rgb8(r, g, b)
}
