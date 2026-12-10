//! Scroll state for fixed-height rows with pull-to-refresh and an extendable item count.

use std::ops::Range;

const REFRESH_DISTANCE: f32 = 64.0;

#[derive(Default)]
pub struct VirtualList {
    offset: f32,
    pull: f32,
}

impl VirtualList {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn offset(&self) -> f32 {
        self.offset
    }

    pub fn pull_progress(&self) -> f32 {
        self.pull / REFRESH_DISTANCE
    }

    pub fn scroll(&mut self, delta: f32, max_offset: f32, gesture: bool) {
        if !delta.is_finite() || !max_offset.is_finite() {
            return;
        }
        let remaining = self.offset.clamp(0.0, max_offset.max(0.0)) + delta - self.pull;
        self.offset = remaining.clamp(0.0, max_offset.max(0.0));
        self.pull = if gesture {
            (-remaining).clamp(0.0, REFRESH_DISTANCE)
        } else {
            0.0
        };
    }

    pub fn end_gesture(&mut self, cancelled: bool) -> bool {
        let pull = std::mem::take(&mut self.pull);
        !cancelled && pull >= REFRESH_DISTANCE
    }

    /// Compute the visible rows, including the partially visible first and last rows.
    /// Callers can append more records at any time without resetting the scroll position.
    pub fn visible(&mut self, rows: usize, row_height: f32, viewport: f32) -> Range<usize> {
        self.scroll(
            0.0,
            Self::max_offset(rows, row_height, viewport),
            self.pull > 0.0,
        );
        let start = (self.offset / row_height).floor() as usize;
        let end = ((self.offset + viewport) / row_height).ceil() as usize;
        start.min(rows)..end.min(rows)
    }

    pub fn max_offset(rows: usize, row_height: f32, viewport: f32) -> f32 {
        (rows as f32 * row_height - viewport.max(0.0)).max(0.0)
    }
}
