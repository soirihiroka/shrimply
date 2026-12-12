//! Scroll state for fixed-height rows with pull-to-refresh and an extendable item count.

use crate::{
    Rect, Vec2,
    animation::{Instant, Transition},
};
use nori_theme::ScrollBehavior;
use std::ops::Range;

#[derive(Default)]
pub struct VirtualList {
    pub offset: f32,
    pull: f32,
    behavior: ScrollBehavior,
    rebound: Transition,
    release: Option<Instant>,
    wheel_pull: bool,
}

impl VirtualList {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn offset(&self) -> f32 {
        self.offset
    }

    pub fn pull_progress(&self) -> f32 {
        if self.wheel_pull {
            return 0.;
        }
        (self.overscroll() / self.behavior.refresh_threshold.max(1.0)).clamp(0.0, 1.0)
    }

    pub fn set_scroll_behavior(&mut self, behavior: ScrollBehavior) {
        self.behavior = behavior;
    }

    pub fn overscroll(&self) -> f32 {
        if self.pull == 0.0 {
            self.rebound.value() as f32
        } else {
            -self.pull * self.behavior.pull_multiplier
        }
    }

    pub fn advance_overscroll(&mut self) -> bool {
        let now = Instant::now();
        if let Some(release) = self.release {
            if now < release {
                return true;
            }
            self.end_gesture(true);
        }
        self.rebound.advance(now, 0.0, self.behavior.rebound)
    }

    /// Standard viewport scrolling never triggers pull-to-refresh.
    pub fn scroll_view(
        &mut self,
        delta: f32,
        limit: f32,
        behavior: ScrollBehavior,
        gesture: bool,
        programmatic: bool,
    ) {
        self.set_scroll_behavior(behavior);
        if programmatic || limit <= 0. {
            self.scroll(delta, limit, false);
        } else if gesture {
            self.scroll(delta, limit, behavior.overshoot_limit.is_some());
        } else {
            self.wheel(delta, limit);
        }
    }

    /// GTK waits 50ms after the last detent before releasing the edge.
    pub fn wheel(&mut self, delta: f32, max_offset: f32) {
        let edge = self.behavior.overshoot_limit.is_some() && max_offset > 0.;
        self.scroll(delta, max_offset, edge);
        if self.pull != 0. {
            self.wheel_pull = true;
            self.release = Some(Instant::now() + std::time::Duration::from_millis(50));
        }
    }

    pub fn scroll(&mut self, delta: f32, max_offset: f32, gesture: bool) {
        if !delta.is_finite() || !max_offset.is_finite() {
            return;
        }
        self.release = None;
        self.wheel_pull = false;
        let remaining = self.offset.clamp(0.0, max_offset.max(0.0)) + delta + self.pull;
        self.offset = remaining.clamp(0.0, max_offset.max(0.0));
        self.rebound = Transition::default();
        self.pull = if gesture {
            let limit = self
                .behavior
                .overshoot_limit
                .unwrap_or(self.behavior.refresh_threshold)
                .max(1.0)
                / self.behavior.pull_multiplier.max(0.01);
            (remaining - self.offset).clamp(-limit, limit)
        } else {
            0.0
        };
    }

    pub fn end_gesture(&mut self, cancelled: bool) -> bool {
        self.release = None;
        if self.pull == 0.0 {
            return false;
        }
        let pulled = self.overscroll();
        let refresh = !cancelled && self.pull < 0.0 && self.pull_progress() >= 1.0;
        self.rebound = Transition::new(f64::from(pulled));
        self.pull = 0.0;
        refresh
    }

    /// Compute the visible rows, including the partially visible first and last rows.
    /// Callers can append more records at any time without resetting the scroll position.
    pub fn visible(&mut self, rows: usize, row_height: f32, viewport: f32) -> Range<usize> {
        self.visible_shifted(rows, row_height, viewport, 0.0)
    }

    fn visible_shifted(
        &mut self,
        rows: usize,
        row_height: f32,
        viewport: f32,
        shift: f32,
    ) -> Range<usize> {
        self.offset = self
            .offset
            .clamp(0.0, Self::max_offset(rows, row_height, viewport));
        let start = ((self.offset - shift) / row_height).floor() as usize;
        let end = ((self.offset - shift + viewport) / row_height).ceil() as usize;
        start.min(rows)..end.min(rows)
    }

    pub fn max_offset(rows: usize, row_height: f32, viewport: f32) -> f32 {
        (rows as f32 * row_height - viewport.max(0.0)).max(0.0)
    }

    pub fn cells(
        &mut self,
        viewport: Rect,
        count: usize,
        row_height: f32,
        gap: f32,
        leading_space: f32,
    ) -> impl Iterator<Item = (usize, Rect)> + use<> {
        let rows = self.visible_shifted(count, row_height, viewport.height(), leading_space);
        let offset = self.offset;
        rows.map(move |row| {
            let top = row as f32 * row_height - offset + leading_space;
            (
                row,
                Rect::from_min_size(
                    viewport.min + Vec2::new(0.0, top),
                    Vec2::new(viewport.width(), (row_height - gap).max(0.0)),
                ),
            )
        })
    }
}
