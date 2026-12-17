use crate::{
    Component, Controls, Frame, GlassHandle, Role, Theme,
    canvas::{Rect, Vec2, ika_rect, vec2},
    math::is_empty,
};
use nori::split::Axis;
use nori_theme::{ButtonState, ScaleStyle, ThumbDetail};
use std::hash::Hash;

/// A normalized range, increasing rightward or downward. The host owns capture and the value's unit.
pub struct Scale<'a, A> {
    label: &'a str,
    action: A,
    fraction: f32,
    axis: Axis,
    disabled: bool,
    markers: &'a [f32],
    active_range: Option<[f32; 2]>,
}

impl<'a, A> Scale<'a, A> {
    pub fn new(label: &'a str, action: A, fraction: f32) -> Self {
        Self {
            label,
            action,
            fraction,
            axis: Axis::Horizontal,
            disabled: false,
            markers: &[],
            active_range: None,
        }
    }

    crate::setters!(
        axis: Axis,
        disabled: bool,
        markers: &'a [f32],
        active_range: Option<[f32; 2]>,
    );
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
        if let Some(action) = self.captured() {
            self.update_slider(action, position, shift);
        }
    }

    /// Read the captured scale on press and subsequent motion. Dispatching
    /// release or cancellation ends the drag even when outside the control.
    pub fn drag_slider(&mut self, position: Vec2, shift: bool, page: f32) -> Option<f32> {
        let action = self.captured()?;
        if self.slider.is_none() {
            let target = self.find_target(action)?;
            self.slider = Some(target.slider?.begin(position, shift, page));
        }
        self.update_slider(action, position, shift)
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
            frame.painter.focus_ring_if(
                state.focused,
                bounds,
                0.,
                0.,
                frame.theme.scale_style(0., 0.).focus,
            );
            None
        });
    }

    fn render<T: Theme>(
        mut self,
        frame: &mut Frame<'_, A, T>,
        bounds: Rect,
        paint: impl FnOnce(&Self, &mut Frame<'_, A, T>, Rect, ButtonState) -> Option<(Rect, ScaleStyle)>,
    ) {
        if is_empty(bounds) {
            return;
        }
        if !self.disabled
            && frame.controls.captured() == Some(self.action)
            && let Some(value) = frame.controls.slider.and_then(|drag| drag.live_fraction)
        {
            self.fraction = value;
        }
        self.fraction = self.fraction.clamp(0., 1.);
        let handle = frame
            .interactive_control(
                (self.action, self.label, Role::Slider),
                bounds,
                false,
                self.disabled,
                8.0,
                |frame, state| {
                    let mut out = None;
                    frame.with_disabled_layer(self.disabled, |frame| {
                        out = paint(&self, frame, bounds, state);
                    });
                    out
                },
            )
            .flatten();
        let axis = self.axis;
        let length = axis.coordinate(bounds.size());
        let surface = frame.surface_bounds(bounds);
        let scale = axis.coordinate(surface.size()) / length;
        let (thumb, inset, track_inset, glass) = match handle {
            Some((thumb, style)) => (
                frame.surface_bounds(thumb),
                style.inset.min(length * 0.5),
                style.track_inset,
                matches!(style.detail, ThumbDetail::Glass(_)),
            ),
            None => (Rect::from_min_size(surface.min, Vec2::ZERO), 0., 0., false),
        };
        if let Some(target) = frame.last_target(self.action) {
            if !glass {
                target.tooltip = Some(target.label.clone());
            }
            target.slider = Some(nori_input::Slider {
                fraction: self.fraction,
                thumb,
                track_length: ((length - 2. * track_inset) * scale).max(1.),
                start: axis.coordinate(surface.min) + inset * scale,
                travel: ((length - 2. * inset) * scale).max(1.),
                vertical: axis == Axis::Vertical,
                follow_pointer: glass || handle.is_none(),
            });
        }
    }

    fn paint<T: Theme>(
        &self,
        frame: &mut Frame<'_, A, T>,
        bounds: Rect,
        state: ButtonState,
    ) -> Option<(Rect, ScaleStyle)> {
        let ((press, growth, rail), hover) = if matches!(
            frame.theme.scale_style(0., 0.).detail,
            ThumbDetail::Glass(_)
        ) {
            (
                frame.slider_lift(self.action, self.label, state.pressed),
                f32::from(state.hovered),
            )
        } else {
            let motion = frame.theme.button_appearance().spatial_timing;
            let (_, press, hover) = frame.control_motion(self.action, self.label, state, motion);
            ((press, press, press), hover)
        };
        let style = frame.theme.scale_style(hover.clamp(0., 1.), growth.max(0.));
        let vertical = self.axis == Axis::Vertical;
        let orient = |along, across| {
            if vertical {
                vec2(across, along)
            } else {
                vec2(along, across)
            }
        };
        let length = self.axis.coordinate(bounds.size());
        let inset = style.inset.min(length * 0.5);
        let at = |distance| bounds.center() + orient(distance - length * 0.5, 0.);
        let fine = state.pressed && frame.controls.slider.is_some_and(|s| s.fine());
        let thickness = if fine {
            style.fine_thickness
        } else {
            style.thickness
        };
        let (extent, center, raw_size) = if let ThumbDetail::Glass(glass) = style.detail {
            let motion = frame.handle_motion(
                self.action,
                self.fraction,
                length - 2. * inset,
                state.pressed,
                false,
            );
            let pixels = frame
                .painter
                .canvas()
                .pixel_scale()
                .max(Vec2::splat(f32::EPSILON));
            let (fill, center) = crate::math::glass_slider(
                length,
                inset,
                self.fraction,
                motion,
                self.axis.coordinate(pixels),
            );
            // Odd pixel diameters lift half a pixel toward the trailing edge.
            let half = orient(glass.expanded.x, glass.expanded.y) * pixels * 0.5;
            let offset = (half.round() - half) * growth / pixels;
            // The lifted contour stays one point wide as the face squeezes.
            let face = style.size - Vec2::splat(2. * growth);
            let outer = style.size + Vec2::splat(2. * (press - growth));
            let stretch = vec2(1., -1.) * motion.stretch;
            (fill, at(center) + offset, outer + face * stretch)
        } else {
            let extent = inset + ((length - 2. * inset) * self.fraction).floor();
            (extent, at(extent), style.size)
        };
        let painter = &frame.painter;
        let bar_rect = |from: f32, to: f32| {
            Rect::from_center_size(at((from + to) * 0.5), orient(to - from, thickness))
        };
        let bar = |from: f32, to: f32, ink| {
            if to > from {
                painter.rect_filled(bar_rect(from, to), thickness * 0.5, ink);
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
        } else if matches!(style.detail, ThumbDetail::Glass(_)) {
            let canvas = painter.canvas();
            canvas.continuous_capsule(
                ika_rect(bar_rect(style.track_inset, length - style.track_inset)),
                style.track,
            );
            if extent > style.track_inset {
                GlassHandle::paint_track(
                    canvas,
                    bar_rect(style.track_inset, extent),
                    style.track,
                    style.highlight,
                    frame.theme.window_active(),
                    rail,
                );
            }
        } else {
            bar(style.track_inset, length - style.track_inset, style.track);
            bar(style.track_inset, extent, style.highlight);
        }
        let travel = (length - 2. * inset).max(0.);
        let cross = if vertical {
            bounds.width()
        } else {
            bounds.height()
        };
        let point_at = |t: f32| inset + travel * t.clamp(0., 1.);
        let thumb_gap = match style.detail {
            ThumbDetail::Gap { spacing, .. } => {
                let half = style.size.x * 0.5 + spacing;
                Some((extent - half, extent + half))
            }
            _ => None,
        };
        let in_gap = |x: f32| thumb_gap.is_some_and(|(lo, hi)| x > lo && x < hi);
        let palette = frame.colors();
        if !self.markers.is_empty() {
            let tick_h = (thickness.min(12.0) + 2.0).min(cross);
            let tick = orient(2.0, tick_h);
            let active_ink = palette.on_primary.alpha_multiply(0.65);
            let idle_ink = palette.on_surface.alpha_multiply(0.45);
            for &marker in self.markers {
                let x = point_at(marker);
                if in_gap(x) {
                    continue;
                }
                let ink = if x <= extent { active_ink } else { idle_ink };
                let rect = Rect::from_center_size(at(x), tick);
                painter.rect_filled(rect, 1.0, ink);
            }
        }
        if let Some([start, end]) = self.active_range {
            let x0 = point_at(start.min(end));
            let x1 = point_at(start.max(end));
            let band_h = (thickness + 2.0).min(cross);
            let paint_band = |from: f32, to: f32| {
                if to <= from {
                    return;
                }
                let band = Rect::from_center_size(
                    at((from + to) * 0.5),
                    orient((to - from).max(2.0), band_h),
                );
                let fill = if matches!(style.detail, ThumbDetail::Gap { .. }) && to <= extent {
                    palette.on_primary.alpha_multiply(0.28)
                } else {
                    style.highlight.alpha_multiply(0.32)
                };
                painter.rect_filled(band, band_h * 0.5, fill);
            };
            if let Some((lo, hi)) = thumb_gap {
                paint_band(x0, x1.min(lo));
                paint_band(x0.max(hi), x1);
            } else {
                paint_band(x0, x1);
            }
            let outer = (thickness * 0.5 + 1.5).clamp(3.0, 5.0).min(cross * 0.5);
            let inner = (outer - 1.25).max(1.5);
            for x in [x0, x1] {
                if !in_gap(x) {
                    let p = at(x);
                    painter.circle_filled(p, outer, palette.surface);
                    painter.circle_filled(p, inner, style.highlight);
                }
                if (x1 - x0).abs() <= 1.5 {
                    break;
                }
            }
        }
        let size = orient(raw_size.x, raw_size.y).min(bounds.size());
        let thumb = Rect::from_center_size(center, size);
        let radius = size.min_element() * 0.5;
        if let ThumbDetail::Glass(glass) = style.detail {
            let handle = GlassHandle::new(glass, style.thumb, press)
                .growth(growth)
                .theme(&frame.theme);
            handle.paint(painter.canvas(), thumb, 1.);
        } else {
            let canvas = painter.canvas();
            canvas.offset_shadow(ika_rect(thumb), radius, vec2(0., 2.), 0., 4., style.shadow);
            canvas.outer_shadow(ika_rect(thumb), radius, 1., 0., style.outline);
            painter.rect_filled(thumb, radius, style.thumb);
        }
        painter.focus_ring_if(state.focused, thumb, radius, 2., style.focus);
        Some((thumb, style))
    }
}
