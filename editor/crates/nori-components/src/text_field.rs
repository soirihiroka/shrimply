use crate::{
    Component, Frame, Theme,
    canvas::{Color, Rect, Stroke, StrokeKind, vec2},
    layout::{Item, row},
    text_entry::{EntryStyle, TextEntry},
};

/// A single-line input. Platform event adapters operate on its persistent `TextEntry` state.
pub struct TextField<'a> {
    entry: &'a mut TextEntry,
    placeholder: &'a str,
    focused: bool,
    start_icon: Option<&'a str>,
    background: Option<Color>,
}

impl<'a> TextField<'a> {
    pub fn new(entry: &'a mut TextEntry) -> Self {
        Self {
            entry,
            placeholder: "",
            focused: false,
            start_icon: None,
            background: None,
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

    pub fn start_icon(mut self, icon: &'a str) -> Self {
        self.start_icon = Some(icon);
        self
    }

    pub fn background(mut self, color: Color) -> Self {
        self.background = Some(color);
        self
    }

    pub fn content_bounds(bounds: Rect) -> Rect {
        bounds.outset(vec2(-8.0_f32.min(bounds.width() * 0.5), 0.0))
    }

    pub fn text_bounds(&self, bounds: Rect) -> Rect {
        self.slots(bounds)[1]
    }

    fn slots(&self, bounds: Rect) -> [Rect; 2] {
        let content = Self::content_bounds(bounds);
        let Some(_) = self.start_icon else {
            return [Rect::default(), content];
        };
        row(
            content,
            6.0,
            [Item::square(16.0), Item::stretch(content.size())],
        )
    }
}

impl<A, T: Theme> Component<A, T> for TextField<'_> {
    fn draw(self, frame: &mut Frame<'_, A, T>, bounds: Rect) {
        let palette = frame.theme.palette();
        let radius = palette.corner_radius.min(bounds.height() * 0.5);
        frame
            .painter
            .rect_filled(bounds, radius, self.background.unwrap_or(palette.panel));
        let [symbol, text] = self.slots(bounds);
        if let Some(icon) = self.start_icon {
            crate::desktop::icon(
                &frame.painter,
                icon,
                symbol,
                palette.foreground.alpha_multiply(0.65),
            );
        }
        if self.focused || palette.bordered_surfaces || self.background.is_some() {
            frame.painter.rect_stroke(
                bounds,
                radius,
                Stroke::new(
                    1.0,
                    if self.focused {
                        palette.primary
                    } else {
                        palette.foreground.alpha_multiply(0.16)
                    },
                ),
                StrokeKind::Inside,
            );
        }
        self.entry.draw(
            &frame.painter,
            text,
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
