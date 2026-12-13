use super::*;
use std::time::Duration;

// gtk/gtktooltip.c starts a shorter timer while browsing adjacent controls.
const HOVER: Duration = Duration::from_millis(500);
const BROWSE: Duration = Duration::from_millis(60);

#[derive(Default)]
pub(super) enum Tooltip<A> {
    #[default]
    Idle,
    Waiting(A, Instant),
    Visible(A),
    Browsing(Instant),
}

impl<A: Copy + Eq + Hash, T: Theme> Frame<'_, A, T> {
    /// Reconcile the topmost layer and draw its pending tooltip outside any
    /// scrolled or cached content. A stationary pointer needs only one wakeup.
    pub fn finish(&mut self, viewport: Rect) {
        self.controls.finish();
        let controls = &mut self.controls;
        if self.pointer.pressed
            || !controls.window_active
            || controls.previous_depth != controls.depth
        {
            controls.tooltip = Tooltip::Idle;
            return;
        }
        let hovered = self
            .pointer
            .position
            .and_then(|point| Dispatcher::target_at(controls.hit_targets.iter(), point))
            .and_then(|t| Some((t.action, t.bounds, t.tooltip.as_deref()?)));
        let now = Instant::now();
        let Some((action, anchor, text)) = hovered else {
            controls.tooltip = match controls.tooltip {
                Tooltip::Visible(_) => Tooltip::Browsing(now + HOVER),
                Tooltip::Browsing(until) if now < until => Tooltip::Browsing(until),
                _ => Tooltip::Idle,
            };
            return;
        };
        let deadline = match controls.tooltip {
            Tooltip::Visible(key) if key == action => now,
            Tooltip::Waiting(key, at) if key == action => at,
            Tooltip::Visible(_) => now + BROWSE,
            Tooltip::Browsing(until) if now < until => now + BROWSE,
            _ => now + HOVER,
        };
        if now < deadline {
            controls.tooltip = Tooltip::Waiting(action, deadline);
            controls.redraw_at(deadline);
            return;
        }
        controls.tooltip = Tooltip::Visible(action);
        let padding = vec2(10., 6.);
        let available = viewport.size() - padding * 2.;
        if available.min_element() <= 0. {
            return;
        }
        let body = FontId::body();
        let width = available.x.min(50. * body.resolved_size() * 0.5);
        let layout = crate::canvas::cached_layout_font(
            text,
            body,
            Some(width),
            crate::canvas::TextFlow::Wrap,
        );
        let size = layout.size.min(available) + padding * 2.;
        let bounds = crate::math::tooltip_bounds(viewport, anchor, size);
        let (background, foreground, border) = self.theme.tooltip_colors();
        self.painter.rect_bordered(bounds, 9., background, border);
        let origin = bounds.min + padding;
        if layout.size.x > available.x || layout.size.y > available.y {
            self.painter
                .with_clip_rect(bounds)
                .draw_text(origin, &layout, foreground);
        } else {
            self.painter.draw_text(origin, &layout, foreground);
        }
    }
}
