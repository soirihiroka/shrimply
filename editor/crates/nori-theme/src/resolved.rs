//! Immutable theme snapshots. Each tree can use its own style and scheme.
use crate::{ButtonAppearance, Colors, Style, Tokens};
use panko::Color;

#[derive(Clone, Copy, PartialEq)]
pub struct ResolvedTheme {
    pub style: Style,
    pub colors: Colors,
    pub radius: f32,
    pub window_radius: f32,
    list_radius: f32,
    material_seed: Option<Color<u8>>,
    pub(crate) material: Option<panko::perceptual::material::Expressive>,
    pub bordered_surfaces: bool,
    pub tonal_buttons: bool,
    button_appearance: ButtonAppearance,
    pub(crate) standalone_accent: Color,
}

impl ResolvedTheme {
    pub fn new(style: Style, dark: bool) -> Self {
        let tokens = style.tokens(dark, None);
        let base = Colors::new(dark);
        let colors = tokens
            .palette
            .map_or(base, |p| base.with_platform_palette(p));
        Self::from_tokens(style, tokens, colors)
    }

    pub fn from_tokens(style: Style, tokens: Tokens, colors: Colors) -> Self {
        let shell = tokens.surfaces;
        // libadwaita --standalone-color-oklab is constant for a theme snapshot.
        let standalone_accent = if style == Style::Adwaita {
            let accent = Color::from_srgba(colors.accent_bg.to_array()).to_oklab();
            let lightness = if colors.dark {
                accent.l.max(0.85)
            } else {
                accent.l.min(0.5)
            };
            Color::from_oklaba(lightness, accent.a, accent.b, colors.accent_bg.a).into()
        } else {
            colors.accent_bg
        };
        Self {
            style,
            colors,
            radius: shell.corner_radius,
            window_radius: shell.window_radius,
            list_radius: shell.list_radius,
            material_seed: tokens.material_seed,
            material: tokens
                .material_seed
                .map(|seed| crate::presets::material_roles(colors.dark, seed)),
            bordered_surfaces: shell.bordered_surfaces,
            tonal_buttons: shell.tonal_buttons,
            button_appearance: tokens.button,
            standalone_accent,
        }
    }

    /// A dark overlay for controls on top of media. Resolve locally so that
    /// adjacent views and the window's configured color scheme are unaffected.
    pub fn on_screen_display(self) -> Self {
        let mut tokens = self.style.tokens(true, self.material_seed);
        // A seeded palette has its own dark primary. Keep explicit overrides.
        if let Some(palette) = &mut tokens.palette
            && self
                .material
                .is_none_or(|m| self.colors.accent_bg != m.primary)
        {
            palette.accent_bg = self.colors.accent_bg;
            palette.accent_fg = self.colors.accent_fg;
        }
        let mut colors = if let Some(palette) = tokens.palette {
            Colors::new(true).with_platform_palette(palette)
        } else {
            // libadwaita _common.scss %osd. The thumb still inherits the
            // window's view background. Only the foreground roles change.
            Colors {
                dark: true,
                accent_bg: Color::<f32>::WHITE.alpha_multiply(0.75),
                accent_fg: Color::<f32>::BLACK.alpha_multiply(0.75),
                scrollbar_outline: Color::<f32>::BLACK.alpha_multiply(0.5),
                ..self.colors
            }
        };
        colors.window_bg = Color::<f32>::BLACK.alpha_multiply(0.7);
        colors.window_fg = Color::<f32>::WHITE.alpha_multiply(0.9);
        Self::from_tokens(self.style, tokens, colors)
    }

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

impl crate::Theme for ResolvedTheme {
    fn tooltip_colors(&self) -> (Color, Color, Color) {
        if self.style == Style::Adwaita {
            (
                Color::<f32>::from(Color::from_rgb_u32(0x000006)).alpha_multiply(0.8),
                Color::WHITE,
                Color::<f32>::WHITE.alpha_multiply(0.1),
            )
        } else {
            self.palette().tooltip_colors()
        }
    }

    fn toggle_group_colors(&self) -> Option<(Color, Color)> {
        (self.style == Style::Adwaita).then_some((
            self.colors.window_fg.alpha_multiply(0.10),
            Color::<f32>::WHITE.alpha_multiply(if self.colors.dark { 0.20 } else { 1. }),
        ))
    }

    fn row_group_style(&self) -> crate::RowGroupStyle {
        let palette = self.palette();
        // SettingsLib MarginItemDecoration uses space_extrasmall1 (2dp).
        // Row heights are chosen by the caller.
        if self.style == Style::MaterialExpressive {
            return crate::RowGroupStyle {
                fill: palette.list_surface,
                outer: 20.,
                inner: 4.,
                gap: 2.,
                separator: None,
                card_shadow: false,
            };
        }
        let mac = self.style == Style::LiquidGlass;
        crate::RowGroupStyle {
            fill: if mac {
                palette.background
            } else {
                palette.list_surface
            },
            outer: if mac {
                palette.list_radius
            } else {
                palette.corner_radius
            },
            inner: 0.,
            // Adwaita boxed rows allocate a 1px bottom border except on the last row.
            gap: if self.style == Style::Adwaita { 1. } else { 0. },
            separator: Some(self.colors.card_shade),
            card_shadow: self.style == Style::Adwaita,
        }
    }

    fn entry_style(&self, search: bool) -> crate::EntryStyle {
        use crate::{EntryStyle, Shape};
        let mut entry = EntryStyle::from_palette(self.palette());
        entry.focus = self.standalone_accent.alpha_multiply(0.5);
        // AndroidX FilledTextFieldTokens. The container is square at the
        // indicator edge, independent of a preferences group's corner shape.
        if let Some(roles) = self.material
            && !search
        {
            entry.filled_row = Some(crate::FilledField {
                background: roles.surface_container_highest,
                indicator: roles.on_surface_variant,
                focused: roles.primary,
                top_radius: 4.,
            });
        }
        match self.style {
            Style::Adwaita => {
                entry.shape = Shape::Rounded(self.button_appearance.radius);
                entry.background = self.colors.window_fg.alpha_multiply(0.10);
                entry.placeholder = self.colors.window_fg.alpha_multiply(0.55);
                // AdwEntryRow uses a dimmed subtitle. Use libadwaita’s
                // high-contrast dim opacity for the small focused caption.
                entry.focused_label = self.colors.window_fg.alpha_multiply(0.90);
                entry.icon_gap = 6.;
            }
            Style::LiquidGlass if search => {
                entry.shape = Shape::Capsule;
                entry.background = self.colors.window_fg.alpha_multiply(0.09);
                entry.border = Color::TRANSPARENT;
            }
            Style::LiquidGlass => entry.shape = Shape::Continuous(self.radius),
            Style::MaterialExpressive if search => {
                entry.shape = Shape::Capsule;
                entry.horizontal_padding = 16.;
                entry.icon_gap = 12.;
                if let Some(roles) = self.material {
                    entry.background = if self.colors.dark {
                        roles.surface_container_highest
                    } else {
                        Color::WHITE
                    };
                    entry.border = roles.outline.alpha_multiply(0.58);
                    entry.focus = roles.primary;
                    entry.icon = roles.on_surface_variant;
                    entry.placeholder = roles.on_surface_variant;
                }
            }
            Style::MaterialExpressive => {
                if let Some(fill) = entry.filled_row {
                    entry.focus = fill.focused;
                    entry.focused_label = fill.focused;
                    entry.placeholder = fill.indicator;
                }
            }
        }
        entry
    }

    fn continuous_corners(&self) -> bool {
        self.style == Style::LiquidGlass
    }
    fn typography(&self) -> std::sync::Arc<crate::Typography> {
        self.style.typography()
    }

    fn glass_style(&self) -> Option<crate::GlassStyle> {
        (self.style == Style::LiquidGlass).then(|| crate::GlassStyle {
            blur: 18.,
            refraction: 2.,
            tint: self.colors.dialog_bg.alpha_multiply(0.62),
        })
    }

    fn header_style(&self) -> crate::HeaderStyle {
        self.style.header_style()
    }
    fn sheet_style(&self) -> crate::SheetStyle {
        self.style.sheet_style()
    }
    fn about_style(&self) -> crate::SheetStyle {
        let mut style = self.sheet_style();
        if self.style == Style::LiquidGlass {
            style.dismiss = crate::DismissPlacement::LeadingClose;
            style.detail_opacity = 0.;
        }
        style
    }
    fn alert_style(&self, short: bool) -> crate::AlertStyle {
        crate::AlertStyle::new(self.style, self.palette(), short)
    }

    fn alert_motion(&self) -> crate::ModalStyle {
        let mut style = self.modal_style();
        if self.style == Style::LiquidGlass {
            style.transition = crate::ModalTransition::ZoomIn(0.9);
            style.motion = crate::math::SHEET;
            style.exit = crate::ModalStyle::default().exit;
        }
        style
    }

    fn draw_button(&self, painter: &mut dyn crate::ButtonPainter, mut input: crate::ButtonInput) {
        if self.style == Style::LiquidGlass {
            match input.style.variant {
                crate::ButtonVariant::Action => {
                    let mut appearance = self.button_appearance();
                    appearance.pressed_scale = 1.10;
                    let opacity = if input.state.disabled { 0.5 } else { 1. };
                    painter.geometry(
                        appearance,
                        crate::Radius::Full,
                        self.colors.window_fg.alpha_multiply(opacity),
                        false,
                    );
                    painter.state_layer();
                    painter.lens(
                        self.colors.view_bg.alpha_multiply(0.18),
                        crate::GlassHandleStyle::LIQUID.refraction,
                    );
                    if input.state.focused {
                        painter.outline(self.colors.accent_bg, 2.);
                    }
                    return;
                }
                crate::ButtonVariant::Tool => {
                    if input.state.selected {
                        input.style = crate::ButtonStyle::PRIMARY;
                    }
                    input.radius = crate::Radius::Fixed(8.);
                }
                _ => {}
            }
        }
        if self.style == Style::LiquidGlass
            && input.radius == crate::Radius::Style
            && input.style.variant != crate::ButtonVariant::Text
        {
            input.radius = crate::Radius::Full;
        }
        let mut palette = self.palette();
        if input.style.variant == crate::ButtonVariant::Navigation
            && let Some(roles) = self.material
        {
            // SettingsLib SPA BackAction uses a round filled tonal icon button.
            input.style = crate::ButtonStyle::SURFACE;
            palette.surface = roles.surface_container_highest;
            palette.on_surface = roles.on_surface;
        }
        if input.style.color == crate::ButtonColor::Primary
            && input.style.variant != crate::ButtonVariant::Contained
        {
            palette.primary = self.standalone_accent;
        }
        crate::button::themed_button(painter, input, palette, self.button_appearance());
    }

    fn modal_style(&self) -> crate::ModalStyle {
        self.style.modal_style()
    }

    fn dropdown_style(&self) -> crate::DropdownStyle {
        let mut style = crate::DropdownStyle::from_palette(self.palette());
        style.glass = self.glass_style();
        style.surface = self.colors.popover_bg;
        style.foreground = self.colors.popover_fg;
        match self.style {
            Style::Adwaita => {
                // libadwaita's menu and popover stylesheet metrics.
                style.radius = 15.0;
                // widgets/_popovers.scss: y-offset, spread, blur, alpha.
                style.shadows = &[(2., 3., 14., 0.05), (1., 1., 5., 0.09), (0., 1., 0., 0.05)];
                style.row_radius = 9.0;
                style.padding = 6.0;
                style.border = Color::TRANSPARENT;
                style.row_height = 34.0;
                style.gap = 12.0;
                style.minimum_width = 120.0;
                style.separator_height = 13.; // _menus.scss: 6px margin either side
                style.placement = crate::DropdownPlacement::BelowCenter;
                style.indicator = crate::DropdownIndicator::AfterLabel;
                style.arrow_width = 24.0;
                style.trigger_padding = None;
                style.opening_scale = 1.0;
                style.motion.duration = std::time::Duration::ZERO;
                style.exit.duration = std::time::Duration::ZERO;
            }
            Style::MaterialExpressive => {
                style.trigger_padding = None;
                if let Some(roles) = self.material {
                    style.surface = roles.surface_container_low;
                    style.foreground = roles.on_surface;
                }
                style.border = self.colors.window_fg.alpha_multiply(0.08);
                style.shadows = &[(1., 0., 2., 0.16), (2., 0., 4., 0.08)];
                style.radius = 16.;
                style.row_radius = 12.;
                style.padding = 4.;
                style.row_padding = 12.;
                style.row_gap = 4.;
                style.separator_height = 5.;
                style.separator_inset = 8.;
                style.shortcut_opacity = 0.86;
                style.row_height = 40.0;
                style.gap = 0.0;
                style.placement = crate::DropdownPlacement::BelowStart;
                style.match_trigger_width = true;
                style.minimum_width = 112.0;
                style.opening_scale = 0.8;
                style.motion = self.button_appearance.spatial_timing;
                style.exit = self.button_appearance.timing;
            }
            Style::LiquidGlass => {
                style.radius = 14.;
                style.shadows = &[(5., 0., 28., 0.18), (1., 0., 4., 0.08)];
                style.motion.duration = std::time::Duration::ZERO;
                style.opening_scale = 1.;
                style.exit.duration = std::time::Duration::from_millis(95);
                style.trigger_padding = None;
                style.row_radius = 8.0;
                style.padding = 6.0;
                style.surface = self.colors.view_bg;
                style.glass = Some(crate::GlassStyle {
                    blur: 10.,
                    refraction: 3.,
                    tint: style.surface.alpha_multiply(0.42),
                });
                style.border = self.colors.window_fg.alpha_multiply(0.15);
                style.row_height = 24.0;
                style.placement = crate::DropdownPlacement::OverSelected;
                style.indicator = crate::DropdownIndicator::Leading;
                style.minimum_width = 126.0;
                style.hover_fill = Some((self.colors.accent_bg, self.colors.accent_fg));
                style.indicator_size = 12.;
                style.indicator_gap = 4.;
                style.separator_align_label = true;
                style.row_padding = 8.;
                style.search_minimum = panko::Vec2::new(160., 0.);
                style.search_height = 28.;
            }
        }
        style
    }

    fn scroll_behavior(&self) -> crate::ScrollBehavior {
        self.style.scroll_behavior()
    }

    fn draw_scroll_effect(
        &self,
        painter: &mut dyn crate::ScrollEffectPainter,
        effect: crate::ScrollEffect,
    ) {
        self.style
            .draw_scroll_effect(painter, effect, self.palette());
    }

    fn stepper_style(&self) -> crate::StepperStyle {
        match self.style {
            Style::LiquidGlass => crate::StepperStyle::Vertical {
                size: panko::Vec2::new(20., 28.),
                spacing: 4.,
                arrow: 12.,
            },
            _ => crate::StepperStyle::STANDARD,
        }
    }

    fn scrollbar_layout(&self) -> crate::ScrollbarLayout {
        if self.style == Style::LiquidGlass {
            crate::ScrollbarLayout {
                thickness: [6., 10.],
                edge_inset: [3., 2.],
                end_inset: 3.,
                min_thumb: 26.,
                max_thumb_fraction: 1.,
                fade: None,
            }
        } else if self.style == Style::MaterialExpressive {
            // AndroidX Compose Material3 InteractiveScrollbarDefaults.
            crate::ScrollbarLayout {
                thickness: [8.0; 2],
                edge_inset: [2.0; 2],
                end_inset: 2.0,
                min_thumb: 24.0,
                max_thumb_fraction: 0.9,
                fade: None,
            }
        } else {
            crate::ScrollbarLayout::OVERLAY
        }
    }

    fn scrollbar_style(&self, expansion: f32, active: bool) -> crate::ScrollbarStyle {
        let mut style = crate::ScrollbarStyle::overlay(
            self.colors.view_fg,
            self.colors.scrollbar_outline,
            expansion,
            active,
        );
        if self.style == Style::LiquidGlass {
            let opacity = if active {
                0.72
            } else {
                0.45 + 0.15 * expansion
            };
            style.thumb = self.colors.window_fg.alpha_multiply(opacity);
            style.outline = self.colors.window_bg.alpha_multiply(0.22);
            style.track = self.colors.window_fg.alpha_multiply(0.06 * expansion);
        } else if self.style == Style::MaterialExpressive {
            style.track = Color::TRANSPARENT;
            let opacity = if active {
                0.95
            } else {
                0.70 + 0.10 * expansion
            };
            style.thumb = self.colors.scrollbar_outline.alpha_multiply(opacity);
            style.outline = Color::TRANSPARENT;
        }
        style
    }

    fn check_timing(&self, radio: bool, selected: bool) -> crate::Timing {
        if radio && self.material.is_some() {
            crate::math::radio_timing(selected)
        } else {
            self.button_appearance.timing
        }
    }

    fn check_style(
        &self,
        radio: bool,
        state: crate::ButtonState,
        motion: crate::CheckMotion,
    ) -> crate::CheckStyle {
        crate::CheckStyle::resolve(self, radio, state, motion)
    }

    fn scale_style(&self, hover: f32, press: f32) -> crate::ScaleStyle {
        crate::ScaleStyle::resolve(self, hover, press)
    }

    fn switch_style(&self, state: crate::ButtonState) -> crate::SwitchStyle {
        let mut style = crate::SwitchStyle::from_palette(self.palette(), state);
        if let Some(roles) = self.material {
            // SettingsLib SettingslibSwitchStyle.Expressive uses a MaterialSwitch
            // with a 52×32 track, 24 unit icon thumb and a two-unit off outline.
            style.padding = 4.;
            style.thumb_size = 24.;
            style.motion = crate::math::SWITCH_SLIDE;
            style.press_motion = Some(crate::math::SWITCH_PRESS);
            if !state.selected {
                style.track = roles.surface_container_highest;
                style.thumb = roles.outline;
                // mtrl_switch_track_decoration_tint is independent of hover.
                style.outline = Some(if state.disabled {
                    roles.on_surface.alpha_multiply(0.12)
                } else {
                    roles.outline
                });
            }
            let icon = style.track;
            if state.disabled {
                style.thumb = if state.selected {
                    roles.surface
                } else {
                    roles.outline
                }
                .alpha_multiply(0.38);
                style.track = if state.selected {
                    roles.on_surface
                } else {
                    roles.surface_container_highest
                }
                .alpha_multiply(0.12);
            }
            style.icon = Some(if state.selected { style.track } else { icon });
            return style;
        }
        if self.style == Style::LiquidGlass {
            style.thumb = Color::WHITE;
            style.glass = Some(crate::GlassHandleStyle::LIQUID);
            style.motion = crate::math::SHEET;
            style.press_motion = Some(self.button_appearance.timing);
            style.travel = 14.;
            style.padding = 2.0;
            style.track = if state.selected {
                self.colors.accent_bg
            } else {
                self.colors.window_fg.alpha_multiply(0.22)
            };
            return style;
        }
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
        style.shadow = (!state.disabled).then_some(crate::SwitchShadow {
            color: shade,
            offset: 2.0,
            sigma: 2.0,
        });
        style
    }

    fn button_appearance(&self) -> ButtonAppearance {
        self.button_appearance
    }

    fn palette(&self) -> crate::Palette {
        let colors = self.colors;
        crate::Palette {
            dark: colors.dark,
            background: colors.window_bg,
            foreground: colors.window_fg,
            sidebar: colors.sidebar_bg,
            on_sidebar: colors.sidebar_fg,
            sidebar_border: if self.style == Style::LiquidGlass {
                Color::TRANSPARENT
            } else {
                colors.sidebar_border
            },
            on_panel: colors.view_fg,
            on_dialog: colors.dialog_fg,
            header: colors.headerbar_bg,
            on_header: colors.headerbar_fg,
            popover: colors.popover_bg,
            on_popover: colors.popover_fg,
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
            border: colors.border,
            corner_radius: self.radius,
            dialog_radius: match self.style {
                Style::LiquidGlass => self.window_radius,
                Style::MaterialExpressive => crate::chrome::MATERIAL_DIALOG_RADIUS,
                _ => self.radius,
            },
            bordered_surfaces: self.bordered_surfaces,
            tonal_surface: self.tonal_buttons,
        }
    }
}
