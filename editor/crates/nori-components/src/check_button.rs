use crate::{
    Component, Frame, Role, Theme,
    canvas::{Color, Rect, Stroke, StrokeKind, Vec2},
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
        let state = frame.control_state(self.action, bounds, self.checked, self.disabled);
        let role = if self.radio {
            Role::RadioButton
        } else {
            Role::CheckBox
        };
        frame.register_control(self.action, self.label, bounds, state, role);
        let timing = frame.theme.button_appearance().timing;
        let (check, press, hover) = frame.control_motion(self.action, self.label, state, timing);
        let colors = frame.colors();
        let alpha = if self.disabled { 0.5 } else { 1. };
        let control = Rect::from_center_size(bounds.center(), Vec2::splat(20.));
        let r = if self.radio { 10. } else { 6. };
        let painter = &frame.painter;
        let amount = check.clamp(0., 1.);
        if self.radio
            && let Some((off, on)) = frame.theme.radio_ring(state)
        {
            // AOSP btn_radio_on_mtrl uses a 9dp radius path with a 2dp
            // stroke and a separate 5dp radius dot.
            let ink = off.lerp(on, amount);
            painter.rect_stroke(control, r, Stroke::new(2., ink), StrokeKind::Inside);
            if amount > 0. {
                painter.circle_filled(control.center(), 5. * amount, ink);
            }
        } else {
            // libadwaita widgets/_checks.scss transitions the background and
            // inset shadow, not the 8px bullet in assets/bullet.svg.
            let border = colors
                .foreground
                .alpha_multiply(alpha * (0.15 + 0.05 * hover) * (1. - amount) * (1. - press));
            let pressed = colors
                .foreground
                .alpha_multiply(alpha * 0.25 * (1. - amount) * press);
            painter.rect_filled(control, r, pressed);
            painter.rect_filled(control, r, colors.primary.alpha_multiply(amount * alpha));
            painter.rect_stroke(control, r, Stroke::new(2., border), StrokeKind::Inside);
            if self.checked {
                let mark = colors.on_primary.alpha_multiply(alpha);
                if state.pressed {
                    painter.rect_filled(
                        control,
                        r,
                        Color::<f32>::from(Color::from_rgb_u32(0x000006)).alpha_multiply(0.2),
                    );
                } else if state.hovered {
                    painter.rect_filled(control, r, mark.alpha_multiply(0.1));
                }
                if self.radio {
                    painter.circle_filled(control.center(), 4., mark);
                } else {
                    crate::icon(
                        painter,
                        "object-select-symbolic",
                        control.outset(Vec2::splat(-3.)),
                        mark,
                    );
                }
            }
        }
        if state.focused {
            painter.rect_stroke(
                control.outset(Vec2::splat(4.)),
                r + 4.,
                Stroke::new(2., colors.primary),
                StrokeKind::Inside,
            );
        }
    }
}
