use crate::{
    Component, Frame, GlassHandle, Label, Progress, Role, Spinner, Theme,
    canvas::{Affine2, Rect, Vec2, ika_rect, vec2},
    math::square_at,
};
use std::{hash::Hash, sync::LazyLock};

fn switch_icon_path(checked: bool) -> &'static ika::draw::Path {
    fn build(points: &[[f32; 2]]) -> ika::draw::Path {
        let mut path = ika::draw::Path::builder();
        let mut pts = points
            .iter()
            .map(|&[x, y]| lyon_path::math::point(x - 480., y - 480.));
        path.begin(pts.next().unwrap());
        pts.for_each(|p| {
            path.line_to(p);
        });
        path.end(true);
        path.build()
    }
    #[rustfmt::skip]
    static CHECK: LazyLock<ika::draw::Path> = LazyLock::new(|| build(&[
        [382., 720.], [154., 492.], [211., 435.], [382., 606.], [749., 239.], [806., 296.],
    ]));
    #[rustfmt::skip]
    static CROSS: LazyLock<ika::draw::Path> = LazyLock::new(|| build(&[
        [256., 760.], [200., 704.], [424., 480.], [200., 256.], [256., 200.], [480., 424.],
        [704., 200.], [760., 256.], [536., 480.], [760., 704.], [704., 760.], [480., 536.],
    ]));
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

    crate::setters!(checked: bool, disabled: bool, busy: bool);

    pub fn preferred_size(theme: &impl Theme) -> Vec2 {
        theme.switch_style(Default::default()).size()
    }
}

impl<A: Copy + Eq + Hash> Switch<'_, A> {
    /// Paint a full settings row with hover/press/ripple feedback and standard
    /// horizontal row padding, keeping the switch's own hover treatment on the track.
    pub fn show_row<T: Theme>(self, frame: &mut Frame<'_, A, T>, slot: Rect, subtitle: &str) {
        let action = self.action;
        frame.row_feedback(action, self.label, slot, self.disabled);
        let row = crate::layout::row_content(slot);
        let size = Self::preferred_size(&frame.theme).min(row.size());
        let track = Rect::from_center_size(vec2(row.right() - size.x / 2., row.center().y), size);
        let mut label = row;
        label.max.x = track.left() - 6.;
        if self.busy {
            let spinner = square_at(vec2(label.right() - 9., row.center().y), 18.);
            label.max.x = spinner.left() - 6.;
            frame.draw(Spinner::default(), spinner);
        }
        frame.draw(Label::new(self.label).subtitle(subtitle), label);
        frame.with_activation_area(action, slot, |ui| ui.draw(self, track));
        if !subtitle.is_empty()
            && let Some(target) = frame.last_target(action)
        {
            target.tooltip = Some(subtitle.into());
        }
    }

    fn paint<T: Theme>(
        &self,
        frame: &mut Frame<'_, A, T>,
        bounds: Rect,
        state: nori_theme::ButtonState,
    ) {
        let mut style = frame.theme.switch_style(state);
        let (position, press, selection, dragging) =
            frame.switch_transitions(self.action, self.label, state, &style);
        let position = if style.glass.is_some() {
            position
        } else {
            position.clamp(0., 1.)
        };
        let press = press.max(0.);
        if style.glass.is_none() && position != f32::from(u8::from(self.checked)) {
            let other = frame.theme.switch_style(nori_theme::ButtonState {
                selected: !self.checked,
                ..state
            });
            let progress = if self.checked {
                position
            } else {
                1. - position
            };
            if let (Some(from), Some(to)) = (other.icon, style.icon) {
                style.track = other.track.lerp(style.track, progress);
                style.thumb = other.thumb.lerp(style.thumb, progress);
                style.icon = Some(from.lerp(to, progress));
                style.outline = style
                    .outline
                    .or(other.outline)
                    .map(|c| c.alpha_multiply(1. - position));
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
        // The Material outline, press expansion and icon use a 24-unit thumb.
        let material_scale = thumb_radius / 12.;
        let travel_x = (position - 0.5) * style.travel * scale;
        let (stretch, pivot) = if let Some(glass) = style.glass {
            frame
                .handle_motion(self.action, position, style.travel, dragging, true)
                .switch_transform(glass.resting.x)
        } else {
            (Vec2::ONE, 0.)
        };
        let thumb_center = track.center() + vec2(travel_x + pivot * scale, 0.);
        frame.with_disabled_layer(state.disabled && style.icon.is_none(), |frame| {
            let painter = &frame.painter;
            let canvas = painter.canvas();
            if let Some(glass) = style.glass {
                let other = frame.theme.switch_style(nori_theme::ButtonState {
                    selected: !state.selected,
                    ..state
                });
                let (off, on) = if state.selected {
                    (other.track, style.track)
                } else {
                    (style.track, other.track)
                };
                let amount = selection.clamp(0., 1.);
                let handle = GlassHandle::new(glass, style.thumb, press).theme(&frame.theme);
                if frame.theme.window_active() {
                    canvas.continuous_capsule(ika_rect(track), off.alpha_multiply(1. - amount));
                }
                GlassHandle::paint_track(
                    canvas,
                    track,
                    off,
                    on.alpha_multiply(amount),
                    frame.theme.window_active(),
                    press.clamp(0., 1.),
                );
                let size = glass.size(press) * scale * stretch;
                let lens = Rect::from_center_size(thumb_center, size);
                handle.paint(canvas, lens, scale);
            } else {
                painter.rect_filled(track, radius, style.track);
                if let Some(outline) = style.outline {
                    painter.stroke_inside(track, radius, 2. * material_scale, outline);
                }
                painter.rect_filled(track, radius, style.state_layer);
                if let Some(shadow) = style.shadow {
                    let thumb =
                        Rect::from_center_size(thumb_center, Vec2::splat(thumb_radius * 2.));
                    canvas.offset_shadow(
                        ika_rect(thumb),
                        ika::draw::Corners::Round(thumb_radius),
                        vec2(0.0, shadow.offset * scale),
                        0.0,
                        shadow.sigma * 2.0 * scale,
                        shadow.color,
                    );
                }
                if let Some(ink) = style.icon {
                    canvas.circle(
                        thumb_center,
                        thumb_radius + 2. * material_scale * press,
                        style.thumb,
                    );
                    canvas.save();
                    canvas.transform(Affine2::from_scale_angle_translation(
                        Vec2::splat(material_scale / 60.),
                        0.,
                        thumb_center,
                    ));
                    painter.path_filled(switch_icon_path(self.checked), ink);
                    canvas.restore();
                } else {
                    canvas.circle(thumb_center, thumb_radius, style.thumb);
                }
            }
            painter.focus_ring_if(state.focused, track, radius, 2.0, style.focus);
        });
    }
}

impl<A: Copy + Eq + Hash, T: Theme> Component<A, T> for Switch<'_, A> {
    fn draw(self, frame: &mut Frame<'_, A, T>, bounds: Rect) {
        let (action, busy) = (self.action, self.busy);
        frame.interactive_control(
            (action, self.label, Role::Switch),
            bounds,
            self.checked,
            self.disabled,
            8.0,
            |frame, state| self.paint(frame, bounds, state),
        );
        if busy && let Some(target) = frame.last_target(action) {
            target.progress = Some(Progress::Indeterminate);
        }
    }
}
