use super::Editor;
use crate::{DisplayText, FindControl, LintSeverity, context::ByteHighlights};
use ebi_core::code::Highlight;
use ika::{
    draw::{self, Corners},
    gpu::canvas::Canvas,
    portable_text::{PreparedParagraph, TextPaint},
};
use ika_fonts::{
    Font,
    portable::{self, LayoutOptions},
};
use nori::surface::ika_rect;
use nori::{
    scrollbar::{Axis, Scrollbar},
    slider,
};
use nori_theme::{Colors as Theme, ResolvedTheme, Theme as _};
use panko::{
    Color, Vec2,
    code_theme::{CodePalette, CodeTheme, rgb},
};
use panko_geometry::Rect;
use parley::{
    Affinity, BoundingBox, Cluster, Layout, LayoutContext, StyleProperty,
    editing::{Cursor, Selection},
    style::OverflowWrap,
};
use std::{cell::RefCell, ops::Range, sync::OnceLock};

const INSET: f32 = 8.0;
const FOLD_WIDTH: f32 = 16.0;

const CARET_WIDTH: f32 = 1.25;

const ROUNDING: f32 = 6.0;
const OUTLINE_BUDGET: usize = 8 * 1024 * 1024;

struct CanvasGuard<'a>(&'a Canvas);
impl Drop for CanvasGuard<'_> {
    fn drop(&mut self) {
        self.0.restore();
    }
}
fn save(
    canvas: &Canvas,
    clip: Option<(draw::Rect, Corners)>,
    offset: Option<Vec2>,
) -> CanvasGuard<'_> {
    canvas.save();
    if let Some((rect, corners)) = clip {
        canvas.clip_rect(rect, corners);
    }
    if let Some(offset) = offset {
        canvas.translate(offset);
    }
    CanvasGuard(canvas)
}

fn layout_rect(b: BoundingBox) -> Rect {
    Rect::from_min_max(
        Vec2::new(b.x0 as f32, b.y0 as f32),
        Vec2::new(b.x1 as f32, b.y1 as f32),
    )
}
fn fill(canvas: &Canvas, bounds: Rect, color: Color) {
    canvas.rect(ika_rect(bounds), Corners::SQUARE, color);
}
fn fill_outline(canvas: &Canvas, bounds: Rect, radius: f32, color: Color) {
    canvas.border(ika_rect(bounds), radius, 1., color);
}
fn caret_box(layout: &Layout<Color>, byte: usize, width: f32) -> Rect {
    layout_rect(Cursor::from_byte_index(layout, byte, Affinity::Downstream).geometry(layout, width))
}
fn byte_boxes(layout: &Layout<Color>, range: Range<usize>) -> impl Iterator<Item = Rect> {
    let a = Cursor::from_byte_index(layout, range.start, Affinity::Downstream);
    let b = Cursor::from_byte_index(layout, range.end, Affinity::Upstream);
    Selection::new(a, b)
        .geometry(layout)
        .into_iter()
        .map(|(r, _)| layout_rect(r))
}
fn range_boxes(
    layout: &Layout<Color>,
    display: &DisplayText,
    range: Range<usize>,
) -> impl Iterator<Item = Rect> {
    byte_boxes(layout, display.range_bytes(range))
}
fn fill_boxes(canvas: &Canvas, boxes: impl Iterator<Item = Rect>, color: Color) {
    for rect in boxes {
        fill(canvas, rect, color);
    }
}

fn draw_context(
    canvas: &Canvas,
    layout: &Layout<Color>,
    display: &DisplayText,
    highlights: ByteHighlights<'_>,
    theme: Theme,
) {
    let line_at = |source| {
        let byte = display.offset_bytes(source, true);
        Cluster::from_byte_index(layout, byte).map(|c| c.line())
    };
    for (index, guide) in highlights.guides.iter().enumerate() {
        let (Some(first), Some(last)) = (line_at(guide.body.start), line_at(guide.body.end - 1))
        else {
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
        fill_boxes(
            canvas,
            range_boxes(layout, display, range.clone()),
            theme.accent_bg.alpha_multiply(0.24),
        );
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
    size: f32,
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
        size,
        width,
        overflow_wrap: width.map(|_| OverflowWrap::Anywhere),
        max_bytes: text.len(),
    };
    LAYOUT
        .with_borrow_mut(|scratch| {
            portable::layout_with(scratch, font, &text, options, |style| {
                style.push_default(StyleProperty::Brush(palette.view_fg));
                style.push_default(StyleProperty::LineHeight(parley::LineHeight::Absolute(
                    (size * 1.4).round(),
                )));
                for span in highlights {
                    // Tree-sitter refines token kinds, e.g. function.method or type.builtin.
                    let color = match span.kind.split('.').next().unwrap() {
                        "keyword" => palette.accent_purple_standalone,
                        "function" | "tag" => palette.accent_blue_standalone,
                        "variable" | "property" => palette.accent_teal_standalone,
                        "type" | "constructor" => palette.accent_pink_standalone,
                        "number" | "constant" | "boolean" => palette.accent_orange_standalone,
                        "string" => palette.accent_green_standalone,
                        "comment" | "inlay" => palette.accent_slate_standalone,
                        "unused" => palette.view_fg.alpha_multiply(0.45),
                        _ => continue,
                    };
                    style.push(StyleProperty::Brush(color), span.start..span.end);
                }
            })
        })
        .expect("shape native editor text")
}

fn label_layout(text: &str, color: Color, palette: Theme, size: f32) -> Layout<Color> {
    code_layout(
        text,
        &[],
        None,
        Theme {
            view_fg: color,
            ..palette
        },
        size,
    )
}

fn draw_layout(
    canvas: &Canvas,
    layout: &Layout<Color>,
    visible_y: Option<[f32; 2]>,
) -> Result<(), String> {
    PreparedParagraph::draw_styled(
        canvas,
        layout,
        &mut Default::default(),
        visible_y,
        OUTLINE_BUDGET,
    )
}

fn draw_label(
    canvas: &Canvas,
    text: &str,
    color: Color,
    theme: Theme,
    size: f32,
    pos: impl FnOnce(&Layout<Color>) -> Vec2,
) -> Result<(), String> {
    let label = label_layout(text, color, theme, size);
    let _g = save(canvas, None, Some(pos(&label)));
    draw_layout(canvas, &label, None)
}

pub(super) struct LineNumber {
    layout: Layout<Color>,
    glyphs: RefCell<Option<PreparedParagraph>>,
    visible: bool,
}

pub struct Signature {
    code_len: usize,
    text: Box<str>,
    width: f32,
    layout: Layout<Color>,
}

impl Signature {
    pub fn size(&self) -> Vec2 {
        Vec2::new(self.layout.full_width().ceil(), self.layout.height().ceil())
    }
    pub fn draw(&self, canvas: &Canvas, bounds: Rect) -> Result<(), String> {
        self.draw_active(canvas, bounds, 0..0, Color::TRANSPARENT, 0.)
    }

    /// Highlight a UTF-8 byte range using the actual shaped parameter geometry.
    pub fn draw_active(
        &self,
        canvas: &Canvas,
        bounds: Rect,
        range: Range<usize>,
        color: Color,
        offset: f32,
    ) -> Result<(), String> {
        let _guard = save(
            canvas,
            Some((ika_rect(bounds), Corners::SQUARE)),
            Some(bounds.min),
        );
        canvas.translate(Vec2::new(0., -offset));
        if !range.is_empty() && self.text.get(range.clone()).is_some() {
            fill_boxes(canvas, byte_boxes(&self.layout, range), color);
        }
        draw_layout(
            canvas,
            &self.layout,
            Some([offset, offset + bounds.height()]),
        )
    }
}

impl Editor {
    /// Reuse the document grammar and current type metrics without editing the buffer.
    pub fn signature(&mut self, text: &str, code_len: usize, width: f32) -> &Signature {
        // A signature, completion documentation and a hover may all be visible.
        if let Some(i) = self
            .signatures
            .iter()
            .position(|s| s.text.as_ref() == text && s.width == width && s.code_len == code_len)
        {
            self.signatures[i..].rotate_left(1);
        } else {
            if self.signatures.len() == 3 {
                self.signatures.remove(0);
            }
            let syntax = self.buffer.syntax(&text[..code_len], "signature");
            let theme = Theme {
                view_fg: self.theme.dropdown_style().foreground,
                ..self.theme.colors
            };
            let layout = code_layout(text, &syntax.highlights, Some(width), theme, self.font_size);
            self.signatures.push(Signature {
                code_len,
                text: text.into(),
                width,
                layout,
            });
        }
        self.signatures.last().unwrap()
    }

    fn vbar_width(&self, overflows: bool) -> f32 {
        if !self.is_script() || overflows {
            slider::hit_size(self.theme.scrollbar_layout())
        } else {
            0.0
        }
    }
    pub(super) fn code_origin(&self) -> Vec2 {
        Vec2::new(self.gutter_width + INSET, INSET)
            - Vec2::from_array(
                self.scroll_axes
                    .each_ref()
                    .map(|a| a.displaced_offset(self.theme.scroll_behavior())),
            )
    }

    pub fn themed_viewport(
        &mut self,
        width: f32,
        height: f32,
        theme: ResolvedTheme,
        font_size: f32,
    ) {
        if self.theme.style != theme.style {
            for axis in &mut self.scroll_axes {
                let offset = axis.offset;
                axis.reset();
                axis.offset = offset;
            }
        }
        let height = height.max(0.);
        let resized = self.width != width || self.height != height;
        let epoch = portable::epoch();
        let restyle = self.theme.code_theme != theme.code_theme
            || self.theme.colors != theme.colors
            || self.font_size != font_size
            || self.font_epoch != epoch;
        let reflow = self.word_wrap()
            && (self.width != width
                || (self.is_script() && self.height != height)
                || self.theme.style != theme.style);
        (self.width, self.height, self.theme, self.font_size) = (width, height, theme, font_size);
        if restyle {
            self.code_colors = theme.colors;
            if theme.code_theme != CodeTheme::Auto {
                let palette = CodePalette::for_theme(theme.code_theme);
                let [_, red, green, yellow, blue, magenta, cyan, ..] = palette.ansi;
                let colors = &mut self.code_colors;
                colors.view_bg = palette.bg_color();
                colors.view_fg = palette.fg_color();
                colors.accent_blue_standalone = rgb(blue);
                colors.accent_green_standalone = rgb(green);
                colors.accent_orange_standalone = rgb(yellow);
                colors.accent_pink_standalone = rgb(red);
                colors.accent_purple_standalone = rgb(magenta);
                colors.accent_teal_standalone = rgb(cyan);
                colors.accent_slate_standalone = colors.view_fg.alpha_multiply(0.65);
                colors.accent_bg = rgb(blue);
                colors.accent_fg = colors.view_bg;
                colors.error = rgb(red);
                colors.warning = rgb(yellow);
            }
            self.font_epoch = epoch;
            self.line_numbers.clear();
            self.signatures.clear();
            self.layout = None;
        } else if reflow && self.layout.is_some() && self.layout_revision == self.buffer.revision()
        {
            self.reflow();
        }
        if resized && self.focused() && width > 0.0 && height > 0.0 {
            self.reveal_caret();
        } else {
            self.scroll(0.0, 0.0);
        }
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
            && caret.left() + (indent + 1) as f32 * self.font_size <= width
            && caret.top() >= 0.
            && caret.bottom() <= height
    }

    pub fn draw(
        &mut self,
        canvas: &Canvas,
        ghost: Option<&str>,
        caret_alpha: f32,
        underlap: f32,
    ) -> Result<bool, String> {
        let animating = self.draw_content(canvas, ghost, caret_alpha, underlap)?;
        if let Some(bounds) = self.find_bounds() {
            let style = self.theme.dropdown_style();
            let corners = Corners::Round(style.radius);
            canvas.rect(ika_rect(bounds), corners, style.surface);
            for &(y, spread, blur, alpha) in style.shadows {
                canvas.offset_shadow(
                    ika_rect(bounds),
                    corners,
                    Vec2::new(0., y),
                    spread,
                    blur,
                    Color::<f32>::BLACK.alpha_multiply(alpha),
                );
            }
            fill_outline(canvas, bounds, style.radius, style.border);
            self.draw_find(canvas, caret_alpha, |bounds, text, color, size| {
                draw_label(canvas, text, color, self.theme.colors, size, |l| {
                    bounds.center() - 0.5 * Vec2::new(l.full_width(), l.height())
                })
            })?;
        }
        Ok(animating)
    }

    /// Hosts that apply scroll stretch draw only the document in that layer.
    pub fn draw_content(
        &mut self,
        canvas: &Canvas,
        ghost: Option<&str>,
        caret_alpha: f32,
        underlap: f32,
    ) -> Result<bool, String> {
        let animating = self.tick();
        self.draw_code(canvas, ghost, caret_alpha, underlap)?;
        Ok(animating)
    }

    fn draw_code(
        &mut self,
        canvas: &Canvas,
        ghost: Option<&str>,
        caret_alpha: f32,
        underlap: f32,
    ) -> Result<(), String> {
        let theme = self.code_colors;
        if !self.is_script() || self.theme.code_theme != CodeTheme::Auto {
            fill(
                canvas,
                Rect::from_xywh(0., -underlap, self.width, self.height + underlap),
                theme.view_bg,
            );
        }
        let composition = self
            .buffer
            .core
            .composition
            .as_ref()
            .map(|c| c.range.clone());
        let (viewport, _) = self.scroll_extents();
        let origin = self.code_origin();
        let caret = (self.focused() && !self.find_focus).then(|| self.code_caret_rect());
        let definition = self
            .hover_pointer
            .filter(|p| p.modifiers.primary())
            .and_then(|p| self.display_glyph_byte_at(p.sample.position.x, p.sample.position.y))
            .and_then(|byte| self.buffer.definition_source_range(byte));
        let vp_guard = save(
            canvas,
            Some((
                draw::rect([0., -underlap, viewport[0], viewport[1]]),
                Corners::SQUARE,
            )),
            None,
        );
        if let Some(caret) = caret {
            fill(
                canvas,
                Rect::from_xywh(0., caret.top(), viewport[0], caret.height()),
                theme
                    .accent_bg
                    .alpha_multiply(if theme.dark { 0.13 } else { 0.065 }),
            );
        }
        if self.gutter_width > 0. {
            fill(
                canvas,
                Rect::from_xywh(0., -underlap, self.gutter_width, viewport[1] + underlap),
                theme.view_fg.alpha_multiply(0.032),
            );
        }
        let code_clip = Rect::from_min_max(
            Vec2::new(self.gutter_width.min(viewport[0]), -underlap),
            Vec2::from_array(viewport),
        );
        let code_guard = save(canvas, Some((ika_rect(code_clip), Corners::SQUARE)), None);
        let origin_guard = save(canvas, None, Some(origin));
        self.buffer.context();
        self.buffer.display();
        let buffer = &self.buffer;
        let display = buffer.display.as_ref().expect("editor display");
        let layout = self.layout.as_ref().expect("editor layout");
        draw_context(canvas, layout, display, buffer.resolve_highlights(), theme);
        let visible = if buffer.find_visible() {
            let mut lines =
                portable::visible_lines(layout, Some([-origin.y, viewport[1] - origin.y]));
            lines.next().map(|first| {
                let (last, len) = (lines.last().unwrap_or(first), display.text.len());
                display.source_byte(first.text_range().start.min(len))
                    ..display.source_byte(last.text_range().end.min(len))
            })
        } else {
            None
        };
        let matches = visible
            .into_iter()
            .flat_map(|range| buffer.find_marks_bytes(range));
        for cursor in buffer.core.selections() {
            let selection = cursor.range();
            if selection.is_empty() || matches.clone().any(|(r, active)| active && r == selection) {
                continue;
            }
            fill_boxes(
                canvas,
                range_boxes(layout, display, selection),
                theme
                    .accent_bg
                    .alpha_multiply(if self.focused() { 0.28 } else { 0.14 }),
            );
        }
        for (range, active) in matches {
            let color =
                theme
                    .accent_orange_standalone
                    .alpha_multiply(if active { 0.55 } else { 0.26 });
            if range.is_empty() {
                fill(
                    canvas,
                    caret_box(layout, display.offset_bytes(range.start, false), 2.),
                    color,
                );
            } else {
                for rect in range_boxes(layout, display, range) {
                    canvas.rect(ika_rect(rect), Corners::Round(2.), color);
                    if active {
                        fill_outline(canvas, rect, 2., theme.accent_orange_standalone);
                    }
                }
            }
        }
        PreparedParagraph::draw_styled(
            canvas,
            layout,
            &mut self.glyphs,
            Some([-origin.y - underlap, viewport[1] - origin.y]),
            OUTLINE_BUDGET,
        )?;
        let visible_code = code_clip.translated(-origin);
        for mark in buffer.cached_diagnostics() {
            let color = match mark.severity {
                LintSeverity::Error => theme.error,
                LintSeverity::Warning => theme.warning,
                LintSeverity::Unused => continue,
            };
            for rect in range_boxes(layout, display, mark.bytes.clone()) {
                if let Some((clip, path)) = super::math::squiggle(rect, visible_code) {
                    let _guard = save(canvas, Some((ika_rect(clip), Corners::SQUARE)), None);
                    canvas.stroke(&path, color, draw::StrokeOptions::default());
                }
            }
        }
        for range in definition.into_iter().chain(composition) {
            for rect in range_boxes(layout, display, range) {
                fill(
                    canvas,
                    Rect::from_xywh(rect.left(), rect.bottom() - 1., rect.width().max(2.), 1.),
                    theme.accent_blue_standalone,
                );
            }
        }
        if caret.is_some() {
            for cursor in &buffer.core.secondary {
                let byte = display.offset_bytes(cursor.caret, false);
                fill(
                    canvas,
                    caret_box(layout, byte, CARET_WIDTH),
                    theme.accent_bg.alpha_multiply(caret_alpha),
                );
            }
        }
        drop(origin_guard);
        if let Some(caret) = caret {
            if let Some(ghost) = ghost {
                let (first, rest) = ghost.split_once('\n').unwrap_or((ghost, ""));
                let color = theme.view_fg.alpha_multiply(0.45);
                for (text, offset) in [
                    (first, Vec2::new(caret.left(), caret.top())),
                    (rest, Vec2::new(origin.x, caret.bottom())),
                ] {
                    if !text.is_empty() {
                        let _g = save(canvas, None, Some(offset));
                        draw_layout(
                            canvas,
                            &label_layout(text, color, theme, self.font_size),
                            Some([-offset.y, viewport[1] - offset.y]),
                        )?;
                    }
                }
            }
            fill(canvas, caret, theme.accent_bg.alpha_multiply(caret_alpha));
        }
        drop(code_guard);
        self.draw_gutter(
            canvas,
            origin.y,
            -underlap..viewport[1],
            theme,
            caret.map(|r| r.center().y),
        )?;
        drop(vp_guard);
        Ok(())
    }

    pub fn draw_indicators(
        &mut self,
        canvas: &Canvas,
        mut redraw_at: impl FnMut(nori::animation::Instant),
    ) -> bool {
        let pointer = self.hover_pointer.map(|p| p.sample.position);
        let mut animating = false;
        for (bar, indicator) in self.scrollbars().into_iter().zip(&mut self.indicators) {
            let frame = indicator.frame(bar, pointer);
            animating |= frame.animating;
            frame.paint(canvas, &self.theme);
            if let Some(at) = indicator.fade_deadline() {
                redraw_at(at);
            }
        }
        animating
    }

    pub fn popup_room(&self, caret: Rect, width: f32) -> Rect {
        let mut room = Rect::from_xywh(0., 0., self.width, self.height);
        if let Some(panel) = self.find_bounds()
            && caret.left() + width > panel.left()
        {
            if self.find_bottom {
                room.max.y = panel.top() - 4.;
            } else {
                room.min.y = panel.bottom() + 4.;
            }
        }
        room
    }

    /// Standalone canvas hosts lack the component tree that draws Nori's menu.
    pub fn draw_completion(&mut self, canvas: &Canvas) -> Result<(), String> {
        let previous = self.completion_popup.take();
        if !self.focused() || self.find_focus || self.buffer.completion().is_none() {
            return Ok(());
        }
        let caret = self.caret_rect();
        const WIDTH: f32 = 240.;
        let mut room = self.popup_room(caret, WIDTH);
        room.min.x = self.gutter_width;
        let (items, selected) = self.buffer.completion().unwrap();
        let row = self.theme.dropdown_style().row_height;
        let layout = super::MenuLayout {
            width: WIDTH,
            row_height: row,
            padding: 0.,
            header: 0.,
            max_rows: 5,
        };
        let Some(menu) = layout
            .place(room, caret, previous, selected, items.len())
            .filter(|_| self.text_bounds().contains(caret.center()))
        else {
            self.buffer.dismiss_completion();
            return Ok(());
        };
        let popup = menu.bounds;
        let theme = self.theme.colors;
        let corners = Corners::Round(ROUNDING);
        let bounds = ika_rect(popup);
        canvas.rect(bounds, corners, theme.popover_bg);
        fill_outline(canvas, popup, ROUNDING, theme.sidebar_border);
        let _guard = save(canvas, Some((bounds, corners)), None);
        for (i, item) in items[menu.visible()].iter().enumerate() {
            let top = popup.top() + i as f32 * row;
            let fg = if menu.first + i == selected {
                fill(
                    canvas,
                    Rect::from_xywh(popup.left(), top, popup.width(), row),
                    theme.accent_bg,
                );
                theme.accent_fg
            } else {
                theme.popover_fg
            };
            draw_label(canvas, &item.name, fg, theme, self.font_size, |l| {
                Vec2::new(popup.left() + INSET, top + (row - l.height()) / 2.)
            })?;
        }
        self.completion_popup = Some(menu);
        Ok(())
    }

    fn draw_gutter(
        &mut self,
        canvas: &Canvas,
        origin_y: f32,
        visible: Range<f32>,
        theme: Theme,
        caret_y: Option<f32>,
    ) -> Result<(), String> {
        if self.gutter_width == 0. {
            return Ok(());
        }
        let label_right = self.gutter_width - FOLD_WIDTH - INSET;
        let layout = self.layout.as_ref().expect("editor layout");
        let rows = self.buffer.gutter_lines();
        for line in portable::visible_lines(
            layout,
            Some([visible.start - origin_y, visible.end - origin_y]),
        ) {
            let m = line.metrics();
            let (top, bottom) = (m.block_min_coord + origin_y, m.block_max_coord + origin_y);
            if bottom <= visible.start {
                continue;
            }
            if top >= visible.end {
                break;
            }
            let Ok(index) = rows.binary_search_by_key(&line.text_range().start, |r| r.display_byte)
            else {
                continue;
            };
            let row = rows[index];
            let color = if caret_y.is_some_and(|y| (top..bottom).contains(&y)) {
                theme.view_fg
            } else {
                theme
                    .view_fg
                    .alpha_multiply(self.theme.palette().dim_opacity)
            };
            let label = self
                .line_numbers
                .entry(row.number)
                .or_insert_with(|| LineNumber {
                    layout: code_layout(&row.number.to_string(), &[], None, theme, self.font_size),
                    glyphs: RefCell::default(),
                    visible: false,
                });
            label.visible = true;
            let baseline = label
                .layout
                .get(0)
                .expect("line number layout")
                .metrics()
                .baseline;
            let offset = Vec2::new(
                label_right - label.layout.full_width(),
                m.baseline + origin_y - baseline,
            );
            {
                let _guard = save(canvas, None, Some(offset));
                PreparedParagraph::draw(
                    &label.layout,
                    &label.glyphs,
                    canvas,
                    color,
                    TextPaint::All,
                    OUTLINE_BUDGET,
                )?;
            }
            if let Some(folded) = row.folded {
                let center = Vec2::new(self.gutter_width - FOLD_WIDTH / 2., (top + bottom) / 2.);
                let offsets = if folded {
                    [[-2., -3.], [1., 0.], [-2., 3.]]
                } else {
                    [[-3., -1.5], [0., 1.5], [3., -1.5]]
                };
                canvas.stroke(
                    &draw::polyline(&offsets.map(|o| center + Vec2::from_array(o)), false),
                    theme.view_fg.alpha_multiply(0.6),
                    draw::stroke_options(1.25),
                );
            }
        }
        self.line_numbers
            .retain(|_, label| std::mem::take(&mut label.visible));
        Ok(())
    }

    pub(super) fn gutter_fold_at(&mut self, x: f32, y: f32) -> Option<(usize, bool)> {
        self.layout();
        if !(self.gutter_width - FOLD_WIDTH..self.gutter_width).contains(&x)
            || !(0.0..self.height).contains(&y)
        {
            return None;
        }
        let y = y - self.code_origin().y;
        let start = portable::visible_lines(self.layout.as_ref()?, Some([y, y]))
            .find(|line| y < line.metrics().block_max_coord)?
            .text_range()
            .start;
        let rows = self.buffer.gutter_lines();
        let row = rows[rows.binary_search_by_key(&start, |r| r.display_byte).ok()?];
        Some((row.number, row.folded?))
    }

    fn find_fields(&self) -> impl Iterator<Item = (bool, Rect)> {
        self.find_panel()
            .into_iter()
            .flat_map(|panel| panel.controls())
            .filter_map(|(c, bounds)| {
                matches!(c, FindControl::Query | FindControl::Replacement)
                    .then_some((c == FindControl::Replacement, bounds))
            })
    }

    fn active_query_layout(&self) -> (Layout<Color>, Vec2) {
        let bounds = self
            .find_fields()
            .find(|(r, _)| *r == self.buffer.find.replace_focus)
            .map_or(Rect::from_xywh(0., 0., 0., 0.), |(_, bounds)| bounds);
        self.query_layout(bounds, self.buffer.find_field())
    }

    fn query_layout(&self, bounds: Rect, field: &crate::TextCore) -> (Layout<Color>, Vec2) {
        let layout = code_layout(
            &field.source,
            &[],
            None,
            self.theme.colors,
            self.font_size.min(bounds.height() * 0.5).max(1.),
        );
        let scroll =
            (caret_box(&layout, field.caret, CARET_WIDTH).right() - (bounds.width() - 10.)).max(0.);
        let origin = Vec2::new(
            bounds.left() + 5. - scroll,
            bounds.top() + (bounds.height() - layout.height()) / 2.,
        );
        (layout, origin)
    }

    pub(super) fn find_offset_byte(&self, x: f32) -> usize {
        let (layout, origin) = self.active_query_layout();
        Cursor::from_point(&layout, (x - origin.x).max(0.), layout.height() / 2.)
            .index()
            .min(self.buffer.find_field().source.len())
    }

    /// Draw controls on the host-provided popover surface, outside scroll effects.
    pub fn draw_find(
        &self,
        canvas: &Canvas,
        caret_alpha: f32,
        label: impl Fn(Rect, &str, Color, f32) -> Result<(), String>,
    ) -> Result<(), String> {
        let Some(panel) = self.find_panel() else {
            return Ok(());
        };
        let theme = self.theme.colors;
        let style = self.theme.dropdown_style();
        let state = self.buffer.find_state();
        let scale = panel.scale;
        let radius = style.row_radius.min(ROUNDING) * scale;
        let rounded = Corners::Round(radius);
        let hover = self
            .hover_pointer
            .and_then(|p| panel.hit(p.sample.position));
        let _clip = save(
            canvas,
            Some((ika_rect(panel.bounds), Corners::Round(style.radius))),
            None,
        );
        for (control, bounds) in panel.controls() {
            let hovered = hover == Some(control) && control.enabled(&state);
            if matches!(control, FindControl::Query | FindControl::Replacement) {
                let replacement = matches!(control, FindControl::Replacement);
                let focused = self.find_focus
                    && self.focused()
                    && self.buffer.find.replace_focus == replacement;
                let invalid = !replacement && state.invalid_pattern;
                let field = if replacement {
                    &self.buffer.find.replacement
                } else {
                    &self.buffer.find.field
                };
                canvas.rect(
                    ika_rect(bounds),
                    rounded,
                    theme.view_bg.alpha_multiply(0.88),
                );
                let (layout, origin) = self.query_layout(bounds, field);
                let guard = save(canvas, Some((ika_rect(bounds), rounded)), Some(origin));
                if focused {
                    let sel = field.selection();
                    if !sel.is_empty() {
                        fill_boxes(
                            canvas,
                            byte_boxes(&layout, sel),
                            theme.accent_bg.alpha_multiply(0.38),
                        );
                    }
                    fill(
                        canvas,
                        caret_box(&layout, field.caret, CARET_WIDTH),
                        theme.view_fg.alpha_multiply(caret_alpha),
                    );
                }
                if field.source.is_empty() {
                    draw_layout(
                        canvas,
                        &label_layout(
                            control.label(),
                            theme.view_fg.alpha_multiply(0.55),
                            theme,
                            self.font_size.min(13. * scale),
                        ),
                        None,
                    )?;
                } else {
                    draw_layout(canvas, &layout, None)?;
                }
                drop(guard);
                let border = if invalid {
                    theme.error
                } else if focused {
                    theme.accent_bg
                } else {
                    style
                        .foreground
                        .alpha_multiply(if hovered { 0.32 } else { 0.15 })
                };
                canvas.border(
                    ika_rect(bounds),
                    radius,
                    if focused { 1.5 } else { 1. },
                    border,
                );
                continue;
            }
            use FindControl::*;
            let selected = control.pressed(&state) == Some(true) && control != ToggleReplace;
            let pressed = self.find_press.is_some_and(|(c, _)| c == control) && hovered;
            if control != Status && (selected || hovered || matches!(control, Replace | ReplaceAll))
            {
                let color = if selected {
                    theme.accent_bg.alpha_multiply(if pressed {
                        0.44
                    } else if hovered {
                        0.32
                    } else {
                        0.21
                    })
                } else {
                    style.foreground.alpha_multiply(if pressed {
                        0.18
                    } else if hovered {
                        0.11
                    } else {
                        0.055
                    })
                };
                canvas.rect(ika_rect(bounds.expand(-scale)), rounded, color);
            }
            let color = if control == Status && (state.invalid_pattern || state.count == 0) {
                theme.error
            } else if selected {
                theme.accent_blue_standalone
            } else {
                style
                    .foreground
                    .alpha_multiply(if !control.enabled(&state) {
                        0.33
                    } else if control == Status {
                        0.72
                    } else {
                        1.
                    })
            };
            let center = bounds.center();
            let stroke = |points: &[Vec2]| {
                canvas.stroke(
                    &draw::polyline(points, false),
                    color,
                    draw::stroke_options(1.5 * scale),
                );
            };
            let x = Vec2::X * (4. * scale);
            let y = Vec2::Y * (4. * scale);
            match control {
                ToggleReplace => {
                    let (axis, tip) = if state.replace_visible {
                        (x, y * 0.5)
                    } else {
                        (y, x * 0.5)
                    };
                    stroke(&[center - axis - tip, center + tip, center + axis - tip]);
                }
                Previous | Next => {
                    let y = if control == Previous { -y } else { y };
                    let end = center + 1.4 * y;
                    stroke(&[center - 1.4 * y, end]);
                    stroke(&[end - x - y, end, end + x - y]);
                }
                Close => {
                    stroke(&[center - x - y, center + x + y]);
                    stroke(&[center + x - y, center - x + y]);
                }
                _ => {
                    let counter;
                    let (text, size) = match control {
                        Status if state.status.len() > 11 && state.count > 0 => {
                            counter = format!("{}/{}", state.current.unwrap_or(0), state.count);
                            (counter.as_str(), 11_f32.min(120. / counter.len() as f32))
                        }
                        Status => (state.short_status(), 11.),
                        ReplaceAll if panel.stacked => ("All", 12.),
                        Replace | ReplaceAll => (control.label(), 12.),
                        _ => (control.symbol(), 13.),
                    };
                    let _clip = save(canvas, Some((ika_rect(bounds), rounded)), None);
                    label(bounds, text, color, size * scale)?;
                    if control == WholeWord {
                        let start = center + 2. * y;
                        stroke(&[start - 2. * x, start + 2. * x]);
                    }
                }
            }
        }
        Ok(())
    }

    pub fn glyph_at(&mut self, x: f32, y: f32) -> Option<usize> {
        self.display_glyph_offset_at_utf16(x, y)
    }

    pub fn input_rect(&mut self, utf16: usize) -> Rect {
        self.input_box(crate::byte_at_utf16(self.input_text(), utf16))
    }

    pub fn caret_rect(&mut self) -> Rect {
        self.input_box(self.active_core().caret)
    }

    fn input_box(&mut self, byte: usize) -> Rect {
        if self.find_focus {
            let (layout, origin) = self.active_query_layout();
            caret_box(&layout, byte, CARET_WIDTH).translated(origin)
        } else {
            self.code_box(byte)
        }
    }

    pub(super) fn code_caret_rect(&mut self) -> Rect {
        self.code_box(self.buffer.core.caret)
    }

    fn code_box(&mut self, caret: usize) -> Rect {
        self.layout();
        let byte = self.buffer.display().offset_bytes(caret, false);
        caret_box(
            self.layout.as_ref().expect("editor layout"),
            byte,
            CARET_WIDTH,
        )
        .translated(self.code_origin())
    }

    pub(super) fn code_offset_at_utf16(&mut self, x: f32, y: f32) -> usize {
        self.layout();
        let point = Vec2::new(x.max(self.gutter_width), y) - self.code_origin();
        let byte = Cursor::from_point(
            self.layout.as_ref().expect("editor layout"),
            point.x.max(0.),
            point.y.max(0.),
        )
        .index();
        let display = self.buffer.display();
        display
            .source_utf16
            .utf16_at_byte(display.source_byte(byte.min(display.text.len())))
    }

    fn display_glyph_byte_at(&mut self, x: f32, y: f32) -> Option<usize> {
        let (viewport, _) = self.scroll_extents();
        if x < self.gutter_width
            || self.over_find(Vec2::new(x, y))
            || !Rect::from_min_size(Vec2::ZERO, Vec2::from_array(viewport))
                .contains(Vec2::new(x, y))
        {
            return None;
        }
        let point = Vec2::new(x, y) - self.code_origin();
        let (cluster, _) = Cluster::from_point_exact(self.layout.as_ref()?, point.x, point.y)?;
        Some(cluster.text_range().start)
    }

    pub(super) fn display_glyph_offset_at_utf16(&mut self, x: f32, y: f32) -> Option<usize> {
        let byte = self.display_glyph_byte_at(x, y)?;
        Some(self.buffer.display().display_utf16.utf16_at_byte(byte))
    }

    pub(super) fn layout(&mut self) -> &Layout<Color> {
        let revision = self.buffer.revision();
        if self.layout.is_none() || self.layout_revision != revision {
            let palette = self.code_colors;
            let last = self
                .buffer
                .gutter_lines()
                .last()
                .expect("source line")
                .number;
            let digits = "0".repeat(last.ilog10() as usize + 1);
            self.gutter_width = self.marker_width
                + FOLD_WIDTH
                + code_layout(&digits, &[], None, palette, self.font_size).full_width()
                + INSET * 2.;
            let width = self.word_wrap().then(|| self.wrap_width(false));
            let display = self.buffer.display();
            self.layout = Some(code_layout(
                &display.text,
                &display.highlights,
                width,
                palette,
                self.font_size,
            ));
            self.fit_scrollbar();
            self.layout_revision = revision;
        }
        self.layout.as_ref().expect("editor layout")
    }

    fn wrap_width(&self, overflow: bool) -> f32 {
        (self.width - self.gutter_width - self.vbar_width(overflow) - 2. * INSET).max(1.)
    }

    fn reflow(&mut self) {
        let width = self.wrap_width(false);
        self.layout
            .as_mut()
            .expect("editor layout")
            .break_all_lines(Some(width));
        self.fit_scrollbar();
    }

    fn fit_scrollbar(&mut self) {
        self.glyphs = Default::default();
        if self.is_script() && self.word_wrap() {
            let width = self.wrap_width(true);
            let layout = self.layout.as_mut().expect("editor layout");
            if layout.height().ceil() + 2. * INSET > self.height {
                layout.break_all_lines(Some(width));
            }
        }
    }

    pub fn scroll_extents(&mut self) -> ([f32; 2], [f32; 2]) {
        let (width, height, wrap, inset) = (self.width, self.height, self.word_wrap(), 2.0 * INSET);
        let paragraph = self.layout();
        let content_height = paragraph.height().ceil() + inset;
        let content_width = paragraph.full_width() + inset + self.gutter_width;
        let h_with_bar = (height - slider::hit_size(self.theme.scrollbar_layout())).max(0.0);
        let h_no_vbar = if !wrap && content_width > width {
            h_with_bar
        } else {
            height
        };
        let vp_w = (width - self.vbar_width(content_height > h_no_vbar)).max(0.0);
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
        [Axis::Horizontal, Axis::Vertical].map(|axis| {
            let (i, w, h) = match axis {
                Axis::Horizontal => (0, viewport[0], self.height),
                Axis::Vertical => (1, self.width, viewport[1]),
            };
            (content[i] > viewport[i]).then(|| Scrollbar {
                axis,
                layout: self.theme.scrollbar_layout(),
                bounds: Rect::from_xywh(0.0, 0.0, w, h),
                content_length: f64::from(content[i]),
                viewport_length: f64::from(viewport[i]),
                value: f64::from(self.scroll_axes[i].offset),
                state: slider::idle_state(),
            })
        })
    }

    pub fn reveal_caret(&mut self) {
        if self.height <= 0.0 || self.width <= 0.0 {
            return;
        }
        let caret = self.code_caret_rect();
        let (vp, _) = self.scroll_extents();
        self.scroll(
            (caret.right() - vp[0] + INSET).max(0.0)
                + (caret.left() - self.gutter_width - INSET).min(0.0),
            (caret.bottom() - vp[1] + INSET).max(0.0) + (caret.top() - INSET).min(0.0),
        );
        // Keep the selected match visible without changing text layout or
        // translating the document on every open/close of the widget.
        if let Some(panel) = self.find_bounds() {
            let range = self
                .buffer
                .find
                .active_match()
                .filter(|r| *r == self.buffer.core.selection());
            if self.find_focus && range.is_none() {
                return;
            }
            let caret = self.code_caret_rect();
            let other = panel.translated(Vec2::new(0., self.height - 2. * panel.center().y));
            let overlaps = |bounds: Rect, rect: Rect| {
                rect.min.cmplt(bounds.max).all() && bounds.min.cmplt(rect.max).all()
            };
            let mut covered = overlaps(panel, caret);
            let mut alternate_covered = overlaps(other, caret);
            if let Some(range) = range {
                let origin = self.code_origin();
                let layout = self.layout.as_ref().expect("editor layout");
                for rect in range_boxes(layout, self.buffer.display(), range) {
                    let rect = rect.translated(origin);
                    covered |= overlaps(panel, rect);
                    alternate_covered |= overlaps(other, rect);
                }
            }
            // Stay put between Next/Previous clicks unless the match
            // would be covered and the other corner is free.
            if covered && !alternate_covered {
                self.find_bottom = !self.find_bottom;
            }
        }
    }

    pub fn text_cursor(&mut self, point: Vec2) -> bool {
        if self.scroll_press.is_some() {
            return false;
        }
        if self.over_find(point) {
            return self.find_fields().any(|(_, bounds)| bounds.contains(point));
        }
        if self
            .completion_popup
            .is_some_and(|menu| menu.bounds.contains(point))
        {
            return false;
        }
        let [left, _, right, bottom] = self.selection_viewport();
        (left..right).contains(&point.x) && point.y >= 0. && point.y < bottom
    }

    pub fn source_glyph(&mut self, point: Vec2) -> Option<usize> {
        let byte = self.display_glyph_byte_at(point.x, point.y)?;
        self.buffer.display().glyph_source_byte(byte)
    }

    /// Reserve a stable lane before the line numbers for host-provided markers.
    pub fn set_marker_width(&mut self, width: f32) {
        if self.marker_width != width {
            self.marker_width = width;
            self.layout = None;
        }
    }

    pub fn text_bounds(&self) -> Rect {
        Rect::from_min_max(
            Vec2::new(self.gutter_width, 0.),
            Vec2::new(self.width, self.height),
        )
    }
}
