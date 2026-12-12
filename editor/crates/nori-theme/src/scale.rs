use crate::{Palette, ResolvedTheme, Style, Theme};
use panko::{Color, Vec2};

/// Thumb dimensions are along the direction of travel and across it.
/// The resting length determines the endpoints even while the thumb animates.
#[derive(Clone, Copy)]
pub struct ScaleStyle {
    pub track: Color,
    pub highlight: Color,
    pub thickness: f32,
    pub fine_thickness: f32,
    pub thumb: Color,
    pub size: Vec2,
    /// Distance from the widget edge to the thumb center at the endpoints.
    pub inset: f32,
    pub track_inset: f32,
    pub outline: Color,
    pub shadow: Color,
    pub focus: Color,
    pub detail: ThumbDetail,
}

#[derive(Clone, Copy)]
pub enum ThumbDetail {
    Plain,
    Dot { diameter: f32 },
    Gap { spacing: f32, stop: f32 },
    Glass(GlassHandleStyle),
}

/// Both switches and scales use the same capsule. Only the resting
/// footprint contributes to measurement and the range of travel.
#[derive(Clone, Copy)]
pub struct GlassHandleStyle {
    pub resting: Vec2,
    pub expanded: Vec2,
    pub refraction: f32,
}

impl GlassHandleStyle {
    pub const LIQUID: Self = Self {
        resting: Vec2::new(24., 16.),
        expanded: Vec2::new(30., 21.),
        refraction: 1.2,
    };

    pub fn size(self, press: f32) -> Vec2 {
        self.resting.lerp(self.expanded, press.clamp(0., 1.))
    }
}

impl ScaleStyle {
    pub fn from_palette(colors: Palette, hover: f32) -> Self {
        let ink = Color::<f32>::from(Color::from_rgb_u32(0x000006));
        Self {
            track: colors.foreground.alpha_multiply(0.15 + 0.05 * hover),
            highlight: colors.primary.lerp(colors.on_primary, 0.10 * hover),
            thickness: 6.,
            fine_thickness: 12.,
            thumb: Color::WHITE,
            size: Vec2::new(24., 18.),
            inset: 12.,
            track_inset: 0.,
            outline: ink.alpha_multiply(0.10),
            shadow: ink.alpha_multiply(0.20),
            focus: colors.primary.alpha_multiply(0.5),
            detail: ThumbDetail::Plain,
        }
    }

    pub(crate) fn resolve(theme: &ResolvedTheme, hover: f32, press: f32) -> Self {
        let palette = theme.palette();
        let active = hover.max(press);
        let mut style = Self::from_palette(palette, active);
        match theme.style {
            Style::Adwaita => {
                // libadwaita 1.9/1.10 widgets/_scale.scss. GtkRange allocates
                // the thumb including its negative margins inside the trough.
                style.size = Vec2::splat(20.);
                style.thickness = 4.;
                style.fine_thickness = 10.;
                style.track_inset = 12.;
                style.inset = style.track_inset + style.thickness * 0.5;
                style.thumb = theme.colors.view_bg.lerp(Color::WHITE, 0.8 + 0.2 * active);
                style.focus = theme.standalone_accent.alpha_multiply(0.5);
            }
            Style::Fluent => {
                // WinUI CommonStyles/Slider_themeresources.xaml.
                style.thickness = 4.;
                style.fine_thickness = 4.;
                style.track = palette.foreground.alpha_multiply(0.45);
                style.highlight = palette.primary;
                style.thumb = if palette.dark {
                    Color::from(Color::from_rgb_u32(0x454545))
                } else {
                    Color::WHITE
                };
                style.size = Vec2::splat(18.);
                style.inset = 9.;
                let normal = 0.86 + (1.167 - 0.86) * hover;
                style.detail = ThumbDetail::Dot {
                    diameter: 12. * (normal + (0.71 - normal) * press),
                };
            }
            Style::MaterialExpressive => {
                // AndroidX SliderTokens. The thumb narrows on press.
                style.thickness = 16.;
                style.fine_thickness = 16.;
                style.track = theme
                    .material
                    .map_or(palette.list_surface, |m| m.secondary_container);
                style.highlight = palette.primary;
                style.thumb = palette.primary;
                style.size = Vec2::new(4. - 2. * press, 26.);
                style.inset = 2.;
                style.shadow = Color::TRANSPARENT;
                style.outline = Color::TRANSPARENT;
                style.detail = ThumbDetail::Gap {
                    spacing: 6.,
                    stop: 4.,
                };
            }
            Style::LiquidGlass => {
                let glass = GlassHandleStyle::LIQUID;
                style.size = glass.size(press);
                // Reserve the expanded thumb once. Pressing must never move its center.
                style.inset = glass.expanded.x / 2.;
                style.track_inset = (glass.expanded.x - glass.resting.x) / 2.;
                style.detail = ThumbDetail::Glass(glass);
            }
        }
        style
    }
}
