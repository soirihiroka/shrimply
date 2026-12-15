use super::*;

#[derive(Default)]
pub struct FrameGraphInputResult {
    pub actions: Vec<FrameGraphComponentAction>,
    pub focus: bool,
    pub handled: bool,
    pub redraw: bool,
    pub history: Option<bool>,
    pub cancelled: bool,
}

fn comp(component: usize, action: FrameGraphAction) -> FrameGraphComponentAction {
    FrameGraphComponentAction { component, action }
}

impl FrameGraphInputResult {
    fn handled(actions: Vec<FrameGraphComponentAction>, focus: bool) -> Self {
        Self {
            actions,
            focus,
            handled: true,
            redraw: true,
            ..Default::default()
        }
    }

    fn merge(&mut self, other: Self) {
        self.actions.extend(other.actions);
        self.redraw |= other.redraw;
        self.handled |= other.handled;
        self.focus |= other.focus;
        self.cancelled |= other.cancelled;
    }

    /// Keep native adapters from dropping gesture cancellation or history requests.
    pub fn into_actions(mut self, component: usize) -> Vec<FrameGraphComponentAction> {
        if self.cancelled {
            self.actions
                .insert(0, comp(component, FrameGraphAction::EditCancelled));
        }
        if let Some(redo) = self.history {
            self.actions
                .push(comp(component, FrameGraphAction::HistoryRequested { redo }));
        }
        self.actions
    }
}

impl FrameGraphComponents {
    pub fn input_begin_pointer(
        &mut self,
        button: FrameGraphPointerButton,
        p: FrameGraphPointerPosition,
        modifiers: FrameGraphModifiers,
    ) -> FrameGraphInputResult {
        let actions = self
            .active_actions(|s| s.begin_pointer(button, p.x, p.y, p.width, p.height, modifiers));
        FrameGraphInputResult::handled(actions, true)
    }

    pub fn input_update_pointer(&mut self, p: FrameGraphPointerPosition) -> FrameGraphInputResult {
        let mut actions = self.active_actions(|s| s.update_pointer(p.x, p.y, p.width, p.height));
        if actions
            .iter()
            .any(|a| matches!(a.action, FrameGraphAction::KeysMoved(_)))
        {
            actions.insert(
                0,
                comp(self.active_component(), FrameGraphAction::EditStarted),
            );
        }
        FrameGraphInputResult::handled(actions, false)
    }

    pub fn input_end_pointer(&mut self) -> FrameGraphInputResult {
        let actions = self.active_actions(FrameGraphState::end_pointer);
        FrameGraphInputResult::handled(actions, false)
    }

    pub fn input_scroll(
        &mut self,
        dx: f64,
        dy: f64,
        position: FrameGraphPointerPosition,
        zoom: bool,
        input: FrameGraphScrollInput,
    ) -> FrameGraphInputResult {
        let handled = self.scroll(dx, dy, position, zoom, input);
        FrameGraphInputResult {
            handled,
            redraw: handled,
            ..Default::default()
        }
    }

    pub fn input_transform(
        &mut self,
        gesture: nori::input::TransformGesture,
        position: FrameGraphPointerPosition,
    ) -> FrameGraphInputResult {
        let zoom = (gesture.scale - 1.).abs() > f64::EPSILON;
        if zoom {
            self.zoom_by(gesture.scale.recip(), position.x, position.width);
        }
        let pan = gesture.pan.x != 0.
            && self.scroll(
                -f64::from(gesture.pan.x),
                0.,
                position,
                false,
                FrameGraphScrollInput::Surface,
            );
        FrameGraphInputResult {
            handled: zoom || pan,
            redraw: zoom || pan,
            ..Default::default()
        }
    }

    pub fn input_key(&mut self, key: FrameGraphKey) -> FrameGraphInputResult {
        let actions = self.active_actions(|s| s.key(key));
        FrameGraphInputResult::handled(actions, false)
    }

    pub fn input_touch(
        &mut self,
        changes: &[nori::input::TouchChange],
        position: FrameGraphPointerPosition,
    ) -> FrameGraphInputResult {
        use nori::input::{TouchAction, TouchPhase};
        if !self.input_touch_active() && changes.iter().any(|c| c.phase == TouchPhase::Begin) {
            self.touch_playhead = Some(self.playhead());
        }
        let at = |p: shrimply_components_nori::Vec2| FrameGraphPointerPosition {
            x: f64::from(p.x),
            y: f64::from(p.y),
            ..position
        };
        let mut result = FrameGraphInputResult::default();
        for gesture in self.touch.update(changes) {
            let update = match gesture {
                TouchAction::Press(p) => self.input_begin_pointer(
                    FrameGraphPointerButton::Primary,
                    at(p),
                    Default::default(),
                ),
                TouchAction::Move(p) => self.input_update_pointer(at(p)),
                TouchAction::Release(_) => self.input_end_pointer(),
                TouchAction::Cancel(_) => self.input_cancel_pointer(),
                TouchAction::Transform(g) => self.input_transform(g, at(g.anchor)),
                TouchAction::History { redo } => {
                    result.history = Some(redo);
                    self.input_end_pointer()
                }
            };
            result.merge(update);
        }
        if !self.input_touch_active() {
            self.touch_playhead = None;
        }
        result
    }

    pub fn input_touch_active(&self) -> bool {
        self.touch.active()
    }

    pub fn input_waiting_long_press(&self) -> bool {
        self.touch.waiting_long_press()
    }

    pub fn input_poll_long_press(
        &mut self,
        position: FrameGraphPointerPosition,
    ) -> FrameGraphInputResult {
        let Some(p) = self.touch.poll_long_press() else {
            return FrameGraphInputResult::default();
        };
        let pos = FrameGraphPointerPosition {
            x: f64::from(p.x),
            y: f64::from(p.y),
            ..position
        };
        let mut result =
            self.input_begin_pointer(FrameGraphPointerButton::Secondary, pos, Default::default());
        for a in &mut result.actions {
            match &mut a.action {
                FrameGraphAction::ContextMenuRequested { touch, .. }
                | FrameGraphAction::InterpolationRequested { touch, .. }
                | FrameGraphAction::TextInterpolationRequested { touch, .. } => *touch = true,
                _ => {}
            }
        }
        result
    }

    pub fn input_cancel_touch(&mut self) -> FrameGraphInputResult {
        if self.touch.cancel().is_empty() {
            self.input_end_pointer()
        } else {
            self.input_cancel_pointer()
        }
    }

    pub fn input_cancel_pointer(&mut self) -> FrameGraphInputResult {
        self.input_end_pointer();
        let c = self.active_component();
        FrameGraphInputResult {
            actions: self
                .touch_playhead
                .take()
                .map(|t| comp(c, FrameGraphAction::PlayheadChanged(t)))
                .into_iter()
                .collect(),
            cancelled: true,
            redraw: true,
            ..Default::default()
        }
    }
}
