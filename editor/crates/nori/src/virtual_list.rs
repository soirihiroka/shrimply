//! Scroll state for fixed-height rows with pull-to-refresh and an extendable item count.

use crate::{
    Rect, Vec2,
    adaptive::{Item, stack},
    animation::{Instant, Transition},
};
use nori_theme::ScrollBehavior;
use std::ops::Range;

#[derive(Default)]
pub struct VirtualList {
    offset: f32,
    pull: f32,
    behavior: ScrollBehavior,
    rebound: Transition,
}

impl VirtualList {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn offset(&self) -> f32 {
        self.offset
    }

    pub fn pull_progress(&self) -> f32 {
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
        self.rebound
            .advance(Instant::now(), 0.0, self.behavior.rebound)
    }

    pub fn scroll(&mut self, delta: f32, max_offset: f32, gesture: bool) {
        if !delta.is_finite() || !max_offset.is_finite() {
            return;
        }
        let remaining = self.offset.clamp(0.0, max_offset.max(0.0)) + delta + self.pull;
        self.offset = remaining.clamp(0.0, max_offset.max(0.0));
        self.rebound = Transition::default();
        self.pull = if gesture {
            let limit =
                self.behavior.refresh_threshold.max(1.0) / self.behavior.pull_multiplier.max(0.01);
            (remaining - self.offset).clamp(-limit, limit)
        } else {
            0.0
        };
    }

    pub fn end_gesture(&mut self, cancelled: bool) -> bool {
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
    ) -> impl Iterator<Item = (usize, Rect)> {
        let rows = self.visible_shifted(count, row_height, viewport.height(), leading_space);
        let content = Rect::from_min_size(
            viewport.min
                + Vec2::new(
                    0.0,
                    rows.start as f32 * row_height - self.offset + leading_space,
                ),
            Vec2::new(
                viewport.width(),
                (rows.len() as f32 * row_height - gap).max(0.0),
            ),
        );
        let items = vec![Item::fixed(Vec2::new(content.width(), row_height - gap)); rows.len()];
        rows.zip(stack(content, gap, &items))
    }
}
