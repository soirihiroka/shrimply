use crate::{
    Component, Frame, Theme,
    canvas::{Rect, Stroke, StrokeKind, vec2},
    text_entry::{EntryStyle, TextEntry},
};

/// A single-line input. Platform event adapters operate on its persistent `TextEntry` state.
pub struct TextField<'a> {
    entry: &'a mut TextEntry,
    placeholder: &'a str,
    focused: bool,
}

impl<'a> TextField<'a> {
    pub fn new(entry: &'a mut TextEntry) -> Self {
        Self {
            entry,
            placeholder: "",
            focused: false,
        }
    }

    pub fn placeholder(mut self, placeholder: &'a str) -> Self {
        self.placeholder = placeholder;
        self
    }

    pub fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }

    pub fn content_bounds(bounds: Rect) -> Rect {
        bounds.outset(vec2(-8.0_f32.min(bounds.width() * 0.5), 0.0))
    }
}

impl<A, T: Theme> Component<A, T> for TextField<'_> {
    fn draw(self, frame: &mut Frame<'_, A, T>, bounds: Rect) {
        let palette = frame.theme.palette();
        let radius = palette.corner_radius.min(bounds.height() * 0.5);
        frame.painter.rect_filled(bounds, radius, palette.panel);
        if self.focused || palette.bordered_surfaces {
            frame.painter.rect_stroke(
                bounds,
                radius,
                Stroke::new(
                    1.0,
                    if self.focused {
                        palette.primary
                    } else {
                        palette.border
                    },
                ),
                StrokeKind::Inside,
            );
        }
        self.entry.draw(
            &frame.painter,
            Self::content_bounds(bounds),
            EntryStyle {
                placeholder: self.placeholder,
                focused: self.focused,
                foreground: palette.foreground,
                selection_bg: palette.primary,
                selection_fg: palette.on_primary,
            },
        );
    }
}
