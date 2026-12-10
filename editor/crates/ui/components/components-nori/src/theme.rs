//! Style tokens for Nori desktop controls. Pane geometry is independent of style.

use nori::button;
use panko::{Color, parse_css_color, perceptual::contrast};
use shrimply_cross_ui_theme as shared;
use std::sync::LazyLock;

pub use nori_theme::Style;

pub fn activate(style: Style, dark: bool) -> Theme {
    activate_with(style, dark, ThemeColors::environment())
}

pub fn activate_with(style: Style, dark: bool, options: ThemeColors) -> Theme {
    let tokens = style.tokens(dark, options.material_seed);
    let mut palette = tokens.palette;
    let override_color = options.primary.map(|color| {
        let primary = Color::from(color);
        let white =
            contrast(primary.to_array(), Color::WHITE.to_array()).expect("opaque RGB contrast");
        let black =
            contrast(primary.to_array(), Color::BLACK.to_array()).expect("opaque RGB contrast");
        let foreground = if white >= black {
            Color::WHITE
        } else {
            Color::BLACK
        };
        (primary, foreground)
    });
    if let Some(palette) = &mut palette
        && let Some((primary, foreground)) = override_color
    {
        palette.accent_bg = primary;
        palette.accent_fg = foreground;
    }
    shared::set_dark(dark);
    shared::set_platform_palette(palette);
    shared::set_accent(override_color);
    let button_appearance = tokens.button;
    button::set_appearance(button_appearance);
    let shell = tokens.surfaces;
    Theme {
        style,
        colors: shared::current(),
        radius: shell.corner_radius,
        window_radius: shell.window_radius,
        list_radius: shell.list_radius,
        bordered_surfaces: shell.bordered_surfaces,
        tonal_buttons: shell.tonal_buttons,
        button_appearance,
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
pub struct ThemeColors {
    pub primary: Option<Color<u8>>,
    pub material_seed: Option<Color<u8>>,
}

impl ThemeColors {
    pub fn environment() -> Self {
        static ENV: LazyLock<ThemeColors> = LazyLock::new(|| ThemeColors {
            primary: environment_color("SHRIMPLY_NORI_PRIMARY"),
            material_seed: environment_color("SHRIMPLY_NORI_MATERIAL_SEED"),
        });
        *ENV
    }
}

#[derive(Clone, Copy)]
pub struct Theme {
    pub style: Style,
    pub colors: shared::Theme,
    pub radius: f32,
    pub window_radius: f32,
    list_radius: f32,
    pub bordered_surfaces: bool,
    pub tonal_buttons: bool,
    button_appearance: button::Appearance,
}

impl Theme {
    pub fn window_active(mut self, active: bool) -> Self {
        if !active {
            self.colors.headerbar_bg = self.colors.headerbar_backdrop;
            self.colors.sidebar_bg = self.colors.sidebar_backdrop;
            self.colors.secondary_sidebar_bg = self.colors.secondary_sidebar_backdrop;
            self.colors.headerbar_fg = self.colors.headerbar_fg.alpha_multiply(0.75);
        }
        self
    }
}

fn environment_color(name: &str) -> Option<Color<u8>> {
    let value = std::env::var(name).ok()?;
    let color = parse_css_color(&value).filter(|color| color.a == 255);
    if color.is_none() {
        eprintln!("Ignoring {name}: expected an opaque CSS color");
    }
    color
}

impl nori_ui::Theme for Theme {
    fn typography(&self) -> nori_theme::Typography {
        self.style.typography()
    }

    fn modal_style(&self) -> nori_theme::ModalStyle {
        self.style.modal_style()
    }

    fn dropdown_style(&self) -> nori_theme::DropdownStyle {
        let mut style = nori_theme::DropdownStyle::from_palette(self.palette());
        style.surface = self.colors.popover_bg;
        style.foreground = self.colors.popover_fg;
        match self.style {
            Style::Adwaita => {
                // libadwaita's menu and popover stylesheet metrics.
                style.radius = 15.0;
                style.row_radius = 9.0;
                style.padding = 8.0;
                style.border = Color::<f32>::BLACK.alpha_multiply(0.05);
            }
            Style::Fluent => {}
            Style::MaterialExpressive => {
                style.surface = self.colors.card_bg;
                style.foreground = self.colors.card_fg;
                style.border = Color::TRANSPARENT;
                style.padding = 8.0;
                style.row_height = 48.0;
                style.opening_scale = 0.8;
                style.motion = self.button_appearance.spatial_timing;
                style.exit = self.button_appearance.timing;
            }
            Style::LiquidGlass => {
                style.radius = 18.0;
                style.row_radius = 10.0;
                style.padding = 6.0;
                style.surface = self.colors.window_bg;
                style.border = self.colors.window_fg.alpha_multiply(0.12);
            }
        }
        style
    }

    fn glass_style(&self) -> Option<nori_theme::GlassStyle> {
        (self.style == Style::LiquidGlass).then_some(nori_theme::GlassStyle {
            blur: 16.0,
            refraction: 1.5,
            tint: self.colors.window_bg.alpha_multiply(0.72),
        })
    }

    fn scroll_behavior(&self) -> nori_theme::ScrollBehavior {
        self.style.scroll_behavior()
    }

    fn draw_scroll_effect(
        &self,
        painter: &mut dyn nori_theme::ScrollEffectPainter,
        effect: nori_theme::ScrollEffect,
    ) {
        self.style
            .draw_scroll_effect(painter, effect, self.palette());
    }

    fn scrollbar_style(&self, expansion: f32, active: bool) -> nori_theme::ScrollbarStyle {
        let mut style = nori_theme::ScrollbarStyle::overlay(
            self.colors.view_fg,
            self.colors.scrollbar_outline,
            expansion,
            active,
        );
        if self.style == Style::Fluent {
            style.radius = Some(2.0);
            style.outline = Color::TRANSPARENT;
        } else if self.style == Style::MaterialExpressive {
            style.track = self.colors.view_fg.alpha_multiply(expansion * 0.08);
            style.thumb = self
                .colors
                .view_fg
                .alpha_multiply(if active { 0.68 } else { 0.38 });
            style.outline = Color::TRANSPARENT;
        }
        style
    }

    fn switch_style(&self, state: nori_theme::ButtonState) -> nori_theme::SwitchStyle {
        let mut style = nori_theme::SwitchStyle::from_palette(self.palette(), state);
        if self.style != Style::Adwaita {
            return style;
        }
        // libadwaita's _switch.scss and the trough and slider colors in _colors.scss.
        let shade = Color::<f32>::from(Color::from_rgb_u32(0x000006)).alpha_multiply(0.2);
        if state.selected {
            style.state_layer = if state.pressed {
                shade
            } else if state.hovered {
                self.colors.accent_fg.alpha_multiply(0.10)
            } else {
                Color::TRANSPARENT
            };
        } else {
            let opacity = if state.pressed {
                0.25
            } else if state.hovered {
                0.20
            } else {
                0.15
            };
            style.track = self.colors.card_fg.alpha_multiply(opacity);
        }
        style.thumb = if state.selected || state.hovered || state.pressed {
            Color::WHITE
        } else {
            self.colors.view_bg.lerp(Color::WHITE, 0.8)
        };
        style.focus = style.focus.alpha_multiply(0.5);
        style.shadow = (!state.disabled).then_some(nori_theme::SwitchShadow {
            color: shade,
            offset: 2.0,
            sigma: 2.0,
        });
        style
    }

    fn button_appearance(&self) -> button::Appearance {
        self.button_appearance
    }

    fn palette(&self) -> nori_ui::Palette {
        let colors = self.colors;
        nori_ui::Palette {
            foreground: colors.window_fg,
            panel: colors.view_bg,
            dialog: colors.dialog_bg,
            surface: colors.card_bg,
            on_surface: colors.card_fg,
            list_surface: if self.style == Style::MaterialExpressive {
                colors.view_bg
            } else {
                colors.card_bg
            },
            on_list_surface: if self.style == Style::MaterialExpressive {
                colors.view_fg
            } else {
                colors.card_fg
            },
            list_radius: self.list_radius,
            primary: colors.accent_bg,
            on_primary: colors.accent_fg,
            error: colors.destructive_bg,
            on_error: colors.destructive_fg,
            border: colors.headerbar_border,
            corner_radius: self.radius,
            bordered_surfaces: self.bordered_surfaces,
            tonal_surface: self.tonal_buttons,
        }
    }
}
