use super::Material;
use panko::Color;

/// Paper with a mottled finish and fine fibers in surface-local coordinates.
pub struct Paper {
    pub color: Color,
    /// Texture strength from zero to one.
    pub grain: f32,
    /// Grain size multiplier from 0.01 to 100.
    pub scale: f32,
}

impl Paper {
    pub fn material(self) -> Material<'static> {
        Material {
            wgsl: include_str!("paper.wgsl"),
            inputs: [
                self.color.to_array(),
                [self.grain, self.scale, 0., 0.],
                [0.; 4],
                [0.; 4],
            ],
            backdrop: false,
        }
    }
}
