use super::*;
use nori::input::{PointerEvent, TouchAction, TouchChange, TouchPhase, TransformGesture};

#[derive(Default)]
pub struct FrameGraphInputResult {
    pub actions: Vec<FrameGraphAction>,
    pub focus: bool,
    pub handled: bool,
    pub redraw: bool,
}

impl FrameGraphInputResult {
    pub(super) fn handled(actions: Vec<FrameGraphAction>, focus: bool) -> Self {
        Self {
            actions,
            focus,
            handled: true,
            redraw: true,
        }
    }

    fn scrolled(handled: bool) -> Self {
        Self {
            handled,
            redraw: handled,
            ..Default::default()
        }
    }
}

impl FrameGraphState {
    /// Input is in the same coordinate space as the plot bounds retained by draw.
    pub fn pointer_event(&mut self, event: PointerEvent<'_>) -> FrameGraphInputResult {
        match event {
            PointerEvent::Hover(input) => {
                self.pointer = Some(input.sample.position - self.bounds.min);
            }
            PointerEvent::Leave => self.pointer = None,
            PointerEvent::Begin(input) => {
                return FrameGraphInputResult::handled(self.begin_pointer(input), true);
            }
            PointerEvent::Samples { input, .. } => {
                return FrameGraphInputResult::handled(
                    self.update_pointer(input.sample.position),
                    false,
                );
            }
            PointerEvent::End(input) => {
                let point = input.sample.position;
                let mut actions = if self.pointer == Some(point - self.bounds.min) {
                    Vec::new()
                } else {
                    self.update_pointer(point)
                };
                actions.extend(self.end_pointer(false));
                return FrameGraphInputResult::handled(actions, false);
            }
            PointerEvent::Cancel => {
                return FrameGraphInputResult::handled(self.end_pointer(true), false);
            }
            PointerEvent::Scroll { input, delta, unit } => {
                let wheel = unit == ScrollUnit::Line;
                if !wheel && delta.y.abs() >= delta.x.abs() {
                    return FrameGraphInputResult::default();
                }
                let amount = if delta.x != 0. { delta.x } else { delta.y };
                return FrameGraphInputResult::scrolled(self.scroll(
                    input.sample.position,
                    f64::from(amount),
                    wheel && input.modifiers.primary(),
                    unit,
                ));
            }
        }
        FrameGraphInputResult {
            redraw: true,
            ..Default::default()
        }
    }

    pub fn transform(&mut self, gesture: TransformGesture) -> FrameGraphInputResult {
        let zoom = (gesture.scale - 1.).abs() > f64::EPSILON;
        if zoom {
            self.zoom_by(
                gesture.scale.recip(),
                f64::from(gesture.anchor.x - self.bounds.min.x),
                f64::from(self.bounds.width()),
            );
        }
        let pan = gesture.pan.x != 0.
            && self.scroll(
                gesture.anchor,
                -f64::from(gesture.pan.x),
                false,
                ScrollUnit::Pixel,
            );
        FrameGraphInputResult::scrolled(zoom || pan)
    }

    pub fn touch(&mut self, change: TouchChange) -> FrameGraphInputResult {
        if !self.touch.active() && change.phase == TouchPhase::Begin {
            self.touch_playhead = Some(self.playhead);
        }
        let mut result = FrameGraphInputResult::default();
        for gesture in self.touch.update(&[change]) {
            let update = match gesture {
                TouchAction::Press(p) => {
                    self.pointer_event(PointerEvent::Begin(PointerInput::touch(p)))
                }
                TouchAction::Move(p) => {
                    self.pointer_event(PointerInput::touch(p).event(TouchPhase::Move))
                }
                TouchAction::Release(p) => {
                    self.pointer_event(PointerEvent::End(PointerInput::touch(p)))
                }
                TouchAction::Cancel(_) => self.pointer_event(PointerEvent::Cancel),
                TouchAction::Transform(g) => self.transform(g),
                TouchAction::History { redo } => {
                    let mut actions = self.end_pointer(false);
                    actions.push(FrameGraphAction::HistoryRequested { redo });
                    FrameGraphInputResult::handled(actions, false)
                }
            };
            result.actions.extend(update.actions);
            result.redraw |= update.redraw;
            result.handled |= update.handled;
            result.focus |= update.focus;
        }
        if !self.touch.active() {
            self.touch_playhead = None;
        }
        result
    }

    pub fn touch_active(&self) -> bool {
        self.touch.active()
    }

    pub fn poll_long_press(&mut self) -> FrameGraphInputResult {
        let Some(point) = self.touch.poll_long_press() else {
            return FrameGraphInputResult::default();
        };
        self.pointer_event(PointerEvent::Begin(PointerInput {
            button: PointerButton::Secondary,
            ..PointerInput::touch(point)
        }))
    }

    pub fn cancel(&mut self) -> FrameGraphInputResult {
        self.touch.cancel();
        self.pointer_event(PointerEvent::Cancel)
    }
}
