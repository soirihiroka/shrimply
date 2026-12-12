use std::time::Duration;

use ika::{
    draw::{LineCap, LoadingCircle, StrokeOptions},
    gpu::canvas::Canvas,
};

use super::canvas::{Color, Rect, ika_rect};

/// Indeterminate activity that only requests animation while mounted.
pub struct Spinner(pub Duration);

impl Default for Spinner {
    fn default() -> Self {
        Self(crate::math::activity_elapsed())
    }
}

impl<A, T: crate::Theme> crate::Component<A, T> for Spinner {
    fn draw(self, frame: &mut crate::Frame<'_, A, T>, bounds: Rect) {
        frame.controls.animating = true;
        draw(frame.painter.canvas(), bounds, frame.foreground(), self.0);
    }
}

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
