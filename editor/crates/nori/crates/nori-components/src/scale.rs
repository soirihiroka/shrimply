use crate::{
    Component, Controls, Frame, GlassHandle, Role, Theme,
    canvas::{Color, Rect, Vec2, ika_rect, vec2},
    math::is_empty,
};
use nori::split::Axis;
use nori_theme::{ButtonState, ScaleStyle, ThumbDetail};
use std::hash::Hash;

/// Optional custom track fill for [`Scale`], preserving native theme track geometry and thumbs.
#[derive(Clone, Copy, Default)]
pub enum ScaleTrack<'a> {
    #[default]
    Theme,
    Solid(Color),
    Gradient(&'a [(f32, Color)]),
}

/// One draggable handle on a [`Scale`].
#[derive(Clone, Copy)]
pub struct ScaleHandle<'a, A> {
    pub label: &'a str,
    pub action: A,
    pub fraction: f32,
}

impl<'a, A> ScaleHandle<'a, A> {
    pub const fn new(label: &'a str, action: A, fraction: f32) -> Self {
        Self {
            label,
            action,
            fraction,
        }
    }
}

/// A normalized range, increasing rightward or downward. Supports one or multiple handles.
/// The host owns capture and the value's unit.
pub struct Scale<'a, A> {
    label: &'a str,
    action: A,
    fraction: f32,
    extra_handles: &'a [ScaleHandle<'a, A>],
    axis: Axis,
    disabled: bool,
    markers: &'a [f32],
    active_range: Option<[f32; 2]>,
    track: ScaleTrack<'a>,
}

impl<'a, A> Scale<'a, A> {
    pub fn new(label: &'a str, action: A, fraction: f32) -> Self {
        Self {
            label,
            action,
            fraction,
            extra_handles: &[],
            axis: Axis::Horizontal,
            disabled: false,
            markers: &[],
            active_range: None,
            track: ScaleTrack::Theme,
        }
    }

    crate::setters!(
        axis: Axis,
        disabled: bool,
        markers: &'a [f32],
        active_range: Option<[f32; 2]>,
        track: ScaleTrack<'a>,
        extra_handles: &'a [ScaleHandle<'a, A>],
    );

    pub fn track_color(mut self, color: Color) -> Self {
        self.track = ScaleTrack::Solid(color);
        self
    }

    pub fn track_gradient(mut self, stops: &'a [(f32, Color)]) -> Self {
        self.track = ScaleTrack::Gradient(stops);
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
        if self.extra_handles.is_empty() {
            self.render(frame, bounds, Self::paint);
        } else {
            self.draw_multi(frame, bounds);
        }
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

    fn live_fraction<T: Theme>(&self, frame: &Frame<'_, A, T>, action: A, fraction: f32) -> f32 {
        let live = if !self.disabled
            && frame.controls.captured() == Some(action)
            && let Some(value) = frame.controls.slider.and_then(|drag| drag.live_fraction)
        {
            value
        } else {
            fraction
        };
        live.clamp(0., 1.)
    }

    fn register_slider_target<T: Theme>(
        &self,
        frame: &mut Frame<'_, A, T>,
        bounds: Rect,
        action: A,
        fraction: f32,
        handle: Option<(Rect, ScaleStyle)>,
    ) {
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
        if let Some(target) = frame.last_target(action) {
            if !glass {
                target.tooltip = Some(target.label.clone());
            }
            target.slider = Some(nori_input::Slider {
                fraction,
                thumb,
                track_length: ((length - 2. * track_inset) * scale).max(1.),
                start: axis.coordinate(surface.min) + inset * scale,
                travel: ((length - 2. * inset) * scale).max(1.),
                vertical: axis == Axis::Vertical,
                follow_pointer: glass || handle.is_none(),
            });
        }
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
        self.fraction = self.live_fraction(frame, self.action, self.fraction);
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
        self.register_slider_target(frame, bounds, self.action, self.fraction, handle);
    }

    fn compute_handle<T: Theme>(
        &self,
        frame: &mut Frame<'_, A, T>,
        bounds: Rect,
        handle: ScaleHandle<'_, A>,
        state: ButtonState,
    ) -> (ScaleStyle, f32, f32, f32, f32, Rect) {
        let (style, press, growth, rail) =
            slider_style_motion(frame, handle.action, handle.label, state);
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
        let (extent, center, raw_size) = if let ThumbDetail::Glass(glass) = style.detail {
            let motion = frame.handle_motion(
                handle.action,
                handle.fraction,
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
                handle.fraction,
                motion,
                self.axis.coordinate(pixels),
            );
            // Odd pixel diameters lift half a pixel toward the trailing edge.
            let half = orient(glass.expanded.x, glass.expanded.y) * pixels * 0.5;
            let offset = (half.round() - half) * growth / pixels;
            (
                fill,
                at(center) + offset,
                glass_thumb_size(style.size, press, growth, motion.stretch),
            )
        } else {
            let extent = inset + ((length - 2. * inset) * handle.fraction).floor();
            (extent, at(extent), style.size)
        };
        let size = orient(raw_size.x, raw_size.y).min(bounds.size());
        let thumb = Rect::from_center_size(center, size);
        (style, press, growth, rail, extent, thumb)
    }

    fn paint_track<T: Theme>(
        &self,
        frame: &Frame<'_, A, T>,
        bounds: Rect,
        style: ScaleStyle,
        thickness: f32,
        rail: f32,
        sorted_extents: &[f32],
    ) {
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
        let painter = &frame.painter;
        let bar_rect = |from: f32, to: f32| {
            Rect::from_center_size(at((from + to) * 0.5), orient(to - from, thickness))
        };
        let bar = |from: f32, to: f32, ink| {
            if to > from {
                painter.rect_filled(bar_rect(from, to), thickness * 0.5, ink);
            }
        };
        let gradient_bar =
            |from: f32, to: f32, span_from: f32, span_to: f32, stops: &[(f32, Color)]| {
                if to > from {
                    let seg = bar_rect(from, to);
                    let full = bar_rect(span_from, span_to);
                    let (start, end) = if vertical {
                        (
                            vec2(full.center().x, full.top()),
                            vec2(full.center().x, full.bottom()),
                        )
                    } else {
                        (
                            vec2(full.left(), full.center().y),
                            vec2(full.right(), full.center().y),
                        )
                    };
                    painter.linear_gradient_along(
                        seg,
                        start,
                        end,
                        painter.corners(seg, thickness * 0.5),
                        stops.iter().copied(),
                    );
                }
            };

        let track = match self.track {
            ScaleTrack::Gradient([]) => ScaleTrack::Theme,
            other => other,
        };
        let custom_track = !matches!(track, ScaleTrack::Theme);
        let multi = sorted_extents.len() >= 2;
        let first_ext = sorted_extents.first().copied().unwrap_or(inset);
        let last_ext = sorted_extents.last().copied().unwrap_or(first_ext);
        let outer_dim =
            Color::<f32>::BLACK.alpha_multiply(if frame.colors().dark { 0.55 } else { 0.40 });

        if let ThumbDetail::Gap { spacing, stop } = style.detail {
            let gap = style.size.x * 0.5 + spacing;
            let count = sorted_extents.len();
            for seg_idx in 0..=count {
                let from = if seg_idx == 0 {
                    0.
                } else {
                    sorted_extents[seg_idx - 1] + gap
                };
                let to = if seg_idx == count {
                    length
                } else {
                    sorted_extents[seg_idx] - gap
                };
                let active = if multi {
                    seg_idx > 0 && seg_idx < count
                } else {
                    seg_idx == 0
                };
                match track {
                    ScaleTrack::Theme => {
                        bar(from, to, if active { style.highlight } else { style.track });
                    }
                    ScaleTrack::Solid(color) => {
                        bar(from, to, color);
                        if multi && !active {
                            bar(from, to, outer_dim);
                        }
                    }
                    ScaleTrack::Gradient(stops) => {
                        gradient_bar(from, to, 0., length, stops);
                        if multi && !active {
                            bar(from, to, outer_dim);
                        }
                    }
                }
            }
            let stop_ink = if custom_track {
                Color::<f32>::BLACK.alpha_multiply(0.38)
            } else {
                style.highlight
            };
            let end = length - thickness * 0.5;
            if end - stop * 0.5 > last_ext + gap {
                painter.circle_filled(at(end), stop * 0.5, stop_ink);
            }
            if multi {
                let start = thickness * 0.5;
                if start + stop * 0.5 < first_ext - gap {
                    painter.circle_filled(at(start), stop * 0.5, stop_ink);
                }
            }
        } else if matches!(style.detail, ThumbDetail::Glass(_)) {
            let canvas = painter.canvas();
            let track_start = style.track_inset;
            let track_end = length - style.track_inset;
            let span = bar_rect(track_start, track_end);
            match track {
                ScaleTrack::Theme => {
                    canvas.continuous_capsule(ika_rect(span), style.track);
                    let (a, b) = if multi {
                        (first_ext, last_ext)
                    } else {
                        (track_start, first_ext)
                    };
                    if b > a {
                        GlassHandle::paint_track(
                            canvas,
                            bar_rect(a, b),
                            style.track,
                            style.highlight,
                            frame.theme.window_active(),
                            rail,
                        );
                    }
                }
                ScaleTrack::Solid(color) => {
                    canvas.continuous_capsule(ika_rect(span), color);
                    if multi {
                        bar(track_start, first_ext, outer_dim);
                        bar(last_ext, track_end, outer_dim);
                    }
                }
                ScaleTrack::Gradient(stops) => {
                    gradient_bar(track_start, track_end, track_start, track_end, stops);
                    if multi {
                        bar(track_start, first_ext, outer_dim);
                        bar(last_ext, track_end, outer_dim);
                    }
                }
            }
        } else {
            let track_start = style.track_inset;
            let track_end = length - style.track_inset;
            match track {
                ScaleTrack::Theme => {
                    bar(track_start, track_end, style.track);
                    let (a, b) = if multi {
                        (first_ext, last_ext)
                    } else {
                        (track_start, first_ext)
                    };
                    bar(a, b, style.highlight);
                }
                ScaleTrack::Solid(color) => {
                    bar(track_start, track_end, color);
                    if multi {
                        bar(track_start, first_ext, outer_dim);
                        bar(last_ext, track_end, outer_dim);
                    }
                }
                ScaleTrack::Gradient(stops) => {
                    gradient_bar(track_start, track_end, track_start, track_end, stops);
                    if multi {
                        bar(track_start, first_ext, outer_dim);
                        bar(last_ext, track_end, outer_dim);
                    }
                }
            }
        }

        let travel = (length - 2. * inset).max(0.);
        let cross = if vertical {
            bounds.width()
        } else {
            bounds.height()
        };
        let point_at = |t: f32| inset + travel * t.clamp(0., 1.);
        let in_any_gap = |x: f32| match style.detail {
            ThumbDetail::Gap { spacing, .. } => {
                let half = style.size.x * 0.5 + spacing;
                sorted_extents.iter().any(|&e| x > e - half && x < e + half)
            }
            _ => false,
        };
        let palette = frame.colors();
        if !self.markers.is_empty() {
            let tick_h = (thickness.min(12.0) + 2.0).min(cross);
            let tick = orient(2.0, tick_h);
            let active_ink = palette.on_primary.alpha_multiply(0.65);
            let idle_ink = palette.on_surface.alpha_multiply(0.45);
            for &marker in self.markers {
                let x = point_at(marker);
                if in_any_gap(x) {
                    continue;
                }
                let active = if multi {
                    x >= first_ext && x <= last_ext
                } else {
                    x <= first_ext
                };
                let ink = if custom_track {
                    Color::<f32>::BLACK.alpha_multiply(0.45)
                } else if active {
                    active_ink
                } else {
                    idle_ink
                };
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
                let fill = if matches!(style.detail, ThumbDetail::Gap { .. }) && to <= first_ext {
                    palette.on_primary.alpha_multiply(0.28)
                } else {
                    style.highlight.alpha_multiply(0.32)
                };
                painter.rect_filled(band, band_h * 0.5, fill);
            };
            if let ThumbDetail::Gap { spacing, .. } = style.detail {
                let half = style.size.x * 0.5 + spacing;
                let mut cur = x0;
                for &e in sorted_extents {
                    paint_band(cur, x1.min(e - half));
                    cur = cur.max(e + half);
                }
                paint_band(cur, x1);
            } else {
                paint_band(x0, x1);
            }
            let outer = (thickness * 0.5 + 1.5).clamp(3.0, 5.0).min(cross * 0.5);
            let inner = (outer - 1.25).max(1.5);
            for x in [x0, x1] {
                if !in_any_gap(x) {
                    let p = at(x);
                    painter.circle_filled(p, outer, palette.surface);
                    painter.circle_filled(p, inner, style.highlight);
                }
                if (x1 - x0).abs() <= 1.5 {
                    break;
                }
            }
        }
    }

    fn paint<T: Theme>(
        &self,
        frame: &mut Frame<'_, A, T>,
        bounds: Rect,
        state: ButtonState,
    ) -> Option<(Rect, ScaleStyle)> {
        let primary = ScaleHandle::new(self.label, self.action, self.fraction);
        let (style, press, growth, rail, extent, thumb) =
            self.compute_handle(frame, bounds, primary, state);
        let fine = state.pressed && frame.controls.slider.is_some_and(|s| s.fine());
        let thickness = if fine {
            style.fine_thickness
        } else {
            style.thickness
        };
        self.paint_track(frame, bounds, style, thickness, rail, &[extent]);
        paint_thumb(frame, thumb, style, press, growth, state.focused);
        Some((thumb, style))
    }

    fn draw_multi<T: Theme>(self, frame: &mut Frame<'_, A, T>, bounds: Rect) {
        if is_empty(bounds) {
            return;
        }
        let count = 1 + self.extra_handles.len();
        let mut handles = Vec::with_capacity(count);
        handles.push(ScaleHandle::new(
            self.label,
            self.action,
            self.fraction.clamp(0., 1.),
        ));
        for h in self.extra_handles {
            handles.push(ScaleHandle::new(
                h.label,
                h.action,
                h.fraction.clamp(0., 1.),
            ));
        }

        // Partition the track into Voronoi hit regions around sorted handle positions so each
        // handle is independently clickable, focusable, and draggable via `Controls::drag_slider`.
        let base_style = frame.theme.scale_style(0., 0.);
        let length = self.axis.coordinate(bounds.size());
        let inset = base_style.inset.min(length * 0.5);
        let travel = (length - 2. * inset).max(0.);
        let mut order: Vec<usize> = (0..count).collect();
        order.sort_by(|&a, &b| handles[a].fraction.total_cmp(&handles[b].fraction));

        let mut hit_rects = vec![bounds; count];
        let sub_rect = |from: f32, to: f32| {
            let from = from.clamp(0., length);
            let to = to.clamp(from, length);
            if self.axis == Axis::Vertical {
                Rect::from_xywh(
                    bounds.left(),
                    bounds.top() + from,
                    bounds.width(),
                    to - from,
                )
            } else {
                Rect::from_xywh(
                    bounds.left() + from,
                    bounds.top(),
                    to - from,
                    bounds.height(),
                )
            }
        };
        let mut splits = Vec::with_capacity(count.saturating_sub(1));
        for pair in order.windows(2) {
            let p0 = inset + travel * handles[pair[0]].fraction;
            let p1 = inset + travel * handles[pair[1]].fraction;
            let mut mid = 0.5 * (p0 + p1);
            if (p1 - p0).abs() < 1.0 {
                if mid <= inset + 2.0 {
                    mid = (inset + 6.0).min(length * 0.5);
                } else if mid >= length - inset - 2.0 {
                    mid = (length - inset - 6.0).max(length * 0.5);
                }
            }
            splits.push(mid);
        }
        for (pos_idx, &handle_idx) in order.iter().enumerate() {
            let from = if pos_idx == 0 {
                0.
            } else {
                splits[pos_idx - 1]
            };
            let to = if pos_idx + 1 == count {
                length
            } else {
                splits[pos_idx]
            };
            hit_rects[handle_idx] = sub_rect(from, to);
        }

        struct HandleLayout {
            state: ButtonState,
            style: ScaleStyle,
            press: f32,
            growth: f32,
            rail: f32,
            extent: f32,
            thumb: Rect,
        }

        let mut states = Vec::with_capacity(count);
        let mut any_focused = false;
        for (idx, h) in handles.iter().enumerate() {
            let state = frame.control_state(h.action, hit_rects[idx], false, self.disabled);
            any_focused |= state.focused;
            states.push(state);
        }

        let visible = frame.is_visible_padded(bounds, 8.0) || any_focused;
        let mut computed: Vec<Option<(Rect, ScaleStyle)>> = vec![None; count];
        if visible {
            frame.with_disabled_layer(self.disabled, |frame| {
                let mut entries = Vec::with_capacity(count);
                for (idx, (&h, &state)) in handles.iter().zip(&states).enumerate() {
                    let (style, press, growth, rail, extent, thumb) =
                        self.compute_handle(frame, bounds, h, state);
                    computed[idx] = Some((thumb, style));
                    entries.push(HandleLayout {
                        state,
                        style,
                        press,
                        growth,
                        rail,
                        extent,
                        thumb,
                    });
                }
                let fine = entries.iter().any(|e| e.state.pressed)
                    && frame.controls.slider.is_some_and(|s| s.fine());
                let max_rail = entries.iter().map(|e| e.rail).fold(0.0_f32, f32::max);
                let thickness = if fine {
                    base_style.fine_thickness
                } else {
                    base_style.thickness
                };
                let mut sorted_extents: Vec<f32> = entries.iter().map(|e| e.extent).collect();
                sorted_extents.sort_by(f32::total_cmp);
                self.paint_track(
                    frame,
                    bounds,
                    base_style,
                    thickness,
                    max_rail,
                    &sorted_extents,
                );

                // Paint resting handles first, then pressed handle on top.
                for e in &entries {
                    if !e.state.pressed {
                        paint_thumb(frame, e.thumb, e.style, e.press, e.growth, e.state.focused);
                    }
                }
                for e in &entries {
                    if e.state.pressed {
                        paint_thumb(frame, e.thumb, e.style, e.press, e.growth, e.state.focused);
                    }
                }
            });
        }

        // Register each handle's control target immediately before attaching its `Slider`
        // metadata so `frame.last_target(h.action)` always matches every handle.
        for (idx, h) in handles.iter().enumerate() {
            frame.register_control(h.action, h.label, hit_rects[idx], states[idx], Role::Slider);
            self.register_slider_target(frame, bounds, h.action, h.fraction, computed[idx]);
        }
    }
}

/// Paint a theme-native slider thumb (LiquidGlass refractive lens, Adwaita shadowed circle,
/// or Material Expressive handle). Shared by `Scale` and curved grading sliders.
pub(crate) fn paint_thumb<A, T: Theme>(
    frame: &Frame<'_, A, T>,
    thumb: Rect,
    style: ScaleStyle,
    press: f32,
    growth: f32,
    focused: bool,
) {
    let painter = &frame.painter;
    let radius = thumb.size().min_element() * 0.5;
    if let ThumbDetail::Glass(glass) = style.detail {
        GlassHandle::new(glass, style.thumb, press)
            .growth(growth)
            .theme(&frame.theme)
            .paint(painter.canvas(), thumb, 1.);
    } else {
        let canvas = painter.canvas();
        canvas.offset_shadow(ika_rect(thumb), radius, vec2(0., 2.), 0., 4., style.shadow);
        canvas.outer_shadow(ika_rect(thumb), radius, 1., 0., style.outline);
        painter.rect_filled(thumb, radius, style.thumb);
    }
    painter.focus_ring_if(focused, thumb, radius, 2., style.focus);
}

/// Sample the active theme's real `ScaleStyle` and press/lift/hover animation state.
pub(crate) fn slider_style_motion<A: Copy + Eq + Hash, T: Theme>(
    frame: &mut Frame<'_, A, T>,
    action: A,
    label: &str,
    state: ButtonState,
) -> (ScaleStyle, f32, f32, f32) {
    let ((press, growth, rail), hover) = if matches!(
        frame.theme.scale_style(0., 0.).detail,
        ThumbDetail::Glass(_)
    ) {
        (
            frame.slider_lift(action, label, state.pressed),
            f32::from(state.hovered),
        )
    } else {
        let motion = frame.theme.button_appearance().spatial_timing;
        let (_, press, hover) = frame.control_motion(action, label, state, motion);
        ((press, press, press), hover)
    };
    let style = frame.theme.scale_style(hover.clamp(0., 1.), growth.max(0.));
    (style, press, growth, rail)
}

/// Compute the lifted/stretched LiquidGlass slider capsule dimensions matching `Scale::paint`.
pub(crate) fn glass_thumb_size(size: Vec2, press: f32, growth: f32, stretch: f32) -> Vec2 {
    let face = size - Vec2::splat(2. * growth);
    let outer = size + Vec2::splat(2. * (press - growth));
    outer + face * vec2(1., -1.) * stretch
}
