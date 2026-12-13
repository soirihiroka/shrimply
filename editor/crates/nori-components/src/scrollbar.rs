use crate::{Component, Frame, Theme, canvas::Rect};
pub use nori::scrollbar::{Axis, Scrollbar, ScrollbarState};

use nori_input::accesskit::{Action, ActionData, ActionRequest, Node, Orientation, Role};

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

pub fn accessible_list(list: &crate::VirtualList, label: &str) -> Option<(Node, Rect)> {
    let (bar, transform) = list.scrollbar_geometry()?;
    let (node, rect) = accessible(bar, label)?;
    Some((
        node,
        Rect::from_min_max(
            transform.transform_point2(rect.min),
            transform.transform_point2(rect.max),
        ),
    ))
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

pub fn adjust_list(list: &mut crate::VirtualList, request: &ActionRequest) -> bool {
    let Some(target) = list
        .scrollbar_geometry()
        .and_then(|(bar, _)| destination(bar, request))
    else {
        return false;
    };
    list.set_offset(target as f32)
}

impl crate::ScrollView {
    /// Lay out a vertical viewport with automatic overflow, keyboard reveal
    /// and a draggable theme scrollbar. Height excludes the view's padding.
    pub fn show<A: Copy + Eq + std::hash::Hash, T: Theme>(
        self,
        ui: &mut Frame<'_, A, T>,
        list: &mut crate::VirtualList,
        height: f32,
        draw: impl FnOnce(&mut Frame<'_, A, T>, Rect, f32),
    ) {
        list.set_extent(height, self.content.height());
        self.clip(ui, |ui, content| draw(ui, content, list.offset()));
        self.overlay(ui, list);
    }

    /// Retained content records with clip(), then draws this part every frame
    /// so hover and rebound do not invalidate the mounted rows.
    pub fn overlay<A: Copy + Eq + std::hash::Hash, T: Theme>(
        self,
        ui: &mut Frame<'_, A, T>,
        list: &mut crate::VirtualList,
    ) {
        ui.controls.animating |= list.advance_overscroll();
        if list.overscroll() != 0. {
            ui.draw(
                crate::ScrollViewEffects::new(nori_theme::ScrollEffect {
                    overscroll: list.overscroll(),
                    pull_progress: 0.,
                    refreshing: false,
                }),
                self.viewport,
            );
        }
        self.indicator(ui, list);
    }

    /// Pull-to-refresh views render their own effects over the scrolling rows.
    pub fn indicator<A: Copy + Eq + std::hash::Hash, T: Theme>(
        self,
        ui: &mut Frame<'_, A, T>,
        list: &mut crate::VirtualList,
    ) {
        let Some((frame, deadline)) = list.scrollbar(
            &ui.theme,
            self.viewport,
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
            ui.draw(
                ScrollViewBar::new(bar).opacity(frame.opacity),
                self.viewport,
            );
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
        let mut style = theme.scrollbar_style(bar.state.expansion, bar.state.active);
        style.thumb = style.thumb.alpha_multiply(self.opacity);
        style.outline = style.outline.alpha_multiply(self.opacity);
        style.track = style.track.alpha_multiply(self.opacity);
        nori::scrollbar::draw_with_style(bar, style, |shape| {
            canvas.rounded_rect(shape);
        });
    }
}

impl<A, T: Theme> Component<A, T> for ScrollViewBar {
    fn draw(mut self, frame: &mut Frame<'_, A, T>, bounds: Rect) {
        self.scrollbar.bounds = bounds;
        self.paint(frame.painter.canvas(), &frame.theme);
    }
}

impl<A, T: crate::Theme> crate::Component<A, T> for &crate::AutoScroll {
    fn draw(self, frame: &mut crate::Frame<'_, A, T>, marker: crate::canvas::Rect) {
        use crate::{
            ScrollAxes,
            canvas::{Rect, Stroke, StrokeKind, Vec2, vec2},
        };
        let colors = frame.colors();
        let center = marker.center();
        let radius = marker.size().min_element() / 2.;
        frame.painter.rect_filled(marker, radius, colors.dialog);
        frame.painter.rect_stroke(
            marker,
            radius,
            Stroke::new(1., colors.border),
            StrokeKind::Inside,
        );
        let arrow = |symbol, offset| {
            crate::icon(
                &frame.painter,
                symbol,
                Rect::from_center_size(center + offset, Vec2::splat(10.)),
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
