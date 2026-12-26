//! Vector/glyph rendering of asciinema frames onto an Ika GPU canvas.
use super::{Cell, CellColor, CursorStyle, DEFAULT_CELL_ASPECT, Recording, Style};
use crate::{
    draw::{Corners, Rect},
    fonts::{
        Font, FontEpoch,
        portable::{self, epoch, shaping},
        typography::FontStyle,
    },
    gpu::canvas::Canvas,
    portable_text::{PreparedParagraph, TextPaint},
};
use panko::code_theme::{CodePalette, CodeTheme, rgb};
use panko::{Color, Mat3, Vec2};
use shrimply_resource_pipeline::cache::Cache;
use std::{
    cell::RefCell,
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
    rc::Rc,
    sync::Arc,
};

const MAX_GLYPH_BYTES: usize = 8 * 1024 * 1024;
const MAX_RUN_CACHE_ENTRIES: usize = 4096;
const MAX_RUN_CACHE_BYTES: usize = 16 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq)]
struct CellMetrics {
    width: f32,
    height: f32,
    glyph_top: f32,
    glyph_height: f32,
}

#[derive(Clone, Eq, Hash, PartialEq)]
struct MetricsKey {
    font_epoch: FontEpoch,
    font_hash: u64,
    font_size: u32,
    line_height: u32,
}

#[derive(Clone, Eq, Hash, PartialEq)]
struct RunKey {
    font_epoch: FontEpoch,
    font_hash: u64,
    font_size: u32,
    bold: bool,
    italic: bool,
    text: Box<str>,
}

struct CachedRun {
    layout: portable::Paragraph,
    prepared: RefCell<Option<PreparedParagraph>>,
}

thread_local! {
    static METRICS_CACHE: RefCell<Cache<MetricsKey, CellMetrics>> =
        RefCell::new(Cache::new(64 * 1024, 128));
    static RUN_CACHE: RefCell<Cache<RunKey, CachedRun, Rc<CachedRun>>> =
        RefCell::new(Cache::new(MAX_RUN_CACHE_BYTES, MAX_RUN_CACHE_ENTRIES));
}

fn hash_font(font: &Font) -> u64 {
    let mut hasher = DefaultHasher::new();
    match font {
        Font::Family(families) => {
            0u8.hash(&mut hasher);
            families.hash(&mut hasher);
        }
        Font::Asset(bytes) => {
            1u8.hash(&mut hasher);
            bytes.hash(&mut hasher);
        }
    }
    hasher.finish()
}

fn measure_cell(style: &Style) -> CellMetrics {
    let font = style.resolved_font();
    let font_size = style.clamped_font_size();
    let line_height = style.clamped_line_height();
    let key = MetricsKey {
        font_epoch: epoch(),
        font_hash: hash_font(&font),
        font_size: font_size.to_bits(),
        line_height: line_height.to_bits(),
    };
    if let Some(hit) = METRICS_CACHE.with_borrow_mut(|cache| cache.get(&key).map(|v| *v)) {
        return hit;
    }

    let cell_h = (font_size * line_height).max(1.0);
    let measured = shaping::paragraph(
        &font,
        "00000000",
        &shaping::Options::new(f64::from(font_size)),
    );
    let (cell_w, glyph_top, glyph_height) = match measured {
        Ok(layout) => {
            let advance = layout.full_width() / 8.0;
            let width =
                if advance.is_finite() && advance >= font_size * 0.35 && advance <= font_size * 1.2
                {
                    advance
                } else {
                    font_size * DEFAULT_CELL_ASPECT
                };
            let layout_h = layout.height();
            if layout_h.is_finite() && layout_h > 0.0 {
                (width, (cell_h - layout_h) * 0.5, layout_h)
            } else {
                (width, 0.0, cell_h)
            }
        }
        Err(_) => (font_size * DEFAULT_CELL_ASPECT, 0.0, cell_h),
    };
    let metrics = CellMetrics {
        width: cell_w,
        height: cell_h,
        glyph_top,
        glyph_height,
    };
    METRICS_CACHE.with_borrow_mut(|cache| {
        cache.insert(key, Arc::new(metrics), size_of::<CellMetrics>());
    });
    metrics
}

fn grid_natural_size(recording: &Recording, cell: CellMetrics, pad: f32) -> [f32; 2] {
    let (cols, rows) = recording.layout_grid();
    [
        (cols as f32 * cell.width + pad * 2.0).max(1.0),
        (rows as f32 * cell.height + pad * 2.0).max(1.0),
    ]
}

pub fn natural_size(recording: &Recording, style: &Style) -> [f32; 2] {
    grid_natural_size(recording, measure_cell(style), style.clamped_padding())
}

fn resolve_cell_colors(cell: &Cell, palette: &CodePalette) -> (Color, Option<Color>) {
    let fg_rgb = match cell.fg {
        CellColor::Default => palette.fg,
        CellColor::Indexed(mut idx) => {
            if cell.flags.bold && idx < 8 {
                idx += 8;
            }
            palette.indexed(idx)
        }
        CellColor::Rgb(c) => c,
    };
    let bg_opt = match cell.bg {
        CellColor::Default => None,
        CellColor::Indexed(idx) => Some(palette.indexed(idx)),
        CellColor::Rgb(c) => Some(c),
    };

    let (fg_rgb, bg_opt) = if cell.flags.inverse {
        (bg_opt.unwrap_or(palette.bg), Some(fg_rgb))
    } else {
        (fg_rgb, bg_opt)
    };

    let mut fg = rgb(fg_rgb);
    if cell.flags.faint {
        fg = fg.with_alpha(0.55);
    }
    (fg, bg_opt.map(rgb))
}

struct RunContext {
    font: Font,
    font_hash: u64,
    font_epoch: FontEpoch,
    font_size: f32,
}

impl RunContext {
    fn draw(
        &self,
        canvas: &Canvas,
        text: &str,
        pos: Vec2,
        color: Color,
        bold: bool,
        italic: bool,
    ) -> Result<(), String> {
        if text.is_empty() || color.a <= 0.0 {
            return Ok(());
        }
        let key = RunKey {
            font_epoch: self.font_epoch,
            font_hash: self.font_hash,
            font_size: self.font_size.to_bits(),
            bold,
            italic,
            text: text.into(),
        };
        let cached = RUN_CACHE.with_borrow_mut(|cache| -> Result<Rc<CachedRun>, String> {
            if let Some(hit) = cache.get(&key) {
                return Ok(hit);
            }
            let mut opts = shaping::Options::new(f64::from(self.font_size));
            if bold {
                opts.weight = 700;
            }
            if italic {
                opts.style = FontStyle::Italic;
            }
            let layout = shaping::paragraph(&self.font, text, &opts)?;
            let entry = Rc::new(CachedRun {
                layout,
                prepared: RefCell::new(None),
            });
            let bytes = text.len() + 256;
            cache.insert(key, Rc::clone(&entry), bytes);
            Ok(entry)
        })?;

        crate::with_save(canvas, || {
            canvas.concat(Mat3::from_translation(pos));
            PreparedParagraph::draw(
                &cached.layout,
                &cached.prepared,
                canvas,
                color,
                TextPaint::All,
                MAX_GLYPH_BYTES,
            )
        })
    }
}

fn fill_rect(canvas: &Canvas, x0: f32, y0: f32, x1: f32, y1: f32, color: Color) {
    canvas.rect(
        Rect::new([x0, y0].into(), [x1, y1].into()),
        Corners::Round(0.0),
        color,
    );
}

pub fn draw(
    canvas: &Canvas,
    recording: &Recording,
    time_seconds: f64,
    style: &Style,
    bounds: Rect,
    opacity: f32,
) -> Result<(), String> {
    if opacity <= 0.0 || bounds.width() <= 0.0 || bounds.height() <= 0.0 {
        return Ok(());
    }
    let frame = recording.frame_at(time_seconds);
    let palette = match (style.theme, recording.embedded_theme()) {
        (CodeTheme::Auto, Some(palette)) => *palette,
        (theme, _) => CodePalette::for_theme(theme),
    };
    let cell = measure_cell(style);
    let pad = style.clamped_padding();
    let font_size = style.clamped_font_size();
    let [nat_w, nat_h] = grid_natural_size(recording, cell, pad);
    let sx = bounds.width() / nat_w;
    let sy = bounds.height() / nat_h;
    let transform = Mat3::from_translation(Vec2::new(bounds.min.x, bounds.min.y))
        * Mat3::from_scale(Vec2::new(sx, sy));

    let font = style.resolved_font();
    let run_ctx = RunContext {
        font_hash: hash_font(&font),
        font,
        font_epoch: epoch(),
        font_size,
    };
    let cursor_on = style.cursor_visible_at(time_seconds);

    crate::with_opacity(canvas, opacity, || {
        crate::with_save(canvas, || {
            canvas.concat(transform);

            // Terminal background fill.
            fill_rect(canvas, 0.0, 0.0, nat_w, nat_h, palette.bg_color());

            let stroke_h = (font_size * 0.075).max(1.0);
            let underline_y_offset = cell.glyph_top + cell.glyph_height * 0.90;
            let strike_y_offset = cell.glyph_top + cell.glyph_height * 0.52;

            for (row_idx, line) in frame.lines.iter().enumerate() {
                let row_y = pad + row_idx as f32 * cell.height;

                // 1. Coalesced cell background fills.
                let mut col = 0usize;
                let mut bg_run: Option<(usize, usize, Color)> = None;
                for c in line {
                    let w = usize::from(c.width.max(1));
                    let (_, bg) = resolve_cell_colors(c, &palette);
                    match (bg_run, bg) {
                        (Some((start, end, prev)), Some(cur)) if prev == cur && end == col => {
                            bg_run = Some((start, col + w, prev));
                        }
                        (Some((start, end, prev)), next) => {
                            fill_rect(
                                canvas,
                                pad + start as f32 * cell.width,
                                row_y,
                                pad + end as f32 * cell.width,
                                row_y + cell.height,
                                prev,
                            );
                            bg_run = next.map(|color| (col, col + w, color));
                        }
                        (None, Some(cur)) => {
                            bg_run = Some((col, col + w, cur));
                        }
                        (None, None) => {}
                    }
                    col += w;
                }
                if let Some((start, end, color)) = bg_run {
                    fill_rect(
                        canvas,
                        pad + start as f32 * cell.width,
                        row_y,
                        pad + end as f32 * cell.width,
                        row_y + cell.height,
                        color,
                    );
                }

                // 2. Foreground text runs and decorations.
                let mut col = 0usize;
                let mut run_text = String::new();
                let mut run_start_col = 0usize;
                let mut run_style: Option<(Color, bool, bool)> = None;
                let flush_run = |text: &mut String,
                                 start_col: usize,
                                 st: &mut Option<(Color, bool, bool)>|
                 -> Result<(), String> {
                    if let Some((color, bold, italic)) = st.take()
                        && !text.is_empty()
                    {
                        run_ctx.draw(
                            canvas,
                            text,
                            Vec2::new(pad + start_col as f32 * cell.width, row_y + cell.glyph_top),
                            color,
                            bold,
                            italic,
                        )?;
                    }
                    text.clear();
                    Ok(())
                };

                for c in line {
                    let w = usize::from(c.width.max(1));
                    let (fg, _) = resolve_cell_colors(c, &palette);
                    let x0 = pad + col as f32 * cell.width;
                    let x1 = pad + (col + w) as f32 * cell.width;

                    if c.flags.underline {
                        fill_rect(
                            canvas,
                            x0,
                            row_y + underline_y_offset,
                            x1,
                            row_y + underline_y_offset + stroke_h,
                            fg,
                        );
                    }
                    if c.flags.strikethrough {
                        fill_rect(
                            canvas,
                            x0,
                            row_y + strike_y_offset,
                            x1,
                            row_y + strike_y_offset + stroke_h,
                            fg,
                        );
                    }

                    let is_space = c.ch == ' ' || c.ch == '\0';
                    let is_ascii_printable = c.ch.is_ascii_graphic();
                    if is_space {
                        flush_run(&mut run_text, run_start_col, &mut run_style)?;
                    } else if is_ascii_printable && w == 1 {
                        let key = (fg, c.flags.bold, c.flags.italic);
                        if run_style != Some(key) {
                            flush_run(&mut run_text, run_start_col, &mut run_style)?;
                            run_start_col = col;
                            run_style = Some(key);
                        }
                        run_text.push(c.ch);
                    } else {
                        flush_run(&mut run_text, run_start_col, &mut run_style)?;
                        let mut buf = [0u8; 4];
                        let s = c.ch.encode_utf8(&mut buf);
                        run_ctx.draw(
                            canvas,
                            s,
                            Vec2::new(x0, row_y + cell.glyph_top),
                            fg,
                            c.flags.bold,
                            c.flags.italic,
                        )?;
                    }
                    col += w;
                }
                flush_run(&mut run_text, run_start_col, &mut run_style)?;
            }

            // 3. Cursor overlay.
            if cursor_on && let Some((cx, cy)) = frame.cursor {
                let cell_under = frame.lines.get(cy).and_then(|line| {
                    let mut cur_col = 0usize;
                    for c in line {
                        if cur_col == cx {
                            return Some(c);
                        }
                        cur_col += usize::from(c.width.max(1));
                        if cur_col > cx {
                            break;
                        }
                    }
                    None
                });
                let cursor_cells = cell_under.map_or(1, |c| usize::from(c.width.max(1))) as f32;
                let cursor_w = cell.width * cursor_cells;
                let x = pad + cx as f32 * cell.width;
                let y = pad + cy as f32 * cell.height;
                let cursor_color = palette.fg_color();
                match style.cursor_style {
                    CursorStyle::Block => {
                        fill_rect(canvas, x, y, x + cursor_w, y + cell.height, cursor_color);
                        if let Some(cell_under) = cell_under
                            && cell_under.ch != ' '
                            && cell_under.ch != '\0'
                        {
                            let mut buf = [0u8; 4];
                            let s = cell_under.ch.encode_utf8(&mut buf);
                            run_ctx.draw(
                                canvas,
                                s,
                                Vec2::new(x, y + cell.glyph_top),
                                palette.bg_color(),
                                cell_under.flags.bold,
                                cell_under.flags.italic,
                            )?;
                        }
                    }
                    CursorStyle::Bar => {
                        let w = (cell.width * 0.14).max(1.5);
                        fill_rect(canvas, x, y, x + w, y + cell.height, cursor_color);
                    }
                    CursorStyle::Underline => {
                        let h = (cell.height * 0.12).max(1.5);
                        fill_rect(
                            canvas,
                            x,
                            y + cell.height - h,
                            x + cursor_w,
                            y + cell.height,
                            cursor_color,
                        );
                    }
                }
            }

            Ok(())
        })
    })
}
