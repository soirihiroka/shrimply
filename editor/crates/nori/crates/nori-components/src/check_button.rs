use crate::{
    Button, ButtonColor, Component, Frame, Label, Role, Theme,
    button::Radius,
    canvas::{Rect, vec2},
    math::{check_path, square_at},
    theme::CheckMotion,
};
use ika::draw::{LineCap, StrokeOptions};
use std::hash::Hash;

/// The model owns the selection. A checked radio cannot toggle itself off.
pub struct CheckButton<'a, A> {
    label: &'a str,
    action: A,
    radio: bool,
    checked: bool,
    disabled: bool,
    labeled: bool,
}

impl<'a, A> CheckButton<'a, A> {
    pub fn new(label: &'a str, action: A) -> Self {
        Self {
            label,
            action,
            radio: false,
            checked: false,
            disabled: false,
            labeled: false,
        }
    }

    crate::setters!(radio: bool, checked: bool, disabled: bool);
    crate::setters!(flag
        /// Draw the label beside the indicator as part of the same activation target.
        labeled
    );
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
                let selection = check.clamp(0., 1.);
                let style = frame.theme.check_style(
                    self.radio,
                    state,
                    CheckMotion {
                        selection,
                        press: press.clamp(0., 1.),
                        hover: hover.clamp(0., 1.),
                    },
                );
                let center = if self.labeled {
                    let leading = style.state_layer_size.unwrap_or(28.).min(bounds.width());
                    let mut text = bounds;
                    text.min.x += leading + 2.;
                    let alpha = if state.disabled { 0.38 } else { 1. };
                    Label::new(self.label).paint_row(
                        &frame.painter,
                        text,
                        frame.foreground().alpha_multiply(alpha),
                    );
                    vec2(bounds.left() + leading * 0.5, bounds.center().y)
                } else {
                    bounds.center()
                };
                // Composite rows already paint their own ripple for this action.
                if let Some(size) = style.state_layer_size
                    && frame
                        .controls
                        .scope
                        .activation_area
                        .is_none_or(|(a, _)| a != self.action)
                {
                    let color = if state.selected {
                        ButtonColor::Primary
                    } else {
                        ButtonColor::Neutral
                    };
                    let button = Button::new(self.label, self.action)
                        .radius(Radius::Full)
                        .color(color);
                    let mut feedback = state;
                    feedback.selected = false;
                    feedback.focused = false;
                    frame.button_surface(&button, square_at(center, size), feedback, 1.);
                }
                let control = square_at(center, style.size);
                let painter = &frame.painter;
                painter.rect_filled(control, style.radius, style.fill);
                painter.stroke_inside(control, style.radius, style.border_width, style.border);
                if style.mark_size > 0. && !style.mark.is_transparent() {
                    if self.radio {
                        painter.circle_filled(control.center(), style.mark_size * 0.5, style.mark);
                    } else if style.state_layer_size.is_some() {
                        let fraction = if state.selected { selection } else { 1. };
                        painter.canvas().stroke(
                            &check_path(control, fraction),
                            style.mark,
                            StrokeOptions::default()
                                .with_line_width(2.)
                                .with_line_cap(LineCap::Square),
                        );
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
