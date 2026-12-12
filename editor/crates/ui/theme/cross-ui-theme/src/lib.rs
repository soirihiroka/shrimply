//! Ambient colors for existing custom-drawn surfaces.
pub use nori_theme::{Colors as Theme, PlatformPalette};
use panko::Color;
use std::cell::Cell;
pub static LIGHT: Theme = Theme::new(false);
pub static DARK: Theme = Theme::new(true);

std::thread_local! {
    static DARK_MODE: Cell<bool> = const { Cell::new(false) };
    static PLATFORM_PALETTE: Cell<Option<PlatformPalette>> = const { Cell::new(None) };
    static ACCENT_OVERRIDE: Cell<Option<(Color, Color)>> = const { Cell::new(None) };
}

pub fn set_dark(dark: bool) {
    DARK_MODE.set(dark);
}

pub fn set_platform_palette(palette: Option<PlatformPalette>) {
    PLATFORM_PALETTE.set(palette);
}

pub fn set_accent(accent: Option<(Color, Color)>) {
    ACCENT_OVERRIDE.set(accent);
}

pub fn current() -> Theme {
    let base = if DARK_MODE.get() { DARK } else { LIGHT };
    let mut theme = PLATFORM_PALETTE
        .get()
        .map_or(base, |palette| base.with_platform_palette(palette));
    if PLATFORM_PALETTE.get().is_none()
        && let Some((accent_bg, accent_fg)) = ACCENT_OVERRIDE.get()
    {
        theme.accent_bg = accent_bg;
        theme.accent_fg = accent_fg;
    }
    theme
}
