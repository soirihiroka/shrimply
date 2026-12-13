use crate::animation::{Instant, Timing, Transition, ease_out_cubic};
use std::time::Duration;

use super::{Color, Rect, rounded_rect};
use ika::draw::RoundedRect;
pub use nori_theme::ScrollbarLayout;

pub const HOVER_HIT_SIZE: f32 =
    ScrollbarLayout::OVERLAY.edge_inset[1] + ScrollbarLayout::OVERLAY.thickness[1];
const SCROLLBAR_THUMB_HOVER_ALPHA: f32 = 0.40;
const SCROLLBAR_THUMB_ACTIVE_ALPHA: f32 = 0.60;
const SCROLL_TIMING: Timing = Timing {
    duration: Duration::from_millis(200),
    easing: ease_out_cubic,
};
pub(crate) const RESIZE_TIMING: Timing = Timing {
    duration: Duration::from_millis(200),
    easing: std::convert::identity,
};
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
    pub layout: ScrollbarLayout,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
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
            thumb: Transition::new(f64::from(super::overlay::THUMB_ALPHA)),
        }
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
        let previous = [self.fade, self.resize, self.thumb].map(Transition::value);
        let visible = self.activity.is_some_and(|activity| {
            over || self.visible_since.is_none_or(|start| {
                let polls = ((now - start).as_millis() / INDICATOR_POLL.as_millis()) as u32;
                start + INDICATOR_POLL * polls < activity + INDICATOR_IDLE
            })
        });
        let fade = self.fade.advance(
            now,
            f64::from(u8::from(visible)),
            Timing {
                duration: if animate {
                    INDICATOR_FADE
                } else {
                    Duration::ZERO
                },
                easing: ease_out_cubic,
            },
        );
        let resize_timing = Timing {
            duration: if animate {
                RESIZE_TIMING.duration
            } else {
                Duration::ZERO
            },
            ..RESIZE_TIMING
        };
        let resize = self
            .resize
            .advance(now, f64::from(u8::from(over)), resize_timing);
        let thumb_alpha = if active {
            SCROLLBAR_THUMB_ACTIVE_ALPHA
        } else if thumb_hover {
            SCROLLBAR_THUMB_HOVER_ALPHA
        } else {
            super::overlay::THUMB_ALPHA
        };
        let thumb = self
            .thumb
            .advance(now, f64::from(thumb_alpha), resize_timing);
        if visible && self.opacity() > 0. {
            self.visible_since.get_or_insert(now);
        } else if !visible {
            self.activity = None;
            self.visible_since = None;
        }
        let pending = (visible && !over) || fade || resize || thumb;
        (
            previous != [self.fade, self.resize, self.thumb].map(Transition::value),
            pending,
        )
    }

    pub fn opacity(&self) -> f32 {
        self.fade.value() as f32
    }

    pub fn expansion(&self) -> f32 {
        self.resize.value() as f32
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
        // Inline editors can be shorter than the theme minimum. Reserve
        // one expanded thumb width of travel before applying that minimum.
        scrollbar.layout.min_thumb.min(f64::from(
            (track_length - scrollbar.layout.thickness[1]).max(0.),
        )),
        scrollbar.layout.max_thumb_fraction,
    );
    let thickness = scrollbar_thickness(scrollbar);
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
        draw_shapes(scrollbar, indicator.thumb.value() as f32, shape);
    }
}

fn draw_shapes(scrollbar: Scrollbar, thumb_alpha: f32, mut shape: impl FnMut(RoundedRect)) {
    let mut style = nori_theme::ScrollbarStyle::overlay(
        scrollbar.color,
        scrollbar.outline_color,
        scrollbar.state.expansion,
        scrollbar.state.active,
    );
    style.thumb = scrollbar.color.alpha_multiply(thumb_alpha);
    draw_with_style(scrollbar, style, &mut shape);
}

pub fn draw_with_style(
    scrollbar: Scrollbar,
    style: nori_theme::ScrollbarStyle,
    mut shape: impl FnMut(RoundedRect),
) {
    let Some(metrics) = metrics(scrollbar) else {
        return;
    };
    let radius = scrollbar_thickness(scrollbar) / 2.0;
    if !style.track.is_transparent() {
        shape(rounded_rect(metrics.track, radius, style.track, None));
    }
    if !style.thumb.is_transparent() {
        shape(rounded_rect(metrics.thumb, radius, style.thumb, None));
    }
    if !style.outline.is_transparent() {
        shape(rounded_rect(
            metrics.thumb,
            radius,
            style.outline,
            Some(1.0),
        ));
    }
}

pub fn animate_scroll(animation: ScrollAnimation) -> (f64, bool) {
    SCROLL_TIMING.sample(animation.source, animation.target, animation.elapsed)
}

fn scrollbar_track(scrollbar: Scrollbar) -> Rect {
    let thickness = scrollbar_thickness(scrollbar);
    let [idle, expanded] = scrollbar.layout.edge_inset;
    let edge_margin = idle + (expanded - idle) * scrollbar.state.expansion.clamp(0.0, 1.0);
    let extent = match scrollbar.axis {
        Axis::Horizontal => scrollbar.bounds.width(),
        Axis::Vertical => scrollbar.bounds.height(),
    };
    let end = scrollbar.layout.end_inset.min(extent / 4.);
    match scrollbar.axis {
        Axis::Horizontal => Rect::from_xywh(
            scrollbar.bounds.left() + end,
            scrollbar.bounds.bottom() - edge_margin - thickness,
            (scrollbar.bounds.width() - end * 2.0).max(0.0),
            thickness,
        ),
        Axis::Vertical => Rect::from_xywh(
            scrollbar.bounds.right() - edge_margin - thickness,
            scrollbar.bounds.top() + end,
            thickness,
            (scrollbar.bounds.height() - end * 2.0).max(0.0),
        ),
    }
}

fn scrollbar_thickness(scrollbar: Scrollbar) -> f32 {
    let [idle, expanded] = scrollbar.layout.thickness;
    idle + (expanded - idle) * scrollbar.state.expansion.clamp(0.0, 1.0)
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
