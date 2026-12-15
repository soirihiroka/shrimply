use crate::{
    AutoScroll, Component, Frame, ScrollAxes, ScrollView, ScrollViewEffects, Theme, VirtualList,
    canvas::{Rect, vec2},
    math::{square_at, transform_rect},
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

impl ScrollView {
    /// Lay out a vertical viewport with automatic overflow, keyboard reveal
    /// and a draggable theme scrollbar. Height excludes the view's padding.
    pub fn show<A: Copy + Eq + Hash, T: Theme>(
        self,
        ui: &mut Frame<'_, A, T>,
        list: &mut VirtualList,
        height: f32,
        draw: impl FnOnce(&mut Frame<'_, A, T>, Rect, f32),
    ) {
        let behavior = ui.theme.scroll_behavior();
        list.set_scroll_behavior(behavior);
        list.set_extent(height, self.content.height());
        ui.controls.animating |= list.advance_overscroll();
        let offset = list.displaced_offset(behavior);
        self.clip(ui, |ui, content| draw(ui, content, offset));
        self.paint_effects(ui, list);
        self.indicator(ui, list);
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
                .padding(self.padding)
                .scrollbar_insets(self.bar_insets[0], self.bar_insets[1]);
            if top_h > 0. {
                (top.1)(ui, top_bar);
            }
            if bottom_h > 0. {
                (bottom.1)(ui, bottom_bar);
            }
            content(ui, view, list);
            if top_h > 0. && ui.theme.sheet_style().undershoot && list.offset() > 0. {
                ui.draw(crate::scroll_effect::Undershoot(ui.colors().shade), inner);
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

    /// Retained content records with clip(), then draws this part every frame
    /// so hover and rebound do not invalidate the mounted rows.
    fn paint_effects<A: Copy + Eq + Hash, T: Theme>(
        self,
        ui: &mut Frame<'_, A, T>,
        list: &VirtualList,
    ) {
        self.paint_edge_effects(ui, list);
        if list.overscroll() != 0. {
            ui.draw(
                ScrollViewEffects::new(nori_theme::ScrollEffect {
                    overscroll: list.overscroll(),
                    pull_progress: 0.,
                    refreshing: false,
                }),
                self.safe_viewport(),
            );
        }
    }

    /// Soft Liquid Glass edge pocket over top/bottom under-chrome bands when
    /// scrolled content passes underneath floating headers or footers.
    pub fn paint_edge_effects<A: Copy + Eq + Hash, T: Theme>(
        self,
        ui: &mut Frame<'_, A, T>,
        list: &VirtualList,
    ) {
        let [top, bottom] = self.edge_insets;
        if (top <= 0. && bottom <= 0.) || !ui.theme.header_style().glass_actions {
            return;
        }
        let in_modal = ui.controls.in_modal();
        let reduce = ui.theme.glass_settings().reduce_transparency;
        let frost = ui.theme.glass_settings().tint.clamp(0., 1.);
        let bg = if in_modal {
            ui.colors().panel
        } else {
            ui.colors().background
        };
        let offset = list.displaced_offset(ui.theme.scroll_behavior());
        let paint_band = |band: Rect, top_edge: bool, strength: f32| {
            if strength <= 0.001 || band.height() <= 0. || band.width() <= 0. {
                return;
            }
            let veil_alpha = if reduce || in_modal {
                0.96
            } else {
                0.14 + 0.22 * frost
            };
            let sigma = if !reduce && !in_modal && ui.theme.glass_style().is_some() {
                (4.5 + 3.0 * frost) * strength * ui.painter.canvas().pixel_scale().x
            } else {
                0.
            };
            if sigma <= 0. {
                let solid = bg.alpha_multiply(veil_alpha * strength);
                let clear = bg.with_alpha(0.);
                let stops = if top_edge {
                    [(0., solid), (1., clear)]
                } else {
                    [(0., clear), (1., solid)]
                };
                ui.painter
                    .linear_gradient(band, true, ika::draw::Corners::Round(0.), stops);
                return;
            }
            let corners = ika::draw::Corners::Round(0.);
            let pocket = ika::gpu::scene::materials::Glass {
                tint: bg.alpha_multiply(veil_alpha),
                blur: sigma,
                refraction: 0.,
                corners,
            };
            ui.painter.canvas().material(
                crate::canvas::ika_rect(band),
                corners,
                pocket.edge_pocket(top_edge, strength),
            );
        };
        let vh = self.viewport.height();
        let top_h = top.min(vh);
        let bottom_h = bottom.min((vh - top_h).max(0.));
        if top_h > 0. {
            let strength = (offset / top_h.min(20.)).clamp(0., 1.);
            paint_band(
                crate::math::hbar(self.viewport, self.viewport.top(), top_h),
                true,
                strength,
            );
        }
        if bottom_h > 0. && list.limit() > 0. {
            let remaining = (list.limit() - offset).max(0.);
            let strength = (remaining / bottom_h.min(20.)).clamp(0., 1.);
            paint_band(
                crate::math::hbar(self.viewport, self.viewport.bottom() - bottom_h, bottom_h),
                false,
                strength,
            );
        }
    }

    pub fn overlay<A: Copy + Eq + Hash, T: Theme>(
        self,
        ui: &mut Frame<'_, A, T>,
        list: &mut VirtualList,
    ) {
        list.set_scroll_behavior(ui.theme.scroll_behavior());
        ui.controls.animating |= list.advance_overscroll();
        self.paint_effects(ui, list);
        self.indicator(ui, list);
    }

    /// Pull-to-refresh views render their own effects over the scrolling rows.
    pub fn indicator<A: Copy + Eq + Hash, T: Theme>(
        self,
        ui: &mut Frame<'_, A, T>,
        list: &mut VirtualList,
    ) {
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
        if let Some(bar) = frame.scrollbar {
            let bounds = bar.bounds;
            ui.draw(ScrollViewBar::new(bar).opacity(frame.opacity), bounds);
        }
    }
}

#[must_use]
pub struct ScrollViewBar {
    scrollbar: Scrollbar,
    opacity: f32,
}

impl ScrollViewBar {
    pub fn new(scrollbar: Scrollbar) -> Self {
        Self {
            scrollbar,
            opacity: 1.0,
        }
    }

    pub fn opacity(mut self, opacity: f32) -> Self {
        self.opacity = opacity.clamp(0.0, 1.0);
        self
    }

    pub fn paint(self, canvas: &ika::gpu::canvas::Canvas, theme: &impl Theme) {
        if self.opacity == 0. {
            return;
        }
        let bar = self.scrollbar;
        let style = theme
            .scrollbar_style(bar.state.expansion, bar.state.active)
            .alpha_multiply(self.opacity);
        nori::scrollbar::draw_with_style(bar, style, |shape| canvas.rounded_rect(shape));
    }
}

impl<A, T: Theme> Component<A, T> for ScrollViewBar {
    fn draw(mut self, frame: &mut Frame<'_, A, T>, bounds: Rect) {
        self.scrollbar.bounds = bounds;
        self.paint(frame.painter.canvas(), &frame.theme);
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
