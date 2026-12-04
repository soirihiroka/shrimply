use super::Material;
use ika_2d::Corners;
use panko::Color;

/// A translucent lens over the current 2D layer. Blur and refraction are
/// measured in destination pixels.
#[derive(Clone, Copy)]
pub struct Glass {
    pub tint: Color,
    pub blur: f32,
    pub refraction: f32,
    pub corners: Corners,
}

impl Glass {
    pub fn material(self) -> Material<'static> {
        let (radius, continuous) = match self.corners {
            Corners::Round(radius) => (radius, 0.),
            Corners::Continuous(radius) => (radius, 1.),
        };
        Material {
            wgsl: include_str!("glass.wgsl"),
            inputs: [
                self.tint.to_array(),
                [self.blur, self.refraction, radius, continuous],
                [0.; 4],
                [0.; 4],
            ],
            backdrop: true,
        }
    }
}
