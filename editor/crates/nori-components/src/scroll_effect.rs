use crate::{
    Component, Frame, Theme,
    canvas::{Rect, Stroke, TimelinePainter, ika_rect, vec2},
    icon,
};
use nori::animation::Instant;
use nori_theme::{RefreshGlyph, RefreshIndicator, ScrollEffect, ScrollEffectPainter};
use panko::{Affine2, Color, Vec2};
use std::sync::LazyLock;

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
        // The libadwaita overshoot layers use narrow and wide radial gradients.
        use ika::draw::{self, Corners, FillRule};
        use ika::gpu::scene::{Brush, Spread};
        let top = distance > 0.0;
        let edge = if top {
            self.bounds.top()
        } else {
            self.bounds.bottom()
        };
        let center = vec2(self.bounds.center().x, edge);
        let strength = (distance.abs() / 64.0).clamp(0.0, 1.0);
        for (fraction, opacity, stop) in [(0.03, 0.12, 0.85), (0.50, 0.05, 0.0)] {
            let height = self.bounds.height() * fraction;
            let radius = vec2(self.bounds.width() * 0.5, height);
            if radius.min_element() <= 0.0 {
                continue;
            }
            let y = if top { edge } else { edge - height };
            let bounds = Rect::from_xywh(self.bounds.left(), y, self.bounds.width(), height);
            let [r, g, b, a] = color.alpha_multiply(opacity * strength.sqrt()).to_array();
            let inverse = Affine2::from_scale(radius.recip()) * Affine2::from_translation(-center);
            let brush = Brush::radial(
                vec![[r, g, b, a, stop], [r, g, b, 0.0, 1.0]],
                inverse,
                Vec2::ZERO,
                Spread::Pad,
            );
            self.painter.canvas().fill_brush(
                &draw::box_path(ika_rect(bounds), Corners::Round(0.0)),
                brush,
                FillRule::NonZero,
                None,
            );
        }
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
