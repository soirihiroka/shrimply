//! Renderer-independent themes, role colors, and motion for Nori controls.

mod button;
mod chrome;
pub use chrome::{
    AlertStyle, CaptionStyle, DismissPlacement, HeaderStyle, Responses, SheetButton, SheetFooter,
    SheetStyle,
};
mod check;
pub use check::{CheckMotion, CheckStyle};
mod colors;
mod resolved;
pub use colors::Colors;
pub use resolved::ResolvedTheme;
mod math;
pub use math::{
    CursorBlink, EDGE_BOUNCE_PEAK, GLASS_DRAIN, GLASS_LIFT, GLASS_LIFT_IN, GLASS_PRESS_SETTLE,
    GLASS_TRACK, GlassMotion, GlassSliderLift, GlassSliderMotion, MaterialNavigation,
    OVERSHOOT_MAX_DISTANCE, OVERSHOOT_VISIBLE_DISTANCE, PagePose, SWITCH_LIFT, edge_bounce,
    glass_slider_lag, glass_switch_track, glass_track_layers, loading_indicator,
    overshoot_distance, refresh_spin_progress, rubber_band, rubber_band_inverse, scroll_stretch,
    stretch_impulse,
};
mod presets;
mod scale;
mod scroll_effect;
pub use scale::{GlassControlSize, GlassHandleStyle, ScaleStyle, ThumbDetail};
mod switch;

use panko::{Color, Vec2};
use panko_interpolation::cubic_bezier;
use std::{
    sync::{Arc, LazyLock},
    time::Duration,
};

pub use button::{
    ButtonColor, ButtonInput, ButtonState, ButtonStyle, ButtonSurface, ButtonVariant, ButtonVisual,
    Radius,
};
pub use ika_fonts::typography::Typography;
pub use presets::{MATERIAL_DESKTOP, SurfaceShapes};
pub use scroll_effect::{
    OverscrollMode, RefreshGlyph, RefreshIndicator, ScrollBehavior, ScrollEffect, ScrollVisual,
    SwipeRefresh,
};
pub use switch::{SwitchShadow, SwitchStyle};

#[derive(Clone, Copy)]
pub struct Timing {
    pub duration: Duration,
    pub easing: fn(f64) -> f64,
}

impl PartialEq for Timing {
    fn eq(&self, other: &Self) -> bool {
        self.duration == other.duration && std::ptr::fn_addr_eq(self.easing, other.easing)
    }
}

impl Timing {
    pub fn sample(self, from: f64, to: f64, elapsed: Duration) -> (f64, bool) {
        if elapsed >= self.duration {
            return (to, false);
        }
        let progress = elapsed.div_duration_f64(self.duration);
        (from + (to - from) * (self.easing)(progress), true)
    }
}

const BACKGROUND_TIMING: Timing = Timing {
    duration: Duration::from_millis(200),
    easing: |progress| f64::from(cubic_bezier(progress as f32, 0.25, 0.46, 0.45, 0.94)),
};
pub const DEFAULT_CORNER_RADIUS: f32 = 9.0;

#[derive(Clone, Copy, PartialEq)]
pub struct ButtonAppearance {
    pub radius: f32,
    pub timing: Timing,
    pub spatial_timing: Timing,
    pub pressed_scale: f32,
    /// Explicit press color for buttons with a fixed face independent of the label.
    pub pressed_overlay: Option<Color>,
    pub pressed_radius: Option<f32>,
    pub selected_radius: Option<f32>,
    pub ripple: bool,
}

impl ButtonAppearance {
    pub(crate) const DEFAULT: Self = Self {
        radius: DEFAULT_CORNER_RADIUS,
        timing: BACKGROUND_TIMING,
        spatial_timing: BACKGROUND_TIMING,
        pressed_scale: 1.0,
        pressed_overlay: None,
        pressed_radius: None,
        selected_radius: None,
        ripple: false,
    };
}

impl Default for ButtonAppearance {
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct Palette {
    pub dark: bool,
    pub background: Color,
    pub sidebar: Color,
    pub on_sidebar: Color,
    pub sidebar_border: Color,
    pub on_panel: Color,
    pub on_dialog: Color,
    pub header: Color,
    pub on_header: Color,
    pub popover: Color,
    pub on_popover: Color,
    pub foreground: Color,
    pub dim_opacity: f32,
    pub panel: Color,
    pub dialog: Color,
    pub surface: Color,
    pub on_surface: Color,
    pub list_surface: Color,
    pub on_list_surface: Color,
    pub list_radius: f32,
    pub primary: Color,
    pub on_primary: Color,
    pub primary_container: Color,
    pub on_primary_container: Color,
    pub error: Color,
    pub on_error: Color,
    pub border: Color,
    pub shade: Color,
    pub corner_radius: f32,
    pub dialog_radius: f32,
    pub bordered_surfaces: bool,
    pub tonal_surface: bool,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum SpinnerStyle {
    #[default]
    Circular,
    Radial,
    Expressive,
}

impl SpinnerStyle {
    /// Diameter for a standalone activity indicator, in logical points.
    pub const fn default_diameter(self) -> f32 {
        match self {
            Self::Radial => 24.,
            Self::Circular | Self::Expressive => 32.,
        }
    }
}

/// Increment and decrement stay separate accessible buttons in both presentations.
#[derive(Clone, Copy)]
pub enum StepperStyle {
    Horizontal {
        diameter: f32,
        spacing: f32,
    },
    Vertical {
        size: Vec2,
        spacing: f32,
        arrow: f32,
    },
}

impl StepperStyle {
    pub const STANDARD: Self = Self::Horizontal {
        diameter: 30.,
        spacing: 10.,
    };
}

#[derive(Clone, Copy)]
pub struct ScrollbarStyle {
    pub track: Color,
    pub thumb: Color,
    pub outline: Color,
}

#[derive(Clone, Copy)]
pub struct ScrollbarLayout {
    pub thickness: [f32; 2],
    pub edge_inset: [f32; 2],
    pub end_inset: f32,
    pub min_thumb: f64,
    pub max_thumb_fraction: f64,
    pub fade: Option<ScrollbarFade>,
}

impl ScrollbarLayout {
    pub const OVERLAY: Self = Self {
        thickness: [3.0, 8.0],
        edge_inset: [4.0, 8.0],
        end_inset: 9.0,
        min_thumb: 40.0,
        max_thumb_fraction: 1.0,
        fade: None,
    };
}

impl Default for ScrollbarLayout {
    fn default() -> Self {
        Self::OVERLAY
    }
}

#[derive(Clone, Copy)]
pub struct ScrollbarFade {
    pub delay: Duration,
    pub duration: Duration,
}

#[derive(Clone, Copy)]
pub enum ModalTransition {
    Zoom(f32),
    ZoomIn(f32),
    AlertZoom,
    SlideFromTop,
}

#[derive(Clone, Copy)]
pub struct ModalStyle {
    /// Window, natural content size, and whether a bottom sheet was explicitly
    /// requested. Automatic presentation may return None for a floating dialog.
    pub bottom_sheet: fn(Vec2, Vec2, bool) -> Option<Vec2>,
    pub transition: ModalTransition,
    pub motion: Timing,
    pub exit: Timing,
    pub shadow: f32,
    /// Parent tint layers, applied before the dimming scrim.
    pub scrim_tints: Option<[Color; 2]>,
    pub border: Color,
    pub scrim: Color,
    pub outer_padding: fn(Vec2) -> Vec2,
}

impl ModalStyle {
    pub(crate) const DEFAULT: Self = Self {
        bottom_sheet: |window, size, requested| requested.then(|| size.min(window)),
        transition: ModalTransition::Zoom(0.98),
        motion: Timing {
            duration: Duration::from_millis(160),
            easing: panko_interpolation::ease_out_cubic,
        },
        exit: Timing {
            duration: Duration::from_millis(140),
            easing: panko_interpolation::ease_out_cubic,
        },
        shadow: 7.0,
        scrim_tints: None,
        border: Color {
            a: 0.07,
            ..Color::WHITE
        },
        scrim: Color {
            a: 0.38,
            ..Color::BLACK
        },
        outer_padding: |_| Vec2::ZERO,
    };
}

impl Default for ModalStyle {
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[derive(Clone, Copy)]
pub struct DropdownStyle {
    pub glass_size: Option<GlassControlSize>,
    pub glass: Option<GlassStyle>,
    pub surface: Color,
    pub foreground: Color,
    pub border: Color,
    pub radius: f32,
    pub row_radius: f32,
    /// Horizontal space between the row background and its label or shortcut.
    pub row_padding: f32,
    /// Space between visible row backgrounds, included in the hit targets.
    pub row_gap: f32,
    pub separator_inset: f32,
    pub separator_align_label: bool,
    pub hover_fill: Option<(Color, Color)>,
    pub indicator_size: f32,
    pub indicator_gap: f32,
    pub shortcut_opacity: f32,
    pub separator_height: f32,
    pub page_motion: Timing,
    pub shadows: &'static [(f32, f32, f32, f32)],
    pub padding: f32,
    pub gap: f32,
    pub row_height: f32,
    pub opening_scale: f32,
    pub motion: Timing,
    pub exit: Timing,
    pub placement: DropdownPlacement,
    pub indicator: DropdownIndicator,
    pub minimum_width: f32,
    pub max_content_height: f32,
    /// Minimum list area and entry height for a searchable popup.
    pub search_minimum: Vec2,
    pub search_height: f32,
    /// GTK menu_sheet content width, maximum list height and outer margin.
    pub sheet_content: Vec2,
    pub sheet_padding: f32,
    /// Search stays above a bounded list, including while filtering.
    pub sheet_search_height: [f32; 2],
    pub arrow_width: f32,
    pub match_trigger_width: bool,
    /// Internal inset of a framed selector. Unframed values share the row edge.
    pub trigger_padding: Option<f32>,
}

#[derive(Clone, Copy)]
pub struct GlassStyle {
    /// Liquid Glass face and blur-fill blend, independent of accent opacity.
    pub frost: f32,
    pub blur: f32,
    pub refraction: f32,
    pub tint: Color,
}

/// Platform glass frostiness and transparency accessibility preferences.
/// Non-macOS platforms keep the default values (`tint: 0.0`, `reduce_transparency: false`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GlassSettings {
    /// macOS Liquid Glass frost amount from `0.0` (Clear) to `1.0` (Tinted/Frosted).
    pub tint: f32,
    /// macOS Reduce Transparency accessibility setting.
    pub reduce_transparency: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub struct ToggleGroupStyle {
    pub track: Color,
    /// Active segment fill; `None` renders the selected segment as a primary pill.
    pub active: Option<Color>,
    pub separator: Option<Color>,
}

#[derive(Clone, Copy)]
pub enum DropdownPlacement {
    BelowStart,
    BelowCenter,
    BelowEnd,
    OverSelected,
}

#[derive(Clone, Copy)]
pub enum DropdownIndicator {
    Leading,
    Trailing,
    AfterLabel,
}

impl DropdownStyle {
    pub(crate) const BASE: Self = Self {
        glass_size: None,
        glass: None,
        surface: Color::TRANSPARENT,
        foreground: Color::TRANSPARENT,
        border: Color::TRANSPARENT,
        radius: 4.0,
        row_radius: 4.0,
        row_padding: 10.,
        row_gap: 0.,
        separator_inset: 0.,
        separator_align_label: false,
        hover_fill: None,
        indicator_size: 16.,
        indicator_gap: 8.,
        shortcut_opacity: 0.55,
        separator_height: 9.,
        // GtkPopoverMenu uses GtkStack's slide-left-right transition.
        page_motion: Timing {
            duration: Duration::from_millis(200),
            easing: panko_interpolation::ease_out_cubic,
        },
        shadows: &[(0., 2., 5., 0.24)],
        padding: 4.0,
        gap: 4.0,
        row_height: 32.0,
        opening_scale: 0.98,
        motion: ModalStyle::DEFAULT.motion,
        exit: ModalStyle::DEFAULT.exit,
        placement: DropdownPlacement::BelowEnd,
        indicator: DropdownIndicator::Trailing,
        minimum_width: 0.0,
        max_content_height: f32::INFINITY,
        search_minimum: Vec2::new(280., 240.),
        search_height: 34.,
        sheet_content: Vec2::new(360., 560.),
        sheet_padding: 12.,
        sheet_search_height: [180., 240.],
        arrow_width: 0.0,
        match_trigger_width: false,
        trigger_padding: Some(8.),
    };

    pub fn from_palette(colors: Palette) -> Self {
        Self {
            surface: colors.dialog,
            foreground: colors.foreground,
            border: colors.border,
            ..Self::BASE
        }
    }
}

impl ScrollbarStyle {
    pub fn overlay(foreground: Color, outline: Color, expansion: f32, active: bool) -> Self {
        let expansion = expansion.clamp(0.0, 1.0);
        Self {
            track: foreground.alpha_multiply(0.10 * expansion),
            thumb: foreground.alpha_multiply(if active {
                0.60
            } else {
                0.20 + 0.20 * expansion
            }),
            outline: outline.alpha_multiply(0.35 + 0.25 * expansion),
        }
    }

    pub fn alpha_multiply(self, opacity: f32) -> Self {
        Self {
            track: self.track.alpha_multiply(opacity),
            thumb: self.thumb.alpha_multiply(opacity),
            outline: self.outline.alpha_multiply(opacity),
        }
    }
}

pub(crate) fn rgb(hex: u32) -> Color {
    Color::from(Color::from_rgb_u32(hex))
}

impl Theme for Palette {
    fn palette(&self) -> Palette {
        *self
    }
}

/// Shape is resolved against the actual allocated short side by the renderer.
#[derive(Clone, Copy, PartialEq)]
pub enum Shape {
    Rounded(f32),
    Continuous(f32),
    Capsule,
}

#[derive(Clone, Copy, PartialEq)]
pub struct FilledField {
    pub background: Color,
    pub indicator: Color,
    pub focused: Color,
    pub top_radius: f32,
}

#[derive(Clone, Copy, PartialEq)]
pub struct EntryStyle {
    pub focus_width: f32,
    pub filled_row: Option<FilledField>,
    pub focused_background: Option<Color>,
    pub shape: Shape,
    pub background: Color,
    pub border: Color,
    pub focus: Color,
    pub horizontal_padding: f32,
    pub icon_gap: f32,
    pub icon: Color,
    pub placeholder: Color,
    pub focused_label: Color,
}

impl EntryStyle {
    pub fn from_palette(colors: Palette) -> Self {
        Self {
            focus_width: 2.,
            filled_row: None,
            focused_background: None,
            shape: Shape::Rounded(colors.corner_radius),
            background: colors.panel,
            border: if colors.bordered_surfaces {
                colors.foreground.alpha_multiply(0.16)
            } else {
                Color::TRANSPARENT
            },
            focus: colors.primary.alpha_multiply(0.5),
            horizontal_padding: 9.,
            icon_gap: 4.,
            icon: colors.foreground.alpha_multiply(0.70),
            placeholder: colors.foreground.alpha_multiply(0.65),
            focused_label: colors.foreground,
        }
    }
}

/// Appearance of a group of rows. A separator joins rows into a card.
/// Without one, each row has its own shape, clipped by the outer card.
#[derive(Clone, Copy, PartialEq)]
pub struct RowGroupStyle {
    pub fill: Color,
    pub outer: f32,
    pub inner: f32,
    pub gap: f32,
    pub separator: Option<Color>,
    pub separator_inset: f32,
    pub card_shadow: bool,
}

impl RowGroupStyle {
    pub fn from_palette(palette: Palette) -> Self {
        Self {
            fill: palette.list_surface,
            outer: palette.list_radius,
            inner: 0.,
            gap: 0.,
            separator: Some(palette.border),
            separator_inset: 0.,
            card_shadow: false,
        }
    }
}

pub trait Theme {
    /// Applied to sibling cards only while a section has the editor's attention.
    fn inactive_card_overlay(&self) -> Color {
        self.palette().background.alpha_multiply(0.18)
    }

    fn row_group_style(&self) -> RowGroupStyle {
        RowGroupStyle::from_palette(self.palette())
    }

    fn palette(&self) -> Palette;

    fn cursor_blink(&self, settings: CursorBlink) -> CursorBlink {
        settings
    }

    fn entry_style(&self, _search: bool) -> EntryStyle {
        EntryStyle::from_palette(self.palette())
    }

    fn toast_style(&self) -> Style {
        Style::Adwaita
    }

    /// Background, text and outline of a transient tooltip.
    fn tooltip_colors(&self) -> (Color, Color, Color) {
        let colors = self.palette();
        (colors.popover, colors.on_popover, colors.border)
    }

    /// Track, optional inactive active-pill fill, and dividers for segmented groups.
    fn toggle_group_style(&self) -> Option<ToggleGroupStyle> {
        None
    }

    fn continuous_corners(&self) -> bool {
        false
    }

    fn window_active(&self) -> bool {
        true
    }

    fn glass_settings(&self) -> GlassSettings {
        GlassSettings::default()
    }

    fn typography(&self) -> Arc<Typography> {
        static STYLE: LazyLock<Arc<Typography>> = LazyLock::new(Arc::default);
        STYLE.clone()
    }

    /// Resolve the indicator separately from its hit area and accessibility role.
    fn check_timing(&self, _radio: bool, _selected: bool) -> Timing {
        self.button_appearance().timing
    }
    fn check_style(&self, radio: bool, state: ButtonState, motion: CheckMotion) -> CheckStyle {
        CheckStyle::from_palette(self.palette(), radio, state, motion)
    }

    fn scale_style(&self, hover: f32, _press: f32) -> ScaleStyle {
        ScaleStyle::from_palette(self.palette(), hover)
    }

    fn switch_style(&self, state: ButtonState) -> SwitchStyle {
        SwitchStyle::from_palette(self.palette(), state)
    }

    fn stepper_style(&self) -> StepperStyle {
        StepperStyle::STANDARD
    }

    fn spinner_style(&self) -> SpinnerStyle {
        SpinnerStyle::Circular
    }

    fn scrollbar_layout(&self) -> ScrollbarLayout {
        ScrollbarLayout::default()
    }

    fn scrollbar_style(&self, expansion: f32, active: bool) -> ScrollbarStyle {
        let colors = self.palette();
        ScrollbarStyle::overlay(colors.foreground, colors.panel, expansion, active)
    }

    fn header_style(&self) -> crate::HeaderStyle {
        Style::Adwaita.header_style()
    }
    fn sheet_style(&self) -> crate::SheetStyle {
        Style::Adwaita.sheet_style()
    }
    fn about_style(&self) -> crate::SheetStyle {
        self.sheet_style()
    }
    fn alert_style(&self, short: bool) -> crate::AlertStyle {
        AlertStyle::new(Style::Adwaita, self.palette(), short)
    }

    fn alert_motion(&self) -> ModalStyle {
        self.modal_style()
    }

    fn modal_style(&self) -> ModalStyle {
        ModalStyle::default()
    }

    fn dropdown_style(&self) -> DropdownStyle {
        DropdownStyle::from_palette(self.palette())
    }

    fn glass_style(&self) -> Option<GlassStyle> {
        None
    }

    fn action_surface(&self) -> ButtonSurface {
        let palette = self.palette();
        ButtonSurface::Bordered {
            fill: palette.surface,
            border: palette.border,
            width: 1.,
        }
    }

    fn scroll_behavior(&self) -> ScrollBehavior {
        ScrollBehavior::default()
    }

    fn scroll_visual(&self, effect: ScrollEffect) -> ScrollVisual {
        let colors = self.palette();
        scroll_effect::resolve(
            effect,
            self.scroll_behavior(),
            colors.foreground,
            Color::TRANSPARENT,
            RefreshGlyph::Circular,
            None,
        )
    }

    fn button_appearance(&self) -> ButtonAppearance {
        ButtonAppearance::default()
    }

    fn button_visual(&self, input: ButtonInput) -> ButtonVisual {
        button::themed_button(input, self.palette(), self.button_appearance())
    }
}

macro_rules! forward_theme {
    ($(fn $name:ident(&self $(, $arg:ident : $ty:ty)*) $(-> $ret:ty)?;)*) => {
        $(
            fn $name(&self $(, $arg: $ty)*) $(-> $ret)? {
                (**self).$name($($arg),*)
            }
        )*
    };
}

impl<T: Theme + ?Sized> Theme for &T {
    forward_theme! {
        fn inactive_card_overlay(&self) -> Color;
        fn row_group_style(&self) -> RowGroupStyle;
        fn cursor_blink(&self, settings: CursorBlink) -> CursorBlink;
        fn entry_style(&self, search: bool) -> EntryStyle;
        fn toast_style(&self) -> Style;
        fn tooltip_colors(&self) -> (Color, Color, Color);
        fn toggle_group_style(&self) -> Option<ToggleGroupStyle>;
        fn continuous_corners(&self) -> bool;
        fn window_active(&self) -> bool;
        fn glass_settings(&self) -> GlassSettings;
        fn typography(&self) -> Arc<Typography>;
        fn check_timing(&self, radio: bool, selected: bool) -> Timing;
        fn check_style(&self, radio: bool, state: ButtonState, motion: CheckMotion) -> CheckStyle;
        fn scale_style(&self, hover: f32, press: f32) -> ScaleStyle;
        fn switch_style(&self, state: ButtonState) -> SwitchStyle;
        fn stepper_style(&self) -> StepperStyle;
        fn spinner_style(&self) -> SpinnerStyle;
        fn scrollbar_layout(&self) -> ScrollbarLayout;
        fn scrollbar_style(&self, expansion: f32, active: bool) -> ScrollbarStyle;
        fn header_style(&self) -> crate::HeaderStyle;
        fn sheet_style(&self) -> crate::SheetStyle;
        fn about_style(&self) -> crate::SheetStyle;
        fn alert_style(&self, short: bool) -> crate::AlertStyle;
        fn alert_motion(&self) -> ModalStyle;
        fn modal_style(&self) -> ModalStyle;
        fn dropdown_style(&self) -> DropdownStyle;
        fn glass_style(&self) -> Option<GlassStyle>;
        fn action_surface(&self) -> ButtonSurface;
        fn scroll_behavior(&self) -> ScrollBehavior;
        fn scroll_visual(&self, effect: ScrollEffect) -> ScrollVisual;
        fn palette(&self) -> Palette;
        fn button_appearance(&self) -> ButtonAppearance;
        fn button_visual(&self, input: ButtonInput) -> ButtonVisual;
    }
}

#[derive(Clone, Copy, Debug)]
pub struct PlatformPalette {
    pub window_bg: Color,
    pub window_fg: Color,
    pub view_bg: Color,
    pub view_fg: Color,
    pub alternate_bg: Color,
    pub button_bg: Color,
    pub button_fg: Color,
    pub border: Color,
    pub accent_bg: Color,
    pub accent_fg: Color,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Style {
    #[cfg_attr(not(any(target_os = "macos", target_os = "android")), default)]
    Adwaita,
    #[cfg_attr(target_os = "android", default)]
    MaterialExpressive,
    #[cfg_attr(target_os = "macos", default)]
    LiquidGlass,
}

impl Style {
    pub const ALL: [Self; 3] = [Self::Adwaita, Self::MaterialExpressive, Self::LiquidGlass];

    pub(crate) const fn spec(self) -> &'static presets::StyleSpec {
        match self {
            Self::Adwaita => &presets::ADWAITA,
            Self::MaterialExpressive => &presets::MATERIAL_EXPRESSIVE,
            Self::LiquidGlass => &presets::LIQUID_GLASS,
        }
    }

    pub const fn id(self) -> &'static str {
        self.spec().id
    }

    pub fn from_id(id: &str) -> Option<Self> {
        if id == "macos" {
            return Some(Self::LiquidGlass);
        }
        Self::ALL.into_iter().find(|style| style.id() == id)
    }

    pub fn label(self) -> &'static str {
        self.spec().label
    }

    pub fn typography(self) -> Arc<Typography> {
        presets::typography(self)
    }

    pub fn modal_style(self) -> ModalStyle {
        self.spec().modal
    }

    pub fn tokens(self, dark: bool, accent: Option<Color<u8>>) -> Tokens {
        self.tokens_with_material(dark, accent, None)
    }

    pub fn tokens_with_material(
        self,
        dark: bool,
        accent: Option<Color<u8>>,
        material: Option<[panko::perceptual::material::Expressive; 2]>,
    ) -> Tokens {
        let spec = self.spec();
        let seed = accent.unwrap_or(panko::perceptual::material::Expressive::DEFAULT_SEED);
        let material_roles = (self == Self::MaterialExpressive).then(|| {
            material.map_or_else(
                || presets::material_roles(dark, seed),
                |pair| pair[usize::from(dark)],
            )
        });
        Tokens {
            palette: presets::palette(self, dark, material_roles),
            accent,
            material: (self == Self::MaterialExpressive)
                .then_some(material)
                .flatten(),
            material_roles,
            button: spec.button,
            surfaces: spec.surfaces,
        }
    }

    pub fn scroll_behavior(self) -> ScrollBehavior {
        self.spec().scroll_behavior
    }
}

#[derive(Clone, Copy)]
pub struct Tokens {
    accent: Option<Color<u8>>,
    material: Option<[panko::perceptual::material::Expressive; 2]>,
    material_roles: Option<panko::perceptual::material::Expressive>,
    pub palette: Option<PlatformPalette>,
    pub button: ButtonAppearance,
    pub surfaces: SurfaceShapes,
}
