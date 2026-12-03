use super::Editor;
use ebi_core::code::Highlight;
use ebi_editor::{CaretHighlights, DisplayText, LintSeverity};
use shrimply_components_skia::{Axis, Scrollbar, ScrollbarState, draw_scrollbar};
use shrimply_cross_ui_theme::{DARK, LIGHT, Theme};
use skia_safe::{
    Canvas, Color, Contains, FontMgr, Paint, Point, RRect, Rect,
    textlayout::{
        FontCollection, Paragraph, ParagraphBuilder, ParagraphStyle, RectHeightStyle,
        RectWidthStyle, TextStyle,
    },
};

const INSET: f32 = 8.0;
const SCROLLBAR_GUTTER: f32 = 16.0;
const FONT_SIZE: f32 = 13.0;
const SUGGESTION_HEIGHT: f32 = 23.0;
const MAX_VISIBLE_SUGGESTIONS: usize = 5;

fn paint(color: shrimply_math_color::Color) -> Paint {
    Paint::new(skia_safe::Color4f::from(color), None)
}

fn draw_context(
    canvas: &Canvas,
    layout: &Paragraph,
    display: &DisplayText,
    highlights: CaretHighlights<'_>,
    origin: (f32, f32),
    theme: Theme,
) {
    let line_at =
        |offset| layout.get_line_metrics_at(layout.get_line_number_at_utf16_offset(offset)?);
    for (index, guide) in highlights.guides.iter().enumerate() {
        let (Some(first), Some(last)) = (
            line_at(display.offset(guide.body.start, true)),
            line_at(display.offset(guide.body.end - 1, true)),
        ) else {
            continue;
        };
        let x = layout
            .get_rects_for_range(
                display.range(guide.indent.clone()),
                RectHeightStyle::Tight,
                RectWidthStyle::Tight,
            )
            .last()
            .map_or(0.0, |item| item.rect.right)
            + origin.0;
        let alpha = if highlights.active_guide == Some(index) {
            0.42
        } else {
            0.18
        };
        canvas.draw_rect(
            Rect::from_ltrb(
                x,
                (first.baseline - first.ascent) as f32 + origin.1,
                x + 1.0,
                (last.baseline + last.descent) as f32 + origin.1,
            ),
            &paint(theme.view_fg.alpha_multiply(alpha)),
        );
    }
    let fill = paint(theme.accent_bg.alpha_multiply(0.24));
    for range in highlights.occurrences {
        for item in layout.get_rects_for_range(
            display.range(range.clone()),
            RectHeightStyle::Max,
            RectWidthStyle::Tight,
        ) {
            canvas.draw_rect(item.rect.with_offset(origin), &fill);
        }
    }
    if let Some(pair) = highlights.brackets {
        let mut outline = paint(theme.accent_bg.alpha_multiply(0.85));
        outline.set_style(skia_safe::paint::Style::Stroke);
        outline.set_stroke_width(1.0);
        for range in pair {
            for item in layout.get_rects_for_range(
                display.range(range.clone()),
                RectHeightStyle::Max,
                RectWidthStyle::Tight,
            ) {
                canvas.draw_rect(
                    item.rect.with_offset(origin).with_inset((0.5, 0.5)),
                    &outline,
                );
            }
        }
    }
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

fn code_paragraph(
    source: &str,
    highlights: &[Highlight],
    width: f32,
    palette: Theme,
    dark: bool,
) -> Paragraph {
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
            "unused" => palette.view_fg.alpha_multiply(0.45),
            "inlay" => {
                let [r, g, b] = DisplayText::inlay_color(dark);
                shrimply_math_color::Color::from_rgb8(r, g, b)
            }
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
    paragraph
}

impl Editor {
    fn palette(&self) -> Theme {
        if self.dark { DARK } else { LIGHT }
    }

    pub fn viewport(&mut self, width: f32, height: f32, dark: bool) {
        let resized = self.width != width || self.height != height;
        if self.width != width || self.dark != dark {
            self.width = width;
            self.dark = dark;
            self.layout = None;
        }
        self.height = height;
        if resized && self.focused() && width > 0.0 && height > 0.0 {
            self.reveal_caret();
        } else {
            self.scroll(0.0, 0.0);
        }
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
        let [scroll_x, scroll_y] = self.scroll;
        let origin = (INSET - scroll_x, INSET - scroll_y);
        let (viewport, _) = self.scroll_extents();
        let caret = self.focused().then(|| self.caret_rect());
        let definition = self
            .hover_pointer
            .filter(|pointer| pointer.modifiers.control)
            .and_then(|pointer| self.display_glyph_offset_at_utf16(pointer.x, pointer.y))
            .and_then(|offset| self.buffer.definition_link(offset));
        canvas.save();
        canvas.clip_rect(Rect::from_wh(viewport[0], viewport[1]), None, false);
        let marks = self
            .buffer
            .presentation()
            .2
            .filter_map(|mark| {
                let color = match mark.severity {
                    LintSeverity::Error => theme.error,
                    LintSeverity::Warning => theme.warning,
                    LintSeverity::Unused => return None,
                };
                Some((mark.range.clone(), color))
            })
            .collect::<Vec<_>>();
        let layout = self.layout.as_ref().expect("editor layout");
        if let Some(caret) = caret {
            canvas.draw_rect(
                Rect::from_ltrb(0.0, caret.top, viewport[0], caret.bottom),
                &paint(theme.view_fg.alpha_multiply(0.045)),
            );
        }
        let (display, highlights) = self.buffer.display_context();
        draw_context(canvas, layout, display, highlights, origin, theme);
        for item in layout.get_rects_for_range(
            display.range(selection),
            RectHeightStyle::Max,
            RectWidthStyle::Tight,
        ) {
            canvas.draw_rect(
                item.rect.with_offset(origin),
                &paint(theme.accent_bg.alpha_multiply(0.32)),
            );
        }
        layout.paint(canvas, origin);
        let underlines = marks
            .into_iter()
            .map(|(range, color)| (display.range(range), color))
            .chain(definition.map(|range| (range, theme.accent_blue_standalone)));
        for (range, color) in underlines {
            for item in
                layout.get_rects_for_range(range, RectHeightStyle::Tight, RectWidthStyle::Tight)
            {
                let rect = item.rect.with_offset(origin);
                canvas.draw_line(
                    (rect.left, rect.bottom),
                    (rect.right.max(rect.left + 2.0), rect.bottom),
                    &paint(color),
                );
            }
        }
        if let Some(range) = composition {
            for item in layout.get_rects_for_range(
                display.range(range),
                RectHeightStyle::Tight,
                RectWidthStyle::Tight,
            ) {
                let rect = item.rect.with_offset(origin);
                canvas.draw_line(
                    (rect.left, rect.bottom),
                    (rect.right, rect.bottom),
                    &paint(theme.accent_blue_standalone),
                );
            }
        }
        if let Some(caret) = caret {
            canvas.draw_rect(caret, &paint(theme.view_fg));
        }
        canvas.restore();
        for scrollbar in self.scrollbars().into_iter().flatten() {
            draw_scrollbar(canvas, scrollbar);
        }
        if self.focused()
            && let Some((popup, first, count)) = self.completion_layout()
            && let Some((candidates, selected)) = self.buffer.completion()
        {
            let shape = RRect::new_rect_xy(popup, 6.0, 6.0);
            canvas.draw_rrect(shape, &paint(theme.popover_bg));
            let mut stroke = paint(theme.sidebar_border);
            stroke.set_style(skia_safe::paint::Style::Stroke);
            canvas.draw_rrect(shape, &stroke);
            canvas.save();
            canvas.clip_rrect(shape, None, true);
            for (row, candidate) in candidates[first..first + count].iter().enumerate() {
                let top = popup.top + row as f32 * SUGGESTION_HEIGHT;
                let foreground = if first + row == selected {
                    canvas.draw_rect(
                        Rect::from_xywh(popup.left, top, popup.width(), SUGGESTION_HEIGHT),
                        &paint(theme.accent_bg),
                    );
                    theme.accent_fg
                } else {
                    theme.popover_fg
                };
                let style = paragraph_style(foreground.into());
                let mut builder = FONTS.with(|fonts| ParagraphBuilder::new(&style, fonts.clone()));
                builder.add_text(&candidate.name);
                let mut label = builder.build();
                label.layout(f32::INFINITY);
                label.paint(
                    canvas,
                    (
                        popup.left + INSET,
                        top + (SUGGESTION_HEIGHT - label.height()) / 2.0,
                    ),
                );
            }
            canvas.restore();
        }
    }

    pub fn caret_rect(&mut self) -> Rect {
        let index = self.buffer.caret_utf16();
        let index = self.buffer.display().offset(index, false);
        let len = self.buffer.caret_grapheme_utf16_len();
        let [scroll_x, scroll_y] = self.scroll;
        let layout = self.layout();
        let box_rect = layout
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
            box_rect.left + INSET - scroll_x,
            box_rect.top + INSET - scroll_y,
            1.25,
            box_rect.height().max(FONT_SIZE),
        )
    }

    pub fn offset_at_utf16(&mut self, x: f32, y: f32) -> usize {
        let point = Point::new(
            (x + self.scroll[0] - INSET).max(0.0),
            (y + self.scroll[1] - INSET).max(0.0),
        );
        let result = self.layout().get_glyph_position_at_coordinate(point);
        let offset = self
            .buffer
            .display()
            .source_offset(usize::try_from(result.position).unwrap_or_default());
        self.buffer.clamp_utf16(offset)
    }

    pub(super) fn display_glyph_offset_at_utf16(&mut self, x: f32, y: f32) -> Option<usize> {
        let (viewport, _) = self.scroll_extents();
        if !Rect::from_wh(viewport[0], viewport[1]).contains(Point::new(x, y)) {
            return None;
        }
        let point = Point::new(x + self.scroll[0] - INSET, y + self.scroll[1] - INSET);
        let glyph = self
            .layout
            .as_mut()?
            .get_closest_utf16_glyph_info_at(point)?;
        glyph
            .grapheme_layout_bounds
            .contains(point)
            .then_some(glyph.grapheme_cluster_text_range.start)
    }

    pub fn hover_text(&mut self, x: f32, y: f32) -> Option<String> {
        let offset = self.display_glyph_offset_at_utf16(x, y)?;
        self.buffer
            .hover_display_utf16(offset)
            .map(|hover| hover.text())
    }

    pub(super) fn layout(&mut self) -> &Paragraph {
        let revision = self.buffer.revision();
        if self.layout.is_none() || self.layout_revision != revision {
            let palette = self.palette();
            let width = if self.word_wrap() {
                self.width - 2.0 * INSET - SCROLLBAR_GUTTER
            } else {
                f32::INFINITY
            };
            let display = self.buffer.display();
            self.layout = Some(code_paragraph(
                &display.text,
                &display.highlights,
                width,
                palette,
                self.dark,
            ));
            self.layout_revision = revision;
        }
        self.layout.as_ref().expect("editor layout")
    }

    pub(super) fn scroll_extents(&mut self) -> ([f32; 2], [f32; 2]) {
        let viewport_width = (self.width - SCROLLBAR_GUTTER).max(0.0);
        let height = self.height;
        let paragraph = self.layout();
        let content = [
            paragraph.longest_line() + 2.0 * INSET,
            paragraph.height() + 2.0 * INSET,
        ];
        let viewport_height = if content[0] > viewport_width {
            (height - SCROLLBAR_GUTTER).max(0.0)
        } else {
            height
        };
        ([viewport_width, viewport_height], content)
    }

    pub(super) fn scrollbars(&mut self) -> [Option<Scrollbar>; 2] {
        let (viewport, content) = self.scroll_extents();
        let palette = self.palette();
        [Axis::Horizontal, Axis::Vertical].map(|axis| {
            let (index, width, height) = match axis {
                Axis::Horizontal => (0, viewport[0], self.height),
                Axis::Vertical => (1, self.width, viewport[1]),
            };
            (content[index] > viewport[index]).then_some(Scrollbar {
                axis,
                bounds: shrimply_components_skia::Rect::from_xywh(0.0, 0.0, width, height),
                content_length: f64::from(content[index]),
                viewport_length: f64::from(viewport[index]),
                value: f64::from(self.scroll[index]),
                color: palette.view_fg,
                outline_color: palette.scrollbar_outline,
                state: ScrollbarState {
                    expansion: 1.0,
                    active: false,
                },
            })
        })
    }

    pub(super) fn reveal_caret(&mut self) {
        if self.height <= 0.0 || self.width <= 0.0 {
            return;
        }
        let caret = self.caret_rect();
        let (viewport, _) = self.scroll_extents();
        self.scroll(
            (caret.right - viewport[0] + INSET).max(0.0) + (caret.left - INSET).min(0.0),
            (caret.bottom - viewport[1] + INSET).max(0.0) + (caret.top - INSET).min(0.0),
        );
    }

    pub(super) fn completion_at(&mut self, x: f32, y: f32) -> Option<usize> {
        let (bounds, first, _) = self.completion_layout()?;
        bounds
            .contains(Point::new(x, y))
            .then(|| first + ((y - bounds.top) / SUGGESTION_HEIGHT) as usize)
    }

    fn completion_layout(&mut self) -> Option<(Rect, usize, usize)> {
        let (items, selected) = self.buffer.completion()?;
        let len = items.len();
        let caret = self.caret_rect();
        let above = caret.top.max(0.0);
        let below = (self.height - caret.bottom).max(0.0);
        let rows = ((above.max(below) / SUGGESTION_HEIGHT) as usize)
            .clamp(1, MAX_VISIBLE_SUGGESTIONS)
            .min(len);
        let first = selected.saturating_sub(rows - 1).min(len - rows);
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
