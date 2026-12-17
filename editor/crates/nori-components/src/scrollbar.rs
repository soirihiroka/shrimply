use crate::{
    AutoScroll, Component, Frame, ScrollAxes, ScrollEdgeStyle, ScrollView, ScrollViewEffects,
    Theme, VirtualList,
    canvas::{Color, Painter, Rect, vec2},
    math::{square_at, transform_rect},
    scroll_effect::Edge,
};
pub use nori::scrollbar::{Axis, Scrollbar, ScrollbarState};
use nori_input::accesskit::{Action, ActionData, ActionRequest, Node, Orientation, Role};
use std::hash::Hash;

/// The native accessibility range uses the same units and hit area as pointer
/// input. GtkViewport uses a tenth of a page for steps and 90% for paging.
const STEP: f64 = 0.1;
pub const PAGE: f64 = 0.9;

pub fn accessible(bar: Scrollbar, label: &str) -> Option<(Node, Rect)> {
    let max = nori::scrollbar::metrics(bar)?.max_value;
    if max <= 0. {
        return None;
    }
    let mut node = Node::new(Role::ScrollBar);
    node.set_label(label);
    node.set_orientation(match bar.axis {
        Axis::Horizontal => Orientation::Horizontal,
        Axis::Vertical => Orientation::Vertical,
    });
    node.set_min_numeric_value(0.);
    node.set_max_numeric_value(max);
    node.set_numeric_value(bar.value.clamp(0., max));
    node.set_numeric_value_step(bar.viewport_length * STEP);
    node.set_numeric_value_jump(bar.viewport_length * PAGE);
    for action in [Action::SetValue, Action::Increment, Action::Decrement] {
        node.add_action(action);
    }
    Some((node, nori::slider::hit_rect(bar)))
}

pub fn accessible_list(list: &VirtualList, label: &str) -> Option<(Node, Rect)> {
    let (bar, transform) = list.scrollbar_geometry()?;
    let (node, rect) = accessible(bar, label)?;
    Some((node, transform_rect(transform, rect)))
}

pub fn destination(bar: Scrollbar, request: &ActionRequest) -> Option<f64> {
    let max = nori::scrollbar::metrics(bar)?.max_value;
    let value = match (&request.action, &request.data) {
        (Action::SetValue, Some(ActionData::NumericValue(value))) if value.is_finite() => *value,
        (Action::Increment, _) => bar.value + bar.viewport_length * STEP,
        (Action::Decrement, _) => bar.value - bar.viewport_length * STEP,
        _ => return None,
    };
    Some(value.clamp(0., max))
}

pub fn adjust_list(list: &mut VirtualList, request: &ActionRequest) -> bool {
    list.scrollbar_geometry()
        .and_then(|(bar, _)| destination(bar, request))
        .is_some_and(|target| list.set_offset(target as f32))
}

/// Advance the rebound before placing rows so paint and hit testing use the same offset.
pub fn scroll_offset<A, T: Theme>(ui: &mut Frame<'_, A, T>, list: &mut VirtualList) -> f32 {
    let behavior = ui.theme.scroll_behavior();
    list.set_scroll_behavior(behavior);
    ui.controls.animating |= list.advance_overscroll();
    list.displaced_offset(behavior)
}

pub(crate) fn paint_edge_blur(
    painter: &Painter<'_>,
    theme: &impl Theme,
    band: Rect,
    edge: Edge,
    background: Color,
    style: ScrollEdgeStyle,
    strength: f32,
) -> bool {
    let glass = theme.glass_settings();
    if glass.reduce_transparency || theme.glass_style().is_none() {
        return false;
    }
    let canvas = painter.canvas();
    if matches!(edge, Edge::Left | Edge::Right) {
        let palette = theme.palette();
        canvas.material(
            crate::canvas::ika_rect(band),
            ika::draw::Corners::Round(0.),
            ika::gpu::scene::materials::Glass::sidebar(
                band.width().min(band.height()),
                palette.background,
                palette.dark,
                glass.tint,
            ),
        );
        return true;
    }
    let frost = glass.tint.clamp(0., 1.);
    let radius = 4.5 + 3. * frost;
    let (veil, radius) = match style {
        ScrollEdgeStyle::Hard => (0.5 + 0.22 * frost, radius),
        ScrollEdgeStyle::Soft { .. } => (0.85, 2.),
        ScrollEdgeStyle::Fade => (0.14 + 0.22 * frost, radius),
    };
    let pocket = ika::gpu::scene::materials::Glass {
        tint: background.alpha_multiply(veil),
        blur: radius * strength * canvas.pixel_scale().x,
        refraction: 0.,
        corners: ika::draw::Corners::Round(0.),
    };
    canvas.material(
        crate::canvas::ika_rect(band),
        pocket.corners,
        pocket.edge_pocket(edge == Edge::Top, strength, style),
    );
    true
}

impl ScrollView {
    /// Advance overscroll, clip and stretch content, then paint edge effects,
    /// overscroll glow, and the theme scrollbar.
    pub fn show_with<A: Copy + Eq + Hash, T: Theme>(
        self,
        ui: &mut Frame<'_, A, T>,
        list: &mut VirtualList,
        draw: impl FnOnce(&mut Frame<'_, A, T>, Rect, &mut VirtualList),
    ) {
        scroll_offset(ui, list);
        self.scrolled(list)
            .clip(ui, |ui, content| draw(ui, content, list));
        self.paint_overlay(ui, list);
    }

    /// Lay out a vertical viewport with automatic overflow, keyboard reveal
    /// and a draggable theme scrollbar. Height excludes the view's padding.
    pub fn show<A: Copy + Eq + Hash, T: Theme>(
        self,
        ui: &mut Frame<'_, A, T>,
        list: &mut VirtualList,
        height: f32,
        draw: impl FnOnce(&mut Frame<'_, A, T>, Rect, f32),
    ) {
        list.set_extent(height, self.content.height());
        self.show_with(ui, list, |ui, content, list| {
            draw(ui, content, list.visual_offset());
        });
    }

    /// Retain scrollable content in a GPU layer keyed by `(props, visual_offset)`,
    /// applying elastic stretch outside the cached tile and painting the overlay.
    pub fn show_layer<A: Copy + Eq + Hash, K: Clone + PartialEq, T: Theme + Copy + PartialEq>(
        self,
        ui: &mut Frame<'_, A, T>,
        layer: &mut crate::Layer<A, (K, f32), T>,
        list: &mut VirtualList,
        props: &K,
        draw: impl FnOnce(&mut Frame<'_, A, T>, Rect, &mut VirtualList),
    ) {
        self.show_with(ui, list, |ui, content, list| {
            let key = (props.clone(), list.visual_offset());
            layer.draw(ui, self.viewport, &key, |ui, _| draw(ui, content, list));
        });
    }

    /// Lay out optional top and bottom chrome bars together with scrollable content.
    /// Themes with floating glass chrome let content scroll underneath the bars with
    /// edge pockets and floating bars on top; other themes place bars outside the viewport.
    pub fn with_chrome<A: Copy + Eq + Hash, T: Theme>(
        self,
        ui: &mut Frame<'_, A, T>,
        list: &mut VirtualList,
        top: (f32, impl FnOnce(&mut Frame<'_, A, T>, Rect)),
        bottom: (f32, impl FnOnce(&mut Frame<'_, A, T>, Rect)),
        content: impl FnOnce(&mut Frame<'_, A, T>, ScrollView, &mut VirtualList),
    ) {
        scroll_offset(ui, list);
        let top_h = top.0.max(0.);
        let bottom_h = bottom.0.max(0.);
        let top_bar = crate::math::hbar(self.viewport, self.viewport.top(), top_h);
        let bottom_bar =
            crate::math::hbar(self.viewport, self.viewport.bottom() - bottom_h, bottom_h);
        let floating = ui.theme.header_style().glass_actions;
        let view = if floating {
            let view = self.edge_insets(top_h, bottom_h);
            content(ui, view, list);
            view.paint_edge_effects(ui, list);
            if top_h > 0. {
                (top.1)(ui, top_bar);
            }
            if bottom_h > 0. {
                (bottom.1)(ui, bottom_bar);
            }
            view
        } else {
            let inner = Rect::from_min_max(
                vec2(self.viewport.left(), top_bar.bottom()),
                vec2(
                    self.viewport.right(),
                    bottom_bar.top().max(top_bar.bottom()),
                ),
            );
            let view = ScrollView::new(inner)
                .wheel_axis(self.wheel_axis)
                .padding(self.padding)
                .scrollbar_insets(self.bar_insets[0], self.bar_insets[1])
                .bounce_when_short(self.bounce_when_short);
            if top_h > 0. {
                (top.1)(ui, top_bar);
            }
            if bottom_h > 0. {
                (bottom.1)(ui, bottom_bar);
            }
            content(ui, view, list);
            if top_h > 0. {
                ui.draw(crate::scroll_effect::Undershoot(list), inner);
            }
            view
        };
        view.indicator(ui, list);
    }

    pub fn with_top_bar<A: Copy + Eq + Hash, T: Theme>(
        self,
        ui: &mut Frame<'_, A, T>,
        list: &mut VirtualList,
        height: f32,
        top: impl FnOnce(&mut Frame<'_, A, T>, Rect),
        content: impl FnOnce(&mut Frame<'_, A, T>, ScrollView, &mut VirtualList),
    ) {
        self.with_chrome(ui, list, (height, top), (0., |_, _| {}), content);
    }

    /// Paint effects and the scrollbar after [`scroll_offset`] advanced this frame.
    pub fn paint_overlay<A: Copy + Eq + Hash, T: Theme>(
        self,
        ui: &mut Frame<'_, A, T>,
        list: &mut VirtualList,
    ) {
        self.paint_edge_effects(ui, list);
        self.paint_overscroll(ui, Axis::Vertical, list);
        self.indicator(ui, list);
    }

    /// Custom surfaces can scroll on both axes while owning their own indicators.
    pub fn paint_overscroll<A: Copy + Eq + Hash, T: Theme>(
        self,
        ui: &mut Frame<'_, A, T>,
        axis: Axis,
        list: &VirtualList,
    ) {
        let overscroll = list.overscroll();
        if overscroll != 0. {
            ui.draw(
                ScrollViewEffects::edge(axis, overscroll),
                self.safe_viewport(),
            );
        }
    }

    /// Draw after the moving rows and before the fixed controls.
    pub fn paint_edge_effects<A: Copy + Eq + Hash, T: Theme>(
        self,
        ui: &mut Frame<'_, A, T>,
        list: &VirtualList,
    ) {
        if self.edge_insets == [0., 0.]
            || self.viewport.width() <= 0.
            || !ui.theme.header_style().glass_actions
        {
            return;
        }
        let bg = if self.sidebar {
            ui.colors().sidebar
        } else if ui.controls.in_modal() {
            ui.colors().panel
        } else {
            ui.colors().background
        };
        let offset = list.displaced_offset(ui.theme.scroll_behavior());
        let mut available = self.viewport.height();
        for (i, style) in self.edge_styles.into_iter().enumerate() {
            let inset = self.edge_insets[i];
            if inset <= 0. || available <= 0. {
                continue;
            }
            let top = i == 0;
            let overlap = match style {
                ScrollEdgeStyle::Soft { overlap, .. } => overlap,
                _ => 0.,
            };
            let height = (inset + overlap.max(0.)).min(available);
            available -= height;
            let distance = if top { offset } else { list.limit() - offset };
            if distance <= 0. {
                continue;
            }
            let y = if top {
                self.viewport.top()
            } else {
                self.viewport.bottom() - height
            };
            let band = crate::math::hbar(self.viewport, y, height);
            let edge = if top { Edge::Top } else { Edge::Bottom };
            if style == ScrollEdgeStyle::Hard {
                Self::paint_pinned_edge(&ui.painter, &ui.theme, band, edge, bg, distance);
                continue;
            }
            let strength = (distance / height.min(20.)).min(1.);
            if paint_edge_blur(&ui.painter, &ui.theme, band, edge, bg, style, strength) {
                continue;
            }
            if style != ScrollEdgeStyle::Fade && inset >= height {
                ui.painter.rect_filled(band, 0., bg.with_alpha(1.));
            } else {
                // Without blur, keep the pinned field opaque. Only fade the
                // overlap extending into the scrollable rows.
                let (stop, solid) = if overlap > 0. {
                    (inset / height, bg.with_alpha(1.))
                } else {
                    (0., bg.alpha_multiply(0.96 * strength))
                };
                let clear = bg.with_alpha(0.);
                let stops = if top {
                    [(stop, solid), (1., clear)]
                } else {
                    [(0., clear), (1. - stop, solid)]
                };
                ui.painter
                    .linear_gradient(band, true, ika::draw::Corners::Round(0.), stops);
            }
        }
    }

    /// Draw a fixed bar over externally scrolled content, before drawing its controls.
    /// Only filter content actually painted under the fixed bar.
    /// Pass the content displacement under this edge in points.
    /// Scrolling reveals a one-device-pixel divider inside the bar.
    pub fn paint_pinned_edge(
        painter: &Painter<'_>,
        theme: &impl Theme,
        band: Rect,
        edge: Edge,
        background: Color,
        distance: f32,
    ) {
        if crate::math::is_empty(band) {
            return;
        }
        let scrolled = distance > 0.;
        if !scrolled
            || !paint_edge_blur(
                painter,
                theme,
                band,
                edge,
                background,
                ScrollEdgeStyle::Hard,
                1.,
            )
        {
            painter.rect_filled(band, 0., background.with_alpha(1.));
        }
        if !scrolled {
            return;
        }
        let pixel = painter.canvas().pixel_scale().recip();
        let divider = match edge {
            Edge::Top => crate::math::hbar(band, band.bottom() - pixel.y, pixel.y),
            Edge::Bottom => crate::math::hbar(band, band.top(), pixel.y),
            Edge::Left => {
                Rect::from_xywh(band.right() - pixel.x, band.top(), pixel.x, band.height())
            }
            Edge::Right => Rect::from_xywh(band.left(), band.top(), pixel.x, band.height()),
        };
        painter.divider(theme, divider, false);
    }

    /// Pull-to-refresh views render their own effects over the scrolling rows.
    pub fn indicator<A: Copy + Eq + Hash, T: Theme>(
        self,
        ui: &mut Frame<'_, A, T>,
        list: &mut VirtualList,
    ) {
        list.bounce_when_short = self.bounce_when_short;
        let insets = [
            self.edge_insets[0] + self.bar_insets[0],
            self.edge_insets[1] + self.bar_insets[1],
        ];
        let Some((frame, deadline)) = list.scrollbar_with_insets(
            &ui.theme,
            self.viewport,
            insets,
            ui.surface_transform(),
            ui.pointer.position,
        ) else {
            return;
        };
        ui.controls.animating |= frame.animating;
        if let Some(at) = deadline {
            ui.controls.redraw_at(at);
        }
        frame.paint(ui.painter.canvas(), &ui.theme);
    }
}

impl<A, T: Theme> Component<A, T> for &AutoScroll {
    fn draw(self, frame: &mut Frame<'_, A, T>, marker: Rect) {
        let colors = frame.colors();
        let center = marker.center();
        frame.painter.rect_bordered(
            marker,
            marker.size().min_element() * 0.5,
            colors.dialog,
            colors.border,
        );
        let arrow = |symbol, offset| {
            crate::icon(
                &frame.painter,
                symbol,
                square_at(center + offset, 10.),
                colors.on_dialog,
            )
        };
        if self.axes() != ScrollAxes::Horizontal {
            arrow("pan-up-symbolic", vec2(0., -7.));
            arrow("pan-down-symbolic", vec2(0., 7.));
        }
        if self.axes() != ScrollAxes::Vertical {
            arrow("pan-start-symbolic", vec2(-7., 0.));
            arrow("pan-end-symbolic", vec2(7., 0.));
        }
        frame.painter.circle_filled(center, 1.5, colors.on_dialog);
    }
}
