use super::{Editor, byte_at_utf16, utf16_at_byte};
use sanim_lang::core::code::Highlight;
use shrimply_cross_ui_theme::{DARK, LIGHT, Theme};
use skia_safe::{
    Canvas, Color, Contains, FontMgr, Paint, Point, RRect, Rect,
    textlayout::{
        FontCollection, Paragraph, ParagraphBuilder, ParagraphStyle, RectHeightStyle,
        RectWidthStyle, TextStyle,
    },
};
use unicode_segmentation::UnicodeSegmentation;

pub(super) const INSET: f32 = 8.0;
const FONT_SIZE: f32 = 13.0;
const SUGGESTION_HEIGHT: f32 = 23.0;
const MAX_VISIBLE_SUGGESTIONS: usize = 5;

fn paint(color: shrimply_math_color::Color) -> Paint {
    Paint::new(skia_safe::Color4f::from(color), None)
}

pub(super) struct Layout {
    pub paragraph: Paragraph,
}

thread_local! {
    static FONTS: FontCollection = {
        let mut fonts = FontCollection::new();
        fonts.set_default_font_manager(FontMgr::new(), None);
        fonts
    };
}

fn paragraph_style(color: Color) -> ParagraphStyle {
    let mut style = TextStyle::new();
    style.set_font_families(&[
        "Menlo",
        "Consolas",
        "DejaVu Sans Mono",
        "Droid Sans Mono",
        "monospace",
    ]);
    style.set_font_size(FONT_SIZE);
    style.set_color(color);
    let mut paragraph = ParagraphStyle::new();
    paragraph.set_text_style(&style);
    paragraph
}

impl Layout {
    fn new(source: &str, highlights: &[Highlight], width: f32, palette: Theme) -> Self {
        let style = paragraph_style(palette.view_fg.into());
        let mut builder = FONTS.with(|fonts| ParagraphBuilder::new(&style, fonts.clone()));
        let mut offset = 0;
        for span in highlights {
            let color = match span.kind.as_ref() {
                "keyword" => palette.accent_purple_standalone,
                "function" | "tag" => palette.accent_blue_standalone,
                "variable" | "property" => palette.accent_teal_standalone,
                "type" => palette.accent_pink_standalone,
                "number" => palette.accent_orange_standalone,
                "string" => palette.accent_green_standalone,
                "comment" => palette.accent_slate_standalone,
                _ => continue,
            };
            builder.add_text(&source[offset..span.start]);
            let mut syntax = style.text_style().clone();
            syntax.set_color(skia_safe::Color::from(color));
            builder.push_style(&syntax);
            builder.add_text(&source[span.start..span.end]);
            builder.pop();
            offset = span.end;
        }
        builder.add_text(&source[offset..]);
        builder.add_text("\u{200b}");
        let mut paragraph = builder.build();
        paragraph.layout(width.max(1.0));
        Self { paragraph }
    }
}

impl Editor {
    fn palette(&self) -> Theme {
        if self.dark { DARK } else { LIGHT }
    }

    pub fn viewport(&mut self, width: f32, height: f32, dark: bool) {
        if self.width != width || self.dark != dark {
            self.width = width;
            self.dark = dark;
            self.layout = None;
        }
        self.height = height;
        self.scroll(0.0);
    }

    pub fn draw_bitmap(
        &mut self,
        pixels: &mut [u8],
        size: (i32, i32),
        stride: usize,
        scale: f32,
        dark: bool,
        color_type: skia_safe::ColorType,
    ) {
        let info = skia_safe::ImageInfo::new(size, color_type, skia_safe::AlphaType::Premul, None);
        let mut surface = skia_safe::surfaces::wrap_pixels(&info, pixels, stride, None)
            .expect("editor framebuffer must match its dimensions");
        let canvas = surface.canvas();
        canvas.scale((scale, scale));
        self.viewport(size.0 as f32 / scale, size.1 as f32 / scale, dark);
        self.draw(canvas);
    }

    pub fn draw(&mut self, canvas: &Canvas) {
        let theme = self.palette();
        canvas.clear(theme.view_bg);
        let selection = self.selection_utf16();
        let composition = self.composition_utf16();
        let scroll = self.scroll;
        let layout = self.layout();
        for item in layout.paragraph.get_rects_for_range(
            selection,
            RectHeightStyle::Max,
            RectWidthStyle::Tight,
        ) {
            canvas.draw_rect(
                item.rect.with_offset((INSET, INSET - scroll)),
                &paint(theme.accent_bg.alpha_multiply(0.32)),
            );
        }
        layout.paragraph.paint(canvas, (INSET, INSET - scroll));
        if let Some(range) = composition {
            for item in layout.paragraph.get_rects_for_range(
                range,
                RectHeightStyle::Tight,
                RectWidthStyle::Tight,
            ) {
                let rect = item.rect.with_offset((INSET, INSET - scroll));
                canvas.draw_line(
                    (rect.left, rect.bottom),
                    (rect.right, rect.bottom),
                    &paint(theme.accent_blue_standalone),
                );
            }
        }
        if self.focused {
            let caret = self.caret_rect();
            canvas.draw_rect(caret, &paint(theme.view_fg));
            if let Some((popup, first, count)) = self.completion_layout()
                && let Some(completion) = &self.completion
            {
                let shape = RRect::new_rect_xy(popup, 6.0, 6.0);
                canvas.draw_rrect(shape, &paint(theme.popover_bg));
                let mut stroke = paint(theme.sidebar_border);
                stroke.set_style(skia_safe::paint::Style::Stroke);
                canvas.draw_rrect(shape, &stroke);
                let font =
                    crate::skia_font::font_with_families(&["monospace".into()], 400.0, FONT_SIZE);
                canvas.save();
                canvas.clip_rrect(shape, None, true);
                for (row, name) in completion.candidates[first..first + count]
                    .iter()
                    .enumerate()
                {
                    let top = popup.top + row as f32 * SUGGESTION_HEIGHT;
                    let foreground = if first + row == self.selected {
                        canvas.draw_rect(
                            Rect::from_xywh(popup.left, top, popup.width(), SUGGESTION_HEIGHT),
                            &paint(theme.accent_bg),
                        );
                        theme.accent_fg
                    } else {
                        theme.popover_fg
                    };
                    canvas.draw_str(
                        name,
                        (popup.left + INSET, top + 16.0),
                        &font,
                        &paint(foreground),
                    );
                }
                canvas.restore();
            }
        }
    }

    pub fn caret_rect(&mut self) -> Rect {
        let index = utf16_at_byte(self.source(), self.text.caret);
        let len = self.source()[self.text.caret..]
            .graphemes(true)
            .next()
            .map_or(1, |value| value.encode_utf16().count());
        let scroll = self.scroll;
        let layout = self.layout();
        let box_rect = layout
            .paragraph
            .get_rects_for_range(
                index..index + len,
                RectHeightStyle::Max,
                RectWidthStyle::Tight,
            )
            .into_iter()
            .next()
            .map(|item| item.rect)
            .unwrap_or_else(|| Rect::from_xywh(0.0, 0.0, 0.0, FONT_SIZE + 3.0));
        Rect::from_xywh(
            box_rect.left + INSET,
            box_rect.top + INSET - scroll,
            1.25,
            box_rect.height().max(FONT_SIZE),
        )
    }

    pub(super) fn offset_at(&mut self, x: f32, y: f32) -> usize {
        let point = Point::new((x - INSET).max(0.0), (y + self.scroll - INSET).max(0.0));
        let result = self
            .layout()
            .paragraph
            .get_glyph_position_at_coordinate(point);
        byte_at_utf16(
            self.source(),
            usize::try_from(result.position).unwrap_or_default(),
        )
    }

    pub(super) fn layout(&mut self) -> &Layout {
        if self.layout.is_none() {
            self.parse_if_needed();
            self.layout = Some(Layout::new(
                self.source(),
                &self.parsed.as_ref().expect("editor syntax").1,
                self.width - INSET * 2.0,
                self.palette(),
            ));
        }
        self.layout.as_ref().expect("editor layout")
    }

    pub(super) fn reveal_caret(&mut self) {
        if self.height <= 0.0 || self.width <= 0.0 {
            return;
        }
        let caret = self.caret_rect();
        if caret.top < INSET {
            self.scroll -= INSET - caret.top;
        } else if caret.bottom > self.height - INSET {
            self.scroll += caret.bottom - self.height + INSET;
        }
        self.scroll(0.0);
    }

    pub(super) fn completion_at(&mut self, x: f32, y: f32) -> Option<usize> {
        let (bounds, first, _) = self.completion_layout()?;
        bounds
            .contains(Point::new(x, y))
            .then(|| first + ((y - bounds.top) / SUGGESTION_HEIGHT) as usize)
    }

    fn completion_layout(&mut self) -> Option<(Rect, usize, usize)> {
        let len = self.completion.as_ref()?.candidates.len();
        let caret = self.caret_rect();
        let above = caret.top.max(0.0);
        let below = (self.height - caret.bottom).max(0.0);
        let rows = ((above.max(below) / SUGGESTION_HEIGHT) as usize)
            .clamp(1, MAX_VISIBLE_SUGGESTIONS)
            .min(len);
        let first = self.selected.saturating_sub(rows - 1).min(len - rows);
        let height = (rows as f32 * SUGGESTION_HEIGHT).min(self.height);
        let width = self.width.clamp(1.0, 240.0);
        let left = caret.left.min((self.width - width).max(0.0));
        let top = if below >= height || below >= above {
            caret.bottom.min((self.height - height).max(0.0))
        } else {
            (caret.top - height).max(0.0)
        };
        Some((Rect::from_xywh(left, top, width, height), first, rows))
    }
}
