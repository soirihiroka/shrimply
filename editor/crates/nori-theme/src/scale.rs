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

impl GlassHandleStyle {
    /// macOS 27 SwiftUI Slider thumb (`20x16` resting capsule, expanding ~1.55x
    /// into a clear magnifying LiftLayer lens with outward lip flare and no aberration).
    pub const SLIDER: Self = Self {
        resting: Vec2::new(20., 16.),
        expanded: Vec2::new(31., 24.),
        refraction: 0.36,
        dispersion: 0.0,
    };

    /// macOS 27 SwiftUI Form Switch thumb (`21x13` resting inside a `36x16` track,
    /// expanding ~1.56x into Apple's centered LiftLayer droplet with crystal halo
    /// and subtle chromatic rim dispersion).
    pub const SWITCH: Self = Self {
        resting: Vec2::new(21., 13.),
        expanded: Vec2::new(33., 21.),
        refraction: -0.34,
        dispersion: 0.24,
    };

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
                let glass = GlassHandleStyle::SLIDER;
                style.thickness = 6.;
                style.fine_thickness = 8.;
                style.track =
                    palette
                        .foreground
                        .alpha_multiply(if palette.dark { 0.18 } else { 0.10 });
                style.highlight = palette.primary;
                style.size = glass.size(press);
                // Reserve the expanded thumb once. Pressing must never move its center.
                style.track_inset = (glass.expanded.x - glass.resting.x) / 2.;
                style.inset = style.track_inset;
                style.detail = ThumbDetail::Glass(glass);
            }
        }
        style
    }
}
