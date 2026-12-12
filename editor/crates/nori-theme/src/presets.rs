use super::math::{FAST_EFFECTS, FAST_SPATIAL};
use super::{ButtonAppearance, PlatformPalette, Timing, Typography};
use ika_fonts::typography::{FontStack, FontWeight, HeadingLevel, TextStyle};
use panko::{Color, perceptual::material::Expressive};
use panko_interpolation::ease_out_cubic;
use std::{
    cell::Cell,
    sync::{Arc, LazyLock},
    time::Duration,
};

pub(super) trait ThemeStyle {
    fn palette(&self, dark: bool, material_seed: Option<Color<u8>>) -> Option<PlatformPalette>;
    fn button(&self) -> ButtonAppearance;
    fn shell(&self) -> SurfaceShapes;
    fn typography(&self) -> Arc<Typography>;
}

#[derive(Clone, Copy)]
pub struct SurfaceShapes {
    pub corner_radius: f32,
    pub window_radius: f32,
    pub list_radius: f32,
    pub bordered_surfaces: bool,
    pub tonal_buttons: bool,
}

pub(super) struct Adwaita;

impl ThemeStyle for Adwaita {
    fn typography(&self) -> Arc<Typography> {
        static STYLE: LazyLock<Arc<Typography>> = LazyLock::new(|| {
            // GNOME's default 11-point interface font at 96 logical dpi.
            let body = interface_font("Adwaita Sans").size(11.0 * 4.0 / 3.0);
            Arc::new(Typography::new(body.clone()).label(body.weight(FontWeight::Bold)))
        });
        STYLE.clone()
    }

    fn palette(&self, _: bool, _: Option<Color<u8>>) -> Option<PlatformPalette> {
        None
    }

    fn button(&self) -> ButtonAppearance {
        ButtonAppearance::default()
    }

    fn shell(&self) -> SurfaceShapes {
        SurfaceShapes {
            corner_radius: 12.0,
            window_radius: 15.0,
            list_radius: 12.0,
            bordered_surfaces: false,
            tonal_buttons: false,
        }
    }
}

pub(super) struct Fluent;

impl ThemeStyle for Fluent {
    fn typography(&self) -> Arc<Typography> {
        static STYLE: LazyLock<Arc<Typography>> =
            LazyLock::new(|| Arc::new(Typography::new(interface_font("Segoe UI"))));
        STYLE.clone()
    }

    fn palette(&self, dark: bool, _: Option<Color<u8>>) -> Option<PlatformPalette> {
        let color = |light, dim| Color::from(Color::from_rgb_u32(if dark { dim } else { light }));
        let foreground = color(0x202020, 0xf5f5f5);
        Some(PlatformPalette {
            window_bg: color(0xf3f3f3, 0x202020),
            window_fg: foreground,
            view_bg: color(0xffffff, 0x272727),
            view_fg: foreground,
            alternate_bg: color(0xf9f9f9, 0x2c2c2c),
            button_bg: color(0xffffff, 0x333333),
            button_fg: foreground,
            border: color(0xd4d4d4, 0x464646),
            accent_bg: color(0x005fb8, 0x60cdff),
            accent_fg: color(0xffffff, 0x101010),
        })
    }

    fn button(&self) -> ButtonAppearance {
        let fast = Timing {
            duration: Duration::from_millis(120),
            easing: ease_out_cubic,
        };
        ButtonAppearance {
            radius: 4.0,
            timing: fast,
            spatial_timing: fast,
            pressed_scale: 0.96,
            ..Default::default()
        }
    }

    fn shell(&self) -> SurfaceShapes {
        SurfaceShapes {
            corner_radius: 8.0,
            window_radius: 8.0,
            list_radius: 8.0,
            bordered_surfaces: true,
            tonal_buttons: false,
        }
    }
}

pub(super) fn material_roles(dark: bool, seed: Option<Color<u8>>) -> Expressive {
    let seed = seed.unwrap_or(Expressive::DEFAULT_SEED);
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
pub(super) struct MaterialExpressive;

impl ThemeStyle for MaterialExpressive {
    fn typography(&self) -> Arc<Typography> {
        static STYLE: LazyLock<Arc<Typography>> = LazyLock::new(|| {
            let body = interface_font("Roboto");
            Arc::new(Typography::new(body.clone()).label(body))
        });
        STYLE.clone()
    }

    fn palette(&self, dark: bool, seed: Option<Color<u8>>) -> Option<PlatformPalette> {
        let colors = material_roles(dark, seed);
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

    fn button(&self) -> ButtonAppearance {
        ButtonAppearance {
            radius: f32::MAX,
            timing: FAST_EFFECTS,
            spatial_timing: FAST_SPATIAL,
            pressed_scale: 1.0,
            pressed_radius: Some(8.0),
            selected_radius: Some(12.0),
            ripple: true,
        }
    }

    fn shell(&self) -> SurfaceShapes {
        SurfaceShapes {
            corner_radius: 24.0,
            window_radius: 16.0,
            list_radius: 4.0,
            bordered_surfaces: false,
            tonal_buttons: true,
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

pub(super) struct LiquidGlass;

impl ThemeStyle for LiquidGlass {
    fn typography(&self) -> Arc<Typography> {
        static STYLE: LazyLock<Arc<Typography>> = LazyLock::new(|| {
            // Apple HIG macOS text styles. The platform supplies SF Pro where available.
            let body = interface_font("SF Pro Text").size(13.0);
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
                        .label(body.clone())
                        .supporting(body.clone().size(11.0)),
                    |typography, (level, size)| {
                        typography
                            .heading(level, body.clone().size(size).weight(FontWeight::Semibold))
                    },
                ),
            )
        });
        STYLE.clone()
    }

    fn palette(&self, dark: bool, _: Option<Color<u8>>) -> Option<PlatformPalette> {
        let color = |light, dim| Color::from(Color::from_rgb_u32(if dark { dim } else { light }));
        let foreground = color(0x1e1e1e, 0xf3f3f3);
        Some(PlatformPalette {
            window_bg: color(0xf7f7f7, 0x252525),
            window_fg: foreground,
            view_bg: color(0xfbfbfb, 0x1e1e1e),
            view_fg: foreground,
            alternate_bg: color(0xededed, 0x151515),
            button_bg: color(0xffffff, 0x363636),
            button_fg: foreground,
            border: color(0xd5d5d5, 0x3c3c3c),
            accent_bg: color(0x1a60d9, 0x2467ce),
            accent_fg: color(0xffffff, 0xffffff),
        })
    }

    fn button(&self) -> ButtonAppearance {
        ButtonAppearance {
            radius: 6.0,
            ..ButtonAppearance::default()
        }
    }

    fn shell(&self) -> SurfaceShapes {
        SurfaceShapes {
            corner_radius: 10.0,
            window_radius: 26.0,
            list_radius: 12.0,
            bordered_surfaces: true,
            tonal_buttons: false,
        }
    }
}
