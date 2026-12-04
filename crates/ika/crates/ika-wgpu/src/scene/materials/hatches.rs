use super::Material;
use panko::Color;

/// Overlapping bundles of short ink lines.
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
    /// Variation in stroke angle, length, and placement from zero to one.
    pub roughness: f32,
    /// Turn the secondary set of bundles perpendicular to the first.
    pub cross: bool,
}

impl Hatches {
    pub fn material(self) -> Material<'static> {
        Material {
            wgsl: include_str!("hatches.wgsl"),
            inputs: [
                self.color.to_array(),
                [
                    self.density,
                    self.angle,
                    self.width,
                    f32::from(u8::from(self.cross)),
                ],
                [self.length, self.roughness, 0., 0.],
                [0.; 4],
            ],
            backdrop: None,
        }
    }
}
