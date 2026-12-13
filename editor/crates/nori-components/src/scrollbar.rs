use crate::{Component, Frame, Theme, canvas::Rect};
pub use nori::scrollbar::{Axis, Scrollbar, ScrollbarState};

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
}

impl<A, T: Theme> Component<A, T> for ScrollViewBar {
    fn draw(self, frame: &mut Frame<'_, A, T>, bounds: Rect) {
        if self.opacity == 0.0 {
            return;
        }
        let bar = Scrollbar {
            bounds,
            ..self.scrollbar
        };
        let mut style = frame
            .theme
            .scrollbar_style(bar.state.expansion, bar.state.active);
        style.thumb = style.thumb.alpha_multiply(self.opacity);
        style.outline = style.outline.alpha_multiply(self.opacity);
        style.track = style.track.alpha_multiply(self.opacity);
        nori::scrollbar::draw_with_style(bar, style, |shape| {
            frame.painter.canvas().rounded_rect(shape);
        });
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
