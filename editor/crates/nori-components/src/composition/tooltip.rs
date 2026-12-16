use super::*;
use crate::canvas::{TextFlow, sp};
use std::time::Duration;

const BROWSE_WINDOW: Duration = Duration::from_millis(500);

#[derive(Default)]
pub(super) enum Tooltip<A> {
    #[default]
    Idle,
    Waiting(A, Instant),
    Visible(A, Vec2),
    Browsing(Instant),
}

impl<A: Copy + Eq + Hash, T: Theme> Frame<'_, A, T> {
    /// Reconcile the topmost layer and draw its pending tooltip outside any
    /// scrolled or cached content. A stationary pointer needs only one wakeup.
    pub fn finish(&mut self, viewport: Rect) {
        self.controls.finish();
        let controls = &mut self.controls;
        if self.pointer.pressed
            || controls.touch
            || !controls.window_active
            || controls.previous_depth != controls.depth
        {
            controls.tooltip = Tooltip::Idle;
            return;
        }
        let hovered = self.pointer.position.and_then(|point| {
            let target = Dispatcher::target_at(controls.hit_targets.iter(), point)?;
            Some((
                target.action,
                target.bounds,
                target.tooltip.as_deref()?,
                point,
            ))
        });
        let now = Instant::now();
        let Some((action, anchor, text, point)) = hovered else {
            controls.tooltip = match controls.tooltip {
                Tooltip::Visible(..) => Tooltip::Browsing(now + BROWSE_WINDOW),
                Tooltip::Browsing(until) if now < until => Tooltip::Browsing(until),
                _ => Tooltip::Idle,
            };
            return;
        };
        let glass = self.theme.header_style().glass_actions;
        // AppKit's initial and quick display delays, and gtk/gtktooltip.c.
        let (hover, browse) = if glass {
            (Duration::from_millis(1500), Duration::from_millis(500))
        } else {
            (Duration::from_millis(500), Duration::from_millis(60))
        };
        let (deadline, point) = match controls.tooltip {
            Tooltip::Visible(key, origin) if key == action => (now, origin),
            Tooltip::Waiting(key, at) if key == action => (at, point),
            Tooltip::Visible(..) => (now + browse, point),
            Tooltip::Browsing(until) if now < until => (now + browse, point),
            _ => (now + hover, point),
        };
        if now < deadline {
            controls.tooltip = Tooltip::Waiting(action, deadline);
            controls.redraw_at(deadline);
            return;
        }
        controls.tooltip = Tooltip::Visible(action, point);
        let (padding, font, max_width, flow, radius) = if glass {
            // NSToolTipPanel adds a point above and below its 6 × 2 pt margins.
            (
                vec2(6., 3.),
                FontId::proportional(sp(11.)),
                250.,
                TextFlow::Block {
                    line_height: sp(14.).to_bits(),
                    centered: false,
                },
                5.,
            )
        } else {
            let body = FontId::body();
            (
                vec2(10., 6.),
                body,
                25. * body.resolved_size(),
                TextFlow::Wrap,
                9.,
            )
        };
        let available = viewport.size() - padding * 2.;
        if available.min_element() <= 0. {
            return;
        }
        let layout =
            crate::canvas::cached_layout_font(text, font, Some(available.x.min(max_width)), flow);
        let size = layout.size.min(available) + padding * 2.;
        let bounds = crate::math::tooltip_bounds(viewport, anchor, size, glass.then_some(point));
        let (background, foreground, border) = self.theme.tooltip_colors();
        if glass {
            self.painter
                .offset_shadows(bounds, radius, Color::<f32>::BLACK, &[(2., 0., 6., 0.2)]);
        }
        self.painter
            .rect_bordered(bounds, radius, background, border);
        let origin = bounds.min + padding;
        self.painter
            .draw_text_in(bounds, origin, &layout, foreground);
    }
}
