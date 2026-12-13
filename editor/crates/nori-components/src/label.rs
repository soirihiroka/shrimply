use crate::{
    Component, Frame, Theme,
    canvas::{Color, FontId, Rect, TimelinePainter, Vec2, vec2},
    layout::{Direction, Item, Stack},
};
use ika_fonts::typography::HeadingLevel;

#[derive(Clone, Copy)]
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

    /// Size of the unwrapped label, including its optional subtitle.
    pub fn natural_size(&self) -> Vec2 {
        let mut size = vec2(self.font.width(self.text), self.font.line_height());
        if !self.subtitle.is_empty() {
            let supporting = FontId::supporting();
            size.x = size.x.max(supporting.width(self.subtitle));
            size.y += supporting.line_height();
        }
        size.ceil()
    }

    /// Shape once at the available width so measurement and paint use identical line breaks.
    pub fn wrapped(self, width: f32) -> WrappedLabel {
        let layout = |text, font: FontId| {
            crate::canvas::text_layout_with_style(text, &font.resolve(), Some(width.max(1.)), true)
        };
        WrappedLabel {
            title: layout(self.text, self.font),
            subtitle: (!self.subtitle.is_empty())
                .then(|| layout(self.subtitle, FontId::supporting())),
            color: self.color,
        }
    }

    /// Natural height of a boxed action row. AdwActionRow gives the
    /// title box six pixels of clearance above and below.
    pub fn row_height(self, width: f32) -> f32 {
        self.wrapped(width).height().ceil() + 12.
    }

    pub fn paint_row(self, painter: &TimelinePainter<'_>, bounds: Rect, color: Color) {
        if bounds.width() <= 0. {
            return;
        }
        let block = self.wrapped(bounds.width());
        if block.height() <= bounds.height() {
            block.paint(painter, bounds, color);
        } else {
            // Hosts with a fixed row height must never paint into a neighbor.
            self.paint(painter, bounds, color);
        }
    }

    pub fn paint(&self, painter: &TimelinePainter<'_>, bounds: Rect, fallback: Color) {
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
        self.paint(&frame.painter, bounds, frame.foreground());
    }
}

pub struct WrappedLabel {
    title: std::rc::Rc<crate::canvas::CachedText>,
    subtitle: Option<std::rc::Rc<crate::canvas::CachedText>>,
    color: Option<Color>,
}

impl WrappedLabel {
    const GAP: f32 = 3.;

    pub fn height(&self) -> f32 {
        self.title.size.y + self.subtitle.as_ref().map_or(0., |s| Self::GAP + s.size.y)
    }

    fn paint(&self, painter: &TimelinePainter<'_>, bounds: Rect, fallback: Color) {
        let color = self.color.unwrap_or(fallback);
        let mut origin = vec2(bounds.left(), bounds.center().y - self.height() * 0.5);
        painter.draw_text(origin, &self.title, color);
        if let Some(subtitle) = &self.subtitle {
            origin.y += self.title.size.y + Self::GAP;
            painter.draw_text(origin, subtitle, color.alpha_multiply(0.62));
        }
    }
}

impl<A, T: Theme> Component<A, T> for &WrappedLabel {
    fn draw(self, frame: &mut Frame<'_, A, T>, bounds: Rect) {
        self.paint(&frame.painter, bounds, frame.foreground());
    }
}
