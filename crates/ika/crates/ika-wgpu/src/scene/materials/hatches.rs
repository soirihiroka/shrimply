use super::Material;
use panko::Color;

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
        Material {
            wgsl: include_str!("hatches.wgsl"),
            inputs: [
                self.color.to_array(),
                [
                    self.density,
                    sin,
                    self.width,
                    f32::from(u8::from(self.cross)),
                ],
                [self.length, self.roughness, cos, 0.],
                [0.; 4],
            ],
            backdrop: None,
        }
    }
}
