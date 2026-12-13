use crate::{
    Component, Frame, Theme,
    canvas::{Affine2, Rect, Stroke, StrokeKind, Vec2, vec2},
};
use std::{hash::Hash, sync::LazyLock};

fn switch_icon_path(checked: bool) -> &'static ika::draw::Path {
    fn build(points: &[[f32; 2]]) -> ika::draw::Path {
        let mut path = ika::draw::Path::builder();
        let mut pts = points
            .iter()
            .map(|&[x, y]| lyon_path::math::point(x - 480., y - 480.));
        path.begin(pts.next().unwrap());
        for p in pts {
            path.line_to(p);
        }
        path.end(true);
        path.build()
    }
    static CHECK: LazyLock<ika::draw::Path> = LazyLock::new(|| {
        build(&[
            [382., 720.],
            [154., 492.],
            [211., 435.],
            [382., 606.],
            [749., 239.],
            [806., 296.],
        ])
    });
    static CROSS: LazyLock<ika::draw::Path> = LazyLock::new(|| {
        build(&[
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
        ])
    });
    if checked { &CHECK } else { &CROSS }
}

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
                frame.draw(crate::Spinner::default(), spinner);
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
        let Self {
            label,
            action,
            checked,
            disabled,
            busy,
        } = self;
        frame.interactive_control(
            action,
            label,
            bounds,
            crate::Role::Switch,
            checked,
            disabled,
            8.0,
            |frame, state| {
                let mut style = frame.theme.switch_style(state);
                let (position, press, _) = frame.control_transitions(
                    action,
                    label,
                    state,
                    [
                        style.motion,
                        style.press_motion.unwrap_or(style.motion),
                        style.motion,
                    ],
                );
                let (position, press) = (position.clamp(0., 1.), press.clamp(0., 1.));
                if position != f32::from(u8::from(checked)) {
                    let other = frame.theme.switch_style(nori_theme::ButtonState {
                        selected: !checked,
                        ..state
                    });
                    let progress = if checked { position } else { 1. - position };
                    if style.glass.is_some() || style.icon.is_some() {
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
                    track.center().x + (position - 0.5) * style.travel * scale,
                    track.center().y,
                );
                frame.with_disabled_layer(state.disabled && style.icon.is_none(), |frame| {
                    let canvas = frame.painter.canvas();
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
                    if let Some(glass) = style.glass {
                        let lens = Rect::from_center_size(thumb_center, glass.size(press) * scale);
                        crate::GlassHandle::new(glass, style.thumb, press, state.pressed)
                            .paint(canvas, lens, scale);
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
                            canvas.circle(
                                thumb_center,
                                thumb_radius + 2. * scale * press,
                                style.thumb,
                            );
                            canvas.save();
                            canvas.transform(Affine2::from_scale_angle_translation(
                                Vec2::splat(scale / 60.),
                                0.,
                                thumb_center,
                            ));
                            frame.painter.path_filled(switch_icon_path(checked), ink);
                            canvas.restore();
                        } else {
                            canvas.circle(thumb_center, thumb_radius, style.thumb);
                        }
                    }
                    if state.focused {
                        frame.painter.focus_ring(
                            track.outset(Vec2::splat(2.0)),
                            radius + 2.0,
                            style.focus,
                        );
                    }
                });
            },
        );
        if busy && let Some(target) = frame.last_target(action) {
            target.progress = Some(crate::Progress::Indeterminate);
        }
    }
}
