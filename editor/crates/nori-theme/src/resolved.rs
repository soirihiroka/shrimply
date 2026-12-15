//! Immutable theme snapshots. Each tree can use its own style and scheme.
use crate::{ButtonAppearance, Colors, Style, Tokens};
use panko::Color;

#[derive(Clone, Copy, PartialEq)]
pub struct ResolvedTheme {
    pub style: Style,
    pub colors: Colors,
    pub radius: f32,
    pub window_radius: f32,
    accent: Option<Color<u8>>,
    system_material: Option<[panko::perceptual::material::Expressive; 2]>,
    pub(crate) material: Option<panko::perceptual::material::Expressive>,
    button_appearance: ButtonAppearance,
    pub(crate) standalone_accent: Color,
    glass: crate::GlassSettings,
    active_window: bool,
    palette: crate::Palette,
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
        let palette = crate::Palette {
            dark: colors.dark,
            background: colors.window_bg,
            foreground: colors.window_fg,
            sidebar: colors.sidebar_bg,
            on_sidebar: colors.sidebar_fg,
            sidebar_border: if style == Style::LiquidGlass {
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
            list_surface: match style {
                Style::MaterialExpressive => colors.view_bg,
                Style::LiquidGlass => crate::rgb(if colors.dark { 0x2a2a2c } else { 0xf7f7f7 }),
                Style::Adwaita => colors.card_bg,
            },
            on_list_surface: match style {
                Style::MaterialExpressive => colors.view_fg,
                Style::LiquidGlass => colors.window_fg,
                Style::Adwaita => colors.card_fg,
            },
            list_radius: shell.list_radius,
            primary: colors.accent_bg,
            on_primary: colors.accent_fg,
            error: if style == Style::LiquidGlass {
                crate::rgb(if colors.dark { 0xff4245 } else { 0xff383c })
            } else {
                colors.destructive_bg
            },
            on_error: colors.destructive_fg,
            border: colors.border,
            shade: colors.shade,
            corner_radius: shell.corner_radius,
            dialog_radius: match style {
                Style::LiquidGlass => shell.window_radius,
                Style::MaterialExpressive => crate::chrome::MATERIAL_DIALOG_RADIUS,
                Style::Adwaita => shell.corner_radius,
            },
            bordered_surfaces: shell.bordered_surfaces,
            tonal_surface: shell.tonal_buttons,
        };
        Self {
            style,
            colors,
            radius: shell.corner_radius,
            window_radius: shell.window_radius,
            accent: tokens.accent,
            system_material: tokens.material,
            material: tokens.material_roles,
            button_appearance: tokens.button,
            standalone_accent,
            glass: crate::GlassSettings::default(),
            active_window: true,
            palette,
        }
    }

    pub fn with_glass_settings(mut self, mut settings: crate::GlassSettings) -> Self {
        settings.tint = settings.tint.clamp(0., 1.);
        self.glass = settings;
        self
    }

    /// A dark overlay for controls on top of media. Resolve locally so that
    /// adjacent views and the window's configured color scheme are unaffected.
    pub fn on_screen_display(self) -> Self {
        let mut tokens = self
            .style
            .tokens_with_material(true, self.accent, self.system_material);
        // A Material palette has its own dark primary; other styles keep their accent.
        if let Some(palette) = &mut tokens.palette
            && self.style != Style::MaterialExpressive
            && self.accent.is_some()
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
        let mut resolved = Self::from_tokens(self.style, tokens, colors)
            .with_glass_settings(self.glass);
        if !self.active_window {
            // `colors.headerbar_fg` was inherited from `self.colors` (already dimmed);
            // avoid dimming it a second time when re-applying inactive roles.
            resolved.colors.headerbar_fg = resolved.colors.headerbar_fg.alpha_multiply(4. / 3.);
            resolved = resolved.window_active(false);
        }
        resolved
    }

    pub fn window_active(mut self, active: bool) -> Self {
        if self.active_window == active {
            return self;
        }
        self.active_window = active;
        if !active {
            self.colors.headerbar_bg = self.colors.headerbar_backdrop;
            self.colors.sidebar_bg = self.colors.sidebar_backdrop;
            self.colors.headerbar_fg = self.colors.headerbar_fg.alpha_multiply(0.75);
            self.palette.header = self.colors.headerbar_bg;
            self.palette.on_header = self.colors.headerbar_fg;
            self.palette.sidebar = self.colors.sidebar_bg;
            if self.style == Style::LiquidGlass {
                // macOS unfocused windows desaturate accent-colored controls
                // (switches, slider fills, checkboxes, segments).
                let muted = crate::rgb(if self.colors.dark { 0x5a5a5e } else { 0xb9b9bd });
                let on_muted = Color::<f32>::WHITE.alpha_multiply(if self.colors.dark {
                    0.88
                } else {
                    0.96
                });
                self.colors.accent_bg = muted;
                self.colors.accent_fg = on_muted;
                self.standalone_accent = muted;
                self.palette.primary = muted;
                self.palette.on_primary = on_muted;
            }
        }
        self
    }

    fn frosted_glass(
        &self,
        color: Color,
        clear_alpha: f32,
        frosted_alpha: f32,
        blur: f32,
        refraction: f32,
    ) -> Option<crate::GlassStyle> {
        if self.style != Style::LiquidGlass || self.glass.reduce_transparency {
            return None;
        }
        let frost = self.glass.tint.clamp(0., 1.);
        let alpha = clear_alpha + (frosted_alpha - clear_alpha) * frost;
        Some(crate::GlassStyle {
            blur: blur + 3.0 * frost,
            refraction: refraction * (1. - 0.25 * frost),
            tint: color.alpha_multiply(alpha),
        })
    }
}

impl crate::Theme for ResolvedTheme {
    fn tooltip_colors(&self) -> (Color, Color, Color) {
        if self.style == Style::Adwaita {
            (
                crate::rgb(0x000006).alpha_multiply(0.8),
                Color::WHITE,
                Color::<f32>::WHITE.alpha_multiply(0.1),
            )
        } else {
            self.palette.tooltip_colors()
        }
    }

    fn toggle_group_style(&self) -> Option<crate::ToggleGroupStyle> {
        match self.style {
            Style::Adwaita => Some(crate::ToggleGroupStyle {
                track: self.colors.window_fg.alpha_multiply(0.10),
                active: Some(Color::<f32>::WHITE.alpha_multiply(if self.colors.dark {
                    0.20
                } else {
                    1.
                })),
                separator: None,
            }),
            Style::LiquidGlass => Some(crate::ToggleGroupStyle {
                track: self
                    .colors
                    .window_fg
                    .alpha_multiply(if self.colors.dark { 0.09 } else { 0.07 }),
                active: (!self.active_window).then(|| {
                    if self.colors.dark {
                        Color::<f32>::WHITE.alpha_multiply(0.16)
                    } else {
                        self.colors.window_fg.alpha_multiply(0.14)
                    }
                }),
                separator: Some(
                    self.colors
                        .window_fg
                        .alpha_multiply(if self.colors.dark { 0.16 } else { 0.12 }),
                ),
            }),
            Style::MaterialExpressive => None,
        }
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
                separator_inset: 0.,
                card_shadow: false,
            };
        }
        let mac = self.style == Style::LiquidGlass;
        crate::RowGroupStyle {
            fill: palette.list_surface,
            outer: palette.list_radius,
            inner: 0.,
            // Adwaita boxed rows allocate a 1px bottom border except on the last row.
            gap: if self.style == Style::Adwaita { 1. } else { 0. },
            separator: Some(if mac {
                self.colors
                    .window_fg
                    .alpha_multiply(if self.colors.dark { 0.09 } else { 0.06 })
            } else {
                self.colors.card_shade
            }),
            separator_inset: if mac { 12. } else { 0. },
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
                entry.focus_width = 3.;
                entry.focus = self.colors.accent_bg.alpha_multiply(0.55);
            }
            Style::LiquidGlass => {
                entry.shape = Shape::Continuous(self.radius);
                entry.focus_width = 3.;
                entry.focus = self.colors.accent_bg.alpha_multiply(0.55);
            }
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
    fn window_active(&self) -> bool {
        self.active_window
    }
    fn glass_settings(&self) -> crate::GlassSettings {
        self.glass
    }
    fn typography(&self) -> std::sync::Arc<crate::Typography> {
        self.style.typography()
    }

    fn glass_style(&self) -> Option<crate::GlassStyle> {
        let base = if self.colors.dark {
            crate::rgb(0x28282c)
        } else {
            Color::WHITE
        };
        self.frosted_glass(
            base,
            if self.colors.dark { 0.28 } else { 0.30 },
            if self.colors.dark { 0.64 } else { 0.66 },
            16.,
            24.,
        )
    }

    fn action_glass(&self) -> Option<crate::GlassStyle> {
        if !self.active_window {
            return None;
        }
        // Matches macOS 27 NSGlassEffectView DLCAFilter:
        // crisp low blur (~3.5..6.5pt), strong 18pt edge refraction, and low
        // face tint so light-mode glass visibly refracts scrolled content.
        let (base, clear, frosted) = if self.colors.dark {
            (crate::rgb(0x323236), 0.14, 0.42)
        } else {
            (Color::WHITE, 0.16, 0.42)
        };
        self.frosted_glass(base, clear, frosted, 4.5, 18.)
    }

    fn action_pill_fallback(&self) -> (Color, Color, f32) {
        if self.style == Style::LiquidGlass && !self.active_window {
            let fill = crate::rgb(if self.colors.dark { 0x424242 } else { 0xf3f3f3 });
            let seam = Color::<f32>::BLACK.alpha_multiply(if self.colors.dark { 0.28 } else { 0.09 });
            (fill, seam, 0.5)
        } else {
            (
                self.colors.card_bg,
                self.colors.border.alpha_multiply(0.8),
                1.,
            )
        }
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
            style.transition = crate::ModalTransition::Zoom(0.84);
            style.motion = crate::math::APPLE_SPRING;
            style.exit = crate::Timing {
                duration: std::time::Duration::from_millis(140),
                easing: panko_interpolation::ease_out_cubic,
            };
        }
        style
    }

    fn draw_button(&self, painter: &mut dyn crate::ButtonPainter, mut input: crate::ButtonInput) {
        if self.style == Style::LiquidGlass {
            if input.radius == crate::Radius::Style
                && input.style.variant != crate::ButtonVariant::Text
            {
                input.radius = crate::Radius::Full;
            }
            match input.style.variant {
                crate::ButtonVariant::Action => {
                    let mut appearance = self.button_appearance();
                    appearance.pressed_scale = 1.06;
                    let fill_opacity = if input.state.disabled { 0.42 } else { 1. };
                    let draw_fallback = |painter: &mut dyn crate::ButtonPainter| {
                        let (fill, border, width) = self.action_pill_fallback();
                        painter.fill(fill.alpha_multiply(fill_opacity));
                        painter.outline(border.alpha_multiply(fill_opacity), width);
                    };
                    if !self.active_window {
                        // macOS 27 unfocused Liquid Glass buttons (prominent and neutral alike)
                        // flatten to the same uniform muted pill with no drop shadow or refraction.
                        let fg = self.colors.window_fg.alpha_multiply(if input.state.disabled {
                            0.38
                        } else {
                            0.45
                        });
                        painter.geometry(appearance, crate::Radius::Full, fg, false);
                        draw_fallback(painter);
                        painter.state_layer();
                        return;
                    }
                    let (tinted, foreground) = match input.style.color {
                        crate::ButtonColor::Primary => {
                            (Some(self.palette.primary), self.palette.on_primary)
                        }
                        crate::ButtonColor::Error => {
                            (Some(self.palette.error), self.palette.on_error)
                        }
                        _ => (None, self.colors.window_fg),
                    };
                    let fg_opacity = if input.state.disabled { 0.38 } else { 1. };
                    painter.geometry(
                        appearance,
                        crate::Radius::Full,
                        foreground.alpha_multiply(fg_opacity),
                        false,
                    );
                    if let Some(tint_color) = tinted {
                        let (clear, frosted) = if self.colors.dark {
                            (0.76, 0.90)
                        } else {
                            (0.88, 0.96)
                        };
                        if let Some(mut glass) =
                            self.frosted_glass(tint_color, clear, frosted, 4.5, 16.)
                        {
                            glass.tint = glass.tint.alpha_multiply(fill_opacity);
                            painter.glass(glass, fill_opacity);
                        } else {
                            painter.fill(tint_color.alpha_multiply(fill_opacity));
                        }
                    } else if let Some(mut glass) = self.action_glass() {
                        glass.tint = glass.tint.alpha_multiply(fill_opacity);
                        painter.glass(glass, fill_opacity);
                    } else {
                        draw_fallback(painter);
                    }
                    painter.state_layer();
                    if input.state.focused {
                        painter.outline(self.colors.accent_bg, 2.);
                    }
                    return;
                }
                crate::ButtonVariant::Surface => {
                    let opacity = if input.state.disabled { 0.5 } else { 1. };
                    let fg = match input.style.color {
                        crate::ButtonColor::Primary => self.standalone_accent,
                        crate::ButtonColor::Error => self.palette.error,
                        crate::ButtonColor::Neutral => self.colors.window_fg,
                    };
                    painter.geometry(
                        self.button_appearance(),
                        input.radius,
                        fg.alpha_multiply(opacity),
                        false,
                    );
                    painter.fill(self.colors.card_bg.alpha_multiply(opacity));
                    painter.state_layer();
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
            && !matches!(
                input.style.variant,
                crate::ButtonVariant::Contained | crate::ButtonVariant::Action
            )
        {
            palette.primary = self.standalone_accent;
        }
        crate::button::themed_button(painter, input, palette, self.button_appearance());
    }

    fn modal_style(&self) -> crate::ModalStyle {
        self.style.modal_style()
    }

    fn dropdown_style(&self) -> crate::DropdownStyle {
        let mut style = self.style.spec().dropdown;
        style.surface = self.colors.popover_bg;
        style.foreground = self.colors.popover_fg;
        match self.style {
            Style::Adwaita => {}
            Style::MaterialExpressive => {
                if let Some(roles) = self.material {
                    style.surface = roles.surface_container_low;
                    style.foreground = roles.on_surface;
                }
                style.border = self.colors.window_fg.alpha_multiply(0.08);
                style.motion = self.button_appearance.spatial_timing;
                style.exit = self.button_appearance.timing;
            }
            Style::LiquidGlass => {
                style.surface = self.colors.view_bg;
                style.glass = self.frosted_glass(style.surface, 0.42, 0.84, 12., 3.5);
                style.border = self.colors.window_fg.alpha_multiply(0.15);
                style.hover_fill = Some((self.colors.accent_bg, self.colors.accent_fg));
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
        self.style.spec().stepper
    }

    fn spinner_style(&self) -> crate::SpinnerStyle {
        if self.style == Style::LiquidGlass {
            crate::SpinnerStyle::Radial
        } else {
            crate::SpinnerStyle::Circular
        }
    }

    fn scrollbar_layout(&self) -> crate::ScrollbarLayout {
        self.style.spec().scrollbar_layout
    }

    fn scrollbar_style(&self, expansion: f32, active: bool) -> crate::ScrollbarStyle {
        match self.style {
            Style::Adwaita => crate::ScrollbarStyle::overlay(
                self.colors.view_fg,
                self.colors.scrollbar_outline,
                expansion,
                active,
            ),
            Style::LiquidGlass => crate::ScrollbarStyle {
                thumb: self.colors.window_fg.alpha_multiply(if active {
                    0.72
                } else {
                    0.45 + 0.15 * expansion
                }),
                outline: self.colors.window_bg.alpha_multiply(0.22),
                track: self.colors.window_fg.alpha_multiply(0.06 * expansion),
            },
            Style::MaterialExpressive => crate::ScrollbarStyle {
                track: Color::TRANSPARENT,
                thumb: self.colors.scrollbar_outline.alpha_multiply(if active {
                    0.95
                } else {
                    0.70 + 0.10 * expansion
                }),
                outline: Color::TRANSPARENT,
            },
        }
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
            style.glass = Some(crate::GlassHandleStyle::SWITCH);
            style.motion = crate::math::SHEET;
            style.press_motion = Some(crate::math::APPLE_SPRING);
            style.travel = 12.;
            style.padding = 1.5;
            style.track = if state.selected {
                self.colors.accent_bg
            } else {
                self.colors
                    .window_fg
                    .alpha_multiply(if self.colors.dark { 0.18 } else { 0.14 })
            };
            return style;
        }
        if self.style != Style::Adwaita {
            return style;
        }
        // libadwaita's _switch.scss and the trough and slider colors in _colors.scss.
        let shade = crate::rgb(0x000006).alpha_multiply(0.2);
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
        self.palette
    }
}
