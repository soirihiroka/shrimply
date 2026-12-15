//! Backgrounds that composite beneath foreground controls on an Ika canvas.

use ika::{
    draw::{Corners, rect},
    gpu::{
        canvas::Canvas,
        scene::{Backdrop, Material},
    },
};

use crate::{Color, Rect};

pub fn ika_rect(bounds: Rect) -> ika::draw::Rect {
    rect([bounds.min.x, bounds.min.y, bounds.max.x, bounds.max.y])
}

#[derive(Clone, Copy)]
pub enum Background {
    Fill(Color),
    /// The tint is composited over the blurred backdrop. Sigma is in logical points.
    Gaussian {
        tint: Color,
        sigma: f32,
    },
}

impl Background {
    /// Draw the background before painting the foreground in the same bounds.
    pub fn draw(self, canvas: &Canvas, bounds: Rect, corners: Corners) {
        let bounds = ika_rect(bounds);
        match self {
            Self::Fill(color) => canvas.rect(bounds, corners, color),
            Self::Gaussian { tint, sigma } => canvas.material(
                bounds,
                corners,
                Material {
                    wgsl: include_str!("surface_gaussian.wgsl"),
                    inputs: [tint.to_array(), [0.0; 4], [0.0; 4], [0.0; 4]],
                    backdrop: Some(Backdrop::Gaussian {
                        sigma: sigma * canvas.pixel_scale().x,
                        displacement: 0.0,
                    }),
                },
            ),
        }
    }
}
