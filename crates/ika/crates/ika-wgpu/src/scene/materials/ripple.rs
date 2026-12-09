use super::{Material, RIPPLE};
use panko::Color;
use panko_interpolation::cubic_bezier;

// Android 17 QPR2 RippleAnimationSession's press and release durations.
const PRESS_MS: u16 = 450;
const RELEASE_MS: u16 = 375;

/// A soft press wave with animated sparkles near its edge.
pub struct Ripple {
    pub tint: Color,
    /// Center in normalized box coordinates.
    pub origin: [f32; 2],
    /// Normalized elapsed time through the press and release.
    pub progress: f32,
    /// Sparkle strength from zero to one.
    pub grain: f32,
}

impl Ripple {
    pub fn material(self) -> Material<'static> {
        let [x, y] = self.origin;
        let elapsed = self.progress.clamp(0.0, 1.0) * f32::from(PRESS_MS + RELEASE_MS);
        let press = f32::from(PRESS_MS);
        let phase = if elapsed < press {
            0.5 * cubic_bezier(elapsed / press, 0.4, 0.0, 0.2, 1.0)
        } else {
            0.5 * (1.0 + (elapsed - press) / f32::from(RELEASE_MS))
        };
        Material {
            wgsl: RIPPLE,
            inputs: [
                self.tint.to_array(),
                [x, y, phase, self.grain],
                [elapsed, 0., 0., 0.],
                [0.; 4],
            ],
            backdrop: None,
        }
    }
}
