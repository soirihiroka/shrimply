use super::{Material, RIPPLE};
use panko::Color;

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
        Material {
            wgsl: RIPPLE,
            inputs: [
                self.tint.to_array(),
                [x, y, self.progress, self.grain],
                [self.elapsed_ms, 0., 0., 0.],
                [0.; 4],
            ],
            backdrop: None,
        }
    }
}
