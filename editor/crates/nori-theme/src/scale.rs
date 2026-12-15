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
    /// Distance from the widget edge to the start of the value range.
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
    Gap { spacing: f32, stop: f32 },
    Glass(GlassHandleStyle),
}

/// Both switches and scales use the same capsule. Only the resting
/// footprint contributes to measurement and the range of travel.
#[derive(Clone, Copy)]
pub struct GlassHandleStyle {
    pub resting: Vec2,
    pub expanded: Vec2,
    /// Signed rim refraction factor in multiples of lens radius:
    /// positive = convex outward flare (slider), negative = crystal ring (switch).
    pub refraction: f32,
    /// Chromatic aberration fraction along the lens rim (0 for slider, >0 for switch).
    pub dispersion: f32,
}

/// Measured macOS switch and slider metrics. Their tracks and lifted
/// handles change independently across control sizes.
#[derive(Clone, Copy, PartialEq)]
pub enum GlassControlSize {
    Mini,
    Small,
    Regular,
    Large,
}

impl GlassControlSize {
    pub(crate) const fn switch(self) -> (GlassHandleStyle, f32, f32) {
        let (resting, expanded, padding, travel) = match self {
            Self::Mini => ((21., 13.), (35., 22.), 1.5, 12.),
            Self::Small => ((26., 16.), (42., 27.), 2., 14.),
            Self::Regular => ((32., 20.), (52., 32.5), 2., 18.),
            Self::Large => ((38., 23.), (61., 39.), 2.5, 21.),
        };
        (
            GlassHandleStyle {
                resting: Vec2::new(resting.0, resting.1),
                expanded: Vec2::new(expanded.0, expanded.1),
                refraction: -0.34,
                dispersion: 0.24,
            },
            padding,
            travel,
        )
    }

    const fn slider(self) -> (GlassHandleStyle, f32) {
        let (resting, expanded, thickness) = match self {
            Self::Mini => ((16., 12.), (22., 17.), 4.),
            Self::Small => ((18., 14.), (24.5, 19.5), 4.),
            Self::Regular => ((20., 16.), (27., 22.), 6.),
            Self::Large => ((24., 20.), (32., 27.), 6.),
        };
        (
            GlassHandleStyle {
                resting: Vec2::new(resting.0, resting.1),
                expanded: Vec2::new(expanded.0, expanded.1),
                refraction: 0.36,
                dispersion: 0.,
            },
            thickness,
        )
    }
}

impl GlassHandleStyle {
    pub const SWITCH: Self = GlassControlSize::Mini.switch().0;
    pub const SLIDER: Self = GlassControlSize::Regular.slider().0;

    pub fn size(self, press: f32) -> Vec2 {
        self.resting.lerp(self.expanded, press.max(0.))
    }
}

impl ScaleStyle {
    pub fn from_palette(colors: Palette, hover: f32) -> Self {
        let ink = crate::rgb(0x000006);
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
                let (glass, thickness) = theme
                    .glass_control_size
                    .unwrap_or(GlassControlSize::Regular)
                    .slider();
                style.thickness = thickness;
                style.fine_thickness = 8.;
                style.track =
                    palette
                        .foreground
                        .alpha_multiply(if palette.dark { 0.105 } else { 0.11 });
                style.highlight = crate::math::glass_highlight(palette, press);
                style.size = glass.size(press);
                // The track is full width. The resting thumb defines its endpoints.
                style.inset = glass.resting.x * 0.5;
                style.detail = ThumbDetail::Glass(glass);
            }
        }
        style
    }
}
