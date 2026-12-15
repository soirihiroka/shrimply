use crate::{
    Component, Frame, Theme,
    canvas::{Affine2, Rect, ika_rect, vec2},
    icon,
    math::{activity_elapsed, hbar, is_empty, square_at},
};
use nori_theme::{RefreshGlyph, RefreshIndicator, ScrollEffect};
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
pub struct ScrollViewEffects {
    effect: ScrollEffect,
    animation: Option<(std::time::Duration, bool)>,
    exit_elapsed: Option<std::time::Duration>,
}

impl ScrollViewEffects {
    pub fn new(effect: ScrollEffect) -> Self {
        Self {
            effect,
            animation: None,
            exit_elapsed: None,
        }
    }

    pub fn refresh(list: &crate::VirtualList, refreshing: bool) -> Self {
        Self {
            effect: ScrollEffect {
                overscroll: list.overscroll(),
                pull_progress: list.pull_progress(),
                refreshing: (refreshing || list.is_refresh_dismissing()) && list.offset() <= 1.,
            },
            animation: list.refresh_animation(),
            exit_elapsed: list.refresh_exit_elapsed(),
        }
    }
}

impl<A: Copy + Eq + std::hash::Hash, T: Theme> Component<A, T> for ScrollViewEffects {
    fn draw(self, frame: &mut Frame<'_, A, T>, bounds: Rect) {
        if !frame.is_visible(bounds)
            || (self.animation.is_some() && self.effect.refreshing && self.effect.overscroll == 0.)
        {
            return;
        }
        let visual = frame.theme.scroll_visual(self.effect);
        if let Some((distance, color)) = visual.edge {
            let edge = if distance > 0. {
                Edge::Top
            } else {
                Edge::Bottom
            };
            draw_overshoot(
                frame.painter.canvas(),
                bounds,
                edge,
                f64::from(distance.abs()),
                color,
            );
        }
        let Some(RefreshIndicator {
            travel,
            diameter,
            surface,
            foreground,
            progress,
            refreshing,
            glyph,
        }) = visual.indicator
        else {
            return;
        };
        let clipped = frame.painter.with_clip_rect(bounds);
        frame.controls.animating |= refreshing;
        let (elapsed, pull_refresh) = self
            .animation
            .unwrap_or_else(|| (activity_elapsed(), false));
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
            // The list rebounds faster than the wheel turns. Let the wheel
            // shrink into the top edge over the full rebound.
            let travel = if pull_refresh && let Some(exit) = self.exit_elapsed {
                let t = exit
                    .div_duration_f32(frame.theme.scroll_behavior().rebound.duration)
                    .min(1.);
                travel.max(diameter * (1. - t * t))
            } else {
                travel
            };
            let scale = if refreshing {
                (travel / (diameter * 1.4).max(1.0)).clamp(0., 1.)
            } else {
                0.76 + 0.24 * reveal
            };
            if scale <= 0.05 {
                return;
            }
            let center = vec2(bounds.center().x, bounds.top() + travel * 0.5);
            if pull_refresh {
                frame.controls.animating = true;
                crate::spinner::refresh_wheel(
                    clipped.canvas(),
                    center,
                    diameter * scale,
                    foreground.alpha_multiply(scale),
                    elapsed,
                    self.exit_elapsed,
                );
                return;
            }
            crate::spinner::draw_radial_bars(
                clipped.canvas(),
                center,
                diameter * scale,
                foreground.alpha_multiply(if refreshing { scale } else { 1.0 }),
                elapsed,
                (!refreshing).then_some((reveal, progress >= 1.)),
            );
            return;
        }
        let center = vec2(bounds.center().x, bounds.top() + travel - diameter * 0.5);
        if matches!(glyph, RefreshGlyph::Expressive) {
            clipped.canvas().circle(center, diameter * 0.5, surface);
            crate::spinner::draw_expressive(
                clipped.canvas(),
                square_at(center, diameter),
                foreground,
                progress,
                refreshing.then_some(elapsed),
            );
            return;
        }
        // The clip guard restores the transform after the badge, shadow and
        // spinner have shrunk together around the same stationary center.
        if refreshing && progress < 1. {
            if progress <= 0. {
                return;
            }
            clipped
                .canvas()
                .transform(Affine2::from_scale_angle_translation(
                    Vec2::splat(progress),
                    0.,
                    center * (1. - progress),
                ));
        }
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
        // Only the glyph transitions. Keep the badge opaque as the arrow
        // gives way to the same circular spinner used by Adwaita controls.
        let swipe = frame.theme.scroll_behavior().swipe_refresh;
        let spin = if !refreshing {
            0.
        } else if pull_refresh && let Some(swipe) = swipe {
            swipe.settle.sample(0., 1., elapsed).0 as f32
        } else {
            1.
        };
        if spin > 0. {
            crate::spinner::draw(
                clipped.canvas(),
                square_at(center, size),
                foreground.alpha_multiply(spin),
                elapsed,
            );
        }
        if spin < 1. {
            let angle = if swipe.is_some() {
                (progress - 1.) * std::f32::consts::PI
            } else {
                0.
            };
            clipped
                .canvas()
                .transform(Affine2::from_scale_angle_translation(
                    Vec2::ONE,
                    angle,
                    center,
                ));
            icon(
                &clipped,
                "view-refresh-symbolic",
                square_at(Vec2::ZERO, size),
                foreground.alpha_multiply(1. - spin),
            );
        }
    }
}

/// libadwaita's top undershoot, painted over the viewport below a pinned header.
pub struct Undershoot<'a>(pub &'a mut crate::VirtualList);
impl<A, T: Theme> Component<A, T> for Undershoot<'_> {
    fn draw(self, frame: &mut Frame<'_, A, T>, bounds: Rect) {
        if !frame.theme.sheet_style().undershoot {
            return;
        }
        let opacity = self.0.undershoot(
            &mut frame.controls.animating,
            frame.theme.button_appearance().timing,
        );
        if opacity <= 0. {
            return;
        }
        // libadwaita _drawing.scss: one inset pixel over a four-pixel gradient.
        let shade = frame.theme.palette().shade.alpha_multiply(0.75 * opacity);
        frame.painter.linear_gradient(
            hbar(bounds, bounds.top(), 4.),
            true,
            ika::draw::Corners::Round(0.),
            [(0., shade), (1., shade.with_alpha(0.))],
        );
        frame
            .painter
            .rect_filled(hbar(bounds, bounds.top(), 1.), 0., shade);
    }
}
