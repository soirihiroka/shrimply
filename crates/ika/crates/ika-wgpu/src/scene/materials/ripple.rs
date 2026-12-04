use super::Material;
use panko::Color;

/// A soft circular wave with surface-local grain.
pub struct Ripple {
    pub tint: Color,
    /// Center in normalized box coordinates.
    pub origin: [f32; 2],
    /// Animation phase from zero to one.
    pub progress: f32,
    /// Grain strength from zero to one.
    pub grain: f32,
}

impl Ripple {
    pub fn material(self) -> Material<'static> {
        let [x, y] = self.origin;
        Material {
            wgsl: include_str!("ripple.wgsl"),
            inputs: [
                self.tint.to_array(),
                [x, y, self.progress, self.grain],
                [0.; 4],
                [0.; 4],
            ],
            backdrop: false,
        }
    }
}
