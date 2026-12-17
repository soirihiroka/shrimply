//! Scroll state for fixed-height rows with pull-to-refresh and an extendable item count.

use crate::{
    Rect, Vec2,
    animation::{Instant, Transition},
    math::RefreshPan,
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

pub use nori_input::scroll::ScrollInput;

#[derive(Clone, Copy)]
struct EdgeBounce {
    velocity: f32,
    limit: f32,
    coefficient: f32,
    stretch: Option<f32>,
    started_at: Instant,
}

impl EdgeBounce {
    fn sample(self, elapsed: std::time::Duration) -> f32 {
        if let Some(initial) = self.stretch {
            return nori_theme::stretch_impulse(initial, self.velocity, elapsed)
                .clamp(-self.limit, self.limit)
                * self.coefficient;
        }
        nori_theme::edge_bounce(self.velocity, self.limit, self.coefficient, elapsed)
    }
}

#[derive(Default)]
struct ScrollVelocity {
    last: Option<Instant>,
    rate: f32,
    pan: RefreshPan,
}

impl ScrollVelocity {
    fn interval(&self, now: Instant) -> Option<f32> {
        self.last
            .map(|prev| now.saturating_duration_since(prev).as_secs_f32())
            .filter(|&dt| dt > 0.0 && dt < RefreshPan::TIMEOUT)
    }

    fn record(&mut self, now: Instant, delta: f32) {
        let dt = self.interval(now);
        let instant = match dt {
            Some(dt) => delta / dt.max(1.0 / 240.0),
            None => delta * 60.0,
        };
        self.pan.record(delta, dt);
        self.rate = if dt.is_some() {
            self.rate * 0.4 + instant * 0.6
        } else {
            instant
        };
        self.last = Some(now);
    }

    fn clear(&mut self) {
        *self = Self::default();
    }

    fn impact(&self, overflow: f32) -> f32 {
        let carried = (self.rate * overflow.signum()).max(0.0);
        let speed = carried.max((overflow.abs() * 60.0).min(1200.0));
        speed.copysign(-overflow)
    }
}

#[derive(Default)]
pub struct VirtualList {
    pub offset: f32,
    /// Allow an elastic gesture even when all rows fit in the viewport.
    pub bounce_when_short: bool,
    limit: f32,
    viewport: f32,
    overlay: Overlay,
    pull: f32,
    behavior: ScrollBehavior,
    rebound: Transition,
    bounce: Option<EdgeBounce>,
    velocity: ScrollVelocity,
    refresh_rest: f32,
    refresh_pull: bool,
    refresh_trigger: Option<Instant>,
    refresh_speed: f32,
    refresh_origin: Option<f32>,
    refresh_held: bool,
    refresh_started: Option<(Instant, bool)>,
    refresh_dismissing: Option<Instant>,
    momentum_absorbed: bool,
}

#[derive(Default)]
struct Overlay {
    undershoot: Transition,
    viewport: Option<Rect>,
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

    /// Fade the top shadow independently of content motion, including on reversal.
    pub fn undershoot(&mut self, animating: &mut bool, timing: nori_theme::Timing) -> f32 {
        let shadow = &mut self.overlay.undershoot;
        *animating |= shadow.advance(Instant::now(), f64::from(self.offset > 0.), timing);
        shadow.value() as f32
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
        self.overlay.viewport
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
        self.overlay.bar.is_some_and(|bar| {
            (bar.layout.fade.is_none() || self.overlay.slider.visible())
                && slider::hit_test(bar, self.local(point))
        })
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
        self.scrollbar_with_insets(theme, bounds, [0., 0.], transform, pointer)
    }

    /// Position the scrollbar track inset from rounded top/bottom viewport corners
    /// while preserving full-viewport bounds for wheel and keyboard paging.
    pub fn scrollbar_with_insets(
        &mut self,
        theme: &impl Theme,
        viewport: Rect,
        bar_insets: [f32; 2],
        transform: Affine2,
        pointer: Option<Vec2>,
    ) -> Option<(slider::Frame, Option<Instant>)> {
        if viewport.size().min_element() <= 0. {
            self.detach();
            return None;
        }
        let overscroll = if theme.scroll_behavior().displace_content {
            self.overscroll()
        } else {
            0.
        };
        let limit = self.limit;
        let offset = self.offset;
        let scrollable_extent = self.viewport;
        let overlay = &mut self.overlay;
        overlay.viewport = Some(viewport);
        overlay.transform = transform;
        if limit <= 0. {
            overlay.bar = None;
            overlay.origin = None;
            return None;
        }
        let [top, bottom] = bar_insets;
        let min_y = (viewport.min.y + top.max(0.)).min(viewport.max.y);
        let max_y = (viewport.max.y - bottom.max(0.)).max(min_y);
        let bar_bounds = Rect::from_min_max(
            Vec2::new(viewport.min.x, min_y),
            Vec2::new(viewport.max.x, max_y),
        );
        // Represent the scrollable safe area rather than any obscured under-chrome region.
        let scrollable = if scrollable_extent > 0. {
            scrollable_extent
        } else {
            bar_bounds.height()
        };
        let stretch = overscroll.abs() * 2.5;
        let value = if overscroll < 0. {
            offset + stretch
        } else {
            offset
        };
        overlay.bar = Some(Scrollbar {
            axis: Axis::Vertical,
            layout: theme.scrollbar_layout(),
            bounds: bar_bounds,
            content_length: f64::from(scrollable + limit + stretch),
            viewport_length: f64::from(scrollable),
            value: f64::from(value),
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
            bounce_when_short: self.bounce_when_short,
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

    pub fn is_refresh_dismissing(&self) -> bool {
        self.refresh_dismissing.is_some()
    }

    pub fn refresh_exit_elapsed(&self) -> Option<std::time::Duration> {
        self.refresh_dismissing.map(|start| start.elapsed())
    }

    pub fn pull_progress(&self) -> f32 {
        if !self.refresh_pull || self.bounce.is_some() || self.is_refresh_dismissing() {
            return 0.;
        }
        let distance = self.overscroll();
        if self.behavior.displace_content {
            let Some(origin) = self.refresh_origin else {
                return 0.;
            };
            return nori_theme::RefreshIndicator::pull_progress(self.viewport, origin, distance);
        }
        (distance / self.behavior.refresh_threshold.max(1.)).clamp(0., 1.)
    }

    /// Effective scroll offset including elastic content displacement when enabled.
    pub fn displaced_offset(&self, behavior: ScrollBehavior) -> f32 {
        self.offset
            - if behavior.displace_content {
                self.overscroll()
            } else {
                0.0
            }
    }

    /// Effective scroll offset using the active scroll behavior set for this frame.
    pub fn visual_offset(&self) -> f32 {
        self.displaced_offset(self.behavior)
    }

    pub fn set_scroll_behavior(&mut self, behavior: ScrollBehavior) {
        if self.behavior.overscroll_mode() != behavior.overscroll_mode() {
            self.pull = 0.0;
            self.bounce = None;
            self.rebound = Transition::new(f64::from(self.refresh_rest));
            self.momentum_absorbed = false;
        }
        self.behavior = behavior;
    }

    /// Keep the loading indicator at its threshold until the refresh completes.
    pub fn set_refreshing(&mut self, refreshing: bool, displaced_height: f32) {
        let rest = if !refreshing || self.offset > 1. {
            0.
        } else if self.behavior.displace_content {
            displaced_height
        } else {
            self.behavior.refresh_threshold
        };
        self.set_refresh_rest(rest);
    }

    /// Elapsed time and whether a pull started the indicator.
    pub fn refresh_animation(&self) -> Option<(std::time::Duration, bool)> {
        if let Some(start) = self.refresh_trigger {
            return Some((start.elapsed(), true));
        }
        self.refresh_started
            .filter(|_| self.refresh_rest > 0. || self.is_refresh_dismissing())
            .map(|(start, pull)| (start.elapsed(), pull))
    }

    /// Pan speed in points per second immediately before activation.
    pub fn refresh_speed(&self) -> f32 {
        self.refresh_speed
    }

    /// Signed vertical scale delta. A top pull assigned to refresh belongs
    /// exclusively to its indicator, while a fling always stretches the list.
    pub fn stretch(&self) -> f32 {
        if !self.behavior.stretch_content {
            return 0.;
        }
        let distance = self.overscroll();
        if distance > 0.
            && (self.refresh_pull || self.refresh_rest > 0. || self.is_refresh_dismissing())
        {
            return 0.;
        }
        nori_theme::scroll_stretch(
            distance / self.behavior.pull_multiplier.max(0.01),
            self.viewport,
        )
    }

    /// Set the resting top displacement while a pull-to-refresh is active.
    /// Transitions smoothly using the theme spring when entering or leaving refresh.
    pub fn set_refresh_rest(&mut self, rest: f32) {
        let rest = rest.max(0.0);
        if (self.refresh_rest - rest).abs() <= f32::EPSILON {
            return;
        }
        let now = Instant::now();
        let current = self.overscroll();
        self.bounce = None;
        self.refresh_dismissing = (self.refresh_rest > 0.0 && rest == 0.0).then_some(now);
        // Scrolling away and back during one held pull restores the same wheel.
        if rest > 0.
            && self.refresh_rest == 0.
            && (!self.refresh_held || self.refresh_trigger.is_some())
        {
            let pull = self.refresh_trigger.take();
            if pull.is_none() {
                self.refresh_speed = 0.;
            }
            self.refresh_started = Some((pull.unwrap_or(now), pull.is_some()));
        }
        self.refresh_rest = rest;
        if self.pull == 0.0 {
            let timing = match (self.behavior.swipe_refresh, self.is_refresh_dismissing()) {
                (Some(swipe), true) => swipe.scale_down,
                (Some(swipe), false) => swipe.settle,
                (None, true) if self.behavior.displace_content => {
                    nori_theme::RefreshIndicator::DISMISS
                }
                _ => self.behavior.rebound,
            };
            self.rebound = Transition::new(f64::from(current));
            self.rebound.advance(now, f64::from(rest), timing);
        }
    }

    fn rubber_band_limit(&self) -> f32 {
        // A refresh pull stretches over the viewport. Ordinary edge bounces
        // and nested scroll views keep their own shorter travel limit.
        let viewport = if self.refresh_pull { self.viewport } else { 0. };
        self.behavior
            .overshoot_limit
            .unwrap_or(self.behavior.refresh_threshold * 2.0)
            .max(self.behavior.refresh_threshold * 1.5)
            .max(viewport)
            .max(1.0)
    }

    fn pull_rate(&self) -> f32 {
        if self.refresh_pull
            && let Some(swipe) = self.behavior.swipe_refresh
        {
            return swipe.drag_rate;
        }
        self.behavior.pull_multiplier
    }

    fn free_pull(&self, distance: f32) -> f32 {
        if self.refresh_pull {
            distance.clamp(0., nori_theme::RefreshIndicator::FREE_PULL)
        } else {
            0.
        }
    }

    pub fn overscroll(&self) -> f32 {
        if self.pull != 0.0 {
            if self.behavior.displace_content {
                let free = self.free_pull(-self.pull);
                free + nori_theme::rubber_band(
                    self.pull + free,
                    self.rubber_band_limit(),
                    self.behavior.pull_multiplier,
                )
            } else {
                -self.pull * self.pull_rate()
            }
        } else if let Some(bounce) = self.bounce {
            bounce.sample(Instant::now().saturating_duration_since(bounce.started_at))
        } else {
            self.rebound.value() as f32
        }
    }

    pub fn advance_overscroll(&mut self) -> bool {
        let now = Instant::now();
        if self.pull != 0.0 {
            return false;
        }
        if let Some(bounce) = self.bounce {
            let elapsed = now.saturating_duration_since(bounce.started_at);
            if elapsed >= nori_theme::EDGE_BOUNCE_PEAK && bounce.sample(elapsed).abs() <= 0.25 {
                self.bounce = None;
                return false;
            }
            return true;
        }
        let delta = (self.rebound.value() as f32 - self.refresh_rest).abs();
        if !self.rebound.pending() && delta <= 0.25 {
            if delta > 0.0 {
                self.rebound = Transition::new(f64::from(self.refresh_rest));
            }
            if self.refresh_rest == 0.0 {
                self.refresh_dismissing = None;
            }
            return false;
        }
        let running =
            self.rebound
                .advance(now, f64::from(self.refresh_rest), self.behavior.rebound);
        if !running && self.refresh_rest == 0.0 {
            self.refresh_dismissing = None;
        }
        running
    }

    /// Standard viewport scrolling never triggers pull-to-refresh.
    pub fn scroll_view(
        &mut self,
        delta: f32,
        behavior: ScrollBehavior,
        input: ScrollInput,
        programmatic: bool,
    ) {
        self.set_scroll_behavior(behavior);
        if !programmatic && delta == 0.0 {
            return;
        }
        if programmatic {
            self.scroll(delta, false);
            return;
        }
        match input {
            ScrollInput::Gesture => {
                // RecyclerView forwards unconsumed drag distance to EdgeEffect
                // even when every row fits in the viewport.
                let elastic = behavior.overshoot_limit.is_some()
                    && (behavior.stretch_content
                        || self.limit > 0.
                        || (self.bounce_when_short && behavior.displace_content));
                self.scroll_by(delta, elastic, false);
            }
            ScrollInput::Momentum => self.scroll_unheld(delta, true),
            ScrollInput::Wheel => self.scroll_unheld(delta, false),
        }
    }

    /// Apply post-release momentum or mouse wheel deltas with a single ballistic edge bounce.
    fn scroll_unheld(&mut self, mut delta: f32, momentum: bool) {
        if !delta.is_finite() || delta == 0.0 || !self.limit.is_finite() || self.limit <= 0.0 {
            return;
        }
        if momentum && self.momentum_absorbed {
            return;
        }
        if momentum && self.behavior.stretch_content && self.pull != 0. {
            // ScrollView.consumeFlingInStretch removes an existing pull before
            // the remaining inward fling can move the content.
            const FLING_DESTRETCH_FACTOR: f32 = 4.;
            let consumed = delta
                .abs()
                .min(self.pull.abs() / FLING_DESTRETCH_FACTOR)
                .copysign(delta);
            self.pull += consumed * FLING_DESTRETCH_FACTOR;
            delta -= consumed;
            if delta == 0. {
                return;
            }
        }
        let rebounding = self.pull == 0.0
            && (self.bounce.is_some()
                || (self.rebound.value() as f32 - self.refresh_rest).abs() > 0.05);
        let same_edge =
            (self.offset <= 0.0 && delta < 0.0) || (self.offset >= self.limit && delta > 0.0);
        if !momentum && rebounding && same_edge {
            return;
        }
        let now = Instant::now();
        self.velocity.record(now, delta);
        let clamped = (self.offset + delta).clamp(0.0, self.limit);
        let overflow = (self.offset + delta) - clamped;
        if clamped != self.offset {
            self.overlay.slider.reveal();
            self.offset = clamped;
            self.bounce = None;
            self.refresh_pull = false;
            if self.refresh_rest == 0.0 {
                self.rebound = Transition::new(0.0);
                self.refresh_dismissing = None;
            }
        }
        if overflow != 0.0 {
            if momentum {
                self.momentum_absorbed = true;
            }
            if (momentum || !self.behavior.displace_content)
                && (!rebounding || momentum)
                && self.behavior.overshoot_limit.is_some()
                && self.refresh_rest == 0.0
                && self.pull == 0.0
            {
                let velocity = if momentum {
                    nori_input::scroll::fling_speed()
                        .map(|speed| speed.copysign(-overflow))
                        .unwrap_or_else(|| self.velocity.impact(overflow))
                } else {
                    self.velocity.impact(overflow) * 0.5
                };
                self.refresh_pull = false;
                self.absorb_edge(velocity, now);
            }
        }
    }

    /// Return whether the content moved so a nested viewport can pass
    /// unused wheel input up to its parent.
    pub fn scroll(&mut self, delta: f32, gesture: bool) -> bool {
        self.scroll_by(delta, gesture, gesture)
    }

    /// Apply one drag delta. A displaced refresh control fires as soon as
    /// it crosses the threshold. Other styles commit in end_gesture.
    pub fn pull_to_refresh(&mut self, delta: f32, refreshing: bool) -> bool {
        self.scroll(delta, !refreshing || self.refresh_held);
        if self.refresh_held || self.refresh_trigger.is_none() {
            return false;
        }
        self.refresh_held = true;
        true
    }

    pub fn refresh_held(&self) -> bool {
        self.refresh_held
    }

    fn scroll_by(&mut self, delta: f32, gesture: bool, refresh: bool) -> bool {
        if !delta.is_finite() || !self.limit.is_finite() {
            return false;
        }
        let old = self.offset;
        self.momentum_absorbed = false;
        if gesture && self.pull == 0.0 {
            self.refresh_origin = None;
            let current = self.overscroll();
            // Neither a fling's stretch nor a closing overlay is drag distance.
            let ignore_overlay = !self.behavior.displace_content
                && (self.is_refresh_dismissing()
                    || (current > 0. && refresh && !self.refresh_pull));
            if !ignore_overlay && (current - self.refresh_rest).abs() > 0.05 {
                self.pull = if self.behavior.displace_content {
                    // Invert with the incoming gesture's travel and limit,
                    // including when taking over a momentum bounce.
                    self.refresh_pull = refresh && current > 0.;
                    let free = self.free_pull(current);
                    nori_theme::rubber_band_inverse(
                        current - free,
                        self.rubber_band_limit(),
                        self.behavior.pull_multiplier,
                    ) - free
                } else {
                    -current / self.pull_rate().max(0.01)
                };
            }
        }
        self.bounce = None;
        self.refresh_dismissing = None;
        let remaining = self.offset.clamp(0.0, self.limit) + delta + self.pull;
        self.offset = remaining.clamp(0.0, self.limit);
        if self.refresh_rest == 0.0 || self.pull != 0.0 {
            self.rebound = Transition::new(f64::from(self.refresh_rest));
        }
        self.refresh_pull = refresh && remaining < 0.;
        self.pull = if gesture {
            let limit = if self.behavior.displace_content {
                self.rubber_band_limit() * 4.0 / self.behavior.pull_multiplier.max(0.01)
            } else if self.refresh_pull {
                3. * self.behavior.refresh_threshold / self.pull_rate().max(0.01)
            } else if self.behavior.stretch_content {
                self.viewport
            } else {
                self.behavior
                    .overshoot_limit
                    .unwrap_or(self.behavior.refresh_threshold)
                    .max(1.0)
                    / self.behavior.pull_multiplier.max(0.01)
            };
            (remaining - self.offset).clamp(-limit, limit)
        } else {
            0.0
        };
        if !self.refresh_held {
            if !self.refresh_pull {
                self.refresh_origin = None;
            } else if self.behavior.displace_content && self.refresh_origin.is_none() {
                // A pan that skips the entry interval never starts the wheel.
                let distance = self.overscroll();
                if distance > 5. && distance < nori_theme::RefreshIndicator::FREE_PULL {
                    self.refresh_origin = Some(distance);
                }
            }
            self.arm_refresh(self.behavior.displace_content && self.pull_progress() >= 1.);
        }
        if delta != 0.0 {
            self.overlay.slider.reveal();
            self.velocity.record(Instant::now(), delta);
        }
        self.offset != old
    }

    fn arm_refresh(&mut self, armed: bool) {
        if !armed {
            self.refresh_trigger = None;
        } else if self.refresh_trigger.is_none() {
            // UIRefreshControl reads the previous pan sample, before the
            // event which crosses the threshold updates the recognizer.
            let now = Instant::now();
            self.refresh_speed = self
                .velocity
                .interval(now)
                .map_or(0., |_| self.velocity.pan.speed.abs());
            self.refresh_trigger = Some(now);
        }
    }

    fn absorb_edge(&mut self, velocity: f32, started_at: Instant) {
        let stretch = self.behavior.stretch_content.then_some(-self.pull);
        self.bounce = Some(EdgeBounce {
            velocity,
            limit: if stretch.is_some() {
                self.viewport
            } else {
                self.rubber_band_limit()
            },
            coefficient: self.behavior.pull_multiplier,
            stretch,
            started_at,
        });
        self.rebound = Transition::default();
    }

    pub fn end_gesture(&mut self, cancelled: bool) -> bool {
        self.release(cancelled, 0.)
    }

    /// Finger velocity is in logical pixels per second, positive downwards.
    pub fn release(&mut self, cancelled: bool, velocity: f32) -> bool {
        let committed = std::mem::take(&mut self.refresh_held);
        if self.pull == 0.0 {
            return false;
        }
        let pulled = self.overscroll();
        let refresh = self.refresh_pull
            && !committed
            && !cancelled
            && self.pull < 0.0
            && self.pull_progress() >= 1.0;
        if !committed {
            self.arm_refresh(refresh);
        }
        if !cancelled && !self.refresh_pull && self.behavior.stretch_content && velocity != 0. {
            if self.pull * velocity > 0. && self.limit > 0. {
                // An inward fling first consumes the pull in scroll_unheld.
                return false;
            }
            self.absorb_edge(velocity, Instant::now());
        } else {
            self.rebound = Transition::new(f64::from(pulled));
        }
        if self.refresh_pull
            && !refresh
            && let Some(swipe) = self.behavior.swipe_refresh
        {
            self.rebound.advance(Instant::now(), 0., swipe.settle);
        }
        self.pull = 0.0;
        self.momentum_absorbed = true;
        self.velocity.clear();
        refresh
    }

    pub fn can_fling(&self) -> bool {
        self.limit > 0. && !self.momentum_absorbed
    }

    pub fn end_momentum(&mut self) {
        if self.pull != 0. && self.behavior.stretch_content {
            self.end_gesture(true);
        }
        self.momentum_absorbed = false;
        self.velocity.clear();
    }

    /// Arrest active edge bounce or inertia when fingers touch down again on a trackpad.
    pub fn catch_scroll(&mut self) {
        self.momentum_absorbed = false;
        self.velocity.clear();
        if let Some(bounce) = self.bounce.take() {
            let current =
                bounce.sample(Instant::now().saturating_duration_since(bounce.started_at));
            self.rebound = Transition::new(f64::from(current));
        }
    }

    /// Compute the visible rows, including the partially visible first and last rows.
    /// Callers can append more records at any time without resetting the scroll position.
    pub fn visible(&mut self, rows: usize, row_height: f32, viewport: f32) -> Range<usize> {
        self.set_extent(rows as f32 * row_height, viewport);
        Self::visible_range(
            rows,
            row_height,
            viewport,
            self.displaced_offset(self.behavior),
        )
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
            self.displaced_offset(self.behavior) - leading_space,
        )
    }

    pub fn visible_overscan(
        &mut self,
        rows: usize,
        row_height: f32,
        viewport: f32,
        overscan: usize,
    ) -> Range<usize> {
        let range = self.visible(rows, row_height, viewport);
        range.start.saturating_sub(overscan)..(range.end + overscan).min(rows)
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

/// Lazy O(log N) prefix-sum height index (Fenwick tree) for variable-height virtual lists.
/// Unmeasured items lazily retain `estimated` until they enter the visible + overscan window.
#[derive(Default)]
pub struct VariableHeights {
    heights: Vec<f32>,
    tree: Vec<f32>,
    estimated: f32,
    gap: f32,
    total: f32,
}

impl VariableHeights {
    pub fn reset(&mut self, count: usize, estimated: f32, gap: f32) {
        let stride = (estimated + gap).max(1.0);
        if self.heights.len() == count
            && (self.estimated - estimated).abs() <= f32::EPSILON
            && (self.gap - gap).abs() <= f32::EPSILON
        {
            return;
        }
        self.estimated = estimated;
        self.gap = gap;
        self.heights.clear();
        self.heights.resize(count, stride);
        self.tree.clear();
        self.tree.resize(count + 1, 0.0);
        for i in 1..=count {
            self.tree[i] += stride;
            let parent = i + i.isolate_lowest_one();
            if parent <= count {
                self.tree[parent] += self.tree[i];
            }
        }
        self.total = count as f32 * stride;
    }

    pub fn len(&self) -> usize {
        self.heights.len()
    }

    pub fn is_empty(&self) -> bool {
        self.heights.is_empty()
    }

    pub fn total(&self) -> f32 {
        if self.heights.is_empty() {
            0.0
        } else {
            (self.total - self.gap).max(0.0)
        }
    }

    pub fn height(&self, index: usize) -> f32 {
        (self.heights[index] - self.gap).max(0.0)
    }

    /// Update an item's measured height in O(log N) and return the height delta.
    pub fn set(&mut self, index: usize, height: f32) -> f32 {
        let stride = (height + self.gap).max(1.0);
        let delta = stride - self.heights[index];
        if delta.abs() <= 0.01 {
            return 0.0;
        }
        self.heights[index] = stride;
        self.total += delta;
        let mut i = index + 1;
        let len = self.tree.len();
        while i < len {
            self.tree[i] += delta;
            i += i.isolate_lowest_one();
        }
        delta
    }

    /// Cumulative offset before `index` in O(log N).
    pub fn offset_of(&self, index: usize) -> f32 {
        let mut i = index.min(self.heights.len());
        let mut sum = 0.0;
        while i > 0 {
            sum += self.tree[i];
            i -= i.isolate_lowest_one();
        }
        sum
    }

    /// First item index whose bottom edge exceeds `y`, found via O(log N) binary lifting.
    pub fn index_at(&self, y: f32) -> usize {
        let n = self.heights.len();
        if n == 0 || y <= 0.0 {
            return 0;
        }
        let mut idx = 0;
        let mut acc = 0.0;
        let mut bit = n.next_power_of_two();
        while bit > 0 {
            let next = idx + bit;
            if next <= n && acc + self.tree[next] <= y {
                idx = next;
                acc += self.tree[next];
            }
            bit >>= 1;
        }
        idx.min(n)
    }

    /// O(log N) visible range with overscan rows above and below the viewport.
    pub fn visible_range(&self, offset: f32, viewport: f32, overscan: usize) -> Range<usize> {
        let n = self.heights.len();
        if n == 0 || viewport <= 0.0 {
            return 0..0;
        }
        let start = self.index_at(offset).saturating_sub(overscan);
        let end = (self.index_at(offset + viewport) + 1 + overscan).min(n);
        start.min(n)..end
    }
}

/// Bounded slot arena that recycles off-screen row state in O(visible) with zero per-frame allocations.
pub struct RecyclePool<S> {
    slots: Vec<S>,
    free: Vec<usize>,
    active: Vec<(usize, usize)>,
}

impl<S> Default for RecyclePool<S> {
    fn default() -> Self {
        Self {
            slots: Vec::new(),
            free: Vec::new(),
            active: Vec::new(),
        }
    }
}

impl<S> RecyclePool<S> {
    /// Synchronize active slots with `visible`. Off-screen slots return to the free list;
    /// still-visible items keep their exact slot without reallocation or rebinding.
    pub fn sync(
        &mut self,
        visible: Range<usize>,
        mut create: impl FnMut() -> S,
        mut on_recycle: impl FnMut(&mut S, usize),
    ) -> &[(usize, usize)] {
        let free = &mut self.free;
        self.active.retain(|&(item, slot)| {
            if visible.contains(&item) {
                true
            } else {
                free.push(slot);
                false
            }
        });
        let mut added = false;
        for item in visible {
            if self.active.binary_search_by_key(&item, |&(i, _)| i).is_ok() {
                continue;
            }
            let slot = if let Some(slot) = self.free.pop() {
                on_recycle(&mut self.slots[slot], item);
                slot
            } else {
                let slot = self.slots.len();
                let mut value = create();
                on_recycle(&mut value, item);
                self.slots.push(value);
                slot
            };
            self.active.push((item, slot));
            added = true;
        }
        if added {
            self.active.sort_unstable_by_key(|&(item, _)| item);
        }
        &self.active
    }

    pub fn slot_mut(&mut self, slot: usize) -> &mut S {
        &mut self.slots[slot]
    }

    pub fn active(&self) -> &[(usize, usize)] {
        &self.active
    }

    pub fn clear(&mut self) {
        self.free
            .extend(self.active.drain(..).map(|(_, slot)| slot));
    }

    pub fn for_each_slot_mut(&mut self, mut f: impl FnMut(&mut S)) {
        for slot in &mut self.slots {
            f(slot);
        }
    }
}
