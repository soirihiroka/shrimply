use std::time::Duration;

use ika::{
    draw::{LineCap, LoadingCircle, Path, StrokeOptions},
    gpu::canvas::Canvas,
};

use super::canvas::{Color, Rect, Vec2, ika_rect, vec2};

/// Indeterminate activity that only requests animation while mounted.
pub struct Spinner(pub Duration);

impl Default for Spinner {
    fn default() -> Self {
        Self(crate::math::activity_elapsed())
    }
}

impl<A: Copy + Eq + std::hash::Hash, T: crate::Theme> crate::Component<A, T> for Spinner {
    fn draw(self, frame: &mut crate::Frame<'_, A, T>, bounds: Rect) {
        if !frame.is_visible(bounds) {
            return;
        }
        let style = frame.theme.spinner_style();
        if style == nori_theme::SpinnerStyle::Radial {
            // 24 discrete steps over 0.8s (30 Hz): wake on the next step instead of 120 Hz.
            const STEP_NS: u128 = 33_333_333;
            let rem = STEP_NS - (self.0.as_nanos() % STEP_NS);
            frame
                .controls
                .redraw_at(nori::animation::Instant::now() + Duration::from_nanos(rem as u64));
        } else {
            frame.controls.animating = true;
        }
        draw_styled(
            frame.painter.canvas(),
            bounds,
            frame.foreground(),
            self.0,
            style,
        );
    }
}

pub fn draw_styled(
    canvas: &Canvas,
    bounds: Rect,
    color: Color,
    elapsed: Duration,
    style: nori_theme::SpinnerStyle,
) {
    match style {
        nori_theme::SpinnerStyle::Radial => draw_radial_bars(
            canvas,
            bounds.center(),
            bounds.size().min_element(),
            color,
            elapsed,
            None,
        ),
        nori_theme::SpinnerStyle::Circular => draw(canvas, bounds, color, elapsed),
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

/// macOS 27 SwiftUI `ProgressView()` / `NSProgressIndicator` 8-spoke radial spinner:
/// - 8 capsule spokes (45 deg apart)
/// - width = 0.125 * D, outer tip = 1.00 * R, inner tip = 0.41 * R
/// - 0.8s cycle stepping in 24 discrete frames with exact linear per-spoke alpha fade.
///
/// When `pull_reveal` is `Some((reveal, armed))`, reveals spokes sequentially for pull-to-refresh.
pub fn draw_radial_bars(
    canvas: &Canvas,
    center: Vec2,
    diameter: f32,
    color: Color,
    elapsed: Duration,
    pull_reveal: Option<(f32, bool)>,
) {
    const SPOKES: usize = 8;
    const PERIOD_SECS: f32 = 0.8;
    const SUBSTEPS: f32 = 24.0;
    if color.is_transparent() || diameter <= 1.0 {
        return;
    }
    let radius = diameter * 0.5;
    let width = (diameter * 0.125).max(1.25);
    let cap = width * 0.5;
    let inner = (radius * 0.406 + cap).min(radius);
    let outer = (radius - cap).max(inner);
    let stroke = StrokeOptions::default()
        .with_line_width(width)
        .with_line_cap(LineCap::Round);
    // Match CUIIndeterminateProgressAnimation: 24 discrete steps over 0.8s.
    let step = ((elapsed.as_secs_f32() / PERIOD_SECS).fract() * SUBSTEPS).floor();
    let head = step * (SPOKES as f32 / SUBSTEPS);
    for index in 0..SPOKES {
        let opacity = if let Some((reveal, armed)) = pull_reveal {
            let spoke = (reveal * SPOKES as f32 - index as f32).clamp(0.0, 1.0);
            if spoke <= 0.0 {
                continue;
            }
            spoke * if armed { 0.58 } else { 0.42 }
        } else {
            let age = (head - index as f32).rem_euclid(SPOKES as f32);
            let t = 1.0 - age / SPOKES as f32;
            0.10 + 0.46 * t
        };
        let angle = std::f32::consts::TAU * index as f32 / SPOKES as f32;
        let dir = vec2(angle.sin(), -angle.cos());
        let start = center + dir * inner;
        let end = center + dir * outer;
        let mut builder = Path::builder();
        builder.begin(lyon_path::math::point(start.x, start.y));
        builder.line_to(lyon_path::math::point(end.x, end.y));
        builder.end(false);
        canvas.stroke(&builder.build(), color.alpha_multiply(opacity), stroke);
    }
}
