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
    pub accent_yellow_standalone: Color,
    pub accent_orange_standalone: Color,
    pub accent_red_standalone: Color,
    pub accent_pink_standalone: Color,
    pub accent_purple_standalone: Color,
    pub accent_slate_standalone: Color,
    pub destructive_bg: Color,
    pub destructive_fg: Color,
    pub destructive: Color,
    pub success_bg: Color,
    pub success_fg: Color,
    pub success: Color,
    pub warning_bg: Color,
    pub warning_fg: Color,
    pub warning: Color,
    pub error_bg: Color,
    pub error_fg: Color,
    pub error: Color,
    pub window_bg: Color,
    pub window_fg: Color,
    pub view_bg: Color,
    pub view_fg: Color,
    pub headerbar_bg: Color,
    pub headerbar_fg: Color,
    pub headerbar_border: Color,
    pub headerbar_backdrop: Color,
    pub headerbar_shade: Color,
    pub headerbar_darker_shade: Color,
    pub sidebar_bg: Color,
    pub sidebar_fg: Color,
    pub sidebar_backdrop: Color,
    pub sidebar_border: Color,
    pub sidebar_shade: Color,
    pub secondary_sidebar_bg: Color,
    pub secondary_sidebar_fg: Color,
    pub secondary_sidebar_backdrop: Color,
    pub secondary_sidebar_border: Color,
    pub secondary_sidebar_shade: Color,
    pub card_bg: Color,
    pub card_fg: Color,
    pub card_shade: Color,
    pub dialog_bg: Color,
    pub dialog_fg: Color,
    pub popover_bg: Color,
    pub popover_fg: Color,
    pub popover_shade: Color,
    pub thumbnail_bg: Color,
    pub thumbnail_fg: Color,
    pub shade: Color,
    pub scrollbar_outline: Color,
    pub active_toggle_bg: Color,
    pub active_toggle_fg: Color,
    pub overview_bg: Color,
    pub overview_fg: Color,
}

impl Colors {
    pub const fn new(dark: bool) -> Self {
        macro_rules! pair {
            ($light:ident, $dark:ident) => {
                if dark { Color::$dark } else { Color::$light }
            };
        }
        let foreground = pair!(WINDOW_FG_LIGHT, WINDOW_FG_DARK);
        Self {
            dark,
            border: Color {
                a: foreground.a * 0.15,
                ..foreground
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
            accent_yellow_standalone: pair!(
                ACCENT_YELLOW_STANDALONE_LIGHT,
                ACCENT_YELLOW_STANDALONE_DARK
            ),
            accent_orange_standalone: pair!(
                ACCENT_ORANGE_STANDALONE_LIGHT,
                ACCENT_ORANGE_STANDALONE_DARK
            ),
            accent_red_standalone: pair!(ACCENT_RED_STANDALONE_LIGHT, ACCENT_RED_STANDALONE_DARK),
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
            destructive: pair!(DESTRUCTIVE_LIGHT, DESTRUCTIVE_DARK),
            success_bg: pair!(SUCCESS_BG_LIGHT, SUCCESS_BG_DARK),
            success_fg: pair!(SUCCESS_FG_LIGHT, SUCCESS_FG_DARK),
            success: pair!(SUCCESS_LIGHT, SUCCESS_DARK),
            warning_bg: pair!(WARNING_BG_LIGHT, WARNING_BG_DARK),
            warning_fg: pair!(WARNING_FG_LIGHT, WARNING_FG_DARK),
            warning: pair!(WARNING_LIGHT, WARNING_DARK),
            error_bg: pair!(ERROR_BG_LIGHT, ERROR_BG_DARK),
            error_fg: pair!(ERROR_FG_LIGHT, ERROR_FG_DARK),
            error: pair!(ERROR_LIGHT, ERROR_DARK),
            window_bg: pair!(WINDOW_BG_LIGHT, WINDOW_BG_DARK),
            window_fg: foreground,
            view_bg: pair!(VIEW_BG_LIGHT, VIEW_BG_DARK),
            view_fg: pair!(VIEW_FG_LIGHT, VIEW_FG_DARK),
            headerbar_bg: pair!(HEADERBAR_BG_LIGHT, HEADERBAR_BG_DARK),
            headerbar_fg: pair!(HEADERBAR_FG_LIGHT, HEADERBAR_FG_DARK),
            headerbar_border: pair!(HEADERBAR_BORDER_LIGHT, HEADERBAR_BORDER_DARK),
            headerbar_backdrop: pair!(HEADERBAR_BACKDROP_LIGHT, HEADERBAR_BACKDROP_DARK),
            headerbar_shade: pair!(HEADERBAR_SHADE_LIGHT, HEADERBAR_SHADE_DARK),
            headerbar_darker_shade: pair!(
                HEADERBAR_DARKER_SHADE_LIGHT,
                HEADERBAR_DARKER_SHADE_DARK
            ),
            sidebar_bg: pair!(SIDEBAR_BG_LIGHT, SIDEBAR_BG_DARK),
            sidebar_fg: pair!(SIDEBAR_FG_LIGHT, SIDEBAR_FG_DARK),
            sidebar_backdrop: pair!(SIDEBAR_BACKDROP_LIGHT, SIDEBAR_BACKDROP_DARK),
            sidebar_border: pair!(SIDEBAR_BORDER_LIGHT, SIDEBAR_BORDER_DARK),
            sidebar_shade: pair!(SIDEBAR_SHADE_LIGHT, SIDEBAR_SHADE_DARK),
            secondary_sidebar_bg: pair!(SECONDARY_SIDEBAR_BG_LIGHT, SECONDARY_SIDEBAR_BG_DARK),
            secondary_sidebar_fg: pair!(SECONDARY_SIDEBAR_FG_LIGHT, SECONDARY_SIDEBAR_FG_DARK),
            secondary_sidebar_backdrop: pair!(
                SECONDARY_SIDEBAR_BACKDROP_LIGHT,
                SECONDARY_SIDEBAR_BACKDROP_DARK
            ),
            secondary_sidebar_border: pair!(
                SECONDARY_SIDEBAR_BORDER_LIGHT,
                SECONDARY_SIDEBAR_BORDER_DARK
            ),
            secondary_sidebar_shade: pair!(
                SECONDARY_SIDEBAR_SHADE_LIGHT,
                SECONDARY_SIDEBAR_SHADE_DARK
            ),
            card_bg: pair!(CARD_BG_LIGHT, CARD_BG_DARK),
            card_fg: pair!(CARD_FG_LIGHT, CARD_FG_DARK),
            card_shade: pair!(CARD_SHADE_LIGHT, CARD_SHADE_DARK),
            dialog_bg: pair!(DIALOG_BG_LIGHT, DIALOG_BG_DARK),
            dialog_fg: pair!(DIALOG_FG_LIGHT, DIALOG_FG_DARK),
            popover_bg: pair!(POPOVER_BG_LIGHT, POPOVER_BG_DARK),
            popover_fg: pair!(POPOVER_FG_LIGHT, POPOVER_FG_DARK),
            popover_shade: pair!(POPOVER_SHADE_LIGHT, POPOVER_SHADE_DARK),
            thumbnail_bg: pair!(THUMBNAIL_BG_LIGHT, THUMBNAIL_BG_DARK),
            thumbnail_fg: pair!(THUMBNAIL_FG_LIGHT, THUMBNAIL_FG_DARK),
            shade: pair!(SHADE_LIGHT, SHADE_DARK),
            scrollbar_outline: pair!(SCROLLBAR_OUTLINE_LIGHT, SCROLLBAR_OUTLINE_DARK),
            active_toggle_bg: pair!(ACTIVE_TOGGLE_BG_LIGHT, ACTIVE_TOGGLE_BG_DARK),
            active_toggle_fg: pair!(ACTIVE_TOGGLE_FG_LIGHT, ACTIVE_TOGGLE_FG_DARK),
            overview_bg: pair!(OVERVIEW_BG_LIGHT, OVERVIEW_BG_DARK),
            overview_fg: pair!(OVERVIEW_FG_LIGHT, OVERVIEW_FG_DARK),
        }
    }

    pub fn with_platform_palette(mut self, palette: PlatformPalette) -> Self {
        self.border = palette.border;
        self.window_bg = palette.window_bg;
        self.window_fg = palette.window_fg;
        self.view_bg = palette.view_bg;
        self.view_fg = palette.view_fg;
        self.headerbar_bg = palette.window_bg;
        self.headerbar_fg = palette.window_fg;
        self.headerbar_border = palette.border;
        self.headerbar_backdrop = palette.window_bg;
        self.headerbar_shade = palette.border;
        self.headerbar_darker_shade = palette.border;
        self.sidebar_bg = palette.alternate_bg;
        self.sidebar_fg = palette.view_fg;
        self.sidebar_backdrop = palette.window_bg;
        self.sidebar_border = palette.border;
        self.sidebar_shade = palette.border.alpha_multiply(0.5);
        self.secondary_sidebar_bg = palette.window_bg;
        self.secondary_sidebar_fg = palette.window_fg;
        self.secondary_sidebar_backdrop = palette.window_bg;
        self.secondary_sidebar_border = palette.border;
        self.secondary_sidebar_shade = palette.border.alpha_multiply(0.5);
        self.card_bg = palette.button_bg;
        self.card_fg = palette.button_fg;
        self.card_shade = palette.border;
        self.dialog_bg = palette.window_bg;
        self.dialog_fg = palette.window_fg;
        self.popover_bg = palette.window_bg;
        self.popover_fg = palette.window_fg;
        self.popover_shade = palette.border;
        self.thumbnail_bg = palette.view_bg;
        self.thumbnail_fg = palette.view_fg;
        self.shade = palette.border;
        self.scrollbar_outline = palette.border;
        self.accent_bg = palette.accent_bg;
        self.accent_fg = palette.accent_fg;
        self.active_toggle_bg = palette.accent_bg;
        self.active_toggle_fg = palette.accent_fg;
        self.overview_bg = palette.window_bg;
        self.overview_fg = palette.window_fg;
        self
    }
}
