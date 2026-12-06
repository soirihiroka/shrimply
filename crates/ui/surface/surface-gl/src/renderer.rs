use ika::gpu::canvas::Canvas;
use panko::{Affine2, Color, UVec2, Vec2};
use shrimply_components_nori::canvas::TimelinePainter;

use crate::CanvasPresenter;

#[derive(Default)]
pub struct TimelineRenderer {
    presenter: CanvasPresenter,
}

impl TimelineRenderer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn draw(
        &mut self,
        size: UVec2,
        pixels_per_point: f32,
        clear: Color,
        draw: impl FnOnce(&TimelinePainter<'_>),
    ) -> Result<(), String> {
        if size.x == 0 || size.y == 0 || !pixels_per_point.is_finite() || pixels_per_point <= 0.0 {
            return Err("invalid timeline surface size or scale".into());
        }
        let canvas = Canvas::new(size.to_array());
        canvas.transform(Affine2::from_scale(Vec2::splat(pixels_per_point)));
        draw(&TimelinePainter::new(&canvas));
        self.presenter
            .present(canvas.size(), &canvas.read_rgba(clear)?)
    }

    pub fn destroy(&mut self) {
        self.presenter.destroy();
    }
}
