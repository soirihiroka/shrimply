use std::time::Duration;
use web_time::Instant;

use super::{Color, END_MARGIN, IDLE_MARGIN, IDLE_THICKNESS, MIN_THUMB, Rect, rounded_rect};
use ika::draw::RoundedRect;
use panko_interpolation::ease_out_cubic;

const SCROLLBAR_HOVER_EDGE_MARGIN: f32 = 8.0;
const SCROLLBAR_THICKNESS: f32 = 8.0;
pub const HOVER_HIT_SIZE: f32 = SCROLLBAR_HOVER_EDGE_MARGIN + SCROLLBAR_THICKNESS;
const SCROLLBAR_TROUGH_ALPHA: f32 = 0.10;
const SCROLLBAR_THUMB_HOVER_ALPHA: f32 = 0.40;
const SCROLLBAR_THUMB_ACTIVE_ALPHA: f32 = 0.60;
const SCROLLBAR_OUTLINE_HOVER_ALPHA: f32 = 0.60;
const SCROLL_ANIMATION_DURATION: Duration = Duration::from_millis(200);
const SCROLLBAR_TRANSITION_DURATION: Duration = Duration::from_millis(200);
// GTK's GtkScrolledWindow indicator uses cubic easing in both directions.
// https://gitlab.gnome.org/GNOME/gtk/-/blob/main/gtk/gtkscrolledwindow.c
const INDICATOR_IDLE: Duration = Duration::from_secs(2);
const INDICATOR_FADE: Duration = Duration::from_secs(1);
const INDICATOR_POLL: Duration = Duration::from_millis(500);

#[derive(Clone, Copy)]
pub struct ScrollbarState {
    pub expansion: f32,
    pub active: bool,
}

#[derive(Clone, Copy)]
pub struct Scrollbar {
    pub axis: Axis,
    pub bounds: Rect,
    pub content_length: f64,
    pub viewport_length: f64,
    pub value: f64,
    pub color: Color,
    pub outline_color: Color,
    pub state: ScrollbarState,
}

#[derive(Clone, Copy)]
pub enum Axis {
    Horizontal,
    Vertical,
}

#[derive(Clone, Copy)]
pub struct ScrollbarMetrics {
    pub track: Rect,
    pub thumb: Rect,
    pub max_value: f64,
}

#[derive(Clone, Copy)]
pub struct ScrollAnimation {
    pub source: f64,
    pub target: f64,
    pub elapsed: Duration,
}

pub struct Indicator {
    activity: Option<Instant>,
    visible_since: Option<Instant>,
    fade: Transition,
    resize: Transition,
    thumb: Transition,
}

impl Default for Indicator {
    fn default() -> Self {
        Self {
            activity: None,
            visible_since: None,
            fade: Transition::default(),
            resize: Transition::default(),
            thumb: Transition {
                value: super::overlay::THUMB_ALPHA,
                animation: None,
            },
        }
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Transition {
    pub(crate) value: f32,
    animation: Option<(Instant, f32, f32)>,
}

impl Transition {
    pub(crate) fn pending(self) -> bool {
        self.animation.is_some()
    }

    pub(crate) fn advance(
        &mut self,
        now: Instant,
        target: f32,
        duration: Duration,
        ease: impl FnOnce(f64) -> f64,
    ) -> bool {
        if duration.is_zero() {
            self.animation = None;
            self.value = target;
            return false;
        }
        if self.animation.map_or(self.value, |(_, _, target)| target) != target {
            self.animation = (self.value != target).then_some((now, self.value, target));
        }
        if let Some((start, source, target)) = self.animation {
            let elapsed = now - start;
            if elapsed >= duration {
                self.value = target;
                self.animation = None;
            } else {
                let progress = elapsed.as_secs_f64() / duration.as_secs_f64();
                self.value = source + ease(progress) as f32 * (target - source);
            }
        }
        self.pending()
    }

    pub(crate) fn resize(&mut self, now: Instant, over: bool, animate: bool) -> bool {
        let duration = if animate {
            SCROLLBAR_TRANSITION_DURATION
        } else {
            Duration::ZERO
        };
        self.advance(now, f32::from(over), duration, std::convert::identity)
    }
}

impl Indicator {
    pub fn reveal(&mut self, now: Instant, scrolled: bool) -> bool {
        let hidden = self.activity.is_none();
        if scrolled || hidden {
            self.activity = Some(now);
        }
        hidden
    }

    pub fn advance(
        &mut self,
        now: Instant,
        over: bool,
        thumb_hover: bool,
        active: bool,
        animate: bool,
    ) -> (bool, bool) {
        let previous = [self.opacity(), self.expansion(), self.thumb.value];
        let visible = self.activity.is_some_and(|activity| {
            over || self.visible_since.is_none_or(|start| {
                let polls = ((now - start).as_millis() / INDICATOR_POLL.as_millis()) as u32;
                start + INDICATOR_POLL * polls < activity + INDICATOR_IDLE
            })
        });
        let duration = if animate {
            INDICATOR_FADE
        } else {
            Duration::ZERO
        };
        let fade = self
            .fade
            .advance(now, f32::from(visible), duration, ease_out_cubic);
        let resize = self.resize.resize(now, over, animate);
        let thumb_alpha = if active {
            SCROLLBAR_THUMB_ACTIVE_ALPHA
        } else if thumb_hover {
            SCROLLBAR_THUMB_HOVER_ALPHA
        } else {
            super::overlay::THUMB_ALPHA
        };
        let duration = if animate {
            SCROLLBAR_TRANSITION_DURATION
        } else {
            Duration::ZERO
        };
        let thumb = self
            .thumb
            .advance(now, thumb_alpha, duration, std::convert::identity);
        if visible && self.opacity() > 0. {
            self.visible_since.get_or_insert(now);
        } else if !visible {
            self.activity = None;
            self.visible_since = None;
        }
        let pending = (visible && !over) || fade || resize || thumb;
        (
            previous != [self.opacity(), self.expansion(), self.thumb.value],
            pending,
        )
    }

    pub fn opacity(&self) -> f32 {
        self.fade.value
    }

    pub fn expansion(&self) -> f32 {
        self.resize.value
    }
}

pub fn metrics(scrollbar: Scrollbar) -> Option<ScrollbarMetrics> {
    if scrollbar.bounds.width() <= 0.0
        || scrollbar.bounds.height() <= 0.0
        || scrollbar.content_length <= 0.0
        || scrollbar.viewport_length <= 0.0
    {
        return None;
    }

    let track = scrollbar_track(scrollbar);
    let track_length = match scrollbar.axis {
        Axis::Horizontal => track.width(),
        Axis::Vertical => track.height(),
    };
    if track_length <= 0.0 {
        return None;
    }

    let max_value = (scrollbar.content_length - scrollbar.viewport_length).max(0.0);
    let (thumb_offset, thumb_length) = super::thumb(
        f64::from(track_length),
        scrollbar.viewport_length,
        max_value,
        if max_value > f64::EPSILON {
            scrollbar.value
        } else {
            0.0
        },
        MIN_THUMB,
    );
    let thickness = scrollbar_thickness(scrollbar.state);
    let thumb = match scrollbar.axis {
        Axis::Horizontal => Rect::from_xywh(
            track.left() + thumb_offset as f32,
            track.top(),
            thumb_length as f32,
            thickness,
        ),
        Axis::Vertical => Rect::from_xywh(
            track.left(),
            track.top() + thumb_offset as f32,
            thickness,
            thumb_length as f32,
        ),
    };

    Some(ScrollbarMetrics {
        track,
        thumb,
        max_value,
    })
}

/// Shapes are ordered from the trough to the thumb outline.
pub fn draw(scrollbar: Scrollbar, shape: impl FnMut(RoundedRect)) {
    draw_shapes(scrollbar, scrollbar_thumb_alpha(scrollbar.state), shape);
}

pub fn draw_indicator(
    mut scrollbar: Scrollbar,
    indicator: &Indicator,
    shape: impl FnMut(RoundedRect),
) {
    let opacity = indicator.opacity();
    if opacity > 0. {
        scrollbar.color = scrollbar.color.alpha_multiply(opacity);
        scrollbar.outline_color = scrollbar.outline_color.alpha_multiply(opacity);
        draw_shapes(scrollbar, indicator.thumb.value, shape);
    }
}

fn draw_shapes(scrollbar: Scrollbar, thumb_alpha: f32, mut shape: impl FnMut(RoundedRect)) {
    let Some(metrics) = metrics(scrollbar) else {
        return;
    };
    if scrollbar.state.expansion > 0.0 {
        shape(rounded_rect(
            metrics.track,
            SCROLLBAR_THICKNESS / 2.0,
            scrollbar
                .color
                .alpha_multiply(SCROLLBAR_TROUGH_ALPHA * scrollbar.state.expansion),
            None,
        ));
    }
    let radius = scrollbar_thickness(scrollbar.state) / 2.0;
    shape(rounded_rect(
        metrics.thumb,
        radius,
        scrollbar.color.alpha_multiply(thumb_alpha),
        None,
    ));
    shape(rounded_rect(
        metrics.thumb,
        radius,
        scrollbar
            .outline_color
            .alpha_multiply(scrollbar_outline_alpha(scrollbar.state)),
        Some(1.0),
    ));
}

pub fn animate_scroll(animation: ScrollAnimation) -> (f64, bool) {
    if animation.elapsed >= SCROLL_ANIMATION_DURATION {
        return (animation.target, false);
    }

    let t =
        (animation.elapsed.as_secs_f64() / SCROLL_ANIMATION_DURATION.as_secs_f64()).clamp(0.0, 1.0);
    let eased = ease_out_cubic(t);
    (
        animation.source + eased * (animation.target - animation.source),
        true,
    )
}

fn scrollbar_track(scrollbar: Scrollbar) -> Rect {
    let thickness = scrollbar_thickness(scrollbar.state);
    let edge_margin = scrollbar_edge_margin(scrollbar.state);
    match scrollbar.axis {
        Axis::Horizontal => Rect::from_xywh(
            scrollbar.bounds.left() + END_MARGIN,
            scrollbar.bounds.bottom() - edge_margin - thickness,
            (scrollbar.bounds.width() - END_MARGIN * 2.0).max(0.0),
            thickness,
        ),
        Axis::Vertical => Rect::from_xywh(
            scrollbar.bounds.right() - edge_margin - thickness,
            scrollbar.bounds.top() + END_MARGIN,
            thickness,
            (scrollbar.bounds.height() - END_MARGIN * 2.0).max(0.0),
        ),
    }
}

fn scrollbar_thickness(state: ScrollbarState) -> f32 {
    IDLE_THICKNESS + (SCROLLBAR_THICKNESS - IDLE_THICKNESS) * state.expansion.clamp(0.0, 1.0)
}

fn scrollbar_edge_margin(state: ScrollbarState) -> f32 {
    IDLE_MARGIN + (SCROLLBAR_HOVER_EDGE_MARGIN - IDLE_MARGIN) * state.expansion.clamp(0.0, 1.0)
}

fn scrollbar_thumb_alpha(state: ScrollbarState) -> f32 {
    if state.active {
        SCROLLBAR_THUMB_ACTIVE_ALPHA
    } else {
        super::overlay::THUMB_ALPHA
            + (SCROLLBAR_THUMB_HOVER_ALPHA - super::overlay::THUMB_ALPHA)
                * state.expansion.clamp(0.0, 1.0)
    }
}

fn scrollbar_outline_alpha(state: ScrollbarState) -> f32 {
    super::overlay::OUTLINE_ALPHA
        + (SCROLLBAR_OUTLINE_HOVER_ALPHA - super::overlay::OUTLINE_ALPHA)
            * state.expansion.clamp(0.0, 1.0)
}
