use crate::{Component, Frame, Theme, canvas::Rect};
pub use nori::scrollbar::{Axis, Scrollbar, ScrollbarState};

#[must_use]
pub struct ScrollViewBar(Scrollbar);

impl ScrollViewBar {
    pub fn new(scrollbar: Scrollbar) -> Self {
        Self(scrollbar)
    }
}

impl<A, T: Theme> Component<A, T> for ScrollViewBar {
    fn draw(self, frame: &mut Frame<'_, A, T>, bounds: Rect) {
        let bar = Scrollbar { bounds, ..self.0 };
        let style = frame
            .theme
            .scrollbar_style(bar.state.expansion, bar.state.active);
        nori::scrollbar::draw_with_style(bar, style, |shape| {
            frame.painter.canvas().rounded_rect(shape);
        });
    }
}
