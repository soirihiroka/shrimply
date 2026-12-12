use crate::{
    Component, Frame, Theme,
    canvas::{Rect, Stroke, TimelinePainter, ika_rect, vec2},
    icon,
};
use nori::animation::Instant;
use nori_theme::{RefreshGlyph, RefreshIndicator, ScrollEffect, ScrollEffectPainter};
use panko::{Affine2, Color, Vec2};
use std::sync::LazyLock;

pub use nori_theme::{OVERSHOOT_MAX_DISTANCE, OVERSHOOT_VISIBLE_DISTANCE, overshoot_distance};

#[derive(Clone, Copy)]
pub enum Edge {
    Left,
    Right,
    Top,
    Bottom,
}

/// GTK snapshots each overshoot node in a strip the size of the
/// unclamped adjustment. Both Adwaita gradients fit inside that strip.
pub fn draw_overshoot(
    canvas: &ika::gpu::canvas::Canvas,
    viewport: Rect,
    edge: Edge,
    distance: f64,
    color: Color,
) {
    let distance = distance.min(OVERSHOOT_MAX_DISTANCE).trunc() as f32;
    if viewport.width() <= 0. || viewport.height() <= 0. || distance < 1. {
        return;
    }
    let size = viewport.size();
    let (normal, tangent) = match edge {
        Edge::Left => (Vec2::X, Vec2::Y),
        Edge::Right => (-Vec2::X, Vec2::Y),
        Edge::Top => (Vec2::Y, Vec2::X),
        Edge::Bottom => (-Vec2::Y, Vec2::X),
    };
    let center = viewport.center() - normal * size * 0.5;
    let depth = distance * 0.5;
    let radius = tangent * size * 0.5 + normal.abs() * depth;
    let extent = tangent * size + normal.abs() * depth;
    let strip = Rect::from_center_size(center + normal * depth * 0.5, extent);
    canvas.material(
        ika_rect(strip),
        ika::draw::Corners::Round(0.),
        ika::gpu::scene::Material {
            wgsl: include_str!("overshoot.wgsl"),
            inputs: [
                [center.x, center.y, radius.x, radius.y],
                color.to_array(),
                [tangent.x, tangent.y, normal.x, normal.y],
                [0.; 4],
            ],
            backdrop: None,
        },
    );
}

#[must_use]
pub struct ScrollViewEffects(ScrollEffect);

impl ScrollViewEffects {
    pub fn new(effect: ScrollEffect) -> Self {
        Self(effect)
    }
}

impl<A, T: Theme> Component<A, T> for ScrollViewEffects {
    fn draw(self, frame: &mut Frame<'_, A, T>, bounds: Rect) {
        frame.controls.animating |= self.0.refreshing;
        let mut painter = IkaEffects {
            bounds,
            painter: &frame.painter,
        };
        frame.theme.draw_scroll_effect(&mut painter, self.0);
    }
}

struct IkaEffects<'a, 'b> {
    bounds: Rect,
    painter: &'a TimelinePainter<'b>,
}

impl ScrollEffectPainter for IkaEffects<'_, '_> {
    fn edge(&mut self, distance: f32, color: Color) {
        let edge = if distance > 0. {
            Edge::Top
        } else {
            Edge::Bottom
        };
        draw_overshoot(
            self.painter.canvas(),
            self.bounds,
            edge,
            f64::from(distance.abs()),
            color,
        );
    }

    fn indicator(&mut self, visual: RefreshIndicator) {
        let RefreshIndicator {
            travel,
            diameter,
            surface,
            foreground,
            progress,
            refreshing,
            glyph,
        } = visual;
        let center = vec2(
            self.bounds.center().x,
            self.bounds.top() + travel - diameter * 0.5,
        );
        self.painter
            .canvas()
            .circle(center, diameter * 0.5, surface);
        let size = if surface.is_transparent() {
            diameter
        } else {
            diameter * 0.5
        };
        static START: LazyLock<Instant> = LazyLock::new(Instant::now);
        let elapsed = START.elapsed();
        if matches!(glyph, RefreshGlyph::RadialBars) {
            const BARS: u32 = 8;
            const BAR_STEP_MS: u128 = 100;
            let phase = ((elapsed.as_millis() / BAR_STEP_MS) % u128::from(BARS)) as u32;
            for index in 0..BARS {
                let angle = std::f32::consts::TAU * index as f32 / BARS as f32;
                let direction = vec2(angle.sin(), -angle.cos());
                let opacity = if refreshing {
                    1.0 - ((phase + BARS - index) % BARS) as f32 / BARS as f32
                } else {
                    (progress * BARS as f32 - index as f32).clamp(0.0, 1.0)
                };
                self.painter.line_segment(
                    [
                        center + direction * (size / 4.0),
                        center + direction * (size / 2.0),
                    ],
                    Stroke::new(size / 10.0, foreground.alpha_multiply(opacity)),
                );
            }
            return;
        }
        let glyph = Rect::from_center_size(center, Vec2::splat(size));
        if refreshing {
            if let Some(circle) = ika::draw::LoadingCircle::sample(ika_rect(glyph), elapsed) {
                let [track, sweep] = circle.paths();
                self.painter.path_stroke(
                    &track,
                    Stroke::new(
                        circle.stroke_width,
                        foreground.alpha_multiply(ika::draw::LoadingCircle::TRACK_OPACITY),
                    ),
                );
                self.painter
                    .path_stroke(&sweep, Stroke::new(circle.stroke_width, foreground));
            }
        } else {
            icon(self.painter, "view-refresh-symbolic", glyph, foreground);
        }
    }
}

/// libadwaita's top undershoot, painted over the viewport below a pinned header.
pub struct Undershoot(pub Color);
impl<A, T: Theme> Component<A, T> for Undershoot {
    fn draw(self, frame: &mut Frame<'_, A, T>, bounds: Rect) {
        use ika::gpu::scene::Brush;
        let shade = self.0.alpha_multiply(0.75);
        let [r, g, b, a] = shade.to_array();
        let strip = Rect::from_min_size(bounds.min, vec2(bounds.width(), 4.));
        let axis = Brush::linear_axis(
            strip.min,
            strip.min + Vec2::Y * strip.height(),
            Affine2::IDENTITY,
        );
        frame.painter.canvas().rect_brush(
            ika_rect(strip),
            ika::draw::Corners::Round(0.),
            Brush::linear(
                vec![[r, g, b, a, 0.], [r, g, b, 0., 1.]],
                axis,
                Default::default(),
            ),
        );
        frame.painter.rect_filled(
            Rect::from_min_size(bounds.min, vec2(bounds.width(), 1.)),
            0.,
            shade,
        );
    }
}
