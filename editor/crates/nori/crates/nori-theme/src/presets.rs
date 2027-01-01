use super::chrome::MATERIAL_DIALOG_RADIUS;
use super::math::{
    APPLE_REBOUND, APPLE_SPRING, FAST_EFFECTS, FAST_SPATIAL, NAVIGATION, OVERSHOOT_MAX_DISTANCE,
    REBOUND, SHEET,
};
use super::{
    ButtonAppearance, ButtonStyle, CaptionStyle, DismissPlacement, DropdownIndicator,
    DropdownPlacement, DropdownStyle, HeaderStyle, ModalStyle, ModalTransition, PlatformPalette,
    Radius, ScrollBehavior, ScrollbarFade, ScrollbarLayout, SheetButton, SheetFooter, SheetStyle,
    StepperStyle, Style, Timing, Typography, math,
};
use ika_fonts::typography::{FontStack, FontWeight, HeadingLevel, TextStyle};
use panko::{Color, Vec2, perceptual::material::Expressive};
use std::{
    cell::Cell,
    sync::{Arc, LazyLock},
    time::Duration,
};

const MATERIAL_REFRESH_THRESHOLD: f32 = 80.;

/// Use compact Material sizing on desktop and retain larger touch controls on mobile.
pub const MATERIAL_DESKTOP: bool = cfg!(any(
    target_os = "macos",
    target_os = "windows",
    target_os = "linux"
));
const MATERIAL_CONTROL_HEIGHT: f32 = if MATERIAL_DESKTOP { 36. } else { 40. };
const MATERIAL_ROW_HEIGHT: f32 = if MATERIAL_DESKTOP { 52. } else { 56. };

#[derive(Clone, Copy)]
pub struct SurfaceShapes {
    pub corner_radius: f32,
    pub window_radius: f32,
    pub list_radius: f32,
    pub bordered_surfaces: bool,
    pub tonal_buttons: bool,
}

pub(crate) struct StyleSpec {
    pub id: &'static str,
    pub label: &'static str,
    pub button: ButtonAppearance,
    pub surfaces: SurfaceShapes,
    pub header: HeaderStyle,
    pub sheet: SheetStyle,
    pub modal: ModalStyle,
    pub scroll_behavior: ScrollBehavior,
    pub stepper: StepperStyle,
    pub scrollbar_layout: ScrollbarLayout,
    pub dropdown: DropdownStyle,
}

const ZERO_EASE_OUT: Timing = Timing {
    duration: Duration::ZERO,
    easing: panko_interpolation::ease_out_cubic,
};

const STANDARD_FOOTER: SheetFooter = SheetFooter {
    height: 64.,
    inset: 16.,
    size: Vec2::new(80., 34.),
    radius: Radius::Style,
};

const ADWAITA_CLOSE: SheetButton = SheetButton {
    size: 24.,
    radius: Radius::Full,
    style: ButtonStyle::SURFACE,
};

const MATERIAL_NAV: SheetButton = SheetButton {
    size: 30.,
    radius: Radius::Full,
    style: ButtonStyle::NAVIGATION,
};

pub(crate) const ADWAITA: StyleSpec = StyleSpec {
    id: "adwaita",
    label: "Adwaita",
    button: ButtonAppearance::DEFAULT,
    surfaces: SurfaceShapes {
        corner_radius: 12.0,
        window_radius: 15.0,
        list_radius: 12.0,
        bordered_surfaces: false,
        tonal_buttons: false,
    },
    header: HeaderStyle {
        height: 48.,
        caption: CaptionStyle::Symbolic(Radius::Full),
        glass_actions: false,
        button_size: Vec2::new(24., 24.),
        gap: 3.,
        inset: 10.,
    },
    sheet: SheetStyle {
        navigation: NAVIGATION,
        header_height: 46.,
        dismiss: DismissPlacement::Header(ADWAITA_CLOSE),
        back: SheetButton {
            size: 34.,
            radius: Radius::Style,
            style: ButtonStyle::TEXT,
        },
        actions_in_header: true,
        form_max_height: None,
        footer: STANDARD_FOOTER,
        margin: 18.,
        sidebar_search: None,
        grouped_sidebar: false,
        dialog_chrome: false,
        detail_opacity: 0.,
        row_height: 52.,
        two_line_height: 52.,
        control_height: 34.,
        search_radius: Radius::Fixed(9.),
        undershoot: true,
        drag_backdrop: true,
    },
    modal: ModalStyle {
        bottom_sheet: math::adwaita_bottom_sheet,
        transition: ModalTransition::Zoom(0.8),
        motion: Timing {
            duration: Duration::from_millis(200),
            easing: math::adwaita_dialog_open,
        },
        exit: Timing {
            duration: Duration::from_millis(130),
            easing: panko_interpolation::ease_out_cubic,
        },
        outer_padding: |size| {
            let progress = ((size - Vec2::splat(720.0)) / 720.0).max(Vec2::ZERO);
            let minimum = Vec2::new(30.0, 20.0);
            minimum + (Vec2::splat(120.0) - minimum) * progress
        },
        ..ModalStyle::DEFAULT
    },
    scroll_behavior: ScrollBehavior {
        overshoot_limit: Some(OVERSHOOT_MAX_DISTANCE as f32),
        displace_content: false,
        rebound: REBOUND,
        swipe_refresh: Some(math::SWIPE_REFRESH),
        ..ScrollBehavior::DEFAULT
    },
    stepper: StepperStyle::STANDARD,
    scrollbar_layout: ScrollbarLayout::OVERLAY,
    dropdown: DropdownStyle {
        // libadwaita's menu and popover stylesheet metrics.
        radius: 15.0,
        // widgets/_popovers.scss: y-offset, spread, blur, alpha.
        shadows: &[(2., 3., 14., 0.05), (1., 1., 5., 0.09), (0., 1., 0., 0.05)],
        row_radius: 9.0,
        padding: 6.0,
        border: Color::TRANSPARENT,
        row_height: 34.0,
        gap: 12.0,
        minimum_width: 120.0,
        separator_height: 13., // _menus.scss: 6px margin either side
        placement: DropdownPlacement::BelowCenter,
        indicator: DropdownIndicator::AfterLabel,
        arrow_width: 24.0,
        trigger_padding: None,
        opening_scale: 1.0,
        motion: ZERO_EASE_OUT,
        exit: ZERO_EASE_OUT,
        ..DropdownStyle::BASE
    },
};

pub(crate) const MATERIAL_EXPRESSIVE: StyleSpec = StyleSpec {
    id: "material-expressive",
    label: "Material Expressive",
    button: ButtonAppearance {
        radius: f32::MAX,
        timing: FAST_EFFECTS,
        spatial_timing: FAST_SPATIAL,
        pressed_scale: 1.0,
        pressed_overlay: None,
        pressed_radius: Some(8.0),
        selected_radius: Some(12.0),
        ripple: true,
    },
    surfaces: SurfaceShapes {
        corner_radius: 24.0,
        window_radius: 16.0,
        list_radius: 4.0,
        bordered_surfaces: false,
        tonal_buttons: true,
    },
    header: HeaderStyle {
        height: 48.,
        caption: CaptionStyle::Symbolic(Radius::Full),
        glass_actions: false,
        button_size: Vec2::new(30., 30.),
        gap: 6.,
        inset: 10.,
    },
    sheet: SheetStyle {
        navigation: math::MATERIAL_PAGE,
        // A square slot puts the button and the dialog corner on the same center.
        header_height: 2. * MATERIAL_DIALOG_RADIUS,
        dismiss: DismissPlacement::Header(MATERIAL_NAV),
        back: MATERIAL_NAV,
        actions_in_header: false,
        form_max_height: Some(620.),
        footer: SheetFooter {
            height: if MATERIAL_DESKTOP { 68. } else { 80. },
            inset: if MATERIAL_DESKTOP { 20. } else { 24. },
            size: Vec2::new(80., MATERIAL_CONTROL_HEIGHT),
            radius: Radius::Full,
        },
        margin: 18.,
        sidebar_search: Some(MATERIAL_ROW_HEIGHT),
        grouped_sidebar: true,
        dialog_chrome: true,
        detail_opacity: 0.,
        row_height: MATERIAL_ROW_HEIGHT,
        two_line_height: if MATERIAL_DESKTOP { 60. } else { 72. },
        control_height: MATERIAL_CONTROL_HEIGHT,
        search_radius: Radius::Style,
        undershoot: false,
        drag_backdrop: false,
    },
    modal: ModalStyle {
        bottom_sheet: math::material_bottom_sheet,
        border: Color::TRANSPARENT,
        // Material3 dialog's m3_motion_fade_enter and m3_motion_fade_exit.
        transition: ModalTransition::ZoomIn(0.8),
        motion: Timing {
            duration: Duration::from_millis(220),
            easing: math::material_dialog_enter,
        },
        exit: Timing {
            duration: Duration::from_millis(120),
            easing: math::material_dialog_exit,
        },
        ..ModalStyle::DEFAULT
    },
    scroll_behavior: ScrollBehavior {
        // Material3 PullToRefreshDefaults.PositionalThreshold and DragMultiplier.
        refresh_threshold: MATERIAL_REFRESH_THRESHOLD,
        overshoot_limit: Some(3. * MATERIAL_REFRESH_THRESHOLD),
        stretch_content: true,
        rebound: math::STRETCH_REBOUND,
        swipe_refresh: None,
        pull_multiplier: 0.5,
        displace_content: false,
    },
    stepper: StepperStyle::STANDARD,
    scrollbar_layout: ScrollbarLayout {
        // AOSP ViewConfiguration: SCROLL_BAR_SIZE=4dp, DEFAULT_DELAY=300ms, FADE_DURATION=250ms.
        thickness: [4.0, 8.0],
        edge_inset: [2.0; 2],
        end_inset: 2.0,
        min_thumb: 24.0,
        max_thumb_fraction: 0.9,
        fade: Some(ScrollbarFade {
            delay: Duration::from_millis(300),
            duration: Duration::from_millis(250),
        }),
    },
    dropdown: DropdownStyle {
        trigger_padding: None,
        shadows: &[(1., 0., 2., 0.16), (2., 0., 4., 0.08)],
        radius: 16.,
        row_radius: 12.,
        padding: 4.,
        row_padding: 12.,
        row_gap: 4.,
        separator_height: 5.,
        separator_inset: 8.,
        shortcut_opacity: 0.86,
        row_height: if MATERIAL_DESKTOP { 40. } else { 48. },
        gap: 0.0,
        placement: DropdownPlacement::BelowStart,
        match_trigger_width: true,
        minimum_width: 112.0,
        opening_scale: 0.8,
        motion: FAST_SPATIAL,
        page_motion: math::MATERIAL_PAGE,
        exit: FAST_EFFECTS,
        ..DropdownStyle::BASE
    },
};

pub(crate) const LIQUID_GLASS: StyleSpec = StyleSpec {
    id: "liquid-glass",
    label: "LiquidGlass",
    button: ButtonAppearance {
        radius: 6.0,
        spatial_timing: APPLE_SPRING,
        ..ButtonAppearance::DEFAULT
    },
    surfaces: SurfaceShapes {
        corner_radius: 10.0,
        window_radius: 26.0,
        list_radius: 12.0,
        bordered_surfaces: true,
        tonal_buttons: false,
    },
    header: HeaderStyle {
        height: 52.,
        caption: CaptionStyle::TrafficLights,
        glass_actions: true,
        button_size: Vec2::new(24., 24.),
        gap: 0.,
        inset: 12.,
    },
    sheet: SheetStyle {
        navigation: SHEET,
        header_height: 48.,
        dismiss: DismissPlacement::Footer,
        back: SheetButton {
            size: 32.,
            radius: Radius::Full,
            style: ButtonStyle::ACTION,
        },
        actions_in_header: false,
        form_max_height: Some(620.),
        footer: SheetFooter {
            height: 64.,
            inset: 20.,
            size: Vec2::new(64., 24.),
            radius: Radius::Full,
        },
        margin: 32.,
        sidebar_search: Some(28.),
        grouped_sidebar: false,
        dialog_chrome: false,
        detail_opacity: 1.0,
        row_height: 38.,
        two_line_height: 52.,
        control_height: 34.,
        search_radius: Radius::Style,
        undershoot: false,
        drag_backdrop: false,
    },
    modal: ModalStyle {
        transition: ModalTransition::SlideFromTop,
        motion: Timing {
            duration: Duration::from_millis(360),
            easing: math::glass_sheet_open,
        },
        exit: Timing {
            duration: Duration::from_millis(220),
            easing: math::ease_in_out,
        },
        shadow: 12.,
        scrim: Color {
            a: 0.2,
            ..Color::BLACK
        },
        ..ModalStyle::DEFAULT
    },
    scroll_behavior: ScrollBehavior {
        overshoot_limit: Some(92.0),
        refresh_threshold: 52.0,
        pull_multiplier: 0.55,
        displace_content: true,
        rebound: APPLE_REBOUND,
        swipe_refresh: None,
        stretch_content: false,
    },
    stepper: StepperStyle::Vertical {
        size: Vec2::new(20., 24.),
        spacing: 4.,
        arrow: 10.,
    },
    scrollbar_layout: ScrollbarLayout {
        thickness: [6., 10.],
        edge_inset: [3., 4.],
        end_inset: 3.,
        min_thumb: 26.,
        max_thumb_fraction: 1.,
        fade: Some(ScrollbarFade {
            delay: Duration::from_millis(800),
            duration: Duration::from_millis(250),
        }),
    },
    dropdown: DropdownStyle {
        radius: 12.,
        shadows: &[(8., 0., 30., 0.21), (1., 0., 4., 0.06)],
        motion: ZERO_EASE_OUT,
        opening_scale: 1.,
        exit: Timing {
            duration: Duration::from_millis(95),
            easing: panko_interpolation::ease_out_cubic,
        },
        trigger_padding: None,
        row_radius: 7.0,
        padding: 5.0,
        row_height: 24.0,
        placement: DropdownPlacement::OverSelected,
        indicator: DropdownIndicator::Leading,
        minimum_width: 120.0,
        indicator_size: 12.,
        indicator_gap: 5.,
        separator_align_label: true,
        separator_height: 11.,
        separator_inset: 11.,
        row_padding: 8.,
        search_minimum: Vec2::new(160., 0.),
        search_height: 28.,
        ..DropdownStyle::BASE
    },
};

pub(super) fn material_roles(dark: bool, seed: Color<u8>) -> Expressive {
    thread_local! {
        static PALETTES: Cell<Option<(Color<u8>, [Expressive; 2])>> = const { Cell::new(None) };
    }
    PALETTES.with(|cache| {
        if let Some((cached, colors)) = cache.get()
            && cached == seed
        {
            return colors[usize::from(dark)];
        }
        let colors = [
            Expressive::from_accent(seed, false),
            Expressive::from_accent(seed, true),
        ];
        cache.set(Some((seed, colors)));
        colors[usize::from(dark)]
    })
}

pub(crate) fn palette(
    style: Style,
    dark: bool,
    material: Option<Expressive>,
) -> Option<PlatformPalette> {
    match style {
        Style::Adwaita => None,
        Style::MaterialExpressive => {
            let colors = material.unwrap_or_else(|| material_roles(dark, Expressive::DEFAULT_SEED));
            Some(PlatformPalette {
                window_bg: colors.surface_container,
                window_fg: colors.on_surface,
                view_bg: colors.surface_bright,
                view_fg: colors.on_surface,
                alternate_bg: colors.surface_container_low,
                button_bg: colors.secondary_container,
                button_fg: colors.on_secondary_container,
                border: colors.outline_variant,
                accent_bg: colors.primary,
                accent_fg: colors.on_primary,
            })
        }
        Style::LiquidGlass => {
            let color = |light, dim| crate::rgb(if dark { dim } else { light });
            // The system label uses the same alpha on both appearances.
            let ink = if dark {
                Color::<f32>::WHITE
            } else {
                Color::<f32>::BLACK
            };
            let foreground = ink.with_alpha(216. / 255.);
            Some(PlatformPalette {
                window_bg: color(0xffffff, 0x1e1e1e),
                window_fg: foreground,
                view_bg: color(0xffffff, 0x1e1e1e),
                view_fg: foreground,
                alternate_bg: color(0xededed, 0x262626),
                button_bg: ink.with_alpha(if dark { 0.14 } else { 0.08 }),
                button_fg: foreground,
                border: color(0xd5d5d5, 0x3c3c3c),
                accent_bg: color(0x007aff, 0x0a84ff),
                accent_fg: color(0xffffff, 0xffffff),
            })
        }
    }
}

pub(crate) fn typography(style: Style) -> Arc<Typography> {
    match style {
        Style::Adwaita => {
            static STYLE: LazyLock<Arc<Typography>> = LazyLock::new(|| {
                // GNOME's default 11-point interface font at 96 logical dpi.
                let body = interface_font("Adwaita Sans").size(11.0 * 4.0 / 3.0);
                Arc::new(Typography::new(body.clone()).label(body.weight(FontWeight::Bold)))
            });
            STYLE.clone()
        }
        Style::MaterialExpressive => {
            static STYLE: LazyLock<Arc<Typography>> = LazyLock::new(|| {
                let size = if MATERIAL_DESKTOP { 15. } else { 16. };
                let body = interface_font("Roboto").size(size);
                Arc::new(
                    Typography::new(body.clone())
                        .label(body.clone().size(size - 1.).weight(FontWeight::Medium))
                        .supporting(body.size(size - 2.)),
                )
            });
            STYLE.clone()
        }
        Style::LiquidGlass => {
            static STYLE: LazyLock<Arc<Typography>> = LazyLock::new(|| {
                // Apple HIG macOS text styles. The platform supplies SF Pro where available.
                let mut body = interface_font("SF Pro Text").size(13.0);
                body.families = body.families.prefer(".SF NS");
                Arc::new(
                    [
                        (HeadingLevel::H1, 26.0),
                        (HeadingLevel::H2, 22.0),
                        (HeadingLevel::H3, 17.0),
                        (HeadingLevel::H4, 15.0),
                        (HeadingLevel::H5, 13.0),
                        (HeadingLevel::H6, 13.0),
                    ]
                    .into_iter()
                    .fold(
                        Typography::new(body.clone())
                            .label(body.clone().weight(FontWeight::Medium))
                            .supporting(body.clone().size(11.0)),
                        |typography, (level, size)| {
                            typography.heading(
                                level,
                                body.clone().size(size).weight(FontWeight::Semibold),
                            )
                        },
                    ),
                )
            });
            STYLE.clone()
        }
    }
}

fn interface_font(preferred: &str) -> TextStyle {
    TextStyle::new(
        FontStack::new(preferred)
            .fallback("system-ui")
            .fallback("sans-serif"),
    )
}
