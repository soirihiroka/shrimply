use crate::{Component, Frame, Theme, canvas::Rect};
pub use nori::scrollbar::{Axis, Scrollbar, ScrollbarState};

/// Persistent vertical scrollbar. Draw after the scrollable layer so fading,
/// edge feedback and thumb hover can reuse the layer's recorded contents.
#[derive(Default)]
pub struct ScrollOverlay {
    bar: Option<Scrollbar>,
    transform: panko::Affine2,
    slider: nori::slider::Lifecycle,
    origin: Option<f32>,
}

impl ScrollOverlay {
    pub fn bounds(&self) -> Option<Rect> {
        self.bar.map(|bar| bar.bounds)
    }
    pub fn max_offset(&self) -> f32 {
        self.bar
            .map_or(0., |bar| (bar.content_length - bar.viewport_length) as f32)
    }
    pub fn dragging(&self) -> bool {
        self.origin.is_some()
    }
    fn local(&self, point: panko::Vec2) -> panko::Vec2 {
        self.transform.inverse().transform_point2(point)
    }
    pub fn contains(&self, point: panko::Vec2) -> bool {
        self.bar
            .is_some_and(|bar| bar.bounds.contains(self.local(point)))
    }
    pub fn hit(&self, point: panko::Vec2) -> bool {
        self.bar
            .is_some_and(|bar| nori::slider::hit_test(bar, self.local(point)))
    }
    pub fn begin(
        &mut self,
        point: panko::Vec2,
        scroll: &mut nori::virtual_list::VirtualList,
    ) -> bool {
        let Some(bar) = self.bar else { return false };
        let local = self.local(point);
        if self.slider.begin(bar, local, |v| scroll.offset = v as f32) != nori::slider::Begin::Drag
        {
            return false;
        }
        scroll.scroll(0., self.max_offset(), false);
        self.origin = Some(local.y);
        true
    }
    pub fn drag(
        &mut self,
        point: panko::Vec2,
        scroll: &mut nori::virtual_list::VirtualList,
    ) -> bool {
        let Some(origin) = self.origin else {
            return false;
        };
        let delta = self.local(point).y - origin;
        self.slider
            .drag_by(f64::from(delta), |v| scroll.offset = v as f32);
        true
    }
    pub fn end(&mut self) -> bool {
        self.slider.end_drag();
        self.origin.take().is_some()
    }

    pub fn show<A: Copy + Eq + std::hash::Hash, T: Theme>(
        &mut self,
        ui: &mut Frame<'_, A, T>,
        bounds: Rect,
        height: f32,
        scroll: &mut nori::virtual_list::VirtualList,
    ) {
        ui.controls.animating |= scroll.advance_overscroll();
        if scroll.overscroll() != 0. {
            ui.draw(
                crate::ScrollViewEffects::new(nori_theme::ScrollEffect {
                    overscroll: scroll.overscroll(),
                    pull_progress: 0.,
                    refreshing: false,
                }),
                bounds,
            );
        }
        self.show_bar(ui, bounds, height, scroll);
    }

    /// Lists with pull-to-refresh draw their own overscroll effects.
    pub fn show_bar<A: Copy + Eq + std::hash::Hash, T: Theme>(
        &mut self,
        ui: &mut Frame<'_, A, T>,
        bounds: Rect,
        height: f32,
        scroll: &nori::virtual_list::VirtualList,
    ) {
        self.transform = ui.surface_transform();
        if height <= bounds.height() || bounds.height() <= 0. {
            *self = Self::default();
            return;
        }
        let style = ui.theme.scrollbar_style(0., false);
        self.bar = Some(Scrollbar {
            axis: Axis::Vertical,
            layout: ui.theme.scrollbar_layout(),
            bounds,
            content_length: height.into(),
            viewport_length: bounds.height().into(),
            value: scroll.offset().into(),
            color: style.thumb,
            outline_color: style.outline,
            state: nori::slider::idle_state(),
        });
        let frame = self.slider.frame(self.bar, ui.pointer.position);
        ui.controls.animating |= frame.animating;
        if let Some(at) = self.slider.fade_deadline() {
            ui.controls.redraw_at(at);
        }
        if let Some(bar) = frame.scrollbar {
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
