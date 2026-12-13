use crate::{
    Component, Frame, Role, Theme,
    canvas::{Rect, Stroke, StrokeKind, Vec2},
    theme::CheckMotion,
};
use std::hash::Hash;

/// The model owns the selection. A checked radio cannot toggle itself off.
pub struct CheckButton<'a, A> {
    label: &'a str,
    action: A,
    radio: bool,
    checked: bool,
    disabled: bool,
}

impl<'a, A> CheckButton<'a, A> {
    pub fn new(label: &'a str, action: A) -> Self {
        Self {
            label,
            action,
            radio: false,
            checked: false,
            disabled: false,
        }
    }
    pub fn radio(mut self, radio: bool) -> Self {
        self.radio = radio;
        self
    }
    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl<A: Copy + Eq + Hash, T: Theme> Component<A, T> for CheckButton<'_, A> {
    fn draw(self, frame: &mut Frame<'_, A, T>, bounds: Rect) {
        let role = if self.radio {
            Role::RadioButton
        } else {
            Role::CheckBox
        };
        frame.interactive_control(
            self.action,
            self.label,
            bounds,
            role,
            self.checked,
            self.disabled,
            6.0,
            |frame, state| {
                let timing = frame.theme.button_appearance().timing;
                let (check, press, hover) = frame.control_transitions(
                    self.action,
                    self.label,
                    state,
                    [
                        frame.theme.check_timing(self.radio, self.checked),
                        timing,
                        timing,
                    ],
                );
                let style = frame.theme.check_style(
                    self.radio,
                    state,
                    CheckMotion {
                        selection: check.clamp(0., 1.),
                        press: press.clamp(0., 1.),
                        hover: hover.clamp(0., 1.),
                    },
                );
                let control = Rect::from_center_size(bounds.center(), Vec2::splat(style.size));
                let r = style.radius;
                let painter = &frame.painter;
                painter.rect_filled(control, r, style.fill);
                if !style.border.is_transparent() {
                    painter.rect_stroke(
                        control,
                        r,
                        Stroke::new(style.border_width, style.border),
                        StrokeKind::Inside,
                    );
                }
                if style.mark_size > 0. && !style.mark.is_transparent() {
                    if self.radio {
                        painter.circle_filled(control.center(), style.mark_size * 0.5, style.mark);
                    } else {
                        crate::icon(
                            painter,
                            "object-select-symbolic",
                            Rect::from_center_size(control.center(), Vec2::splat(style.mark_size)),
                            style.mark,
                        );
                    }
                }
                if state.focused {
                    painter.focus_ring(
                        control.outset(Vec2::splat(4.)),
                        r + 4.,
                        frame.colors().primary,
                    );
                }
            },
        );
    }
}
