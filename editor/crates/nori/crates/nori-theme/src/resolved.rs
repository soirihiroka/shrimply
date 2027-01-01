//! Immutable theme snapshots. Each tree can use its own style and scheme.
use crate::{ButtonAppearance, ButtonSurface, ButtonVisual, Colors, Style, Tokens};
use panko::{Color, code_theme::CodeTheme};

#[derive(Clone, Copy, PartialEq)]
pub struct ResolvedTheme {
    pub style: Style,
    pub colors: Colors,
    pub code_theme: CodeTheme,
    pub radius: f32,
    pub window_radius: f32,
    accent: Option<Color<u8>>,
    system_material: Option<[panko::perceptual::material::Expressive; 2]>,
    pub(crate) material: Option<panko::perceptual::material::Expressive>,
    button_appearance: ButtonAppearance,
    pub(crate) standalone_accent: Color,
    glass: crate::GlassSettings,
    pub(crate) glass_control_size: Option<crate::GlassControlSize>,
    active_window: bool,
    palette: crate::Palette,
}

impl ResolvedTheme {
    pub fn new(style: Style, dark: bool) -> Self {
        Self::from_tokens(style, dark, style.tokens(dark, None))
    }

    pub fn from_tokens(style: Style, dark: bool, tokens: Tokens) -> Self {
        let base = Colors::new(dark);
        let mut colors = tokens
            .palette
            .map_or(base, |p| base.with_platform_palette(p));
        if style != Style::MaterialExpressive
            && let Some(accent) = tokens.accent
        {
            colors.accent_bg = Color::from(accent);
            // Keep white marks on standard system accents, black on bright accents.
            colors.accent_fg = if Color::from_srgba(colors.accent_bg.to_array()).to_oklab().l < 0.75
            {
                Color::WHITE
            } else {
                Color::BLACK
            };
        }
        if let Some(roles) = tokens.material_roles {
            colors.dialog_bg = roles.surface_container_high;
        }
        Self::resolve(style, tokens, colors)
    }

    fn resolve(style: Style, tokens: Tokens, colors: Colors) -> Self {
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
            // libadwaita's --dim-opacity is relative to the inherited foreground.
            dim_opacity: if style == Style::Adwaita { 0.55 } else { 0.62 },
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
            primary_container: tokens
                .material_roles
                .map_or(colors.card_bg, |r| r.primary_container),
            on_primary_container: tokens
                .material_roles
                .map_or(colors.card_fg, |r| r.on_primary_container),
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
            code_theme: CodeTheme::Auto,
            radius: shell.corner_radius,
            window_radius: shell.window_radius,
            accent: tokens.accent,
            system_material: tokens.material,
            material: tokens.material_roles,
            button_appearance: tokens.button,
            standalone_accent,
            glass: crate::GlassSettings::default(),
            glass_control_size: None,
            active_window: true,
            palette,
        }
    }

    /// Override the default mini switches and regular sliders for this subtree.
    pub fn with_glass_control_size(mut self, size: crate::GlassControlSize) -> Self {
        self.glass_control_size = Some(size);
        self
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
        let mut resolved =
            Self::resolve(self.style, tokens, colors).with_glass_settings(self.glass);
        resolved.glass_control_size = self.glass_control_size;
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
                let on_muted =
                    Color::<f32>::WHITE.alpha_multiply(if self.colors.dark { 0.88 } else { 0.96 });
                self.colors.accent_bg = muted;
                self.colors.accent_fg = on_muted;
                self.standalone_accent = muted;
                self.palette.primary = muted;
                self.palette.on_primary = on_muted;
            }
        }
        self
    }

    // The default macOS control tint stays blue in both appearances.
    fn control_accent(&self) -> Color {
        if self.active_window && self.accent.is_none() {
            crate::rgb(0x007aff)
        } else {
            self.palette.primary
        }
    }

    pub(super) fn glass_highlight(&self) -> Color {
        if self.active_window {
            self.control_accent()
        } else {
            self.palette
                .foreground
                .with_alpha(crate::math::GLASS_INACTIVE_ALPHA)
        }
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
        let frost = self.glass.tint;
        let alpha = clear_alpha + (frosted_alpha - clear_alpha) * frost;
        Some(crate::GlassStyle {
            frost,
            blur,
            refraction,
            tint: color.alpha_multiply(alpha),
        })
    }
}

impl crate::Theme for ResolvedTheme {
    fn tooltip_colors(&self) -> (Color, Color, Color) {
        if self.style == Style::Adwaita {
            (
                self.colors.shade.with_alpha(0.8),
                Color::WHITE,
                Color::<f32>::WHITE.alpha_multiply(0.1),
            )
        } else if self.style == Style::LiquidGlass {
            // Sampled from light and dark NSToolTipPanel content views.
            let (fill, ink) = if self.colors.dark {
                (0x3a3a3a, 0xebebeb)
            } else {
                (0xe4e4e4, 0x454545)
            };
            (crate::rgb(fill), crate::rgb(ink), Color::TRANSPARENT)
        } else {
            let (fill, ink, _) = self.palette.tooltip_colors();
            (fill, ink, Color::TRANSPARENT)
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
                track: self.colors.window_fg.alpha_multiply(if self.colors.dark {
                    0.09
                } else {
                    0.07
                }),
                active: (!self.active_window).then(|| {
                    if self.colors.dark {
                        Color::<f32>::WHITE.alpha_multiply(0.16)
                    } else {
                        self.colors.window_fg.alpha_multiply(0.14)
                    }
                }),
                separator: Some(self.colors.window_fg.alpha_multiply(if self.colors.dark {
                    0.16
                } else {
                    0.12
                })),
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
                let ink = if self.colors.dark {
                    Color::<f32>::WHITE
                } else {
                    Color::<f32>::BLACK
                };
                ink.alpha_multiply(0.05)
            } else {
                self.colors.card_shade
            }),
            separator_inset: if mac { 10. } else { 0. },
            card_shadow: self.style == Style::Adwaita,
        }
    }

    fn cursor_blink(&self, settings: crate::CursorBlink) -> crate::CursorBlink {
        crate::CursorBlink {
            style: self.style,
            ..settings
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
                entry.focus_width = 3.5;
                let ring = if self.accent.is_some() {
                    self.colors.accent_bg
                } else if self.colors.dark {
                    crate::rgb(0x19abff)
                } else {
                    crate::rgb(0x0069f5)
                };
                entry.focus = ring.alpha_multiply(0.5);
                entry.focused_label = self.control_accent();
                let ink = if self.colors.dark {
                    Color::<f32>::WHITE
                } else {
                    Color::<f32>::BLACK
                };
                entry.placeholder = ink.alpha_multiply(0.5);
                entry.icon = ink.alpha_multiply(if self.colors.dark { 0.55 } else { 0.5 });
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
                    // AndroidX SearchBarTokens uses a filled capsule and a caret.
                    entry.background = roles.surface_container_high;
                    entry.focused_background = Some(roles.secondary_container);
                    entry.focused_label = roles.primary;
                    entry.border = Color::TRANSPARENT;
                    entry.focus = Color::TRANSPARENT;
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
        // Light glass whitens progressively. Dark glass keeps its luminous
        // face through the middle of the tint range, then darkens.
        let frost = self.glass.tint;
        let (base, clear, frosted) = if self.colors.dark {
            let weight = (2. * frost - 1.).max(0.);
            (
                Color::<f32>::WHITE.lerp(crate::rgb(0x28282a), weight),
                0.13,
                0.13 + 0.33 * weight,
            )
        } else {
            (Color::WHITE, 0.10, 0.40 + 0.15 * frost)
        };
        self.frosted_glass(base, clear, frosted, 13., 60.)
    }

    fn action_surface(&self) -> ButtonSurface {
        if let Some(roles) = self.material {
            return ButtonSurface::Fill(roles.surface_container_highest);
        }
        if self.style == Style::LiquidGlass {
            if self.active_window
                && let Some(glass) = self.glass_style()
            {
                return ButtonSurface::Glass(glass);
            }
            return ButtonSurface::Bordered {
                fill: crate::rgb(match (self.active_window, self.colors.dark) {
                    (true, true) => 0x161616,
                    (true, false) => 0xffffff,
                    (false, true) => 0x424242,
                    (false, false) => 0xf3f3f3,
                }),
                border: Color::<f32>::BLACK.alpha_multiply(if self.colors.dark {
                    0.28
                } else {
                    0.09
                }),
                width: 0.5,
            };
        }
        ButtonSurface::Bordered {
            fill: self.colors.card_bg,
            border: self.colors.border.alpha_multiply(0.8),
            width: 1.,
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
    fn toast_style(&self) -> Style {
        self.style
    }

    fn alert_style(&self, short: bool) -> crate::AlertStyle {
        let mut style = crate::AlertStyle::new(self.style, self.palette(), short);
        if self.style == Style::LiquidGlass {
            let (base, alpha) = if self.colors.dark {
                (0x585858, 0.44)
            } else {
                (0xfffefe, 0.61)
            };
            style.glass = self.frosted_glass(crate::rgb(base), alpha, 0.86, 11., 60.);
        }
        style
    }

    fn alert_motion(&self) -> crate::ModalStyle {
        let mut style = self.modal_style();
        if self.style == Style::LiquidGlass {
            style.transition = crate::ModalTransition::AlertZoom;
            style.motion = crate::math::MACOS_ALERT;
            style.exit = crate::math::MACOS_ALERT;
        }
        style
    }

    fn button_visual(&self, mut input: crate::ButtonInput) -> ButtonVisual {
        if self.style == Style::LiquidGlass {
            if input.radius == crate::Radius::Style
                && input.style.variant != crate::ButtonVariant::Text
            {
                input.radius = crate::Radius::Full;
            }
            use crate::{ButtonColor, ButtonVariant};
            let variant = input.style.variant;
            match variant {
                ButtonVariant::Action | ButtonVariant::Surface | ButtonVariant::Contained => {
                    let dark = self.colors.dark;
                    let disabled = input.state.disabled;
                    let ink = if dark {
                        Color::<f32>::WHITE
                    } else {
                        Color::<f32>::BLACK
                    };
                    let action = variant == ButtonVariant::Action;
                    let mut appearance = self.button_appearance();
                    let (tint, label) = match input.style.color {
                        ButtonColor::Primary => (self.control_accent(), self.palette.on_primary),
                        ButtonColor::Error => (self.palette.error, self.palette.on_error),
                        ButtonColor::Neutral => (self.colors.window_fg, self.colors.window_fg),
                    };
                    let tinted = variant != ButtonVariant::Surface
                        && input.style.color != ButtonColor::Neutral;
                    let (surface, foreground) = if action {
                        // Disabled and inactive glass actions share the neutral platter.
                        let tinted = tinted && !disabled && self.active_window;
                        appearance.pressed_overlay = Some(if !tinted {
                            ink.alpha_multiply(if dark { 0.19 } else { 0.02 })
                        } else if input.style.color == ButtonColor::Primary && self.accent.is_none()
                        {
                            // The system blue highlight shifts toward cyan in dark mode.
                            if dark {
                                crate::rgb(0x26ffff).alpha_multiply(0.37)
                            } else {
                                crate::rgb(0x0000ff).alpha_multiply(0.06)
                            }
                        } else {
                            ink.alpha_multiply(if dark { 0.18 } else { 0.06 })
                        });
                        let foreground = if !self.active_window {
                            self.colors
                                .window_fg
                                .alpha_multiply(if disabled { 0.38 } else { 0.45 })
                        } else if disabled {
                            ink.alpha_multiply(if dark { 0.26 } else { 0.30 })
                        } else if tinted {
                            label
                        } else {
                            ink
                        };
                        let surface = if tinted {
                            self.frosted_glass(tint, 0.84, 0.92, 13., 60.)
                                .map_or(ButtonSurface::Fill(tint), ButtonSurface::Glass)
                        } else {
                            self.action_surface()
                        };
                        (surface, foreground)
                    } else {
                        appearance.pressed_overlay = Some(ink.alpha_multiply(25. / 255.));
                        let (fill, foreground) = if tinted {
                            (
                                tint.alpha_multiply(if disabled { 0.69 } else { 1. }),
                                label.alpha_multiply(if disabled { 0.5 } else { 1. }),
                            )
                        } else if input.style.color == ButtonColor::Error {
                            let red = crate::rgb(if dark { 0xf01e14 } else { 0xff383c });
                            let opacity = if disabled { 0.3 } else { 1. };
                            (
                                self.palette.error.alpha_multiply(0.25 * opacity),
                                red.alpha_multiply(opacity),
                            )
                        } else {
                            let fg = if input.style.color == ButtonColor::Neutral {
                                ink.alpha_multiply(0.85)
                            } else {
                                tint
                            };
                            (
                                ink.alpha_multiply(if disabled { 0.04 } else { 0.075 }),
                                fg.alpha_multiply(if disabled { 0.30 } else { 1. }),
                            )
                        };
                        (ButtonSurface::Fill(fill), foreground)
                    };
                    return ButtonVisual {
                        appearance,
                        radius: if action {
                            crate::Radius::Full
                        } else {
                            input.radius
                        },
                        foreground,
                        raised: false,
                        surface,
                        surface_opacity: 1.,
                        focus: (self.active_window && input.state.focused)
                            .then_some(self.colors.accent_bg),
                    };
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
        if input.style.variant == crate::ButtonVariant::Connected
            && let Some(roles) = self.material
        {
            let (fill, foreground) = if input.state.disabled {
                (
                    roles.on_surface.alpha_multiply(0.10),
                    roles.on_surface_variant.alpha_multiply(0.38),
                )
            } else if input.state.selected {
                (roles.primary, roles.on_primary)
            } else {
                // Nori windows already use SurfaceContainer as the backdrop.
                (roles.surface_container_highest, roles.on_surface_variant)
            };
            return ButtonVisual {
                appearance: ButtonAppearance {
                    radius: 8.,
                    pressed_radius: Some(4.),
                    selected_radius: Some(f32::MAX),
                    ..self.button_appearance()
                },
                radius: crate::Radius::Style,
                foreground,
                raised: false,
                surface: ButtonSurface::Fill(fill),
                surface_opacity: 1.,
                focus: input.state.focused.then_some(if input.state.selected {
                    roles.on_primary
                } else {
                    roles.primary
                }),
            };
        }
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
        crate::button::themed_button(input, palette, self.button_appearance())
    }

    fn modal_style(&self) -> crate::ModalStyle {
        let mut style = self.style.modal_style();
        if self.style == Style::LiquidGlass {
            // AppKit draws the window background, a faint adaptive tint in
            // dark mode, then black. Each pass rounds to the target format.
            style.scrim_tints = Some(if self.colors.dark {
                // Neutral fallback for the wallpaper-dependent chameleon layer,
                // measured with the native gray ramp in sRGB.
                [
                    crate::rgb(0x1e1e1e).with_alpha(0.5),
                    Color::new(0.4, 0.4, 0.4, 0.025),
                ]
            } else {
                [Color::WHITE.with_alpha(0.5), Color::TRANSPARENT]
            });
        }
        style
    }

    fn dropdown_style(&self) -> crate::DropdownStyle {
        let mut style = self.style.spec().dropdown;
        style.surface = self.colors.popover_bg;
        style.foreground = self.colors.popover_fg;
        match self.style {
            Style::Adwaita => {}
            Style::MaterialExpressive => {
                style.motion = self.button_appearance.spatial_timing;
                style.exit = self.button_appearance.timing;
            }
            Style::LiquidGlass => {
                use crate::GlassControlSize::*;
                let size = self.glass_control_size.unwrap_or(Regular);
                style.glass_size = Some(size);
                (style.row_height, style.indicator_size) = match size {
                    Mini => (19., 9.),
                    Small => (22., 11.),
                    Regular | Large => (24., 12.),
                };
                let dark = self.colors.dark;
                style.surface = crate::rgb(if dark { 0x454545 } else { 0xffffff });
                style.glass = (!self.glass.reduce_transparency).then_some(crate::GlassStyle {
                    frost: self.glass.tint,
                    tint: style.surface,
                    blur: 13.,
                    refraction: 60.,
                });
                style.border = self.colors.window_fg.alpha_multiply(0.15);
                style.hover_fill = Some((self.control_accent(), self.colors.accent_fg));
            }
        }
        style
    }

    fn scroll_behavior(&self) -> crate::ScrollBehavior {
        self.style.scroll_behavior()
    }

    fn scroll_visual(&self, effect: crate::ScrollEffect) -> crate::ScrollVisual {
        use crate::RefreshGlyph;
        let colors = self.palette();
        let behavior = self.scroll_behavior();
        let (surface, foreground, glyph, metrics) = match self.style {
            Style::LiquidGlass => (
                Color::TRANSPARENT,
                // UIRefreshControl multiplies the spoke and replicator tints.
                crate::rgb(if self.colors.dark { 0xd9d9eb } else { 0x0e0e12 }).with_alpha(0.6),
                RefreshGlyph::RadialBars,
                Some((
                    crate::RefreshIndicator::RADIAL_INSET,
                    self.spinner_style().default_diameter(),
                )),
            ),
            Style::Adwaita => (
                colors.popover,
                colors.on_popover.with_alpha(1.),
                RefreshGlyph::Circular,
                None,
            ),
            Style::MaterialExpressive => (
                colors.primary_container,
                colors.on_primary_container,
                RefreshGlyph::Expressive,
                Some((behavior.refresh_threshold, 48.)),
            ),
        };
        crate::scroll_effect::resolve(effect, behavior, foreground, surface, glyph, metrics)
    }

    fn stepper_style(&self) -> crate::StepperStyle {
        self.style.spec().stepper
    }

    fn spinner_style(&self) -> crate::SpinnerStyle {
        match self.style {
            Style::LiquidGlass => crate::SpinnerStyle::Radial,
            Style::MaterialExpressive => crate::SpinnerStyle::Expressive,
            Style::Adwaita => crate::SpinnerStyle::Circular,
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
            (style.padding, style.thumb_size) = if crate::MATERIAL_DESKTOP {
                (3., 22.)
            } else {
                (4., 24.)
            };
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
            let (glass, padding, travel) = self
                .glass_control_size
                .unwrap_or(crate::GlassControlSize::Mini)
                .switch();
            style.glass = Some(glass);
            style.padding = padding;
            style.travel = travel;
            style.motion = crate::math::GLASS_SWITCH;
            style.press_motion = Some(if state.pressed {
                crate::math::SWITCH_LIFT
            } else {
                style.motion
            });
            style.track = if state.selected {
                self.glass_highlight()
            } else {
                self.colors
                    .window_fg
                    .with_alpha(crate::math::GLASS_RAIL_ALPHA)
            };
            return style;
        }
        if self.style != Style::Adwaita {
            return style;
        }
        // libadwaita's _switch.scss and the trough and slider colors in _colors.scss.
        let shade = self.colors.shade.with_alpha(0.2);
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
