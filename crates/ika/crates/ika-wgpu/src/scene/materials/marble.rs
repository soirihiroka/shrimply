use super::Material;
use panko::Color;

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
        Material {
            wgsl: include_str!("marble.wgsl"),
            inputs: [
                self.color.to_array(),
                self.vein.to_array(),
                [self.contrast, self.scale, 0., 0.],
                [0.; 4],
            ],
            backdrop: None,
        }
    }
}
