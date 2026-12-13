use crate::{
    Component, Controls, Frame, Theme,
    canvas::{Rect, Stroke, StrokeKind, Vec2, ika_rect, vec2},
};
use nori::split::Axis;
use nori_theme::ThumbDetail;
use std::hash::Hash;

/// A normalized range, increasing rightward or downward. The host owns capture and the value's unit.
pub struct Scale<'a, A> {
    label: &'a str,
    action: A,
    fraction: f32,
    axis: Axis,
    disabled: bool,
}

impl<'a, A> Scale<'a, A> {
    pub fn new(label: &'a str, action: A, fraction: f32) -> Self {
        Self {
            label,
            action,
            fraction,
            axis: Axis::Horizontal,
            disabled: false,
        }
    }

    pub fn axis(mut self, axis: Axis) -> Self {
        self.axis = axis;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// Place a vertical popover beside the trigger, keeping the track on screen.
pub fn vertical_popover(anchor: Rect, viewport: Rect) -> Rect {
    let size = vec2(56., 280.).min(viewport.size());
    let left = if anchor.right() + size.x <= viewport.right() {
        anchor.right()
    } else {
        anchor.left() - size.x
    };
    let origin = vec2(left, anchor.center().y - size.y * 0.5);
    Rect::from_min_size(origin.max(viewport.min).min(viewport.max - size), size)
}

/// Retain the original hit location and the unrounded adjustment through
/// a smooth scroll, even when the host quantizes the result to whole frames.
pub struct ScrollGesture<A> {
    pub origin: Vec2,
    adjustment: Option<(A, f32)>,
}

impl<A> ScrollGesture<A> {
    pub fn new(origin: Vec2) -> Self {
        Self {
            origin,
            adjustment: None,
        }
    }
}

/// Wheels advance by pages. Smooth surface input follows the trough length.
pub enum ScaleScroll {
    Pages(f32),
    Fraction(f32),
}

impl ScaleScroll {
    pub fn value(self, current: f32, range: std::ops::RangeInclusive<f32>, page: f32) -> f32 {
        let (min, max) = range.into_inner();
        match self {
            Self::Pages(n) => current + n * page,
            Self::Fraction(t) => min + t * (max - min),
        }
        .clamp(min, max)
    }
}

impl<A: Copy + Eq + Hash> Controls<A> {
    pub fn slider_scroll(
        &self,
        position: Vec2,
        delta: Vec2,
        wheel: bool,
        gesture: Option<&mut ScrollGesture<A>>,
    ) -> Option<(A, ScaleScroll)> {
        let target = nori_input::Dispatcher::target_at(self.targets().iter(), position)
            .filter(|t| !t.disabled)?;
        let slider = target.slider?;
        let amount = if wheel {
            ScaleScroll::Pages(if slider.vertical { -delta.y } else { delta.y })
        } else {
            let axis = usize::from(slider.vertical);
            let previous = gesture
                .as_ref()
                .and_then(|g| g.adjustment)
                .filter(|(action, _)| *action == target.action)
                .map_or(slider.fraction, |(_, value)| value);
            let fraction = previous - delta[axis] / slider.track_length;
            if let Some(gesture) = gesture {
                gesture.adjustment = Some((target.action, fraction));
            }
            ScaleScroll::Fraction(fraction)
        };
        Some((target.action, amount))
    }

    pub fn slider_modifiers(&mut self, position: Vec2, shift: bool) {
        if let Some(slider) = self.slider.as_mut() {
            slider.update(position, shift);
        }
    }

    /// Read the captured scale on press and subsequent motion. Dispatching
    /// release or cancellation ends the drag even when outside the control.
    pub fn drag_slider(&mut self, position: Vec2, shift: bool, page: f32) -> Option<f32> {
        let action = self.captured()?;
        if self.slider.is_none() {
            let target = self.targets().iter().rev().find(|t| t.action == action)?;
            self.slider = Some(target.slider?.begin(position, shift, page));
        }
        Some(self.slider.as_mut()?.update(position, shift))
    }
}

impl<A: Copy + Eq + Hash, T: Theme> Component<A, T> for Scale<'_, A> {
    fn draw(self, frame: &mut Frame<'_, A, T>, bounds: Rect) {
        self.render(frame, bounds, Self::paint);
    }
}

impl<A: Copy + Eq + Hash> Scale<'_, A> {
    /// A full-bleed track such as a waveform. The host supplies the paint,
    /// while the scale owns focus, capture, scrolling and accessible range data.
    pub fn draw_with<T: Theme>(
        self,
        frame: &mut Frame<'_, A, T>,
        bounds: Rect,
        paint: impl FnOnce(&mut Frame<'_, A, T>, Rect, f32),
    ) {
        self.render(frame, bounds, |scale, frame, bounds, state| {
            paint(frame, bounds, scale.fraction);
            if state.focused {
                frame.painter.rect_stroke(
                    bounds,
                    0.,
                    Stroke::new(2., frame.theme.scale_style(0., 0.).focus),
                    StrokeKind::Inside,
                );
            }
            None
        });
    }

    fn render<T: Theme>(
        mut self,
        frame: &mut Frame<'_, A, T>,
        bounds: Rect,
        paint: impl FnOnce(
            &Self,
            &mut Frame<'_, A, T>,
            Rect,
            nori_theme::ButtonState,
        ) -> Option<(Rect, nori_theme::ScaleStyle)>,
    ) {
        if bounds.size().min_element() <= 0. {
            return;
        }
        let state = frame.control_state(self.action, bounds, false, self.disabled);
        if self.disabled {
            frame.painter.canvas().save_layer(0.5);
        } else if frame.controls.captured() == Some(self.action)
            && let Some(value) = frame.controls.slider.and_then(|drag| drag.live_fraction)
        {
            self.fraction = value;
        }
        self.fraction = self.fraction.clamp(0., 1.);
        let handle = paint(&self, frame, bounds, state);
        if self.disabled {
            frame.painter.canvas().restore();
        }
        frame.register_control(self.action, self.label, bounds, state, crate::Role::Slider);
        let axis = self.axis;
        let length = axis.coordinate(bounds.size());
        let surface = frame.surface_bounds(bounds);
        let scale = axis.coordinate(surface.size()) / length;
        let (thumb, inset, track_inset, follow_pointer) = match handle {
            Some((thumb, style)) => (
                frame.surface_bounds(thumb),
                style.inset.min(length * 0.5),
                style.track_inset,
                matches!(style.detail, ThumbDetail::Glass(_)),
            ),
            None => (Rect::from_min_size(surface.min, Vec2::ZERO), 0., 0., true),
        };
        if let Some(target) = frame.last_target(self.action) {
            target.tooltip = Some(target.label.clone());
            target.slider = Some(nori_input::Slider {
                fraction: self.fraction,
                thumb,
                track_length: ((length - 2. * track_inset) * scale).max(1.),
                start: axis.coordinate(surface.min) + inset * scale,
                travel: ((length - 2. * inset) * scale).max(1.),
                vertical: axis == Axis::Vertical,
                follow_pointer,
            });
        }
    }

    fn paint<T: Theme>(
        &self,
        frame: &mut Frame<'_, A, T>,
        bounds: Rect,
        state: nori_theme::ButtonState,
    ) -> Option<(Rect, nori_theme::ScaleStyle)> {
        let (_, press, hover) = frame.control_motion(
            self.action,
            self.label,
            state,
            frame.theme.button_appearance().timing,
        );
        let style = frame
            .theme
            .scale_style(hover.clamp(0., 1.), press.clamp(0., 1.));
        let axis = self.axis;
        let vertical = axis == Axis::Vertical;
        let orient = |along, across| {
            if vertical {
                vec2(across, along)
            } else {
                vec2(along, across)
            }
        };
        let length = axis.coordinate(bounds.size());
        let inset = style.inset.min(length * 0.5);
        let at = |distance| bounds.center() + orient(distance - length * 0.5, 0.);
        let value = (length - 2. * inset) * self.fraction;
        let (extent, center) = if let ThumbDetail::Glass(glass) = style.detail {
            let split = inset + value;
            let limit = (glass.expanded.x * 0.5).min(length * 0.5);
            (split, at(split.clamp(limit, length - limit)))
        } else {
            let extent = inset + value.floor();
            (extent, at(extent))
        };
        let fine = state.pressed && frame.controls.slider.is_some_and(|s| s.fine());
        let thickness = if fine {
            style.fine_thickness
        } else {
            style.thickness
        };
        let painter = &frame.painter;
        let canvas = painter.canvas();
        let bar = |from: f32, to: f32, ink| {
            if to > from {
                painter.rect_filled(
                    Rect::from_center_size(at((from + to) * 0.5), orient(to - from, thickness)),
                    thickness * 0.5,
                    ink,
                );
            }
        };
        if let ThumbDetail::Gap { spacing, stop } = style.detail {
            let gap = style.size.x * 0.5 + spacing;
            bar(0., extent - gap, style.highlight);
            bar(extent + gap, length, style.track);
            let end = length - thickness * 0.5;
            if end - stop * 0.5 > extent + gap {
                painter.circle_filled(at(end), stop * 0.5, style.highlight);
            }
        } else {
            bar(style.track_inset, length - style.track_inset, style.track);
            bar(style.track_inset, extent, style.highlight);
        }
        let size = orient(style.size.x, style.size.y).min(bounds.size());
        let thumb = Rect::from_center_size(center, size);
        let radius = size.min_element() * 0.5;
        if let ThumbDetail::Glass(glass) = style.detail {
            crate::GlassHandle::new(glass, style.thumb, press, state.pressed)
                .paint(canvas, thumb, 1.);
        } else {
            canvas.offset_shadow(ika_rect(thumb), radius, vec2(0., 2.), 0., 4., style.shadow);
            canvas.outer_shadow(ika_rect(thumb), radius, 1., 0., style.outline);
            painter.rect_filled(thumb, radius, style.thumb);
        }
        if state.focused {
            painter.rect_stroke(
                thumb.outset(Vec2::splat(2.)),
                radius + 2.,
                Stroke::new(2., style.focus),
                StrokeKind::Inside,
            );
        }
        Some((thumb, style))
    }
}
