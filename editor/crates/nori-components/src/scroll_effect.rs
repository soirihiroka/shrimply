use crate::{
    Component, Frame, Theme,
    canvas::{Rect, TimelinePainter, ika_rect, vec2},
    icon,
    math::{activity_elapsed, hbar, is_empty, square_at},
};
use nori_theme::{RefreshGlyph, RefreshIndicator, ScrollEffect, ScrollEffectPainter};
use panko::{Color, Vec2};

pub use nori_theme::{OVERSHOOT_MAX_DISTANCE, OVERSHOOT_VISIBLE_DISTANCE, overshoot_distance};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Left,
    Right,
    Top,
    Bottom,
}

#[derive(Clone, Copy)]
pub struct EdgeOverscroll {
    pub edge: Edge,
    started_at: nori::animation::Instant,
    distance: f64,
}

impl EdgeOverscroll {
    pub fn update(slot: &mut Option<Self>, next: Option<(Edge, f64)>) {
        *slot = next.map(|(edge, distance)| {
            if let Some(prev) = *slot
                && prev.edge == edge
                && overshoot_distance(prev.distance, prev.started_at.elapsed()) >= distance
            {
                prev
            } else {
                Self {
                    edge,
                    started_at: nori::animation::Instant::now(),
                    distance,
                }
            }
        });
    }

    pub fn sample(slot: &mut Option<Self>) -> Option<(Edge, f64)> {
        let sampled = (*slot).and_then(|o| {
            let d = overshoot_distance(o.distance, o.started_at.elapsed());
            (d > OVERSHOOT_VISIBLE_DISTANCE).then_some((o.edge, d))
        });
        if sampled.is_none() {
            *slot = None;
        }
        sampled
    }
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
    if is_empty(viewport) || distance < 1. {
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
        frame.theme.draw_scroll_effect(
            &mut IkaEffects {
                bounds,
                painter: &frame.painter,
            },
            self.0,
        );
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
        let elapsed = activity_elapsed();
        if matches!(glyph, RefreshGlyph::RadialBars) {
            const DEADZONE: f32 = 0.15;
            if !refreshing && progress <= DEADZONE {
                return;
            }
            let reveal = if refreshing {
                1.0
            } else {
                ((progress - DEADZONE) / (1.0 - DEADZONE)).clamp(0.0, 1.0)
            };
            let armed = !refreshing && progress >= 1.0;
            let scale = if refreshing {
                (travel / (diameter * 1.4).max(1.0)).clamp(0.0, 1.0)
            } else if armed {
                1.06
            } else {
                0.76 + 0.24 * reveal
            };
            if scale <= 0.05 {
                return;
            }
            let center = vec2(self.bounds.center().x, self.bounds.top() + travel * 0.5);
            let clipped = self.painter.with_clip_rect(self.bounds);
            crate::spinner::draw_radial_bars(
                clipped.canvas(),
                center,
                diameter * scale,
                foreground.alpha_multiply(if refreshing { scale } else { 1.0 }),
                elapsed,
                (!refreshing).then_some((reveal, armed)),
            );
            return;
        }
        let center = vec2(
            self.bounds.center().x,
            self.bounds.top() + travel - diameter * 0.5,
        );
        let clipped = self.painter.with_clip_rect(self.bounds);
        if !surface.is_transparent() {
            let pill = square_at(center, diameter);
            let corners = ika::draw::Corners::Round(diameter * 0.5);
            clipped.canvas().offset_shadow(
                ika_rect(pill),
                corners,
                vec2(0., 2.),
                0.,
                6.,
                Color::<f32>::BLACK.alpha_multiply(0.14),
            );
            clipped.canvas().circle(center, diameter * 0.5, surface);
        }
        let size = if surface.is_transparent() {
            diameter
        } else {
            diameter * 0.5
        };
        let glyph = square_at(center, size);
        if refreshing {
            crate::spinner::draw(clipped.canvas(), glyph, foreground, elapsed);
        } else {
            icon(&clipped, "view-refresh-symbolic", glyph, foreground);
        }
    }
}

/// libadwaita's top undershoot, painted over the viewport below a pinned header.
pub struct Undershoot(pub Color);
impl<A, T: Theme> Component<A, T> for Undershoot {
    fn draw(self, frame: &mut Frame<'_, A, T>, bounds: Rect) {
        let hairline = self.0.alpha_multiply(1.4);
        frame.painter.linear_gradient(
            hbar(bounds, bounds.top(), 6.),
            true,
            ika::draw::Corners::Round(0.),
            [(0., self.0), (1., self.0.with_alpha(0.))],
        );
        frame
            .painter
            .rect_filled(hbar(bounds, bounds.top(), 1.), 0., hairline);
    }
}
