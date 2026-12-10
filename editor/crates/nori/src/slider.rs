use crate::animation::{Instant, Transition};

use super::{
    Rect, Vec2,
    scrollbar::{self, Axis, RESIZE_TIMING, ScrollAnimation, Scrollbar, ScrollbarState},
};

const SURFACE_SCROLL_FACTOR: f64 = 2.5;
const WHEEL_SCROLL_EXPONENT: f64 = 2.0 / 3.0;
const WHEEL_SCROLL_MAX_PAGE_FRACTION: f64 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    None,
    Drag { target: Option<f64> },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Begin {
    None,
    Drag,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScrollInput {
    Wheel,
    Surface,
}

#[derive(Clone, Copy)]
pub struct Frame {
    pub scrollbar: Option<Scrollbar>,
    pub animating: bool,
    pub opacity: f32,
}

#[derive(Clone, Copy)]
pub struct Event {
    pub handled: bool,
    pub animating: bool,
}

#[derive(Clone, Copy, Default)]
pub struct Lifecycle {
    resize: Transition,
    scroll: ScrollState,
    drag: Option<DragState>,
    last_value: Option<f64>,
    fade_at: Option<Instant>,
    was_over: bool,
}

#[derive(Clone, Copy, Default)]
struct ScrollState {
    animation: Option<ValueAnimation>,
}

#[derive(Clone, Copy)]
struct ValueAnimation {
    source: f64,
    target: f64,
    started_at: Instant,
}

#[derive(Clone, Copy)]
struct DragState {
    source: f64,
    max_value: f64,
    max_travel: f64,
}

impl Lifecycle {
    pub fn frame(&mut self, scrollbar: Option<Scrollbar>, pointer: Option<Vec2>) -> Frame {
        let over = self.drag.is_some() || scrollbar.is_some_and(|bar| hovered(bar, pointer));
        let mut fading = false;
        let opacity = if let Some((bar, fade)) =
            scrollbar.and_then(|bar| bar.layout.fade.map(|fade| (bar, fade)))
        {
            let now = Instant::now();
            let moved = self
                .last_value
                .replace(bar.value)
                .is_some_and(|value| value != bar.value);
            if over || self.was_over || moved {
                self.fade_at = Some(now + fade.delay);
            }
            self.was_over = over;
            self.fade_at.map_or(0.0, |start| {
                let elapsed = now.saturating_duration_since(start);
                if elapsed.is_zero() {
                    return 1.0;
                }
                let progress = elapsed.as_secs_f32() / fade.duration.as_secs_f32();
                fading = progress < 1.0;
                if fading {
                    1.0 - panko_interpolation::cubic_bezier(progress, 0.4, 0.0, 0.2, 1.0)
                } else {
                    self.fade_at = None;
                    0.0
                }
            })
        } else {
            self.fade_at = None;
            self.last_value = None;
            self.was_over = false;
            1.0
        };
        let (scrollbar, resizing) =
            update_resize(&mut self.resize, scrollbar, pointer, self.drag.is_some());
        Frame {
            scrollbar,
            animating: resizing || fading,
            opacity,
        }
    }

    pub fn fade_deadline(&self) -> Option<Instant> {
        self.fade_at.filter(|_| !self.was_over)
    }

    pub fn begin(
        &mut self,
        scrollbar: Scrollbar,
        pointer: Vec2,
        mut on_value: impl FnMut(f64),
    ) -> Begin {
        let mut scrollbar = interaction_scrollbar(scrollbar);
        let animated_value = animation_value(&mut self.scroll).map(|(value, _)| value);
        if let Some(value) = animated_value {
            scrollbar.value = value;
        }
        match action(scrollbar, pointer) {
            Action::None => Begin::None,
            Action::Drag { target } => {
                cancel(&mut self.scroll);
                let Some(metrics) = scrollbar::metrics(scrollbar) else {
                    return Begin::None;
                };
                let (track_length, thumb_length) = match scrollbar.axis {
                    Axis::Horizontal => (metrics.track.width(), metrics.thumb.width()),
                    Axis::Vertical => (metrics.track.height(), metrics.thumb.height()),
                };
                let max_travel = f64::from(track_length - thumb_length).max(0.0);
                if max_travel <= f64::EPSILON || metrics.max_value <= f64::EPSILON {
                    return Begin::None;
                }
                let source = target
                    .unwrap_or(scrollbar.value)
                    .clamp(0.0, metrics.max_value);
                if target.is_some() || animated_value.is_some() {
                    on_value(source);
                }
                self.drag = Some(DragState {
                    source,
                    max_value: metrics.max_value,
                    max_travel,
                });
                Begin::Drag
            }
        }
    }

    pub fn scroll_pages_at(
        &mut self,
        scrollbar: Scrollbar,
        pointer: Option<Vec2>,
        pages: f64,
        on_value: impl FnMut(f64),
    ) -> Event {
        self.scroll_units_at(
            scrollbar,
            pointer,
            pages * scrollbar.viewport_length,
            on_value,
        )
    }

    pub fn scroll_units_at(
        &mut self,
        scrollbar: Scrollbar,
        pointer: Option<Vec2>,
        units: f64,
        on_value: impl FnMut(f64),
    ) -> Event {
        let scrollbar = interaction_scrollbar(scrollbar);
        if !hovered(scrollbar, pointer) {
            return Event {
                handled: false,
                animating: false,
            };
        }

        Event {
            handled: true,
            animating: animate_by_units(&mut self.scroll, scrollbar, units, on_value),
        }
    }

    pub fn scroll_at(
        &mut self,
        scrollbar: Scrollbar,
        pointer: Option<Vec2>,
        delta: f64,
        input: ScrollInput,
        mut on_value: impl FnMut(f64),
    ) -> Event {
        let units = match input {
            ScrollInput::Wheel => {
                let page_size = scrollbar.viewport_length;
                delta
                    * page_size
                        .powf(WHEEL_SCROLL_EXPONENT)
                        .min(page_size * WHEEL_SCROLL_MAX_PAGE_FRACTION)
            }
            ScrollInput::Surface => delta * SURFACE_SCROLL_FACTOR,
        };
        let scrollbar = interaction_scrollbar(scrollbar);
        if hovered(scrollbar, pointer) {
            return Event {
                handled: true,
                animating: animate_by_units(&mut self.scroll, scrollbar, units, on_value),
            };
        }

        cancel(&mut self.scroll);
        let Some(value) = scroll_by_units(scrollbar, units) else {
            return Event {
                handled: false,
                animating: false,
            };
        };
        on_value(value);
        Event {
            handled: true,
            animating: false,
        }
    }

    pub fn drag_by(&mut self, delta: f64, mut on_value: impl FnMut(f64)) -> bool {
        let Some(drag) = self.drag else {
            return false;
        };
        let target =
            (drag.source + delta * drag.max_value / drag.max_travel).clamp(0.0, drag.max_value);
        on_value(target);
        true
    }

    pub fn apply_scroll(&mut self, on_value: impl FnMut(f64)) -> bool {
        apply_animation(&mut self.scroll, on_value)
    }

    pub fn end_drag(&mut self) {
        self.drag = None;
    }

    pub fn cancel_scroll(&mut self) {
        cancel(&mut self.scroll);
    }

    pub fn animating(&self) -> bool {
        self.drag.is_some() || self.visual_animating()
    }

    pub fn visual_animating(&self) -> bool {
        self.resize.pending() || scroll_animating(self.scroll)
    }
}

fn interaction_scrollbar(mut scrollbar: Scrollbar) -> Scrollbar {
    scrollbar.state = ScrollbarState {
        expansion: 1.0,
        active: false,
    };
    scrollbar
}

pub fn idle_state() -> ScrollbarState {
    ScrollbarState {
        expansion: 0.0,
        active: false,
    }
}

fn update_resize(
    state: &mut Transition,
    scrollbar: Option<Scrollbar>,
    pointer: Option<Vec2>,
    active: bool,
) -> (Option<Scrollbar>, bool) {
    let over = active || scrollbar.is_some_and(|scrollbar| hovered(scrollbar, pointer));
    let animating = state.advance(Instant::now(), f64::from(u8::from(over)), RESIZE_TIMING);
    (
        scrollbar.map(|mut scrollbar| {
            scrollbar.state = ScrollbarState {
                expansion: state.value() as f32,
                active,
            };
            scrollbar
        }),
        animating,
    )
}

fn cancel(state: &mut ScrollState) {
    state.animation = None;
}

fn animate_to(
    state: &mut ScrollState,
    current_value: f64,
    target: f64,
    mut on_value: impl FnMut(f64),
) -> bool {
    let source = animation_value(state)
        .map(|(value, _)| value)
        .unwrap_or(current_value);
    if (source - target).abs() <= f64::EPSILON {
        state.animation = None;
        on_value(target);
        return false;
    }

    on_value(source);
    state.animation = Some(ValueAnimation {
        source,
        target,
        started_at: Instant::now(),
    });
    true
}

fn animate_by_units(
    state: &mut ScrollState,
    scrollbar: Scrollbar,
    units: f64,
    on_value: impl FnMut(f64),
) -> bool {
    let scrollbar = animation_base_scrollbar(state, scrollbar);
    let Some(target) = scroll_by_units(scrollbar, units) else {
        return false;
    };
    animate_to(state, scrollbar.value, target, on_value)
}

fn apply_animation(state: &mut ScrollState, mut on_value: impl FnMut(f64)) -> bool {
    let Some((value, active)) = animation_value(state) else {
        return false;
    };
    on_value(value);
    active
}

fn scroll_animating(state: ScrollState) -> bool {
    state.animation.is_some()
}

pub fn hit_test(scrollbar: Scrollbar, pointer: Vec2) -> bool {
    hit_rect(scrollbar).contains(pointer)
}

fn hovered(scrollbar: Scrollbar, pointer: Option<Vec2>) -> bool {
    pointer.is_some_and(|pointer| hit_test(scrollbar, pointer))
}

pub fn action(scrollbar: Scrollbar, pointer: Vec2) -> Action {
    if !hit_rect(scrollbar).contains(pointer) {
        return Action::None;
    }

    let Some(metrics) = scrollbar::metrics(scrollbar) else {
        return Action::None;
    };
    let pointer_on_thumb = match scrollbar.axis {
        Axis::Horizontal => (metrics.thumb.left()..=metrics.thumb.right()).contains(&pointer.x),
        Axis::Vertical => (metrics.thumb.top()..=metrics.thumb.bottom()).contains(&pointer.y),
    };
    if metrics.thumb.contains(pointer) || (scrollbar.layout.fade.is_some() && pointer_on_thumb) {
        return Action::Drag { target: None };
    }

    let target = match scrollbar.axis {
        Axis::Horizontal
            if pointer.x >= metrics.track.left() && pointer.x <= metrics.track.right() =>
        {
            let max_travel = f64::from(metrics.track.width() - metrics.thumb.width()).max(0.0);
            (max_travel > f64::EPSILON).then(|| {
                let track_offset = f64::from(pointer.x - metrics.track.left())
                    - f64::from(metrics.thumb.width()) / 2.0;
                track_offset / max_travel * metrics.max_value
            })
        }
        Axis::Vertical
            if pointer.y >= metrics.track.top() && pointer.y <= metrics.track.bottom() =>
        {
            let max_travel = f64::from(metrics.track.height() - metrics.thumb.height()).max(0.0);
            (max_travel > f64::EPSILON).then(|| {
                let track_offset = f64::from(pointer.y - metrics.track.top())
                    - f64::from(metrics.thumb.height()) / 2.0;
                track_offset / max_travel * metrics.max_value
            })
        }
        _ => None,
    };

    target
        .map(|target| Action::Drag {
            target: Some(target.clamp(0.0, metrics.max_value)),
        })
        .unwrap_or(Action::None)
}

fn scroll_by_units(scrollbar: Scrollbar, units: f64) -> Option<f64> {
    let metrics = scrollbar::metrics(scrollbar)?;
    Some((scrollbar.value + units).clamp(0.0, metrics.max_value))
}

pub fn drag_target(scrollbar: Scrollbar, source: f64, delta: f64) -> Option<f64> {
    let metrics = scrollbar::metrics(scrollbar)?;
    let (track_length, thumb_length) = match scrollbar.axis {
        Axis::Horizontal => (metrics.track.width(), metrics.thumb.width()),
        Axis::Vertical => (metrics.track.height(), metrics.thumb.height()),
    };
    let max_travel = f64::from(track_length - thumb_length).max(0.0);
    if max_travel <= f64::EPSILON || metrics.max_value <= f64::EPSILON {
        return None;
    }

    Some((source + delta * metrics.max_value / max_travel).clamp(0.0, metrics.max_value))
}

fn animation_base_scrollbar(state: &ScrollState, mut scrollbar: Scrollbar) -> Scrollbar {
    if let Some(animation) = state.animation {
        scrollbar.value = animation.target;
    }
    scrollbar
}

fn animation_value(state: &mut ScrollState) -> Option<(f64, bool)> {
    let animation = state.animation?;
    let (value, active) = scrollbar::animate_scroll(ScrollAnimation {
        source: animation.source,
        target: animation.target,
        elapsed: animation.started_at.elapsed(),
    });
    if !active {
        state.animation = None;
    }
    Some((value, active))
}

fn hit_rect(scrollbar: Scrollbar) -> Rect {
    let hit_size = scrollbar::HOVER_HIT_SIZE
        .max(scrollbar.layout.thickness[1] + scrollbar.layout.edge_inset[1]);
    match scrollbar.axis {
        Axis::Horizontal => Rect::from_xywh(
            scrollbar.bounds.left(),
            scrollbar.bounds.top() + (scrollbar.bounds.height() - hit_size).max(0.0),
            scrollbar.bounds.width(),
            scrollbar.bounds.height().min(hit_size),
        ),
        Axis::Vertical => Rect::from_xywh(
            scrollbar.bounds.left() + (scrollbar.bounds.width() - hit_size).max(0.0),
            scrollbar.bounds.top(),
            scrollbar.bounds.width().min(hit_size),
            scrollbar.bounds.height(),
        ),
    }
}
