//! Style tokens for Nori desktop controls. Pane geometry is independent of style.

use nori::{
    animation::{Timing, ease_out_cubic},
    button::{self, Appearance},
};
use panko::Color;
use shrimply_cross_ui_theme::{self as shared, PlatformPalette};
use std::time::Duration;

mod math;
use math::expressive_spring;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Style {
    #[default]
    Fluent,
    Adwaita,
    MaterialExpressive,
}

impl Style {
    pub const ALL: [Self; 3] = [Self::Adwaita, Self::Fluent, Self::MaterialExpressive];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Adwaita => "adwaita",
            Self::Fluent => "fluent",
            Self::MaterialExpressive => "material-expressive",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|style| style.id() == id)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Fluent => "Fluent",
            Self::Adwaita => "Adwaita",
            Self::MaterialExpressive => "Material Expressive",
        }
    }

    pub fn palette(self, dark: bool) -> Option<PlatformPalette> {
        match self {
            Self::Adwaita => None,
            Self::Fluent => Some(fluent_palette(dark)),
            Self::MaterialExpressive => Some(material_palette(dark)),
        }
    }

    pub fn activate(self, dark: bool) -> Theme {
        shared::set_dark(dark);
        shared::set_platform_palette(self.palette(dark));
        let fast = Timing {
            duration: Duration::from_millis(120),
            easing: ease_out_cubic,
        };
        let button = match self {
            Self::Adwaita => Appearance::default(),
            Self::Fluent => Appearance {
                radius: 4.0,
                timing: fast,
                spatial_timing: fast,
                pressed_scale: 0.96,
                pressed_radius: None,
            },
            Self::MaterialExpressive => Appearance {
                radius: 24.0,
                timing: fast,
                spatial_timing: Timing {
                    duration: Duration::from_millis(280),
                    easing: expressive_spring,
                },
                pressed_scale: 0.98,
                pressed_radius: Some(8.0),
            },
        };
        button::set_appearance(button);
        Theme {
            colors: shared::current(),
            radius: match self {
                Self::Fluent => 8.0,
                Self::Adwaita => 12.0,
                Self::MaterialExpressive => 24.0,
            },
            button_outline: self == Self::Fluent,
        }
    }
}

#[derive(Clone, Copy)]
pub struct Theme {
    pub colors: shared::Theme,
    pub radius: f32,
    pub button_outline: bool,
}

fn fluent_palette(dark: bool) -> PlatformPalette {
    let color = |light, dim| Color::from(Color::from_rgb_u32(if dark { dim } else { light }));
    let foreground = color(0x202020, 0xf5f5f5);
    PlatformPalette {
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
    }
}

fn material_palette(dark: bool) -> PlatformPalette {
    let color = |light, dim| Color::from(Color::from_rgb_u32(if dark { dim } else { light }));
    let foreground = color(0x1d192b, 0xe8def8);
    PlatformPalette {
        window_bg: color(0xf3edf7, 0x141218),
        window_fg: foreground,
        view_bg: color(0xfff7ff, 0x211f26),
        view_fg: foreground,
        alternate_bg: color(0xece6f0, 0x2b2930),
        button_bg: color(0xe8def8, 0x4a4458),
        button_fg: foreground,
        border: color(0xcac4d0, 0x49454f),
        accent_bg: color(0x6750a4, 0xd0bcff),
        accent_fg: color(0xffffff, 0x381e72),
    }
}
