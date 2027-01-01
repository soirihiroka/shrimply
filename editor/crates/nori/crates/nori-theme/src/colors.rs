//! Shared colors for custom-drawn UI.
//!
//! Adwaita colors provide the defaults. Platform adapters may supply their
//! native palette without coupling shared drawing code to a window toolkit.

use crate::PlatformPalette;
use panko::Color;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Colors {
    pub border: Color,
    pub dark: bool,
    pub accent_bg: Color,
    pub accent_fg: Color,
    pub accent_blue_standalone: Color,
    pub accent_teal_standalone: Color,
    pub accent_green_standalone: Color,
    pub accent_orange_standalone: Color,
    pub accent_pink_standalone: Color,
    pub accent_purple_standalone: Color,
    pub accent_slate_standalone: Color,
    pub destructive_bg: Color,
    pub destructive_fg: Color,
    pub warning: Color,
    pub error: Color,
    pub window_bg: Color,
    pub window_fg: Color,
    pub view_bg: Color,
    pub view_fg: Color,
    pub headerbar_bg: Color,
    pub headerbar_fg: Color,
    pub headerbar_backdrop: Color,
    pub sidebar_bg: Color,
    pub sidebar_fg: Color,
    pub sidebar_backdrop: Color,
    pub sidebar_border: Color,
    pub sidebar_shade: Color,
    pub card_bg: Color,
    pub card_fg: Color,
    pub card_shade: Color,
    pub dialog_bg: Color,
    pub dialog_fg: Color,
    pub popover_bg: Color,
    pub popover_fg: Color,
    pub shade: Color,
    pub scrollbar_outline: Color,
}

impl Colors {
    pub const fn new(dark: bool) -> Self {
        macro_rules! pair {
            ($light:ident, $dark:ident) => {
                if dark { Color::$dark } else { Color::$light }
            };
        }
        let window_fg = pair!(WINDOW_FG_LIGHT, WINDOW_FG_DARK);
        Self {
            dark,
            border: Color {
                a: window_fg.a * 0.15,
                ..window_fg
            },
            accent_bg: Color::ACCENT_BLUE,
            accent_fg: Color::ACCENT_FG,
            accent_blue_standalone: pair!(
                ACCENT_BLUE_STANDALONE_LIGHT,
                ACCENT_BLUE_STANDALONE_DARK
            ),
            accent_teal_standalone: pair!(
                ACCENT_TEAL_STANDALONE_LIGHT,
                ACCENT_TEAL_STANDALONE_DARK
            ),
            accent_green_standalone: pair!(
                ACCENT_GREEN_STANDALONE_LIGHT,
                ACCENT_GREEN_STANDALONE_DARK
            ),
            accent_orange_standalone: pair!(
                ACCENT_ORANGE_STANDALONE_LIGHT,
                ACCENT_ORANGE_STANDALONE_DARK
            ),
            accent_pink_standalone: pair!(
                ACCENT_PINK_STANDALONE_LIGHT,
                ACCENT_PINK_STANDALONE_DARK
            ),
            accent_purple_standalone: pair!(
                ACCENT_PURPLE_STANDALONE_LIGHT,
                ACCENT_PURPLE_STANDALONE_DARK
            ),
            accent_slate_standalone: pair!(
                ACCENT_SLATE_STANDALONE_LIGHT,
                ACCENT_SLATE_STANDALONE_DARK
            ),
            destructive_bg: pair!(DESTRUCTIVE_BG_LIGHT, DESTRUCTIVE_BG_DARK),
            destructive_fg: pair!(DESTRUCTIVE_FG_LIGHT, DESTRUCTIVE_FG_DARK),
            warning: pair!(WARNING_LIGHT, WARNING_DARK),
            error: pair!(ERROR_LIGHT, ERROR_DARK),
            window_bg: pair!(WINDOW_BG_LIGHT, WINDOW_BG_DARK),
            window_fg,
            view_bg: pair!(VIEW_BG_LIGHT, VIEW_BG_DARK),
            view_fg: pair!(VIEW_FG_LIGHT, VIEW_FG_DARK),
            headerbar_bg: pair!(HEADERBAR_BG_LIGHT, HEADERBAR_BG_DARK),
            headerbar_fg: pair!(HEADERBAR_FG_LIGHT, HEADERBAR_FG_DARK),
            headerbar_backdrop: pair!(HEADERBAR_BACKDROP_LIGHT, HEADERBAR_BACKDROP_DARK),
            sidebar_bg: pair!(SIDEBAR_BG_LIGHT, SIDEBAR_BG_DARK),
            sidebar_fg: pair!(SIDEBAR_FG_LIGHT, SIDEBAR_FG_DARK),
            sidebar_backdrop: pair!(SIDEBAR_BACKDROP_LIGHT, SIDEBAR_BACKDROP_DARK),
            sidebar_border: pair!(SIDEBAR_BORDER_LIGHT, SIDEBAR_BORDER_DARK),
            sidebar_shade: pair!(SIDEBAR_SHADE_LIGHT, SIDEBAR_SHADE_DARK),
            card_bg: pair!(CARD_BG_LIGHT, CARD_BG_DARK),
            card_fg: pair!(CARD_FG_LIGHT, CARD_FG_DARK),
            card_shade: pair!(CARD_SHADE_LIGHT, CARD_SHADE_DARK),
            dialog_bg: pair!(DIALOG_BG_LIGHT, DIALOG_BG_DARK),
            dialog_fg: pair!(DIALOG_FG_LIGHT, DIALOG_FG_DARK),
            popover_bg: pair!(POPOVER_BG_LIGHT, POPOVER_BG_DARK),
            popover_fg: pair!(POPOVER_FG_LIGHT, POPOVER_FG_DARK),
            shade: pair!(SHADE_LIGHT, SHADE_DARK),
            scrollbar_outline: pair!(SCROLLBAR_OUTLINE_LIGHT, SCROLLBAR_OUTLINE_DARK),
        }
    }

    pub fn with_platform_palette(self, palette: PlatformPalette) -> Self {
        Self {
            border: palette.border,
            window_bg: palette.window_bg,
            window_fg: palette.window_fg,
            view_bg: palette.view_bg,
            view_fg: palette.view_fg,
            headerbar_bg: palette.window_bg,
            headerbar_fg: palette.window_fg,
            headerbar_backdrop: palette.window_bg,
            sidebar_bg: palette.alternate_bg,
            sidebar_fg: palette.view_fg,
            sidebar_backdrop: palette.window_bg,
            sidebar_border: palette.border,
            sidebar_shade: palette.border.alpha_multiply(0.5),
            card_bg: palette.button_bg,
            card_fg: palette.button_fg,
            card_shade: palette.border,
            dialog_bg: palette.window_bg,
            dialog_fg: palette.window_fg,
            popover_bg: palette.window_bg,
            popover_fg: palette.window_fg,
            shade: palette.border,
            scrollbar_outline: palette.border,
            accent_bg: palette.accent_bg,
            accent_fg: palette.accent_fg,
            ..self
        }
    }
}
