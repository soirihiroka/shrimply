use crate::{
    Component, Frame, Theme,
    canvas::{Rect, Stroke, StrokeKind, Vec2, vec2},
};
use std::hash::Hash;

#[must_use]
pub struct Switch<'a, A> {
    label: &'a str,
    action: A,
    checked: bool,
    disabled: bool,
}

impl<'a, A> Switch<'a, A> {
    pub fn new(label: &'a str, action: A) -> Self {
        Self {
            label,
            action,
            checked: false,
            disabled: false,
        }
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn preferred_size(theme: &impl Theme) -> Vec2 {
        theme.switch_style(Default::default()).size()
    }
}

impl<A: Copy + Eq + Hash, T: Theme> Component<A, T> for Switch<'_, A> {
    fn draw(self, frame: &mut Frame<'_, A, T>, bounds: Rect) {
        let state = frame.control_state(self.action, bounds, self.checked, self.disabled);
        let mut style = frame.theme.switch_style(state);
        let position = frame.switch_position(self.action, self.label, self.checked, style.motion);
        let painted_checked = if self.checked {
            position >= 1.0
        } else {
            position > 0.0
        };
        if painted_checked != self.checked {
            style = frame.theme.switch_style(nori_theme::ButtonState {
                selected: painted_checked,
                ..state
            });
        }
        let scale = (bounds.size() / style.size()).min_element().clamp(0.0, 1.0);
        if scale == 0.0 {
            return;
        }
        let track = Rect::from_center_size(bounds.center(), style.size() * scale);
        let radius = track.height() * 0.5;
        let thumb_radius = style.thumb_size * scale * 0.5;
        let thumb_center = vec2(
            track.left() + style.padding * scale + thumb_radius + position * 2.0 * thumb_radius,
            track.center().y,
        );
        let canvas = frame.painter.canvas();
        if state.disabled {
            canvas.save_layer(0.5);
        }
        frame.painter.rect_filled(track, radius, style.track);
        frame.painter.rect_filled(track, radius, style.state_layer);
        if let Some(shadow) = style.shadow {
            canvas.blur(shadow.sigma * scale, || {
                canvas.circle(
                    thumb_center + vec2(0.0, shadow.offset * scale),
                    thumb_radius,
                    shadow.color,
                );
            });
        }
        canvas.circle(thumb_center, thumb_radius, style.thumb);
        if state.focused {
            // A two-pixel ring separated from the track by one logical pixel.
            frame.painter.rect_stroke(
                track.outset(Vec2::splat(2.0)),
                radius + 2.0,
                Stroke::new(2.0, style.focus),
                StrokeKind::Inside,
            );
        }
        if state.disabled {
            canvas.restore();
        }
        frame.register_control(self.action, self.label, bounds, state);
    }
}
