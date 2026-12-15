use crate::animation::{Instant, Timing, Transition, ease_out_cubic};
use std::time::Duration;

use super::{Rect, surface::ika_rect};
use ika::{draw::Corners, gpu::canvas::Canvas};
pub use nori_theme::ScrollbarLayout;
use nori_theme::ScrollbarStyle;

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
    pub state: ScrollbarState,
    pub layout: ScrollbarLayout,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Axis {
    Horizontal,
    Vertical,
}

impl Axis {
    pub(crate) fn index(self) -> usize {
        usize::from(self == Self::Vertical)
    }

    pub(crate) fn rect(self, origin: [f32; 2], along: f32, across: f32) -> Rect {
        let mut size = [0.0; 2];
        size[self.index()] = along;
        size[1 - self.index()] = across;
        Rect::from_min_size(origin.into(), size.into())
    }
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

    pub fn style(&self, colors: &nori_theme::Colors) -> ScrollbarStyle {
        let mut style = ScrollbarStyle::overlay(
            colors.view_fg,
            colors.scrollbar_outline,
            self.expansion(),
            false,
        );
        style.thumb = colors.view_fg.alpha_multiply(self.thumb.value() as f32);
        style.alpha_multiply(self.opacity())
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
    let axis = scrollbar.axis.index();
    let track_length = track.size()[axis];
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
    let thickness = track.size()[1 - axis];
    let mut origin = track.min.to_array();
    origin[axis] += thumb_offset as f32;
    let thumb = scrollbar.axis.rect(origin, thumb_length as f32, thickness);

    Some(ScrollbarMetrics {
        track,
        thumb,
        max_value,
    })
}

impl Scrollbar {
    pub fn paint(self, canvas: &Canvas, style: ScrollbarStyle) {
        let Some(metrics) = metrics(self) else {
            return;
        };
        let corners = Corners::Round(metrics.track.size()[1 - self.axis.index()] * 0.5);
        let thumb = ika_rect(metrics.thumb);
        canvas.rect(ika_rect(metrics.track), corners, style.track);
        canvas.rect(thumb, corners, style.thumb);
        canvas.outline(thumb, corners, 1., style.outline);
    }
}

pub fn animate_scroll(animation: ScrollAnimation) -> (f64, bool) {
    SCROLL_TIMING.sample(animation.source, animation.target, animation.elapsed)
}

fn scrollbar_track(scrollbar: Scrollbar) -> Rect {
    let expansion = scrollbar.state.expansion.clamp(0.0, 1.0);
    let interpolate = |[idle, expanded]: [f32; 2]| idle + (expanded - idle) * expansion;
    let thickness = interpolate(scrollbar.layout.thickness);
    let edge_margin = interpolate(scrollbar.layout.edge_inset);
    let axis = scrollbar.axis.index();
    let cross = 1 - axis;
    let extent = scrollbar.bounds.size()[axis];
    let end = scrollbar.layout.end_inset.min(extent / 4.);
    let mut origin = [0.0; 2];
    origin[axis] = scrollbar.bounds.min[axis] + end;
    origin[cross] = scrollbar.bounds.max[cross] - edge_margin - thickness;
    scrollbar
        .axis
        .rect(origin, (extent - end * 2.0).max(0.0), thickness)
}
