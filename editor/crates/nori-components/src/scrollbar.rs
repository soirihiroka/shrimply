use crate::{Component, Frame, Theme, canvas::Rect};
pub use nori::scrollbar::{Axis, Scrollbar, ScrollbarState};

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
