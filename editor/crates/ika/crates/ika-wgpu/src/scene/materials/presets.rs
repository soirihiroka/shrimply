use super::{Backdrop, EGGSHELL, GLASS, HATCHES, MARBLE, Material, PAPER, RIPPLE};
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
    /// Refract across a capsule with smoothly animated optical strength in `0..=1`
    /// and optional chromatic dispersion (`0..=1`; 0 for sliders, >0 for switches).
    pub fn lens_with_dispersion(self, strength: f32, dispersion: f32) -> Material<'static> {
        let mut m = self.material();
        m.inputs[2][0] = 1.;
        m.inputs[2][1] = dispersion.clamp(0., 1.);
        m.inputs[2][2] = strength.clamp(0., 1.);
        m
    }

    /// Smoothly feathered vertical edge pocket (macOS `NSScrollPocket`):
    /// transitions seamlessly from sharp backdrop at the inner edge to blurred + veiled under chrome.
    pub fn edge_pocket(self, top: bool, strength: f32) -> Material<'static> {
        let mut m = self.material();
        m.inputs[2][2] = strength.clamp(0., 1.);
        m.inputs[2][3] = if top { 1. } else { -1. };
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
