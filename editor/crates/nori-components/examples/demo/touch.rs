use super::*;
use nori_input::{
    TouchChange, TouchPhase,
    scroll::{ScrollEvent, TouchScroll},
};

#[derive(Default)]
pub(super) struct Input {
    pub scroll: TouchScroll,
    direct: Option<u64>,
    pub sampled: bool,
}

impl App {
    pub(super) fn cancel_touch(&mut self) {
        if let Some((swipe, _, _)) = self.state.sheet_swipe() {
            swipe.end(true, 0.);
        }
        self.touch = Input::default();
        self.state.pointer = Pointer::default();
        self.state.cancel_pointer();
        let end = self
            .state
            .scroll_session
            .cancel()
            .unwrap_or(ScrollEvent::End { cancelled: true });
        self.state.scroll_event(end, Vec2::ZERO);
    }

    pub(super) fn touch(&mut self, change: TouchChange) {
        let TouchChange { id, point, phase } = change;
        let now = Instant::now();
        if self.touch.direct == Some(id) {
            if phase == TouchPhase::Cancel {
                self.cancel_touch();
            } else {
                self.motion(point, true);
                if phase == TouchPhase::End {
                    self.button(false);
                    self.touch.direct = None;
                    self.state.pointer = Pointer::default();
                }
            }
        } else if phase == TouchPhase::Begin {
            if self.touch.direct.is_some() || self.touch.scroll.owner().is_some() {
                return;
            }
            if self.touch.scroll.animating() {
                self.state
                    .scroll_event(ScrollEvent::EndMomentum, Vec2::ZERO);
            }
            #[cfg(feature = "lsp")]
            if self.state.controls.hit(point) == Some(Action::Code) {
                // Route the entire swipe to the popup or document beneath its first contact.
                self.motion(point, true);
            }
            self.state.pointer.position = Some(point);
            self.state.scroll_event(ScrollEvent::Begin, Vec2::ZERO);
            let on_bar = self
                .state
                .scroll_target()
                .is_some_and(|list| list.hit(point));
            let target =
                nori_input::Dispatcher::target_at(self.state.controls.targets().iter(), point)
                    .filter(|t| !t.disabled);
            if on_bar
                || self.state.divider_at(point).is_some()
                || target.is_some_and(|t| t.role == Role::Slider)
            {
                self.touch = Input {
                    direct: Some(id),
                    ..Default::default()
                };
                self.motion(point, true);
                self.button(true);
            } else {
                #[cfg(feature = "lsp")]
                if let Some(target) = target
                    && target.action == Action::Code
                {
                    self.touch.scroll.begin_pan(id, point, now, target.bounds);
                    self.touch.sampled = true;
                    self.request_redraw();
                    return;
                }
                let bounds = target.map(|t| t.bounds);
                if let Some((swipe, bounds, top)) = self.state.sheet_swipe() {
                    swipe.begin(top && bounds.contains(point));
                }
                self.touch.scroll.begin(id, point, now, bounds);
            }
        } else if self.touch.scroll.owner() == Some(id) {
            if phase == TouchPhase::Move {
                if let Some(origin) = self.touch.scroll.horizontal_start(point)
                    && self.state.controls.switch_at(origin).is_some()
                {
                    let pressed = self.touch.scroll.take_pressed();
                    self.touch = Input {
                        direct: Some(id),
                        ..Default::default()
                    };
                    if !pressed {
                        self.motion(origin, true);
                        self.button(true);
                    }
                    self.motion(point, true);
                } else if let Some((origin, delta)) = self.touch.scroll.motion(point, now) {
                    if self.touch.scroll.take_pressed() {
                        self.state.controls.dispatch(ControlEvent::Cancel);
                    }
                    self.state.pointer = Pointer::default();
                    if !self.state.sheet_swipe().is_some_and(|(swipe, bounds, _)| {
                        swipe.drag(point - origin, bounds.height())
                    }) {
                        self.state
                            .scroll_event(ScrollEvent::Delta(ScrollInput::Gesture), -delta);
                    }
                }
            } else if phase.finished() {
                let pressed = self.touch.scroll.take_pressed();
                let cancelled = phase == TouchPhase::Cancel;
                let velocity = self.touch.scroll.release_velocity(now).unwrap_or_default();
                let dismiss = self
                    .state
                    .sheet_swipe()
                    .and_then(|(swipe, _, _)| swipe.end(cancelled, velocity.y));
                if dismiss == Some(true) && !self.state.close_dropdown() {
                    self.state.modal.close();
                }
                let tap = self
                    .touch
                    .scroll
                    .end(point, cancelled || dismiss.is_some(), now);
                self.state.scroll_event(
                    ScrollEvent::End {
                        cancelled: cancelled || dismiss.is_some(),
                    },
                    velocity,
                );
                if let Some(origin) = tap {
                    if !pressed {
                        self.motion(origin, true);
                        self.button(true);
                    }
                    self.button(false);
                } else if pressed {
                    self.state.controls.dispatch(ControlEvent::Cancel);
                }
                self.state.pointer = Pointer::default();
            }
        }
        self.touch.sampled = !phase.finished();
        self.request_redraw();
    }

    pub(super) fn advance_touch(&mut self) {
        let now = Instant::now();
        if let Some(origin) = self.touch.scroll.poll_press(now) {
            #[cfg(feature = "lsp")]
            if self.state.scroll_owner == Some(ScrollPane::Code)
                && self.state.code_context(Some(origin), true)
            {
                self.touch.scroll = TouchScroll::default();
                self.state
                    .scroll_event(ScrollEvent::End { cancelled: true }, Vec2::ZERO);
                self.state.pointer = Pointer::default();
                self.request_redraw();
                return;
            }
            self.motion(origin, true);
            self.button(true);
        }
        if let Some((_, delta)) = self.touch.scroll.advance(now) {
            self.state
                .scroll_event(ScrollEvent::Delta(ScrollInput::Momentum), -delta);
            if self.state.scroll_owner.is_none()
                || self
                    .state
                    .scroll_target()
                    .is_some_and(|list| !list.can_fling())
            {
                self.touch.scroll = TouchScroll::default();
            }
            if !self.touch.scroll.animating() {
                self.state
                    .scroll_event(ScrollEvent::EndMomentum, Vec2::ZERO);
            }
        }
    }
}
