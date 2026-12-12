use crate::{
    Component, Frame, Theme,
    canvas::{Color, Rect, Stroke, StrokeKind, Vec2, ika_rect, vec2},
};
use std::hash::Hash;

#[must_use]
pub struct Switch<'a, A> {
    label: &'a str,
    action: A,
    checked: bool,
    disabled: bool,
    busy: bool,
}

impl<'a, A> Switch<'a, A> {
    pub fn new(label: &'a str, action: A) -> Self {
        Self {
            label,
            action,
            checked: false,
            disabled: false,
            busy: false,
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

    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }

    pub fn preferred_size(theme: &impl Theme) -> Vec2 {
        theme.switch_style(Default::default()).size()
    }
}

impl<A: Copy + Eq + Hash> Switch<'_, A> {
    /// The entire row activates the switch. The switch's own hover treatment
    /// is limited to the track, even when the label handles the click.
    pub fn show_row<T: Theme>(self, frame: &mut Frame<'_, A, T>, row: Rect, subtitle: &str) {
        let size = Self::preferred_size(&frame.theme).min(row.size());
        let track = Rect::from_center_size(vec2(row.right() - size.x / 2., row.center().y), size);
        let mut label = row;
        label.max.x = track.left() - 6.;
        if self.busy {
            let spinner =
                Rect::from_center_size(vec2(label.right() - 9., row.center().y), Vec2::splat(18.));
            label.max.x = spinner.left() - 6.;
            if frame.hit_bounds(spinner).height() > 0. {
                frame.draw(crate::Spinner(crate::math::activity_elapsed()), spinner);
            }
        }
        frame.draw(crate::Label::new(self.label).subtitle(subtitle), label);
        let action = self.action;
        frame.with_activation_area(action, row, |ui| ui.draw(self, track));
        if !subtitle.is_empty()
            && let Some(target) = frame.last_target(action)
        {
            target.tooltip = Some(subtitle.into());
        }
    }
}

impl<A: Copy + Eq + Hash, T: Theme> Component<A, T> for Switch<'_, A> {
    fn draw(self, frame: &mut Frame<'_, A, T>, bounds: Rect) {
        let state = frame.control_state(self.action, bounds, self.checked, self.disabled);
        let mut style = frame.theme.switch_style(state);
        let (position, press, hover) = frame.control_transitions(
            self.action,
            self.label,
            state,
            [
                style.motion,
                style.press_motion.unwrap_or(style.motion),
                style.motion,
            ],
        );
        let position = position.clamp(0., 1.);
        let press = press.clamp(0., 1.);
        if position != f32::from(u8::from(self.checked)) {
            let other = frame.theme.switch_style(nori_theme::ButtonState {
                selected: !self.checked,
                ..state
            });
            let progress = if self.checked {
                position
            } else {
                1. - position
            };
            if style.glass || style.icon.is_some() {
                style.track = other.track.lerp(style.track, progress);
                style.thumb = other.thumb.lerp(style.thumb, progress);
                if let (Some(from), Some(to)) = (other.icon, style.icon) {
                    style.icon = Some(from.lerp(to, progress));
                    style.outline = style
                        .outline
                        .or(other.outline)
                        .map(|color| color.alpha_multiply(1. - position));
                }
            } else if progress < 1. {
                style = other;
            }
        }
        let scale = (bounds.size() / style.size()).min_element().clamp(0.0, 1.0);
        if scale == 0.0 {
            return;
        }
        let track = Rect::from_center_size(bounds.center(), style.size() * scale);
        let radius = track.height() * 0.5;
        let thumb_radius = style.thumb_size * scale * 0.5;
        let thumb_center = vec2(
            track.left() + style.padding * scale + thumb_radius + position * style.travel * scale,
            track.center().y,
        );
        let canvas = frame.painter.canvas();
        if state.disabled && style.icon.is_none() {
            canvas.save_layer(0.5);
        }
        frame.painter.rect_filled(track, radius, style.track);
        if let Some(outline) = style.outline {
            frame.painter.rect_stroke(
                track,
                radius,
                Stroke::new(2. * scale, outline),
                StrokeKind::Inside,
            );
        }
        frame.painter.rect_filled(track, radius, style.state_layer);
        if style.glass {
            use ika::gpu::scene::materials::Glass;
            let lift = press.max(4. * position * (1. - position)).max(0.12 * hover);
            let center = vec2(
                track.center().x + (position - 0.5) * 14. * scale,
                track.center().y,
            );
            let size = vec2(20. + 8. * lift, style.thumb_size + 6. * lift) * scale;
            let lens = Rect::from_center_size(center, size);
            let corners = ika::draw::Corners::Round(size.y * 0.5);
            let pixel_scale = canvas.pixel_scale().x * scale;
            canvas.outer_shadow(
                ika_rect(lens),
                size.y * 0.5,
                scale,
                1.5 * scale,
                Color::<f32>::BLACK.alpha_multiply(0.24),
            );
            let glass = Glass {
                corners,
                tint: style.thumb.alpha_multiply(0.92 - 0.64 * lift),
                blur: 0.,
                refraction: (1. + 3. * lift) * pixel_scale,
            };
            canvas.material(ika_rect(lens), corners, glass.material());
            canvas.border(
                ika_rect(lens),
                corners,
                scale,
                style.thumb.alpha_multiply(0.66),
            );
        } else {
            if let Some(shadow) = style.shadow {
                canvas.blur(shadow.sigma * scale, || {
                    canvas.circle(
                        thumb_center + vec2(0.0, shadow.offset * scale),
                        thumb_radius,
                        shadow.color,
                    );
                });
            }
            if let Some(ink) = style.icon {
                // Android 17 SettingsLib expressive: both states use the icon
                // thumb (24dp, 28dp pressed) and a 16dp vector on a 960 grid.
                canvas.circle(thumb_center, thumb_radius + 2. * scale * press, style.thumb);
                let point = |[x, y]: [f32; 2]| {
                    thumb_center + (vec2(x, y) - Vec2::splat(480.)) * (scale / 60.)
                };
                if self.checked {
                    frame.painter.polygon_filled(
                        &[
                            [382., 720.],
                            [154., 492.],
                            [211., 435.],
                            [382., 606.],
                            [749., 239.],
                            [806., 296.],
                        ]
                        .map(point),
                        ink,
                    );
                } else {
                    frame.painter.polygon_filled(
                        &[
                            [256., 760.],
                            [200., 704.],
                            [424., 480.],
                            [200., 256.],
                            [256., 200.],
                            [480., 424.],
                            [704., 200.],
                            [760., 256.],
                            [536., 480.],
                            [760., 704.],
                            [704., 760.],
                            [480., 536.],
                        ]
                        .map(point),
                        ink,
                    );
                }
            } else {
                canvas.circle(thumb_center, thumb_radius, style.thumb);
            }
        }
        if state.focused {
            // A two-pixel ring separated from the track by one logical pixel.
            frame.painter.rect_stroke(
                track.outset(Vec2::splat(2.0)),
                radius + 2.0,
                Stroke::new(2.0, style.focus),
                StrokeKind::Inside,
            );
        }
        if state.disabled && style.icon.is_none() {
            canvas.restore();
        }
        frame.register_control(self.action, self.label, bounds, state, crate::Role::Switch);
        if self.busy
            && let Some(target) = frame.last_target(self.action)
        {
            target.progress = Some(crate::Progress::Indeterminate);
        }
    }
}
