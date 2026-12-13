use crate::{
    Component, Frame, Theme,
    canvas::{
        Color, FontId, Rect, TextFlow, TimelinePainter, Vec2, cached_layout_font, text_layout, vec2,
    },
};
use ika_fonts::typography::HeadingLevel;

const SUBTITLE_ALPHA: f32 = 0.62;

fn stacked_top(bounds: Rect, total_height: f32) -> f32 {
    bounds.center().y - total_height.min(bounds.height()) * 0.5
}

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
        let mut size = text_layout(self.text, self.font, None).size;
        if !self.subtitle.is_empty() {
            let sub = text_layout(self.subtitle, FontId::supporting(), None).size;
            size.x = size.x.max(sub.x);
            size.y += sub.y;
        }
        size.ceil()
    }

    /// Shape once at the available width so measurement and paint use identical line breaks.
    pub fn wrapped(self, width: f32) -> WrappedLabel {
        let width = Some(width.max(1.));
        WrappedLabel {
            title: cached_layout_font(self.text, self.font, width, TextFlow::Wrap),
            subtitle: (!self.subtitle.is_empty()).then(|| {
                cached_layout_font(self.subtitle, FontId::supporting(), width, TextFlow::Wrap)
            }),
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
            painter.draw_ellipsized(bounds, self.text, self.font, color);
            return;
        }
        let supporting = FontId::supporting();
        let title_h = self.font.line_height();
        let sub_h = supporting.line_height();
        let top = stacked_top(bounds, title_h + sub_h);
        painter.draw_ellipsized(
            Rect::from_xywh(bounds.left(), top, bounds.width(), title_h),
            self.text,
            self.font,
            color,
        );
        painter.draw_ellipsized(
            Rect::from_xywh(bounds.left(), top + title_h, bounds.width(), sub_h),
            self.subtitle,
            supporting,
            color.alpha_multiply(SUBTITLE_ALPHA),
        );
    }
}

impl<A, T: Theme> Component<A, T> for Label<'_> {
    fn paint_bounds(&self, bounds: Rect) -> Option<Rect> {
        Some(bounds)
    }

    fn draw(self, frame: &mut Frame<'_, A, T>, bounds: Rect) {
        self.paint(&frame.painter, bounds, frame.foreground());
    }
}

/// A fixed-column counter or timecode with an optional space-separated
/// suffix. Cache fields independently so ticking the counter can reuse the
/// GPU masks for the higher digits, units or total duration.
pub struct Readout<'a> {
    pub text: &'a str,
    pub trailing: bool,
}

impl<A, T: Theme> Component<A, T> for Readout<'_> {
    fn paint_bounds(&self, bounds: Rect) -> Option<Rect> {
        Some(bounds)
    }

    fn draw(self, frame: &mut Frame<'_, A, T>, bounds: Rect) {
        if self.text.is_empty() || bounds.width() <= 0. {
            return;
        }
        let style = FontId::monospace().resolve();
        let start = |width| {
            if self.trailing {
                bounds.right() - width
            } else {
                bounds.center().x - width * 0.5
            }
        };
        let color = frame.foreground();
        let paint = |x, glyph: &crate::canvas::CachedText| {
            frame.painter.draw_text(
                vec2(x, bounds.center().y - glyph.size.y * 0.5),
                glyph,
                color,
            );
        };
        if !self.text.is_ascii() {
            // Preserve clusters, direction and fallback shaping.
            let run = crate::canvas::text_layout_with_style(
                self.text,
                &style,
                Some(bounds.width()),
                false,
            );
            if run.size.x <= bounds.width() {
                paint(start(run.size.x), &run);
            }
            return;
        }
        let cell = |text| crate::canvas::text_layout_with_style(text, &style, None, false);
        let advance = cell("0").size.x;
        let count = self.text.len();
        let ellipsis = (advance * count as f32 > bounds.width()).then(|| cell("…"));
        let tail = ellipsis.as_ref().map_or(0., |glyph| glyph.size.x);
        if tail > bounds.width() {
            return;
        }
        let visible = if ellipsis.is_some() {
            ((bounds.width() - tail) / advance) as usize
        } else {
            count
        };
        let mut x = start(visible as f32 * advance + tail);
        let text = &self.text[..visible];
        let (value, suffix) = text.split_at(text.find(' ').unwrap_or(visible));
        // Higher fields change infrequently. Only the least significant
        // field needs individual digits, even at high refresh rates.
        let separator = |c: char| !c.is_ascii_digit();
        let (prefix, digits) = value.split_at(value.rfind(separator).map_or(0, |i| i + 1));
        for field in prefix
            .split_inclusive(separator)
            .chain((0..digits.len()).map(|i| &digits[i..=i]))
            .chain((!suffix.is_empty()).then_some(suffix))
        {
            paint(x, &cell(field));
            x += field.len() as f32 * advance;
        }
        if let Some(glyph) = ellipsis {
            paint(x, &glyph);
        }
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
            painter.draw_text(origin, subtitle, color.alpha_multiply(SUBTITLE_ALPHA));
        }
    }
}

impl<A, T: Theme> Component<A, T> for &WrappedLabel {
    fn paint_bounds(&self, bounds: Rect) -> Option<Rect> {
        Some(Rect::from_center_size(
            bounds.center(),
            vec2(bounds.width(), self.height()),
        ))
    }

    fn draw(self, frame: &mut Frame<'_, A, T>, bounds: Rect) {
        self.paint(&frame.painter, bounds, frame.foreground());
    }
}
