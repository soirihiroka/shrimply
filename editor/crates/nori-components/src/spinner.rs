use std::time::Duration;

use ika::{
    draw::{FillRule, LineCap, LoadingCircle, Path, StrokeOptions},
    gpu::canvas::Canvas,
};

use super::canvas::{Affine2, Color, Rect, Vec2, ika_rect, vec2};

/// Indeterminate activity that only requests animation while mounted.
pub struct Spinner(pub Duration);

impl Spinner {
    /// Place the indicator on a circular primary container.
    pub fn contained<A: Copy + Eq + std::hash::Hash, T: crate::Theme>(
        self,
    ) -> impl crate::Component<A, T> {
        move |frame: &mut crate::Frame<'_, A, T>, bounds: Rect| {
            let palette = frame.colors();
            frame.painter.circle_filled(
                bounds.center(),
                bounds.size().min_element() * 0.5,
                palette.primary_container,
            );
            frame.draw_child(self, bounds, palette.on_primary_container);
        }
    }
}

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
        let color = if style == nori_theme::SpinnerStyle::Expressive {
            frame
                .controls
                .scope
                .foreground
                .unwrap_or_else(|| frame.colors().primary)
        } else {
            frame.foreground()
        };
        draw_styled(frame.painter.canvas(), bounds, color, self.0, style);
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
        nori_theme::SpinnerStyle::Expressive => {
            draw_expressive(canvas, bounds, color, 0., Some(elapsed))
        }
    }
}

pub(crate) fn draw_expressive(
    canvas: &Canvas,
    bounds: Rect,
    color: Color,
    progress: f32,
    elapsed: Option<Duration>,
) {
    // M3 active shape is 38dp within a 48dp square.
    let radius = bounds.size().min_element() * (19. / 48.);
    if radius <= 0. || color.is_transparent() {
        return;
    }
    let points = nori_theme::loading_indicator(progress, elapsed)
        .map(|point| bounds.center() + point * radius);
    canvas.fill(
        &ika::draw::polyline(&points, true),
        color,
        FillRule::NonZero,
    );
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
    // Match CUIIndeterminateProgressAnimation: 24 steps over 0.8s.
    let step = (elapsed.as_secs_f32() / 0.8).fract() * 24.;
    let head = step.floor() / 3.;
    let spoke = if pull_reveal.is_some() {
        refresh_spoke(diameter, canvas.pixel_scale().x)
    } else {
        ((diameter * 0.125).max(1.25), diameter * 0.297, 0.)
    };
    draw_spokes(canvas, center, diameter, color, spoke, 0., |index| {
        if let Some((reveal, armed)) = pull_reveal {
            // The layer's opacity rises while its per-instance alpha offset
            // approaches zero, revealing clockwise spokes from twelve o'clock.
            let opacity = if armed { 1. } else { reveal };
            opacity * (1. - (1. - opacity) * index).max(0.)
        } else {
            let age = (head - index).rem_euclid(SPOKES);
            0.10 + 0.46 * (1.0 - age / SPOKES)
        }
    });
}

const SPOKES: f32 = 8.;

// The 2× and 3× wheels have 7 and 11 pixel spokes. Their leading
// edges snap before replication, so odd widths rotate half a pixel
// clockwise from the radial axis.
fn refresh_spoke(diameter: f32, scale: f32) -> (f32, f32, f32) {
    let scale = scale.max(f32::EPSILON);
    let pixels = (diameter * scale * 0.12).round().max(1.);
    (
        pixels / scale,
        diameter / 3.,
        (pixels * 0.5).fract() / scale,
    )
}

/// The outer spring runs uninterrupted from activation. Dismissal replaces
/// the repeating spoke phase with a turn and scale on the inner layer.
pub(crate) fn refresh_wheel(
    canvas: &Canvas,
    center: Vec2,
    diameter: f32,
    color: Color,
    elapsed: Duration,
    speed: f32,
    exit_elapsed: Option<Duration>,
) {
    let fade = nori_theme::RefreshIndicator::turn(elapsed, speed);
    let head = if exit_elapsed.is_some() {
        0.
    } else {
        (elapsed.subsec_millis() / 125) as f32
    };
    let exit = exit_elapsed.map_or(0., |t| nori_theme::refresh_spin_progress(t, true));
    let angle = (std::f32::consts::PI - 0.01) * (fade + exit);
    let spoke = refresh_spoke(diameter, canvas.pixel_scale().x);
    // Transform the complete wheel so the round caps shrink with it.
    let scale = crate::math::lerp(1., 0.001, exit);
    canvas.save();
    canvas.transform(Affine2::from_scale_angle_translation(
        Vec2::splat(scale),
        0.,
        center,
    ));
    draw_spokes(canvas, Vec2::ZERO, diameter, color, spoke, angle, |index| {
        let step = (index - head).rem_euclid(SPOKES);
        crate::math::lerp(1., 0.08 * step, fade)
    });
    canvas.restore();
}

fn draw_spokes(
    canvas: &Canvas,
    center: Vec2,
    diameter: f32,
    color: Color,
    (width, length, offset): (f32, f32, f32),
    rotation: f32,
    alpha: impl Fn(f32) -> f32,
) {
    if color.is_transparent() || diameter <= 1.0 {
        return;
    }
    let radius = diameter * 0.5;
    let cap = width * 0.5;
    let inner = (radius - length + cap).min(radius);
    let outer = (radius - cap).max(inner);
    let stroke = StrokeOptions::default()
        .with_line_width(width)
        .with_line_cap(LineCap::Round);
    for index in 0..SPOKES as usize {
        let opacity = alpha(index as f32);
        if opacity <= 0. {
            continue;
        }
        let angle = rotation + std::f32::consts::TAU * index as f32 / SPOKES;
        let dir = vec2(angle.sin(), -angle.cos());
        let center = center + vec2(-dir.y, dir.x) * offset;
        let start = center + dir * inner;
        let end = center + dir * outer;
        let mut builder = Path::builder();
        builder.begin(lyon_path::math::point(start.x, start.y));
        builder.line_to(lyon_path::math::point(end.x, end.y));
        builder.end(false);
        canvas.stroke(&builder.build(), color.alpha_multiply(opacity), stroke);
    }
}
