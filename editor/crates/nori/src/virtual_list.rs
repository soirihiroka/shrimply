//! Scroll state for fixed-height rows with pull-to-refresh and an extendable item count.

use crate::{
    Rect, Vec2,
    animation::{Instant, Transition},
    scrollbar::{Axis, Scrollbar},
    slider,
};
use nori_theme::{ScrollBehavior, Theme};
use panko::Affine2;
use std::ops::Range;

/// Retains source indices between layout passes. Refilter after replacing
/// the source or changing the query. An unfiltered list needs no allocation.
#[derive(Default)]
pub struct RowFilter(Option<Vec<usize>>);

impl RowFilter {
    pub fn filter<T>(&mut self, items: &[T], matches: impl Fn(&T) -> bool) {
        let indices = self.0.get_or_insert_with(Vec::new);
        indices.clear();
        indices.extend(
            items
                .iter()
                .enumerate()
                .filter_map(|(i, item)| matches(item).then_some(i)),
        );
    }

    pub fn reset(&mut self) {
        self.0 = None;
    }

    pub fn position(&self, source: usize) -> Option<usize> {
        self.0
            .as_ref()
            .map_or(Some(source), |v| v.binary_search(&source).ok())
    }

    pub fn source(&self, row: usize) -> usize {
        self.0.as_ref().map_or(row, |v| v[row])
    }

    /// Range and slice indexing keep both count and skip constant time.
    pub fn indices(&self, count: usize) -> impl ExactSizeIterator<Item = usize> + Clone + '_ {
        (0..self.0.as_ref().map_or(count, Vec::len)).map(|i| self.source(i))
    }
}

#[derive(Default)]
pub struct VirtualList {
    pub offset: f32,
    limit: f32,
    viewport: f32,
    overlay: Overlay,
    pull: f32,
    behavior: ScrollBehavior,
    rebound: Transition,
    release: Option<Instant>,
    wheel_pull: bool,
}

#[derive(Default)]
struct Overlay {
    bar: Option<Scrollbar>,
    transform: Affine2,
    slider: slider::Lifecycle,
    origin: Option<f32>,
}

impl VirtualList {
    /// Measure before laying out rows. The overlay and input use this same range,
    /// including when a retained page reuses its previous layout.
    pub fn set_extent(&mut self, height: f32, viewport: f32) {
        self.viewport = viewport.max(0.);
        self.limit = (height - self.viewport).max(0.);
        self.offset = self.offset.clamp(0., self.limit);
    }

    pub fn limit(&self) -> f32 {
        self.limit
    }

    /// Keep the content position when a pane is hidden, but release its input.
    pub fn detach(&mut self) {
        self.overlay = Overlay::default();
    }

    /// Geometry from the last layout, together with its local-to-window transform.
    pub fn scrollbar_geometry(&self) -> Option<(Scrollbar, Affine2)> {
        self.overlay.bar.map(|bar| {
            (
                Scrollbar {
                    value: self.offset.into(),
                    content_length: bar.viewport_length + f64::from(self.limit),
                    ..bar
                },
                self.overlay.transform,
            )
        })
    }

    pub fn bounds(&self) -> Option<Rect> {
        self.overlay.bar.map(|bar| bar.bounds)
    }

    pub fn dragging(&self) -> bool {
        self.overlay.origin.is_some()
    }

    fn local(&self, point: Vec2) -> Vec2 {
        self.overlay.transform.inverse().transform_point2(point)
    }

    pub fn contains(&self, point: Vec2) -> bool {
        self.bounds()
            .is_some_and(|rect| rect.contains(self.local(point)))
    }

    pub fn hit(&self, point: Vec2) -> bool {
        self.overlay
            .bar
            .is_some_and(|bar| slider::hit_test(bar, self.local(point)))
    }

    pub fn begin_drag(&mut self, point: Vec2) -> bool {
        self.begin_local_drag(self.local(point))
    }

    pub fn begin_local_drag(&mut self, local: Vec2) -> bool {
        let Some((bar, _)) = self.scrollbar_geometry() else {
            return false;
        };
        if self
            .overlay
            .slider
            .begin(bar, local, |v| self.offset = v as f32)
            != slider::Begin::Drag
        {
            return false;
        }
        self.pull = 0.;
        self.scroll(0., false);
        self.overlay.origin = Some(local.y);
        true
    }

    pub fn drag(&mut self, point: Vec2) -> bool {
        self.drag_local(self.local(point))
    }

    pub fn drag_local(&mut self, point: Vec2) -> bool {
        let Some(origin) = self.overlay.origin else {
            return false;
        };
        let delta = point.y - origin;
        self.overlay.slider.drag_by(f64::from(delta), |v| {
            self.offset = (v as f32).min(self.limit)
        })
    }

    pub fn end_drag(&mut self) -> bool {
        self.overlay.slider.end_drag();
        self.overlay.origin.take().is_some()
    }

    pub fn scrollbar(
        &mut self,
        theme: &impl Theme,
        bounds: Rect,
        transform: Affine2,
        pointer: Option<Vec2>,
    ) -> Option<(slider::Frame, Option<Instant>)> {
        if self.limit <= 0. || bounds.size().min_element() <= 0. {
            self.detach();
            return None;
        }
        let style = theme.scrollbar_style(0., false);
        let overlay = &mut self.overlay;
        overlay.transform = transform;
        overlay.bar = Some(Scrollbar {
            axis: Axis::Vertical,
            layout: theme.scrollbar_layout(),
            bounds,
            content_length: (bounds.height() + self.limit).into(),
            viewport_length: bounds.height().into(),
            value: self.offset.into(),
            color: style.thumb,
            outline_color: style.outline,
            state: slider::idle_state(),
        });
        Some((
            overlay.slider.frame(overlay.bar, pointer),
            overlay.slider.fade_deadline(),
        ))
    }

    pub fn reveal(&mut self, range: Range<f32>) {
        if self.viewport > 0. {
            let first = (range.end - self.viewport).min(range.start);
            self.offset = self.offset.clamp(first, range.start).clamp(0., self.limit);
        }
    }

    /// Return to the top without losing a retained layer's measured extent.
    pub fn reset(&mut self) {
        *self = Self {
            limit: self.limit,
            viewport: self.viewport,
            behavior: self.behavior,
            ..Self::default()
        };
    }

    /// An absolute adjustment supersedes any pull or drag in progress.
    pub fn set_offset(&mut self, value: f32) -> bool {
        if !value.is_finite() {
            return false;
        }
        self.end_drag();
        self.pull = 0.;
        self.scroll(value - self.offset, false)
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
        if self.release.is_none() && !self.rebound.pending() {
            return false;
        }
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
        behavior: ScrollBehavior,
        gesture: bool,
        programmatic: bool,
    ) {
        self.set_scroll_behavior(behavior);
        if programmatic || self.limit <= 0. {
            self.scroll(delta, false);
        } else if gesture {
            self.scroll(delta, behavior.overshoot_limit.is_some());
        } else {
            self.wheel(delta);
        }
    }

    /// GTK waits 50ms after the last detent before releasing the edge.
    fn wheel(&mut self, delta: f32) {
        let edge = self.behavior.overshoot_limit.is_some() && self.limit > 0.;
        self.scroll(delta, edge);
        if self.pull != 0. {
            self.wheel_pull = true;
            self.release = Some(Instant::now() + std::time::Duration::from_millis(50));
        }
    }

    /// Return whether the content moved so a nested viewport can pass
    /// unused wheel input up to its parent.
    pub fn scroll(&mut self, delta: f32, gesture: bool) -> bool {
        if !delta.is_finite() || !self.limit.is_finite() {
            return false;
        }
        let old = self.offset;
        self.release = None;
        self.wheel_pull = false;
        let remaining = self.offset.clamp(0.0, self.limit) + delta + self.pull;
        self.offset = remaining.clamp(0.0, self.limit);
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
        self.offset != old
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
        self.set_extent(rows as f32 * row_height, viewport);
        Self::visible_range(rows, row_height, viewport, self.offset)
    }

    fn visible_range(rows: usize, row_height: f32, viewport: f32, offset: f32) -> Range<usize> {
        let start = (offset / row_height).floor() as usize;
        let end = ((offset + viewport) / row_height).ceil() as usize;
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
        self.set_extent(count as f32 * row_height - gap, viewport.height());
        Self::cells_at(
            viewport,
            count,
            row_height,
            gap,
            self.offset - leading_space,
        )
    }

    /// Project an already measured list into an immutable drawing pass.
    pub fn cells_at(
        viewport: Rect,
        count: usize,
        row_height: f32,
        gap: f32,
        offset: f32,
    ) -> impl Iterator<Item = (usize, Rect)> {
        let rows = Self::visible_range(count, row_height, viewport.height(), offset);
        rows.map(move |row| {
            let top = row as f32 * row_height - offset;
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
