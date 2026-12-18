use super::{
    Backdrop, COLOR_WHEEL, EGGSHELL, GLASS, HATCHES, MARBLE, Material, PAPER, RIPPLE, WHEEL_ARC,
};
use ika_2d::Corners;
use panko::Color;

fn material(
    wgsl: &'static str,
    rows: &[[f32; 4]],
    backdrop: Option<Backdrop>,
) -> Material<'static> {
    Material {
        wgsl,
        inputs: std::array::from_fn(|i| rows.get(i).copied().unwrap_or_default()),
        backdrop,
    }
}

/// How a scrolling surface meets stationary chrome.
#[derive(Clone, Copy, PartialEq)]
pub enum EdgePocket {
    /// Uniform frost through the edge of a fixed bar.
    Hard,
    /// Gradually vary blur and tint beyond the edge, in logical points.
    Soft { overlap: f32, ramp: f32 },
    /// Fade a floating bar into the content within its own bounds.
    Fade,
}

/// A translucent lens over the current 2D layer. Gaussian standard deviation
/// and maximum refraction displacement use destination pixels.
#[derive(Clone, Copy)]
pub struct Glass {
    pub tint: Color,
    pub blur: f32,
    pub refraction: f32,
    pub corners: Corners,
}

impl Glass {
    /// Pre-composite a modal's background, adaptive tint and dimming scrim
    /// into a single straight RGBA color for hardware alpha blending.
    pub fn scrim_color(tints: [Color; 2], dim: Color, opacity: f32) -> Color {
        let mut dst = [0.0f32; 4];
        for ink in [tints[0], tints[1], dim] {
            let [r, g, b, a] = ink.to_array();
            let a = (a * 255.0).round() / 255.0;
            if a > 0.0 {
                let inv = 1.0 - a;
                dst = [
                    r * a + dst[0] * inv,
                    g * a + dst[1] * inv,
                    b * a + dst[2] * inv,
                    a + dst[3] * inv,
                ];
            }
        }
        let opacity = (opacity.clamp(0.0, 1.0) * 255.0).round() / 255.0;
        let a = (dst[3] * opacity).clamp(0.0, 1.0);
        if a <= 0.0 {
            return Color::TRANSPARENT;
        }
        Color::new(
            (dst[0] * opacity / a).clamp(0.0, 1.0),
            (dst[1] * opacity / a).clamp(0.0, 1.0),
            (dst[2] * opacity / a).clamp(0.0, 1.0),
            a,
        )
    }

    /// Refract across a capsule with smoothly animated optical strength in `0..=1`
    /// and optional chromatic dispersion (`0..=1`; 0 for sliders, >0 for switches).
    pub fn lens_with_dispersion(self, strength: f32, dispersion: f32) -> Material<'static> {
        self.handle(strength, dispersion, false)
    }

    /// An opaque lift keeps the track visible but closes any transparent
    /// window pixels with the handle color.
    pub fn handle(self, strength: f32, dispersion: f32, opaque: bool) -> Material<'static> {
        self.control_handle(strength, dispersion, opaque, 1., 0.)
    }

    /// Point size controls the width of the contour and the inner shadow,
    /// independently of the radius and the destination pixel density.
    pub fn control_handle(
        self,
        strength: f32,
        dispersion: f32,
        opaque: bool,
        point: f32,
        shadow: f32,
    ) -> Material<'static> {
        let mut m = self.material();
        m.inputs[3][0] = point;
        m.inputs[3][1] = shadow.clamp(0., 1.);
        m.inputs[2][0] = if opaque { 2. } else { 1. };
        m.inputs[2][1] = dispersion.clamp(0., 1.);
        m.inputs[2][2] = strength.clamp(0., 1.);
        m
    }

    pub fn alert(self, dark: bool, frost: f32, active: bool) -> Material<'static> {
        let mut m = self.action(dark, frost);
        m.inputs[2] = [4., f32::from(active), Self::INTERACTIVE_PADDING, 0.];
        m
    }

    /// Floating controls preserve backdrop chroma and adapt their contrast
    /// to the appearance, independently of window and document glass.
    pub fn action(self, dark: bool, opacity: f32) -> Material<'static> {
        let mut m = self.material();
        m.inputs[3][0] = if dark { -1. } else { 1. };
        m.inputs[3][1] = opacity.clamp(0., 1.);
        m
    }

    /// Half a point for the rim and half a point for coverage at 1×.
    pub const INTERACTIVE_PADDING: f32 = 1.;

    /// Composite both contact lights over the face and its foreground.
    pub fn contact_light(
        dark: bool,
        offset: [f32; 2],
        glow: f32,
        spread: f32,
    ) -> Material<'static> {
        material(
            GLASS,
            &[
                [0.; 4],
                [glow, spread, if dark { 1. } else { 0. }, 0.],
                [-Self::INTERACTIVE_PADDING, offset[0], offset[1], 0.],
            ],
            Some(Backdrop::Raw),
        )
    }

    /// Apply the full-face press matrix below the label and contact lights.
    pub fn interactive(self, dark: bool, frost: f32, pressed: bool) -> Material<'static> {
        let mut m = self.action(dark, 1.);
        // The silhouette animates independently of the resting lens radius.
        // The backdrop already reserved its full sampling footprint.
        m.inputs[1][0] = frost.clamp(0., 1.);
        // Interactive geometry derives its own corners. The fourth
        // component instead carries the signed face color adjustment.
        // Native color matrices store ±0.08 as a half-float.
        const PRESS_BIAS: f32 = 0.08001709;
        m.inputs[1][3] = match (pressed, dark) {
            (false, _) => 0.,
            (true, true) => PRESS_BIAS,
            (true, false) => -PRESS_BIAS,
        };
        m.inputs[2] = [-Self::INTERACTIVE_PADDING, 0., 0., 0.];
        m
    }

    /// Sidebar search applies an additional vibrant color matrix. The
    /// light variant composites a -0.04 bias at 75% opacity.
    pub fn search(self, dark: bool, frost: f32, sidebar: bool) -> Material<'static> {
        let mut m = self.interactive(dark, frost, false);
        if sidebar {
            m.inputs[1][3] = if dark { 0.08 } else { -0.04 * 0.75 };
        }
        m
    }

    /// Regular overlay glass shares the color response of floating actions,
    /// with an opaque fallback at transparent window boundaries.
    pub fn overlay(self, dark: bool) -> Material<'static> {
        let mut m = self.action(dark, 1.);
        m.inputs[2][1] = 1.;
        m
    }

    /// Split views use 70% of the half-extent for ambient color. The
    /// corresponding blur radius is 40% of that distance.
    pub fn sidebar(
        short_side: f32,
        background: Color,
        dark: bool,
        frost: f32,
    ) -> Material<'static> {
        let reach = 0.35 * short_side;
        material(
            GLASS,
            &[
                background.to_array(),
                [reach, frost, 0., 0.],
                [6., f32::from(dark), 0., 0.],
            ],
            Some(Backdrop::Gaussian {
                sigma: 0.4 * reach,
                displacement: reach,
            }),
        )
    }

    /// The sign selects the edge. A magnitude of two keeps the band uniform.
    pub fn edge_pocket(self, top: bool, strength: f32, style: EdgePocket) -> Material<'static> {
        let mut m = self.material();
        let (overlap, ramp, mode) = match style {
            EdgePocket::Hard => (0., 0., 2.),
            EdgePocket::Soft { overlap, ramp } => (overlap, ramp, 1.),
            EdgePocket::Fade => (0., 0., 1.),
        };
        m.inputs[2] = [
            overlap,
            ramp,
            strength.clamp(0., 1.),
            if top { mode } else { -mode },
        ];
        m
    }

    /// Draw in a rectangular quad expanded by INTERACTIVE_PADDING. A separate
    /// window masks the filtered parent snapshot with Popover::glass_mask.
    pub fn menu(
        self,
        dark: bool,
        frost: f32,
        pointer: Option<Popover>,
        masked: bool,
    ) -> Material<'static> {
        let mut m = self.action(dark, frost);
        m.inputs[2] = [3., f32::from(masked), Self::INTERACTIVE_PADDING, 0.];
        if let Some(p) = pointer {
            m.inputs[3][2] = p.center;
            m.inputs[3][3] = p.inset;
        }
        m
    }

    /// Keep a window-backed lens opaque even where the Gaussian kernel
    /// samples the transparent padding of the surrounding swapchain.
    pub fn opaque(self) -> Material<'static> {
        let mut m = self.material();
        m.inputs[2][1] = 1.;
        m
    }

    pub fn material(self) -> Material<'static> {
        let (radius, continuous) = match self.corners {
            Corners::Round(radius) => (radius, 0.),
            Corners::Continuous(radius) => (radius, 1.),
        };
        let backdrop = if self.blur > 0. {
            Backdrop::Gaussian {
                sigma: self.blur,
                displacement: self.refraction.abs(),
            }
        } else {
            Backdrop::Raw
        };
        material(
            GLASS,
            &[
                self.tint.to_array(),
                [self.blur, self.refraction, radius, continuous],
                [0., 0., 1., 0.],
            ],
            Some(backdrop),
        )
    }
}

/// A rounded popover with a tangent pointer. The signed inset reserves
/// space above (negative) or below the panel, including the trigger gap.
#[derive(Clone, Copy)]
pub struct Popover {
    pub panel: ika_2d::Rect,
    pub radius: f32,
    pub center: f32,
    pub inset: f32,
}

impl Popover {
    /// Include the half-point exterior optical stroke in the window mask.
    pub fn glass_mask(self) -> Material<'static> {
        self.material(Color::WHITE, 0., -0.5, -1.)
    }

    pub fn ink(self, color: Color, stroke: f32) -> Material<'static> {
        self.material(color, 0., stroke, -1.)
    }

    pub fn shadow(self, color: Color, y: f32, spread: f32, blur: f32) -> Material<'static> {
        self.material(color, y, spread, blur.max(0.) * 0.5)
    }

    fn material(self, color: Color, y: f32, spread: f32, sigma: f32) -> Material<'static> {
        let b = self.panel;
        material(
            super::SHADOW,
            &[
                color.to_array(),
                [self.radius, spread, sigma, -1.],
                [b.min.x, b.min.y, b.max.x, b.max.y],
                [0., y, self.center, self.inset],
            ],
            None,
        )
    }
}

/// Overlapping, surface-local bundles of fine ink lines.
pub struct Hatches {
    pub color: Color,
    /// Lines per 100 logical points.
    pub density: f32,
    /// Main direction in radians.
    pub angle: f32,
    /// Line width in logical points.
    pub width: f32,
    /// Scale of stroke lengths and directional variation in logical points.
    pub length: f32,
    /// Variation in stroke angle and placement from zero to one.
    pub roughness: f32,
    /// Alternate perpendicular and parallel directions in neighboring bundles.
    pub cross: bool,
}

impl Hatches {
    pub fn material(self) -> Material<'static> {
        let (sin, cos) = self.angle.sin_cos();
        material(
            HATCHES,
            &[
                self.color.to_array(),
                [self.density, sin, self.width, super::flag(self.cross)],
                [self.length, self.roughness, cos, 0.],
            ],
            None,
        )
    }
}

/// Polished stone with softly branching mineral veins in surface-local coordinates.
pub struct Marble {
    pub color: Color,
    pub vein: Color,
    /// Vein contrast from zero to one.
    pub contrast: f32,
    /// Vein size multiplier from 0.01 to 100.
    pub scale: f32,
}

impl Marble {
    pub fn material(self) -> Material<'static> {
        material(
            MARBLE,
            &[
                self.color.to_array(),
                self.vein.to_array(),
                [self.contrast, self.scale, 0., 0.],
            ],
            None,
        )
    }
}

/// Smooth matte paper with fine pulp fibers in surface-local coordinates.
pub struct Paper {
    pub color: Color,
    /// Texture strength from zero to one.
    pub grain: f32,
    /// Grain size multiplier from 0.01 to 100.
    pub scale: f32,
    /// Integer seeds are repeatable. Fractions blend adjacent patterns.
    pub seed: f32,
}

impl Paper {
    pub fn material(self) -> Material<'static> {
        self.surface(PAPER)
    }

    fn surface(self, wgsl: &'static str) -> Material<'static> {
        material(
            wgsl,
            &[
                self.color.to_array(),
                [self.grain, self.scale, self.seed, 0.],
            ],
            None,
        )
    }
}

/// A softly textured eggshell finish with the same base color and grain controls as paper.
pub struct Eggshell(pub Paper);

impl Eggshell {
    pub fn material(self) -> Material<'static> {
        self.0.surface(EGGSHELL)
    }
}

/// A soft press wave with animated sparkles near its edge.
#[derive(Clone, Copy)]
pub struct Ripple {
    pub tint: Color,
    /// Center in normalized box coordinates.
    pub origin: [f32; 2],
    /// Eased wave phase from zero to one.
    pub progress: f32,
    /// Elapsed milliseconds for the sparkle animation.
    pub elapsed_ms: f32,
    /// Sparkle strength from zero to one.
    pub grain: f32,
}

impl Ripple {
    pub fn material(self) -> Material<'static> {
        let [x, y] = self.origin;
        material(
            RIPPLE,
            &[
                self.tint.to_array(),
                [x, y, self.progress, self.grain],
                [self.elapsed_ms, 0., 0., 0.],
            ],
            None,
        )
    }
}

/// Calibrated RGB color grading wheel matching the grading tight-frame axes.
#[derive(Clone, Copy)]
pub struct ColorWheel {
    pub surface: Color,
    pub dark: bool,
    pub border: Color,
    pub hovered: f32,
    pub pressed: f32,
    pub disabled: bool,
}

impl ColorWheel {
    pub fn material(self) -> Material<'static> {
        let [sr, sg, sb, _] = self.surface.to_array();
        material(
            COLOR_WHEEL,
            &[
                [sr, sg, sb, f32::from(self.dark)],
                self.border.to_array(),
                [self.hovered, self.pressed, f32::from(self.disabled), 0.],
            ],
            None,
        )
    }
}

/// Rounded circular-arc slider track concentric to a color grading wheel.
#[derive(Clone, Copy)]
pub struct WheelArc {
    /// `-1.0` for the left (saturation) arc, `+1.0` for the right (brightness) arc.
    pub side: f32,
    /// Arc centerline radius divided by outer bounding radius.
    pub mid_ratio: f32,
    /// Half track thickness divided by outer bounding radius.
    pub half_thickness_ratio: f32,
    /// Normalized slider value in `0..=1`.
    pub value: f32,
    pub low: Color,
    pub high: Color,
    /// Angular half-gap around the handle in radians (`> 0` for Material Expressive).
    pub gap_half_angle: f32,
    /// Stop dot radius divided by outer bounding radius (for Material Expressive).
    pub stop_radius_ratio: f32,
    pub disabled: bool,
    pub use_gap: bool,
}

impl WheelArc {
    pub fn material(self) -> Material<'static> {
        material(
            WHEEL_ARC,
            &[
                [
                    self.side,
                    self.mid_ratio,
                    self.half_thickness_ratio,
                    self.value,
                ],
                self.low.to_array(),
                self.high.to_array(),
                [
                    self.gap_half_angle,
                    self.stop_radius_ratio,
                    f32::from(self.disabled),
                    f32::from(self.use_gap),
                ],
            ],
            None,
        )
    }
}
