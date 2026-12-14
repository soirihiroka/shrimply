use crate::{Component, Frame, Role, Theme, canvas::Rect, math::square_at, theme::CheckMotion};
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

    crate::setters!(radio: bool, checked: bool, disabled: bool);
}

impl<A: Copy + Eq + Hash, T: Theme> Component<A, T> for CheckButton<'_, A> {
    fn draw(self, frame: &mut Frame<'_, A, T>, bounds: Rect) {
        let role = if self.radio {
            Role::RadioButton
        } else {
            Role::CheckBox
        };
        frame.interactive_control(
            (self.action, self.label, role),
            bounds,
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
                let control = square_at(bounds.center(), style.size);
                let painter = &frame.painter;
                painter.rect_filled(control, style.radius, style.fill);
                painter.stroke_inside(control, style.radius, style.border_width, style.border);
                if style.mark_size > 0. && !style.mark.is_transparent() {
                    if self.radio {
                        painter.circle_filled(control.center(), style.mark_size * 0.5, style.mark);
                    } else {
                        crate::icon(
                            painter,
                            "object-select-symbolic",
                            square_at(control.center(), style.mark_size),
                            style.mark,
                        );
                    }
                }
                painter.focus_ring_if(
                    state.focused,
                    control,
                    style.radius,
                    4.,
                    frame.colors().primary,
                );
            },
        );
    }
}
