use std::time::Duration;

use ika::draw::{LoadingCircle, rect};
use skia_safe::{Canvas, Paint, PaintCap, paint::Style as PaintStyle};

use super::{Color, Rect};

#[derive(Clone, Copy)]
pub struct Config {
    bounds: Rect,
    color: Color,
    elapsed: Duration,
}

impl Config {
    pub fn new(bounds: Rect) -> Self {
        Self {
            bounds,
            color: Color::<f32>::WHITE,
            elapsed: Duration::ZERO,
        }
    }

    pub fn color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    pub fn elapsed(mut self, elapsed: Duration) -> Self {
        self.elapsed = elapsed;
        self
    }
}

pub fn draw(canvas: &Canvas, config: Config) {
    if config.color.a <= 0.0 {
        return;
    }
    let bounds = rect([
        config.bounds.left(),
        config.bounds.top(),
        config.bounds.right(),
        config.bounds.bottom(),
    ]);
    let Some(circle) = LoadingCircle::sample(bounds, config.elapsed) else {
        return;
    };
    let [x, y] = circle.center;
    let mut paint = Paint::default();
    paint.set_anti_alias(true);
    paint.set_style(PaintStyle::Stroke);
    paint.set_stroke_width(circle.stroke_width);
    paint.set_stroke_cap(PaintCap::Round);
    paint.set_color(config.color.alpha_multiply(LoadingCircle::TRACK_OPACITY));
    canvas.draw_circle((x, y), circle.path_radius, &paint);

    let oval = skia_safe::Rect::from_xywh(
        x - circle.path_radius,
        y - circle.path_radius,
        2.0 * circle.path_radius,
        2.0 * circle.path_radius,
    );
    paint.set_color(config.color);
    canvas.draw_arc(
        oval,
        circle.start_angle.to_degrees(),
        circle.sweep_angle.to_degrees(),
        false,
        &paint,
    );
}
