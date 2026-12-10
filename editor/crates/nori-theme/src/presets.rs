use super::math::{FAST_EFFECTS, FAST_SPATIAL};
use super::{ButtonAppearance, PlatformPalette, Timing, Typography};
use ika_fonts::typography::{FontStack, TextStyle};
use panko::{Color, perceptual::material::Expressive};
use panko_interpolation::ease_out_cubic;
use std::{cell::Cell, sync::LazyLock, time::Duration};

pub(super) trait ThemeStyle {
    fn palette(&self, dark: bool, material_seed: Option<Color<u8>>) -> Option<PlatformPalette>;
    fn button(&self) -> ButtonAppearance;
    fn shell(&self) -> SurfaceShapes;
    fn typography(&self) -> Typography;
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
    fn typography(&self) -> Typography {
        static STYLE: LazyLock<Typography> = LazyLock::new(|| {
            // GNOME's default 11-point interface font at 96 logical dpi.
            let body = interface_font("Adwaita Sans").size(11.0 * 4.0 / 3.0);
            Typography::new(body.clone()).label(body)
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
    fn typography(&self) -> Typography {
        static STYLE: LazyLock<Typography> =
            LazyLock::new(|| Typography::new(interface_font("Segoe UI")));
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

pub(super) struct MaterialExpressive;

impl ThemeStyle for MaterialExpressive {
    fn typography(&self) -> Typography {
        static STYLE: LazyLock<Typography> = LazyLock::new(|| {
            let body = interface_font("Roboto");
            Typography::new(body.clone()).label(body)
        });
        STYLE.clone()
    }

    fn palette(&self, dark: bool, seed: Option<Color<u8>>) -> Option<PlatformPalette> {
        let seed = seed.unwrap_or(Expressive::DEFAULT_SEED);
        thread_local! {
            static PALETTES: Cell<Option<(Color<u8>, [Expressive; 2])>> = const { Cell::new(None) };
        }
        let colors = PALETTES.with(|cache| {
            if let Some((cached, colors)) = cache.get()
                && cached == seed
            {
                return colors[usize::from(dark)];
            }
            let colors = [
                Expressive::from_seed(seed, false),
                Expressive::from_seed(seed, true),
            ];
            cache.set(Some((seed, colors)));
            colors[usize::from(dark)]
        });
        Some(PlatformPalette {
            window_bg: colors.surface_container,
            window_fg: colors.on_surface,
            view_bg: colors.surface,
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
    fn typography(&self) -> Typography {
        Typography::default()
    }

    fn palette(&self, dark: bool, _: Option<Color<u8>>) -> Option<PlatformPalette> {
        let color = |light, dim| Color::from(Color::from_rgb_u32(if dark { dim } else { light }));
        let foreground = color(0x19202b, 0xf0f4fc);
        Some(PlatformPalette {
            window_bg: color(0xe9eef5, 0x1a202b),
            window_fg: foreground,
            view_bg: color(0xf4f7fb, 0x222b39),
            view_fg: foreground,
            alternate_bg: color(0xe1e8f2, 0x263446),
            button_bg: color(0xd7e4f3, 0x354760),
            button_fg: foreground,
            border: color(0xb6c4d4, 0x57718d),
            accent_bg: color(0x1766d5, 0x73baff),
            accent_fg: color(0xffffff, 0x121b28),
        })
    }

    fn button(&self) -> ButtonAppearance {
        ButtonAppearance {
            radius: 14.0,
            timing: FAST_EFFECTS,
            spatial_timing: FAST_SPATIAL,
            pressed_scale: 0.96,
            ..ButtonAppearance::default()
        }
    }

    fn shell(&self) -> SurfaceShapes {
        SurfaceShapes {
            corner_radius: 24.0,
            window_radius: 20.0,
            list_radius: 13.0,
            bordered_surfaces: false,
            tonal_buttons: false,
        }
    }
}
