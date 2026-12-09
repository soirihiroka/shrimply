use super::{BitmapStyle, Editor, PixelOrder};
use crate::{
    CaretHighlights, DisplayText, FindControl, LintSeverity, byte_at_utf16, utf16_at_byte,
};
use ebi_core::code::Highlight;
use ika::{
    draw::{self, Corners, FillRule, StrokeOptions},
    gpu::canvas::Canvas,
};
use ika_fonts::{
    Font,
    portable::{self, LayoutOptions},
};
use nori::scrollbar::{Axis, HOVER_HIT_SIZE, Scrollbar, ScrollbarState};
use panko::{Affine2, Color, Vec2};
use panko_geometry::Rect;
use parley::{
    Affinity, BoundingBox, Cluster, Layout, LayoutContext, StyleProperty,
    editing::{Cursor, Selection},
    style::OverflowWrap,
};
use shrimply_cross_ui_theme::{DARK, LIGHT, Theme};
use std::{cell::RefCell, ops::Range, sync::OnceLock};

const INSET: f32 = 8.0;
const FOLD_WIDTH: f32 = 16.0;
const FONT_SIZE: f32 = 13.0;
const CARET_WIDTH: f32 = 1.25;
const SUGGESTION_HEIGHT: f32 = 23.0;
const MAX_VISIBLE_SUGGESTIONS: usize = 5;
const ROUNDING: f32 = 6.0;
const OUTLINE_BUDGET: usize = 8 * 1024 * 1024;

fn box_rect(bounds: Rect) -> draw::Rect {
    draw::rect([bounds.left(), bounds.top(), bounds.right(), bounds.bottom()])
}

fn layout_rect(bounds: BoundingBox) -> Rect {
    Rect::from_min_max(
        Vec2::new(bounds.x0 as f32, bounds.y0 as f32),
        Vec2::new(bounds.x1 as f32, bounds.y1 as f32),
    )
}

fn fill(canvas: &Canvas, bounds: Rect, color: Color) {
    canvas.rect(box_rect(bounds), Corners::Round(0.), color);
}

fn fill_outline(canvas: &Canvas, bounds: Rect, radius: f32, color: Color) {
    canvas.stroke(
        &draw::rounded_rect(box_rect(bounds.expand(-0.5)), radius),
        color,
        StrokeOptions::default().with_line_width(1.),
    );
}

fn range_boxes(
    layout: &Layout<Color>,
    display: &DisplayText,
    range: Range<usize>,
) -> impl Iterator<Item = Rect> {
    let range = display.range(range);
    let a = Cursor::from_byte_index(
        layout,
        byte_at_utf16(&display.text, range.start),
        Affinity::Downstream,
    );
    let b = Cursor::from_byte_index(
        layout,
        byte_at_utf16(&display.text, range.end),
        Affinity::Upstream,
    );
    Selection::new(a, b)
        .geometry(layout)
        .into_iter()
        .map(|(rect, _)| layout_rect(rect))
}

fn draw_context(
    canvas: &Canvas,
    layout: &Layout<Color>,
    display: &DisplayText,
    highlights: CaretHighlights<'_>,
    theme: Theme,
) {
    let line_at = |source, after| {
        let offset = byte_at_utf16(&display.text, display.offset(source, after));
        layout
            .lines()
            .find(|line| line.text_range().contains(&offset))
    };
    for (index, guide) in highlights.guides.iter().enumerate() {
        let (Some(first), Some(last)) = (
            line_at(guide.body.start, true),
            line_at(guide.body.end - 1, true),
        ) else {
            continue;
        };
        let x = range_boxes(layout, display, guide.indent.clone())
            .last()
            .map_or(0., Rect::right);
        let top = first.metrics().block_min_coord;
        let bottom = last.metrics().block_max_coord;
        let alpha = if highlights.active_guide == Some(index) {
            0.42
        } else {
            0.18
        };
        fill(
            canvas,
            Rect::from_xywh(x, top, 1., bottom - top),
            theme.view_fg.alpha_multiply(alpha),
        );
    }
    for range in highlights.occurrences {
        for rect in range_boxes(layout, display, range.clone()) {
            fill(canvas, rect, theme.accent_bg.alpha_multiply(0.24));
        }
    }
    if let Some(pair) = highlights.brackets {
        for range in pair {
            for rect in range_boxes(layout, display, range.clone()) {
                fill_outline(canvas, rect, 0., theme.accent_bg.alpha_multiply(0.85));
            }
        }
    }
}

fn code_layout(
    source: &str,
    highlights: &[Highlight],
    width: Option<f32>,
    palette: Theme,
    dark: bool,
) -> Layout<Color> {
    static FONT: OnceLock<Font> = OnceLock::new();
    thread_local! {
        static LAYOUT: RefCell<LayoutContext<Color>> = RefCell::default();
    }
    let font = FONT.get_or_init(|| {
        Font::family(
            "Menlo,Consolas,DejaVu Sans Mono,Droid Sans Mono",
            "monospace",
        )
        .expect("valid editor font families")
    });
    let text = String::from(source) + "\u{200b}";
    let options = LayoutOptions {
        size: FONT_SIZE,
        width,
        overflow_wrap: width.map(|_| OverflowWrap::Anywhere),
        max_bytes: text.len(),
    };
    LAYOUT
        .with_borrow_mut(|scratch| {
            portable::layout_with(scratch, font, &text, options, |style| {
                style.push_default(StyleProperty::Brush(palette.view_fg));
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
                            Color::from_rgb8(r, g, b)
                        }
                        _ => continue,
                    };
                    style.push(StyleProperty::Brush(color), span.start..span.end);
                }
            })
        })
        .expect("shape native editor text")
}

#[derive(Clone, Eq, Hash, PartialEq)]
pub(super) struct GlyphKey {
    font: u64,
    face: u32,
    id: u32,
    size: u32,
    color: [u32; 4],
}

pub(super) struct GlyphBitmap {
    bitmap: ika::gpu::canvas::Bitmap,
    origin: [i32; 2],
}

pub(super) type GlyphCache =
    shrimply_resource_pipeline::cache::Cache<GlyphKey, Option<GlyphBitmap>>;

fn draw_layout(
    canvas: &Canvas,
    layout: &Layout<Color>,
    visible_y: Option<[f32; 2]>,
    cache: &mut GlyphCache,
) -> Result<(), String> {
    let scale = canvas.pixel_scale().max_element().max(1.);
    portable::visit_runs(layout, visible_y, OUTLINE_BUDGET, |color, drawing| {
        match drawing {
            portable::GlyphDrawing::Outline(outline) => {
                canvas.fill(&draw::outline(outline), *color, FillRule::NonZero);
            }
            portable::GlyphDrawing::Raster(glyph) => {
                let key = GlyphKey {
                    font: glyph.font.data.id(),
                    face: glyph.font.index,
                    id: glyph.id,
                    size: (glyph.size * scale).to_bits(),
                    color: color.to_array().map(f32::to_bits),
                };
                let saved = if let Some(saved) = cache.get(&key) {
                    saved
                } else {
                    let mut bytes = 0;
                    let raster = glyph.rasterize(scale, color.to_array())?;
                    let saved = raster
                        .map(|raster| {
                            bytes = raster.pixels.len();
                            Ok::<_, String>(GlyphBitmap {
                                origin: raster.origin,
                                bitmap: ika::gpu::canvas::Bitmap::from_premultiplied(
                                    raster.size,
                                    raster.pixels,
                                )?,
                            })
                        })
                        .transpose()?;
                    let saved = std::sync::Arc::new(saved);
                    cache.insert(key, saved.clone(), bytes);
                    saved
                };
                if let Some(raster) = saved.as_ref() {
                    let [x, y] = glyph.position;
                    let [left, top] = raster.origin.map(|side| side as f32 / scale);
                    let [width, height] = raster.bitmap.size().map(|side| side as f32 / scale);
                    let bounds =
                        draw::rect([x + left, y + top, x + left + width, y + top + height]);
                    canvas.image(bounds, &raster.bitmap, 1.);
                }
            }
        }
        Ok(())
    })
}

impl Editor {
    fn palette(&self) -> Theme {
        if self.dark { DARK } else { LIGHT }
    }

    fn code_inset(&self) -> f32 {
        if self.is_script() { 0.0 } else { INSET }
    }

    fn code_origin(&self) -> Vec2 {
        Vec2::new(self.gutter_width + self.code_inset(), self.code_inset())
            - Vec2::from_array(self.scroll)
    }

    pub fn viewport(&mut self, width: f32, height: f32, dark: bool) {
        self.surface_height = height;
        let height = (height - self.find_panel_height()).max(0.);
        let resized = self.width != width || self.height != height;
        if self.width != width || self.dark != dark || (resized && self.is_script()) {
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
        order: PixelOrder,
    ) -> Result<(), String> {
        self.draw_bitmap_styled(
            pixels,
            size,
            stride,
            scale,
            BitmapStyle {
                dark,
                order,
                inline: None,
            },
        )
    }

    pub fn draw_bitmap_styled(
        &mut self,
        pixels: &mut [u8],
        size: (i32, i32),
        stride: usize,
        scale: f32,
        style: BitmapStyle<'_>,
    ) -> Result<(), String> {
        if size.0 <= 0 || size.1 <= 0 || !scale.is_finite() || scale <= 0. {
            return Err("invalid editor framebuffer size or scale".into());
        }
        let row_size = size.0 as usize * 4;
        if stride < row_size || pixels.len() / stride < size.1 as usize {
            return Err("editor framebuffer exceeds its backing pixels".into());
        }
        let canvas = Canvas::new([size.0 as u32, size.1 as u32]);
        canvas.transform(Affine2::from_scale(Vec2::splat(scale)));
        self.viewport(size.0 as f32 / scale, size.1 as f32 / scale, style.dark);
        self.draw_with_inline(&canvas, style.inline)?;
        let rgba = canvas.read_rgba(Color::TRANSPARENT)?;
        for (dst, src) in pixels
            .chunks_exact_mut(stride)
            .zip(rgba.chunks_exact(row_size))
        {
            dst[..row_size].copy_from_slice(src);
            if matches!(style.order, PixelOrder::Bgra) {
                for pixel in dst[..row_size].as_chunks_mut::<4>().0 {
                    pixel.swap(0, 2);
                }
            }
        }
        Ok(())
    }

    pub fn draw(&mut self, canvas: &Canvas) -> Result<(), String> {
        self.draw_with_inline(canvas, None)
    }

    pub fn inline_visible(&mut self, text: &str) -> bool {
        let after = &self.buffer.source()[self.buffer.caret_byte()..];
        if !after.is_empty() && (!after.starts_with(['\r', '\n']) || text.contains('\n')) {
            return false;
        }
        let [width, height] = self.scroll_extents().0;
        let caret = self.code_caret_rect();
        let first = text.lines().next().unwrap_or_default();
        let indent = first
            .chars()
            .take_while(|ch| ch.is_whitespace())
            .map(|ch| if ch == '\t' { 4 } else { 1 })
            .sum::<usize>();
        !first.trim().is_empty()
            && caret.left() >= 0.
            && caret.left() + (indent + 1) as f32 * FONT_SIZE <= width
            && caret.top() >= 0.
            && caret.bottom() <= height
    }

    pub fn draw_with_inline(&mut self, canvas: &Canvas, ghost: Option<&str>) -> Result<(), String> {
        canvas.save();
        canvas.translate(Vec2::new(0., self.find_panel_height()));
        let result = self.draw_code(canvas, ghost);
        canvas.restore();
        result?;
        if self.buffer.find_visible() {
            self.draw_find(canvas)?;
        }
        Ok(())
    }

    fn draw_code(&mut self, canvas: &Canvas, ghost: Option<&str>) -> Result<(), String> {
        let theme = self.palette();
        let inset = self.code_inset();
        if inset > 0.0 {
            fill(
                canvas,
                Rect::from_xywh(0., 0., self.width, self.height),
                theme.view_bg,
            );
        }
        let selection = self.buffer.selection_utf16();
        let composition = self.buffer.composition_utf16();
        let (viewport, _) = self.scroll_extents();
        let origin = self.code_origin();
        let caret = (self.focused() && !self.find_focus).then(|| self.code_caret_rect());
        let definition = self
            .hover_pointer
            .filter(|pointer| pointer.modifiers.control)
            .and_then(|pointer| self.display_glyph_offset_at_utf16(pointer.x, pointer.y))
            .and_then(|offset| self.buffer.definition_link(offset));
        canvas.save();
        canvas.clip_rect(
            draw::rect([0., 0., viewport[0], viewport[1]]),
            Corners::Round(0.),
        );
        if let Some(caret) = caret {
            fill(
                canvas,
                Rect::from_xywh(0., caret.top(), viewport[0], caret.height()),
                theme.view_fg.alpha_multiply(0.045),
            );
        }
        canvas.save();
        canvas.clip_rect(
            draw::rect([
                self.gutter_width.min(viewport[0]),
                0.,
                viewport[0],
                viewport[1],
            ]),
            Corners::Round(0.),
        );
        canvas.save();
        canvas.translate(origin);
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
        let matches = if self.buffer.find_visible() {
            let display = self.buffer.display();
            let mut lines = layout.lines().filter(|line| {
                line.metrics().block_max_coord + origin.y >= 0.
                    && line.metrics().block_min_coord + origin.y <= viewport[1]
            });
            let visible = lines.next().map(|first| {
                let range =
                    first.text_range().start..lines.next_back().unwrap_or(first).text_range().end;
                let source =
                    |byte: usize| display.source_offset(utf16_at_byte(&display.text, byte));
                source(range.start)..source(range.end)
            });
            visible.map_or_else(Vec::new, |range| self.buffer.find_marks(range).collect())
        } else {
            Vec::new()
        };
        let (display, highlights) = self.buffer.display_context();
        draw_context(canvas, layout, display, highlights, theme);
        if !matches
            .iter()
            .any(|(range, active)| *active && range == &selection)
        {
            for rect in range_boxes(layout, display, selection) {
                fill(canvas, rect, theme.accent_bg.alpha_multiply(0.32));
            }
        }
        for (range, active) in matches {
            let alpha = if active { 0.55 } else { 0.26 };
            let color = theme.accent_orange_standalone.alpha_multiply(alpha);
            if range.is_empty() {
                let byte = byte_at_utf16(&display.text, display.offset(range.start, false));
                let caret = Cursor::from_byte_index(layout, byte, Affinity::Downstream);
                fill(canvas, layout_rect(caret.geometry(layout, 2.)), color);
            } else {
                for rect in range_boxes(layout, display, range) {
                    fill(canvas, rect, color);
                }
            }
        }
        let drawn = draw_layout(
            canvas,
            layout,
            Some([-origin.y, viewport[1] - origin.y]),
            &mut self.glyphs,
        );
        let underlines = marks
            .into_iter()
            .chain(definition.map(|range| (range, theme.accent_blue_standalone)))
            .chain(composition.map(|range| (range, theme.accent_blue_standalone)));
        for (range, color) in underlines {
            for rect in range_boxes(layout, display, range) {
                fill(
                    canvas,
                    Rect::from_xywh(rect.left(), rect.bottom() - 1., rect.width().max(2.), 1.),
                    color,
                );
            }
        }
        canvas.restore();
        let mut inline_drawn = Ok(());
        if let Some(caret) = caret {
            if let Some(ghost) = ghost {
                let (first, rest) = ghost.split_once('\n').unwrap_or((ghost, ""));
                let theme = Theme {
                    view_fg: theme.view_fg.alpha_multiply(0.45),
                    ..theme
                };
                for (text, offset) in [
                    (first, Vec2::new(caret.left(), caret.top())),
                    (rest, Vec2::new(origin.x, caret.bottom())),
                ] {
                    if text.is_empty() {
                        continue;
                    }
                    let label = code_layout(text, &[], None, theme, self.dark);
                    canvas.save();
                    canvas.translate(offset);
                    inline_drawn = draw_layout(
                        canvas,
                        &label,
                        Some([-offset.y, viewport[1] - offset.y]),
                        &mut self.glyphs,
                    );
                    canvas.restore();
                    if inline_drawn.is_err() {
                        break;
                    }
                }
            }
            fill(canvas, caret, theme.view_fg);
        }
        canvas.restore();
        let gutter_drawn = self.draw_gutter(
            canvas,
            origin.y,
            viewport[1],
            theme,
            caret.map(|rect| rect.center().y),
        );
        canvas.restore();
        drawn?;
        inline_drawn?;
        gutter_drawn?;
        for (bar, indicator) in self.scrollbars().into_iter().zip(&self.indicators) {
            if let Some(mut bar) = bar
                && indicator.opacity() > 0.
            {
                bar.color = bar.color.alpha_multiply(indicator.opacity());
                bar.outline_color = bar.outline_color.alpha_multiply(indicator.opacity());
                nori::scrollbar::draw(bar, |shape| canvas.rounded_rect(shape));
            }
        }
        if self.focused()
            && let Some((popup, first, count)) = self.completion_layout()
            && let Some((candidates, selected)) = self.buffer.completion()
        {
            let corners = Corners::Round(ROUNDING);
            let bounds = box_rect(popup);
            canvas.rect(bounds, corners, theme.popover_bg);
            fill_outline(canvas, popup, ROUNDING, theme.sidebar_border);
            canvas.save();
            canvas.clip_rect(bounds, corners);
            for (row, candidate) in candidates[first..first + count].iter().enumerate() {
                let top = popup.top() + row as f32 * SUGGESTION_HEIGHT;
                let foreground = if first + row == selected {
                    fill(
                        canvas,
                        Rect::from_xywh(popup.left(), top, popup.width(), SUGGESTION_HEIGHT),
                        theme.accent_bg,
                    );
                    theme.accent_fg
                } else {
                    theme.popover_fg
                };
                let label = code_layout(
                    &candidate.name,
                    &[],
                    None,
                    Theme {
                        view_fg: foreground,
                        ..theme
                    },
                    self.dark,
                );
                canvas.save();
                canvas.translate(Vec2::new(
                    popup.left() + INSET,
                    top + (SUGGESTION_HEIGHT - label.height()) / 2.,
                ));
                let result = draw_layout(canvas, &label, None, &mut self.glyphs);
                canvas.restore();
                if let Err(error) = result {
                    canvas.restore();
                    return Err(error);
                }
            }
            canvas.restore();
        }
        Ok(())
    }

    fn draw_gutter(
        &mut self,
        canvas: &Canvas,
        origin_y: f32,
        height: f32,
        theme: Theme,
        caret_y: Option<f32>,
    ) -> Result<(), String> {
        if self.gutter_width == 0. {
            return Ok(());
        }
        let fold_width = if self.gutter.fold_controls {
            FOLD_WIDTH
        } else {
            0.
        };
        let label_right = self.gutter_width - fold_width - INSET;
        let layout = self.layout.as_ref().expect("editor layout");
        let rows = self.buffer.gutter_lines();
        for line in layout.lines() {
            let metrics = line.metrics();
            let top = metrics.block_min_coord + origin_y;
            let bottom = metrics.block_max_coord + origin_y;
            if bottom <= 0. {
                continue;
            }
            if top >= height {
                break;
            }
            let Ok(index) =
                rows.binary_search_by_key(&line.text_range().start, |row| row.display_byte)
            else {
                continue;
            };
            let row = rows[index];
            if self.gutter.line_numbers {
                let label = code_layout(
                    &row.number.to_string(),
                    &[],
                    None,
                    Theme {
                        view_fg: theme.view_fg.alpha_multiply(
                            if caret_y.is_some_and(|y| (top..bottom).contains(&y)) {
                                0.8
                            } else {
                                0.48
                            },
                        ),
                        ..theme
                    },
                    self.dark,
                );
                canvas.save();
                canvas.translate(Vec2::new(
                    label_right - label.full_width(),
                    metrics.baseline + origin_y
                        - label
                            .lines()
                            .next()
                            .expect("line number layout")
                            .metrics()
                            .baseline,
                ));
                let result = draw_layout(canvas, &label, None, &mut self.glyphs);
                canvas.restore();
                result?;
            }
            if self.gutter.fold_controls
                && let Some(folded) = row.folded
            {
                let center = Vec2::new(self.gutter_width - fold_width / 2., (top + bottom) / 2.);
                let offsets = if folded {
                    [[-2., -3.], [1., 0.], [-2., 3.]]
                } else {
                    [[-3., -1.5], [0., 1.5], [3., -1.5]]
                };
                let [first, middle, last] =
                    offsets.map(|offset| (center + Vec2::from_array(offset)).to_array().into());
                let mut path = draw::Path::builder();
                path.begin(first);
                path.line_to(middle);
                path.line_to(last);
                path.end(false);
                canvas.stroke(
                    &path.build(),
                    theme.view_fg.alpha_multiply(0.6),
                    StrokeOptions::default().with_line_width(1.25),
                );
            }
        }
        Ok(())
    }

    pub(super) fn gutter_fold_at(&mut self, x: f32, y: f32) -> Option<(usize, bool)> {
        self.layout();
        if !self.gutter.fold_controls
            || !(self.gutter_width - FOLD_WIDTH..self.gutter_width).contains(&x)
            || !(0.0..self.height).contains(&y)
        {
            return None;
        }
        let y = y - self.code_origin().y;
        let layout = self.layout.as_ref().expect("editor layout");
        let start = layout
            .lines()
            .find(|line| {
                let metrics = line.metrics();
                (metrics.block_min_coord..metrics.block_max_coord).contains(&y)
            })?
            .text_range()
            .start;
        let rows = self.buffer.gutter_lines();
        let row = rows[rows
            .binary_search_by_key(&start, |row| row.display_byte)
            .ok()?];
        Some((row.number, row.folded?))
    }

    fn find_query_bounds(&self) -> Rect {
        let (_, [x, y, w, h]) = self
            .buffer
            .find_panel(self.width.into())
            .first()
            .copied()
            .unwrap_or((FindControl::Query, [0., 0., 0., 0.]));
        Rect::from_xywh(x as f32, y as f32, w as f32, h as f32)
    }

    fn query_layout(&self, bounds: Rect) -> (Layout<Color>, Vec2) {
        let field = self.buffer.find_input();
        let query = field.map_or("", |field| field.source());
        let caret = field.map_or(0, |field| field.caret_byte());
        let layout = code_layout(query, &[], None, self.palette(), self.dark);
        let caret = Cursor::from_byte_index(&layout, caret, Affinity::Downstream);
        let scroll = (layout_rect(caret.geometry(&layout, CARET_WIDTH)).right()
            - (bounds.width() - 10.))
            .max(0.);
        let origin = Vec2::new(
            bounds.left() + 5. - scroll,
            bounds.top() + (bounds.height() - layout.height()) / 2.,
        );
        (layout, origin)
    }

    pub(super) fn find_offset(&self, x: f32) -> usize {
        let (layout, origin) = self.query_layout(self.find_query_bounds());
        let byte =
            Cursor::from_point(&layout, (x - origin.x).max(0.), layout.height() / 2.).index();
        utf16_at_byte(
            self.buffer.find_input().map_or("", |field| field.source()),
            byte,
        )
    }

    fn draw_find(&mut self, canvas: &Canvas) -> Result<(), String> {
        let theme = self.palette();
        let state = self.buffer.find_state();
        fill(
            canvas,
            Rect::from_xywh(0., 0., self.width, self.find_panel_height()),
            theme.popover_bg,
        );
        for (control, [x, y, w, h]) in self.buffer.find_panel(self.width.into()) {
            let bounds = Rect::from_xywh(x as f32, y as f32, w as f32, h as f32);
            let rounded = Corners::Round(ROUNDING);
            if matches!(control, FindControl::Query) {
                canvas.rect(box_rect(bounds), rounded, theme.view_bg);
                let (layout, origin) = self.query_layout(bounds);
                canvas.save();
                canvas.clip_rect(box_rect(bounds), rounded);
                canvas.translate(origin);
                if self.find_focus && self.focused() {
                    if let Some(field) = self.buffer.find_input() {
                        let anchor = Cursor::from_byte_index(
                            &layout,
                            byte_at_utf16(field.source(), field.anchor_utf16()),
                            Affinity::Downstream,
                        );
                        let caret = Cursor::from_byte_index(
                            &layout,
                            field.caret_byte(),
                            Affinity::Downstream,
                        );
                        for (rect, _) in Selection::new(anchor, caret).geometry(&layout) {
                            fill(
                                canvas,
                                layout_rect(rect),
                                theme.accent_bg.alpha_multiply(0.38),
                            );
                        }
                        fill(
                            canvas,
                            layout_rect(caret.geometry(&layout, CARET_WIDTH)),
                            theme.view_fg,
                        );
                    }
                }
                let result = if state.query.is_empty() {
                    let label = code_layout(
                        control.label(),
                        &[],
                        None,
                        Theme {
                            view_fg: theme.view_fg.alpha_multiply(0.55),
                            ..theme
                        },
                        self.dark,
                    );
                    draw_layout(canvas, &label, None, &mut self.glyphs)
                } else {
                    draw_layout(canvas, &layout, None, &mut self.glyphs)
                };
                canvas.restore();
                result?;
                if state.invalid_pattern || self.find_focus && self.focused() {
                    fill_outline(
                        canvas,
                        bounds,
                        ROUNDING,
                        if state.invalid_pattern {
                            theme.error
                        } else {
                            theme.accent_bg
                        },
                    );
                }
                continue;
            }
            if control.pressed(&state) == Some(true) {
                canvas.rect(
                    box_rect(bounds),
                    rounded,
                    theme.accent_bg.alpha_multiply(0.24),
                );
            }
            let enabled = control.enabled(&state);
            let (text, color) = if matches!(control, FindControl::Status) {
                (
                    state.status.as_str(),
                    if state.invalid_pattern {
                        theme.error
                    } else {
                        theme.view_fg.alpha_multiply(0.68)
                    },
                )
            } else {
                (
                    control.symbol(),
                    theme
                        .view_fg
                        .alpha_multiply(if enabled { 1. } else { 0.35 }),
                )
            };
            let label = code_layout(
                text,
                &[],
                None,
                Theme {
                    view_fg: color,
                    ..theme
                },
                self.dark,
            );
            canvas.save();
            canvas.clip_rect(box_rect(bounds), rounded);
            canvas.translate(Vec2::new(
                bounds.left() + ((bounds.width() - label.width()) / 2.).max(0.),
                bounds.top() + (bounds.height() - label.height()) / 2.,
            ));
            let result = draw_layout(canvas, &label, None, &mut self.glyphs);
            canvas.restore();
            result?;
        }
        Ok(())
    }

    pub fn caret_rect(&mut self) -> Rect {
        if self.find_focus {
            let (layout, origin) = self.query_layout(self.find_query_bounds());
            let caret =
                Cursor::from_byte_index(&layout, self.input().caret_byte(), Affinity::Downstream);
            layout_rect(caret.geometry(&layout, CARET_WIDTH)).translated(origin)
        } else {
            self.code_caret_rect()
                .translated(Vec2::new(0., self.find_panel_height()))
        }
    }

    pub(super) fn code_caret_rect(&mut self) -> Rect {
        self.layout();
        let index = self.buffer.caret_utf16();
        let display = self.buffer.display();
        let byte = byte_at_utf16(&display.text, display.offset(index, false));
        let layout = self.layout.as_ref().expect("editor layout");
        let caret = Cursor::from_byte_index(layout, byte, Affinity::Downstream);
        layout_rect(caret.geometry(layout, CARET_WIDTH)).translated(self.code_origin())
    }

    pub fn offset_at_utf16(&mut self, x: f32, y: f32) -> usize {
        if self.find_focus {
            return self.find_offset(x);
        }
        self.code_offset_at_utf16(x, y - self.find_panel_height())
    }

    pub(super) fn code_offset_at_utf16(&mut self, x: f32, y: f32) -> usize {
        self.layout();
        let point = Vec2::new(x.max(self.gutter_width), y) - self.code_origin();
        let byte = Cursor::from_point(self.layout(), point.x.max(0.), point.y.max(0.)).index();
        let display = self.buffer.display();
        let offset = display.source_offset(utf16_at_byte(&display.text, byte));
        self.buffer.clamp_utf16(offset)
    }

    pub(super) fn display_glyph_offset_at_utf16(&mut self, x: f32, y: f32) -> Option<usize> {
        let (viewport, _) = self.scroll_extents();
        if x < self.gutter_width
            || !Rect::from_min_size(Vec2::ZERO, Vec2::from_array(viewport))
                .contains(Vec2::new(x, y))
        {
            return None;
        }
        let point = Vec2::new(x, y) - self.code_origin();
        let (cluster, _) = Cluster::from_point_exact(self.layout.as_ref()?, point.x, point.y)?;
        let byte = cluster.text_range().start;
        Some(utf16_at_byte(&self.buffer.display().text, byte))
    }

    pub fn hover_text(&mut self, x: f32, y: f32) -> Option<String> {
        if y >= 0. && y < self.find_panel_height() {
            return self
                .find_hit(x, y)
                .map(|control| match control {
                    FindControl::Status => self.buffer.find_state().status,
                    _ => control.label().into(),
                })
                .filter(|text| !text.is_empty());
        }
        if let Some((_, folded)) = self.gutter_fold_at(x, y - self.find_panel_height()) {
            return Some(if folded { "Unfold" } else { "Fold" }.into());
        }
        let offset = self.display_glyph_offset_at_utf16(x, y - self.find_panel_height())?;
        self.buffer
            .hover_display_utf16(offset)
            .map(|hover| hover.text())
    }

    pub(super) fn layout(&mut self) -> &Layout<Color> {
        let revision = self.buffer.revision();
        if self.layout.is_none() || self.layout_revision != revision {
            let palette = self.palette();
            let inset = (2.0 * self.code_inset()).max(CARET_WIDTH);
            let script = self.is_script();
            let wrap = self.word_wrap();
            let fold_width = if self.gutter.fold_controls {
                FOLD_WIDTH
            } else {
                0.
            };
            self.gutter_width = fold_width;
            if self.gutter.line_numbers {
                let last = self
                    .buffer
                    .gutter_lines()
                    .last()
                    .expect("source line")
                    .number;
                let digits = "0".repeat(last.ilog10() as usize + 1);
                self.gutter_width +=
                    code_layout(&digits, &[], None, palette, self.dark).full_width() + INSET * 2.;
            }
            let width = self.width - self.gutter_width;
            let display = self.buffer.display();
            let layout = |gutter: f32| {
                let width = wrap.then(|| (width - gutter - inset).max(1.0));
                code_layout(
                    &display.text,
                    &display.highlights,
                    width,
                    palette,
                    self.dark,
                )
            };
            self.layout = Some(if script {
                let full_width = layout(0.0);
                if wrap && full_width.height().ceil() > self.height {
                    layout(HOVER_HIT_SIZE)
                } else {
                    full_width
                }
            } else {
                layout(HOVER_HIT_SIZE)
            });
            self.layout_revision = revision;
        }
        self.layout.as_ref().expect("editor layout")
    }

    pub(super) fn scroll_extents(&mut self) -> ([f32; 2], [f32; 2]) {
        let width = self.width;
        let height = self.height;
        let script = self.is_script();
        let wrap = self.word_wrap();
        let inset = 2.0 * self.code_inset();
        let paragraph = self.layout();
        let content_height = if script {
            paragraph.height().ceil()
        } else {
            paragraph.height() + inset
        };
        let content_width = paragraph.full_width() + inset.max(CARET_WIDTH) + self.gutter_width;
        let height_with_horizontal_bar = (height - HOVER_HIT_SIZE).max(0.0);
        let height_without_vertical_bar = if !wrap && content_width > width {
            height_with_horizontal_bar
        } else {
            height
        };
        let viewport_width = if !script || content_height > height_without_vertical_bar {
            (width - HOVER_HIT_SIZE).max(0.0)
        } else {
            width
        };
        // Wrapped lines may have trailing glyph advances beyond the line-break width.
        let content_width = if wrap { viewport_width } else { content_width };
        let viewport_height = if content_width > viewport_width {
            height_with_horizontal_bar
        } else {
            height
        };
        (
            [viewport_width, viewport_height],
            [content_width, content_height],
        )
    }

    pub(super) fn scrollbars(&mut self) -> [Option<Scrollbar>; 2] {
        let (viewport, content) = self.scroll_extents();
        let palette = self.palette();
        [Axis::Horizontal, Axis::Vertical].map(|axis| {
            let (index, width, height) = match axis {
                Axis::Horizontal => (0, viewport[0], self.height),
                Axis::Vertical => (1, self.width, viewport[1]),
            };
            let bar = Scrollbar {
                axis,
                bounds: Rect::from_xywh(0.0, 0.0, width, height),
                content_length: f64::from(content[index]),
                viewport_length: f64::from(viewport[index]),
                value: f64::from(self.scroll[index]),
                color: palette.view_fg,
                outline_color: palette.scrollbar_outline,
                state: ScrollbarState {
                    expansion: self.indicators[index].expansion(),
                    active: self
                        .scroll_press
                        .is_some_and(|(owner, _, _)| owner == index),
                },
            };
            (content[index] > viewport[index]).then_some(bar)
        })
    }

    pub(super) fn reveal_caret(&mut self) {
        if self.height <= 0.0 || self.width <= 0.0 {
            return;
        }
        let caret = self.code_caret_rect();
        let (viewport, _) = self.scroll_extents();
        let inset = self.code_inset();
        self.scroll(
            (caret.right() - viewport[0] + inset).max(0.0)
                + (caret.left() - self.gutter_width - inset).min(0.0),
            (caret.bottom() - viewport[1] + inset).max(0.0) + (caret.top() - inset).min(0.0),
        );
    }

    pub(super) fn completion_at(&mut self, x: f32, y: f32) -> Option<usize> {
        let (bounds, first, _) = self.completion_layout()?;
        bounds
            .contains(Vec2::new(x, y))
            .then(|| first + ((y - bounds.top()) / SUGGESTION_HEIGHT) as usize)
    }

    fn completion_layout(&mut self) -> Option<(Rect, usize, usize)> {
        let (items, selected) = self.buffer.completion()?;
        let len = items.len();
        let caret = self.code_caret_rect();
        let above = caret.top().max(0.0);
        let below = (self.height - caret.bottom()).max(0.0);
        let rows = ((above.max(below) / SUGGESTION_HEIGHT) as usize)
            .clamp(1, MAX_VISIBLE_SUGGESTIONS)
            .min(len);
        let first = selected.saturating_sub(rows - 1).min(len - rows);
        let height = (rows as f32 * SUGGESTION_HEIGHT).min(self.height);
        let width = self.width.clamp(1.0, 240.0);
        let left = caret.left().min((self.width - width).max(0.0));
        let top = if below >= height || below >= above {
            caret.bottom().min((self.height - height).max(0.0))
        } else {
            (caret.top() - height).max(0.0)
        };
        Some((Rect::from_xywh(left, top, width, height), first, rows))
    }
}
