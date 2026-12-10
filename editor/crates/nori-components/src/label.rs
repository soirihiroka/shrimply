use crate::{
    Component, Frame, Theme,
    canvas::{Color, FontId, Rect, TimelinePainter, vec2},
    layout::{Direction, Item, Stack},
};
use ika_fonts::typography::HeadingLevel;

#[must_use]
pub struct Label<'a> {
    text: &'a str,
    subtitle: &'a str,
    font: FontId,
    color: Option<Color>,
}

impl<'a> Label<'a> {
    pub fn new(text: &'a str) -> Self {
        Self {
            text,
            subtitle: "",
            font: FontId::body(),
            color: None,
        }
    }

    pub fn subtitle(mut self, subtitle: &'a str) -> Self {
        self.subtitle = subtitle;
        self
    }

    pub fn font(mut self, font: FontId) -> Self {
        self.font = font;
        self
    }

    pub fn heading(self, level: HeadingLevel) -> Self {
        self.font(FontId::heading(level))
    }

    pub fn color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }

    pub fn paint(self, painter: &TimelinePainter<'_>, bounds: Rect, fallback: Color) {
        let color = self.color.unwrap_or(fallback);
        if self.subtitle.is_empty() {
            painter.system_text_ellipsized(bounds, self.text, self.font, color);
            return;
        }
        let supporting = FontId::supporting();
        let width = bounds.width();
        let title_size = vec2(width, self.font.line_height());
        let subtitle_size = vec2(width, supporting.line_height());
        let block = Rect::from_center_size(
            bounds.center(),
            vec2(width, (title_size.y + subtitle_size.y).min(bounds.height())),
        );
        let [title, subtitle] = Stack::new(Direction::Column)
            .resolve(block, [Item::fixed(title_size), Item::fixed(subtitle_size)]);
        painter.system_text_ellipsized(title, self.text, self.font, color);
        painter.system_text_ellipsized(
            subtitle,
            self.subtitle,
            supporting,
            color.alpha_multiply(0.62),
        );
    }
}

impl<A, T: Theme> Component<A, T> for Label<'_> {
    fn draw(self, frame: &mut Frame<'_, A, T>, bounds: Rect) {
        self.paint(&frame.painter, bounds, frame.theme.palette().foreground);
    }
}
