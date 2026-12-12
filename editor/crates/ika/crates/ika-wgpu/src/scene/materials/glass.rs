use super::{Backdrop, GLASS, Material};
use ika_2d::Corners;
use panko::Color;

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
    /// Refract across the full curved cross-section of a capsule, including
    /// its center. Large panels instead keep a flat reading surface.
    pub fn lens(self) -> Material<'static> {
        let mut material = self.material();
        material.inputs[2][0] = 1.;
        material
    }

    /// Keep a window-backed lens opaque even where the Gaussian kernel
    /// samples the transparent padding of the surrounding swapchain.
    pub fn opaque(self) -> Material<'static> {
        let mut material = self.material();
        material.inputs[2][1] = 1.;
        material
    }

    pub fn material(self) -> Material<'static> {
        let (radius, continuous) = match self.corners {
            Corners::Round(radius) => (radius, 0.),
            Corners::Continuous(radius) => (radius, 1.),
        };
        Material {
            wgsl: GLASS,
            inputs: [
                self.tint.to_array(),
                [self.blur, self.refraction, radius, continuous],
                [0.; 4],
                [0.; 4],
            ],
            backdrop: Some(if self.blur > 0. {
                Backdrop::Gaussian {
                    sigma: self.blur,
                    displacement: self.refraction,
                }
            } else {
                Backdrop::Raw
            }),
        }
    }
}
