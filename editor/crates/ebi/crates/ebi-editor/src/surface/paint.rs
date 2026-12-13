use super::Editor;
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

fn box_rect(b: Rect) -> draw::Rect {
    draw::rect([b.left(), b.top(), b.right(), b.bottom()])
}
fn layout_rect(b: BoundingBox) -> Rect {
    Rect::from_min_max(
        Vec2::new(b.x0 as f32, b.y0 as f32),
        Vec2::new(b.x1 as f32, b.y1 as f32),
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
fn caret_box(layout: &Layout<Color>, byte: usize, width: f32) -> Rect {
    layout_rect(Cursor::from_byte_index(layout, byte, Affinity::Downstream).geometry(layout, width))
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
        .map(|(r, _)| layout_rect(r))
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
        layout.lines().find(|l| l.text_range().contains(&offset))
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
        let (top, bottom) = (
            first.metrics().block_min_coord,
            last.metrics().block_max_coord,
        );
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
    for range in highlights.brackets.into_iter().flatten() {
        for rect in range_boxes(layout, display, range.clone()) {
            fill_outline(canvas, rect, 0., theme.accent_bg.alpha_multiply(0.85));
        }
    }
}

fn code_layout(
    source: &str,
    highlights: &[Highlight],
    width: Option<f32>,
    palette: Theme,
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
                            let [r, g, b] = DisplayText::inlay_color(palette.dark);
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

fn label_layout(text: &str, color: Color, palette: Theme) -> Layout<Color> {
    code_layout(
        text,
        &[],
        None,
        Theme {
            view_fg: color,
            ..palette
        },
    )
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
                canvas.fill(&draw::outline(outline), *color, FillRule::NonZero)
            }
            #[cfg(target_arch = "wasm32")]
            portable::GlyphDrawing::Raster(glyph) => canvas.fill(
                &draw::outline(&glyph.fallback_outline()?),
                *color,
                FillRule::NonZero,
            ),
            #[cfg(not(target_arch = "wasm32"))]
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
                    let saved = std::sync::Arc::new(
                        glyph
                            .rasterize(scale, color.to_array())?
                            .map(|r| {
                                bytes = r.pixels.len();
                                Ok::<_, String>(GlyphBitmap {
                                    origin: r.origin,
                                    bitmap: ika::gpu::canvas::Bitmap::from_premultiplied(
                                        r.size, r.pixels,
                                    )?,
                                })
                            })
                            .transpose()?,
                    );
                    cache.insert(key, saved.clone(), bytes);
                    saved
                };
                if let Some(raster) = saved.as_ref() {
                    let [x, y] = glyph.position;
                    let [left, top] = raster.origin.map(|s| s as f32 / scale);
                    let [w, h] = raster.bitmap.size().map(|s| s as f32 / scale);
                    canvas.image(
                        draw::rect([x + left, y + top, x + left + w, y + top + h]),
                        &raster.bitmap,
                        1.,
                    );
                }
            }
        }
        Ok(())
    })
}

fn draw_translated(
    canvas: &Canvas,
    offset: Vec2,
    layout: &Layout<Color>,
    visible_y: Option<[f32; 2]>,
    cache: &mut GlyphCache,
) -> Result<(), String> {
    canvas.save();
    canvas.translate(offset);
    let result = draw_layout(canvas, layout, visible_y, cache);
    canvas.restore();
    result
}

impl Editor {
    pub fn set_caret_alpha(&mut self, alpha: f32) {
        self.caret_alpha = alpha.clamp(0., 1.);
    }
    fn code_inset(&self) -> f32 {
        if self.is_script() { 0.0 } else { INSET }
    }
    fn code_origin(&self) -> Vec2 {
        Vec2::new(self.gutter_width + self.code_inset(), self.code_inset())
            - Vec2::from_array(self.scroll)
    }
    pub fn viewport(&mut self, width: f32, height: f32, dark: bool) {
        self.themed_viewport(width, height, if dark { DARK } else { LIGHT });
    }
    pub fn draw(&mut self, canvas: &Canvas) -> Result<(), String> {
        self.draw_with_inline(canvas, None)
    }

    pub fn themed_viewport(&mut self, width: f32, height: f32, palette: Theme) {
        self.surface_height = height;
        let height = (height - self.find_panel_height()).max(0.);
        let resized = self.width != width || self.height != height;
        if self.width != width || self.palette != palette || (resized && self.is_script()) {
            self.width = width;
            self.palette = palette;
            self.layout = None;
        }
        self.height = height;
        if resized && self.focused() && width > 0.0 && height > 0.0 {
            self.reveal_caret();
        } else {
            self.scroll(0.0, 0.0);
        }
    }

    pub fn prepare_canvas(&mut self, size: [u32; 2], scale: f32, dark: bool) -> Canvas {
        self.viewport(size[0] as f32 / scale, size[1] as f32 / scale, dark);
        let canvas = Canvas::new(size);
        canvas.transform(Affine2::from_scale(Vec2::splat(scale)));
        canvas
    }

    pub fn inline_visible(&mut self, text: &str) -> bool {
        let after = &self.buffer.source()[self.buffer.caret_byte()..];
        if !after.is_empty() && (!after.starts_with(['\r', '\n']) || text.contains('\n')) {
            return false;
        }
        let [width, height] = self.scroll_extents().0;
        let caret = self.code_caret_rect();
        let first = text.lines().next().unwrap_or_default();
        let indent: usize = first
            .chars()
            .take_while(|c| c.is_whitespace())
            .map(|c| if c == '\t' { 4 } else { 1 })
            .sum();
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
        let theme = self.palette;
        if self.code_inset() > 0.0 {
            fill(
                canvas,
                Rect::from_xywh(0., 0., self.width, self.height),
                theme.view_bg,
            );
        }
        let (selection, composition) = (
            self.buffer.selection_utf16(),
            self.buffer.composition_utf16(),
        );
        let (viewport, _) = self.scroll_extents();
        let origin = self.code_origin();
        let caret = (self.focused() && !self.find_focus).then(|| self.code_caret_rect());
        let definition = self
            .hover_pointer
            .filter(|p| p.modifiers.control)
            .and_then(|p| self.display_glyph_offset_at_utf16(p.x, p.y))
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
        let marks: Vec<_> = self
            .buffer
            .presentation()
            .2
            .filter_map(|m| {
                let color = match m.severity {
                    LintSeverity::Error => theme.error,
                    LintSeverity::Warning => theme.warning,
                    LintSeverity::Unused => return None,
                };
                Some((m.range.clone(), color))
            })
            .collect();
        let layout = self.layout.as_ref().expect("editor layout");
        let matches = if self.buffer.find_visible() {
            let visible = {
                let display = self.buffer.display();
                let mut lines = layout.lines().filter(|l| {
                    l.metrics().block_max_coord + origin.y >= 0.
                        && l.metrics().block_min_coord + origin.y <= viewport[1]
                });
                lines.next().map(|first| {
                    let r = first.text_range().start
                        ..lines.next_back().unwrap_or(first).text_range().end;
                    let src = |b: usize| display.source_offset(utf16_at_byte(&display.text, b));
                    src(r.start)..src(r.end)
                })
            };
            visible.map_or_else(Vec::new, |range| self.buffer.find_marks(range).collect())
        } else {
            Vec::new()
        };
        let (display, highlights) = self.buffer.display_context();
        draw_context(canvas, layout, display, highlights, theme);
        if !matches.iter().any(|(r, active)| *active && r == &selection) {
            for rect in range_boxes(layout, display, selection) {
                fill(canvas, rect, theme.accent_bg.alpha_multiply(0.32));
            }
        }
        for (range, active) in matches {
            let color =
                theme
                    .accent_orange_standalone
                    .alpha_multiply(if active { 0.55 } else { 0.26 });
            if range.is_empty() {
                let byte = byte_at_utf16(&display.text, display.offset(range.start, false));
                fill(canvas, caret_box(layout, byte, 2.), color);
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
            .chain(definition.map(|r| (r, theme.accent_blue_standalone)))
            .chain(composition.map(|r| (r, theme.accent_blue_standalone)));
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
                let color = theme.view_fg.alpha_multiply(0.45);
                for (text, offset) in [
                    (first, Vec2::new(caret.left(), caret.top())),
                    (rest, Vec2::new(origin.x, caret.bottom())),
                ] {
                    if !text.is_empty() {
                        let label = label_layout(text, color, theme);
                        inline_drawn = draw_translated(
                            canvas,
                            offset,
                            &label,
                            Some([-offset.y, viewport[1] - offset.y]),
                            &mut self.glyphs,
                        );
                        if inline_drawn.is_err() {
                            break;
                        }
                    }
                }
            }
            fill(
                canvas,
                caret,
                theme.view_fg.alpha_multiply(self.caret_alpha),
            );
        }
        canvas.restore();
        let gutter_drawn = self.draw_gutter(
            canvas,
            origin.y,
            viewport[1],
            theme,
            caret.map(|r| r.center().y),
        );
        canvas.restore();
        drawn?;
        inline_drawn?;
        gutter_drawn?;
        for (bar, indicator) in self.scrollbars().into_iter().zip(&self.indicators) {
            if let Some(bar) = bar {
                nori::scrollbar::draw_indicator(bar, indicator, |shape| canvas.rounded_rect(shape));
            }
        }
        if self.focused()
            && let Some((popup, first, count)) = self.completion_layout()
            && let Some((candidates, selected)) = self.buffer.completion()
        {
            let (corners, bounds) = (Corners::Round(ROUNDING), box_rect(popup));
            canvas.rect(bounds, corners, theme.popover_bg);
            fill_outline(canvas, popup, ROUNDING, theme.sidebar_border);
            canvas.save();
            canvas.clip_rect(bounds, corners);
            let mut result = Ok(());
            for (row, candidate) in candidates[first..first + count].iter().enumerate() {
                let top = popup.top() + row as f32 * SUGGESTION_HEIGHT;
                let fg = if first + row == selected {
                    fill(
                        canvas,
                        Rect::from_xywh(popup.left(), top, popup.width(), SUGGESTION_HEIGHT),
                        theme.accent_bg,
                    );
                    theme.accent_fg
                } else {
                    theme.popover_fg
                };
                let label = label_layout(&candidate.name, fg, theme);
                let pos = Vec2::new(
                    popup.left() + INSET,
                    top + (SUGGESTION_HEIGHT - label.height()) / 2.,
                );
                result = draw_translated(canvas, pos, &label, None, &mut self.glyphs);
                if result.is_err() {
                    break;
                }
            }
            canvas.restore();
            result?;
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
            let m = line.metrics();
            let (top, bottom) = (m.block_min_coord + origin_y, m.block_max_coord + origin_y);
            if bottom <= 0. {
                continue;
            }
            if top >= height {
                break;
            }
            let Ok(index) = rows.binary_search_by_key(&line.text_range().start, |r| r.display_byte)
            else {
                continue;
            };
            let row = rows[index];
            if self.gutter.line_numbers {
                let alpha = if caret_y.is_some_and(|y| (top..bottom).contains(&y)) {
                    0.8
                } else {
                    0.48
                };
                let label = label_layout(
                    &row.number.to_string(),
                    theme.view_fg.alpha_multiply(alpha),
                    theme,
                );
                let baseline = label
                    .lines()
                    .next()
                    .expect("line number layout")
                    .metrics()
                    .baseline;
                draw_translated(
                    canvas,
                    Vec2::new(
                        label_right - label.full_width(),
                        m.baseline + origin_y - baseline,
                    ),
                    &label,
                    None,
                    &mut self.glyphs,
                )?;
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
                let [a, b, c] = offsets.map(|o| (center + Vec2::from_array(o)).to_array().into());
                let mut path = draw::Path::builder();
                path.begin(a);
                path.line_to(b);
                path.line_to(c);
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
        let start = self
            .layout
            .as_ref()
            .expect("editor layout")
            .lines()
            .find(|l| (l.metrics().block_min_coord..l.metrics().block_max_coord).contains(&y))?
            .text_range()
            .start;
        let rows = self.buffer.gutter_lines();
        let row = rows[rows.binary_search_by_key(&start, |r| r.display_byte).ok()?];
        Some((row.number, row.folded?))
    }

    fn find_query_bounds(&self) -> Rect {
        let (_, [x, y, w, h]) = self
            .buffer
            .find_panel(self.width.into())
            .first()
            .copied()
            .unwrap_or((FindControl::Query, [0.; 4]));
        Rect::from_xywh(x as f32, y as f32, w as f32, h as f32)
    }

    fn query_layout(&self, bounds: Rect) -> (Layout<Color>, Vec2) {
        let field = self.buffer.find_input();
        let layout = code_layout(field.map_or("", |f| f.source()), &[], None, self.palette);
        let scroll = (caret_box(&layout, field.map_or(0, |f| f.caret_byte()), CARET_WIDTH).right()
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
        utf16_at_byte(self.buffer.find_input().map_or("", |f| f.source()), byte)
    }

    fn draw_find(&mut self, canvas: &Canvas) -> Result<(), String> {
        let (theme, state, rounded) = (
            self.palette,
            self.buffer.find_state(),
            Corners::Round(ROUNDING),
        );
        fill(
            canvas,
            Rect::from_xywh(0., 0., self.width, self.find_panel_height()),
            theme.popover_bg,
        );
        for (control, [x, y, w, h]) in self.buffer.find_panel(self.width.into()) {
            let bounds = Rect::from_xywh(x as f32, y as f32, w as f32, h as f32);
            if matches!(control, FindControl::Query) {
                canvas.rect(box_rect(bounds), rounded, theme.view_bg);
                let (layout, origin) = self.query_layout(bounds);
                canvas.save();
                canvas.clip_rect(box_rect(bounds), rounded);
                canvas.translate(origin);
                if self.find_focus
                    && self.focused()
                    && let Some(field) = self.buffer.find_input()
                {
                    let anchor = Cursor::from_byte_index(
                        &layout,
                        byte_at_utf16(field.source(), field.anchor_utf16()),
                        Affinity::Downstream,
                    );
                    let caret =
                        Cursor::from_byte_index(&layout, field.caret_byte(), Affinity::Downstream);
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
                        theme.view_fg.alpha_multiply(self.caret_alpha),
                    );
                }
                let result = if state.query.is_empty() {
                    let label =
                        label_layout(control.label(), theme.view_fg.alpha_multiply(0.55), theme);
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
                        .alpha_multiply(if control.enabled(&state) { 1. } else { 0.35 }),
                )
            };
            let label = label_layout(text, color, theme);
            canvas.save();
            canvas.clip_rect(box_rect(bounds), rounded);
            let pos = Vec2::new(
                bounds.left() + ((bounds.width() - label.width()) / 2.).max(0.),
                bounds.top() + (bounds.height() - label.height()) / 2.,
            );
            let result = draw_translated(canvas, pos, &label, None, &mut self.glyphs);
            canvas.restore();
            result?;
        }
        Ok(())
    }

    pub fn caret_rect(&mut self) -> Rect {
        if self.find_focus {
            let (layout, origin) = self.query_layout(self.find_query_bounds());
            caret_box(&layout, self.input().caret_byte(), CARET_WIDTH).translated(origin)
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
        caret_box(
            self.layout.as_ref().expect("editor layout"),
            byte,
            CARET_WIDTH,
        )
        .translated(self.code_origin())
    }

    pub fn offset_at_utf16(&mut self, x: f32, y: f32) -> usize {
        if self.find_focus {
            self.find_offset(x)
        } else {
            self.code_offset_at_utf16(x, y - self.find_panel_height())
        }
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
        Some(utf16_at_byte(
            &self.buffer.display().text,
            cluster.text_range().start,
        ))
    }

    pub fn hover_text(&mut self, x: f32, y: f32) -> Option<String> {
        if y >= 0. && y < self.find_panel_height() {
            return self
                .find_hit(x, y)
                .map(|c| match c {
                    FindControl::Status => self.buffer.find_state().status,
                    _ => c.label().into(),
                })
                .filter(|t| !t.is_empty());
        }
        let local_y = y - self.find_panel_height();
        if let Some((_, folded)) = self.gutter_fold_at(x, local_y) {
            return Some(if folded { "Unfold" } else { "Fold" }.into());
        }
        let offset = self.display_glyph_offset_at_utf16(x, local_y)?;
        self.buffer.hover_display_utf16(offset).map(|h| h.text())
    }

    pub(super) fn layout(&mut self) -> &Layout<Color> {
        let revision = self.buffer.revision();
        if self.layout.is_none() || self.layout_revision != revision {
            let (palette, script, wrap) = (self.palette, self.is_script(), self.word_wrap());
            let inset = (2.0 * self.code_inset()).max(CARET_WIDTH);
            self.gutter_width = if self.gutter.fold_controls {
                FOLD_WIDTH
            } else {
                0.
            };
            if self.gutter.line_numbers {
                let last = self
                    .buffer
                    .gutter_lines()
                    .last()
                    .expect("source line")
                    .number;
                let digits = "0".repeat(last.ilog10() as usize + 1);
                self.gutter_width +=
                    code_layout(&digits, &[], None, palette).full_width() + INSET * 2.;
            }
            let width = self.width - self.gutter_width;
            let display = self.buffer.display();
            let make = |gutter: f32| {
                code_layout(
                    &display.text,
                    &display.highlights,
                    wrap.then(|| (width - gutter - inset).max(1.0)),
                    palette,
                )
            };
            self.layout = Some(if script {
                let full = make(0.0);
                if wrap && full.height().ceil() > self.height {
                    make(HOVER_HIT_SIZE)
                } else {
                    full
                }
            } else {
                make(HOVER_HIT_SIZE)
            });
            self.layout_revision = revision;
        }
        self.layout.as_ref().expect("editor layout")
    }

    pub fn scroll_extents(&mut self) -> ([f32; 2], [f32; 2]) {
        let (width, height, script, wrap, inset) = (
            self.width,
            self.height,
            self.is_script(),
            self.word_wrap(),
            2.0 * self.code_inset(),
        );
        let paragraph = self.layout();
        let content_height = if script {
            paragraph.height().ceil()
        } else {
            paragraph.height() + inset
        };
        let content_width = paragraph.full_width() + inset.max(CARET_WIDTH) + self.gutter_width;
        let h_with_bar = (height - HOVER_HIT_SIZE).max(0.0);
        let h_no_vbar = if !wrap && content_width > width {
            h_with_bar
        } else {
            height
        };
        let vp_w = if !script || content_height > h_no_vbar {
            (width - HOVER_HIT_SIZE).max(0.0)
        } else {
            width
        };
        let content_width = if wrap { vp_w } else { content_width };
        let vp_h = if content_width > vp_w {
            h_with_bar
        } else {
            height
        };
        ([vp_w, vp_h], [content_width, content_height])
    }

    pub(super) fn scrollbars(&mut self) -> [Option<Scrollbar>; 2] {
        let (viewport, content) = self.scroll_extents();
        let palette = self.palette;
        [Axis::Horizontal, Axis::Vertical].map(|axis| {
            let (i, w, h) = match axis {
                Axis::Horizontal => (0, viewport[0], self.height),
                Axis::Vertical => (1, self.width, viewport[1]),
            };
            (content[i] > viewport[i]).then(|| Scrollbar {
                axis,
                layout: Default::default(),
                bounds: Rect::from_xywh(0.0, 0.0, w, h),
                content_length: f64::from(content[i]),
                viewport_length: f64::from(viewport[i]),
                value: f64::from(self.scroll[i]),
                color: palette.view_fg,
                outline_color: palette.scrollbar_outline,
                state: ScrollbarState {
                    expansion: self.indicators[i].expansion(),
                    active: self.scroll_press.is_some_and(|(owner, _, _)| owner == i),
                },
            })
        })
    }

    pub(super) fn reveal_caret(&mut self) {
        if self.height <= 0.0 || self.width <= 0.0 {
            return;
        }
        let caret = self.code_caret_rect();
        let (vp, _) = self.scroll_extents();
        let inset = self.code_inset();
        self.scroll(
            (caret.right() - vp[0] + inset).max(0.0)
                + (caret.left() - self.gutter_width - inset).min(0.0),
            (caret.bottom() - vp[1] + inset).max(0.0) + (caret.top() - inset).min(0.0),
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
        let (len, caret) = (items.len(), self.code_caret_rect());
        let (above, below) = (
            caret.top().max(0.0),
            (self.height - caret.bottom()).max(0.0),
        );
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
