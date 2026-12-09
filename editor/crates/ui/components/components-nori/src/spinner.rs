use std::time::Duration;

use ika::{
    draw::{LineCap, LoadingCircle, StrokeOptions},
    gpu::canvas::Canvas,
};

use super::{Color, Rect, canvas::ika_rect};

pub fn draw(canvas: &Canvas, bounds: Rect, color: Color, elapsed: Duration) {
    if color.is_transparent() {
        return;
    }
    let Some(circle) = LoadingCircle::sample(ika_rect(bounds), elapsed) else {
        return;
    };
    let [track, sweep] = circle.paths();
    let stroke = StrokeOptions::default()
        .with_line_width(circle.stroke_width)
        .with_line_cap(LineCap::Round);
    canvas.stroke(
        &track,
        color.alpha_multiply(LoadingCircle::TRACK_OPACITY),
        stroke,
    );
    canvas.stroke(&sweep, color, stroke);
}
