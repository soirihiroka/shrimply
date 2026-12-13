use std::cell::RefCell;

use ika::{
    draw::{self, Corners, FillRule, Path},
    fonts::{
        Font,
        portable::{self, LayoutOptions},
    },
};
use panko::{Color, Vec2, vec2};
use parley::{
    Alignment, AlignmentOptions, FontStyle, FontWeight, Layout, OverflowWrap, PositionedLayoutItem,
    StyleProperty, editing::Cursor,
};
use shrimply_preview_provider_nori::{PreviewCanvas, Rect, drawing::path_rect, math};
use shrimply_project_document::caption::markup::{self, Span};
use shrimply_project_document::project::{
    CaptionEdgeStyle, CaptionFont, CaptionItem, CaptionWritingDirection, HorizontalAlign,
    ItemAddress, Project, Time, VerticalAlign,
};

const PREVIEW_CAPTION_SAFE_MARGIN: f32 = 24.0;
const PREVIEW_CAPTION_BOTTOM_PADDING: f32 = 24.0;
const PREVIEW_CAPTION_PADDING_X: f32 = 8.0;
const PREVIEW_CAPTION_PADDING_Y: f32 = 3.0;
const PARAGRAPH_LAYOUT_EPSILON: f32 = 1.0;
const CAPTION_SPLIT_CARET_WIDTH: f32 = 2.0;
const CAPTION_SPLIT_CARET_PADDING: f32 = 2.0;
const CAPTION_TEXT_BUDGET: usize = 8 * 1024 * 1024;
const CAPTION_CACHE_LIMIT: usize = 32;

#[derive(Clone, Copy)]
pub struct CaptionAppearance {
    pub preview_rect: Rect,
    pub font_size: f32,
    pub background_color: Color<u8>,
    pub bottom_inset: f32,
}

#[derive(Clone, Copy)]
struct CaptionStyle {
    text_color: Color<u8>,
    background_color: Color<u8>,
    edge_color: Color<u8>,
    edge_style: CaptionEdgeStyle,
    font: CaptionFont,
    font_scale: u16,
    h_align: HorizontalAlign,
    v_align: VerticalAlign,
    position_x: u8,
    position_y: u8,
}

impl CaptionStyle {
    fn resolve(item: &CaptionItem, default_bg: Color<u8>) -> Self {
        let (text_color, background_color, edge_color, edge_style, font, font_scale) =
            if item.styling_enabled {
                (
                    item.text_color,
                    item.background_color,
                    item.edge_color,
                    item.edge_style,
                    item.font,
                    item.font_scale,
                )
            } else {
                (
                    Color::<u8>::WHITE,
                    default_bg,
                    Color::<u8>::from_rgb(34, 34, 34),
                    CaptionEdgeStyle::None,
                    CaptionFont::Roboto,
                    100,
                )
            };
        let (h_align, v_align, position_x, position_y) = if item.layout_enabled {
            (item.h_align, item.v_align, item.position_x, item.position_y)
        } else {
            (HorizontalAlign::Center, VerticalAlign::Bottom, 50, 90)
        };
        Self {
            text_color,
            background_color,
            edge_color,
            edge_style,
            font,
            font_scale,
            h_align,
            v_align,
            position_x,
            position_y,
        }
    }
}

struct CachedShape {
    text: String,
    font: CaptionFont,
    font_size_bits: u32,
    wrap_width_bits: u32,
    align: HorizontalAlign,
    vertical: bool,
    min_step: u32,
    next_step: Option<u32>,
    paragraph: Layout<()>,
    rendered: String,
    text_size: Vec2,
    path: Path,
    baseline: f32,
    underlines: Vec<Rect>,
}

thread_local! {
    static CAPTION_CACHE: RefCell<Vec<CachedShape>> = const { RefCell::new(Vec::new()) };
}

fn shape_caption(
    text: &str,
    elapsed_millis: u32,
    font: CaptionFont,
    font_size: f32,
    wrap_width: f32,
    align: HorizontalAlign,
    vertical: bool,
) -> CachedShape {
    let mut min_step = 0u32;
    let mut next_step: Option<u32> = None;
    let mut spans: Vec<Span> = Vec::new();
    for mut span in markup::parse(text) {
        if span.start_millis <= elapsed_millis {
            min_step = min_step.max(span.start_millis);
            if let Some(ruby) = span.ruby.take() {
                span.text = format!("{}({})", ruby.base, ruby.annotation);
            }
            spans.push(span);
        } else {
            next_step = Some(next_step.map_or(span.start_millis, |cur| cur.min(span.start_millis)));
        }
    }
    let mut rendered = markup::plain_text_from_spans(&spans);
    if vertical {
        rendered = rendered.chars().flat_map(|c| [c, '\n']).collect();
    }
    let family = match font {
        CaptionFont::Roboto => "Roboto",
        CaptionFont::MonospaceSerif => "Courier New",
        CaptionFont::Serif => "Times New Roman",
        CaptionFont::MonospaceSans => "Lucida Console",
        CaptionFont::Casual => "Comic Sans MS",
        CaptionFont::Cursive => "Monotype Corsiva",
        CaptionFont::SmallCapitals => "Arial",
    };
    let resolved_font = Font::family(family, Font::DEFAULT_FAMILY).expect("load caption font");
    let style_spans: &[Span] = if vertical { &[] } else { &spans };
    let mut paragraph = portable::layout(
        &resolved_font,
        &rendered,
        LayoutOptions {
            size: font_size.max(1.0),
            width: None,
            overflow_wrap: Some(OverflowWrap::Anywhere),
            max_bytes: CAPTION_TEXT_BUDGET,
        },
        |builder| {
            let mut start = 0;
            for span in style_spans {
                let end = start + span.text.len();
                if span.bold {
                    builder.push(StyleProperty::FontWeight(FontWeight::BOLD), start..end);
                }
                if span.italic {
                    builder.push(StyleProperty::FontStyle(FontStyle::Italic), start..end);
                }
                if span.underline {
                    builder.push(StyleProperty::Underline(true), start..end);
                }
                start = end;
            }
        },
    )
    .expect("shape preview caption");
    let width = (paragraph.calculate_content_widths().max + PARAGRAPH_LAYOUT_EPSILON)
        .min(wrap_width)
        .max(1.0);
    paragraph.set_alignment(
        match align {
            HorizontalAlign::Left => Alignment::Left,
            HorizontalAlign::Center => Alignment::Center,
            HorizontalAlign::Right => Alignment::Right,
        },
        AlignmentOptions::default(),
    );
    paragraph.break_all_lines(Some(width));
    let text_size = vec2(width, paragraph.height());
    let shaped = portable::outlines(&paragraph, CAPTION_TEXT_BUDGET).expect("outline caption");
    let path = draw::outline(&shaped.outline);
    let baseline = portable::first_baseline(&paragraph);
    let mut underlines = Vec::new();
    for line in paragraph.lines() {
        for item in line.items() {
            if let PositionedLayoutItem::GlyphRun(run) = item
                && let Some(underline) = &run.style().underline
            {
                let metrics = run.run().font_metrics();
                let offset = underline.offset.unwrap_or(-metrics.underline_offset);
                let thickness = underline.size.unwrap_or(metrics.underline_size).max(1.0);
                underlines.push(Rect::from_min_size(
                    vec2(run.offset(), run.baseline() + offset),
                    vec2(run.advance(), thickness),
                ));
            }
        }
    }
    CachedShape {
        text: text.to_owned(),
        font,
        font_size_bits: font_size.to_bits(),
        wrap_width_bits: wrap_width.to_bits(),
        align,
        vertical,
        min_step,
        next_step,
        paragraph,
        rendered,
        text_size,
        path,
        baseline,
        underlines,
    }
}

pub fn draw_captions(
    canvas: &PreviewCanvas,
    project: &Project,
    position: Time,
    appearance: CaptionAppearance,
    split: Option<(&ItemAddress, Vec2, Color)>,
) {
    let CaptionAppearance {
        preview_rect,
        font_size: caption_font_size,
        background_color,
        bottom_inset,
    } = appearance;
    if preview_rect.width() <= 1.0 || preview_rect.height() <= 1.0 {
        return;
    }
    let mut active: Vec<(&CaptionItem, CaptionStyle)> = project
        .caption_tracks
        .iter()
        .rev()
        .filter(|track| track.enabled)
        .flat_map(|track| &track.items)
        .filter(|item| position >= item.start && position < item.end)
        .map(|item| (item, CaptionStyle::resolve(item, background_color)))
        .collect();
    if active.is_empty() {
        return;
    }
    active.sort_by_key(|(item, style)| (style.position_y, item.start));
    let scale = math::caption_preview_scale(preview_rect.size());
    let margin = PREVIEW_CAPTION_SAFE_MARGIN * scale;
    let wrap_width = (preview_rect.width() - margin * 2.0).max(1.0);
    let pad = vec2(PREVIEW_CAPTION_PADDING_X, PREVIEW_CAPTION_PADDING_Y) * scale;
    let mut bottom_stack = bottom_inset;
    CAPTION_CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        for (item, style) in active {
            if item.text.trim().is_empty() || style.text_color.a == 0 {
                continue;
            }
            let font_size = caption_font_size * scale * f32::from(style.font_scale) / 100.0;
            let elapsed_millis = ((position.as_nanos_i128() - item.start.as_nanos_i128()).max(0)
                / 1_000_000)
                .min(i128::from(u32::MAX)) as u32;
            let vertical = item.writing_direction != CaptionWritingDirection::Horizontal;
            let font_size_bits = font_size.to_bits();
            let wrap_width_bits = wrap_width.to_bits();
            let index = if let Some(pos) = cache.iter().position(|e| {
                e.text == item.text
                    && e.font == style.font
                    && e.font_size_bits == font_size_bits
                    && e.wrap_width_bits == wrap_width_bits
                    && e.align == style.h_align
                    && e.vertical == vertical
                    && elapsed_millis >= e.min_step
                    && e.next_step.is_none_or(|next| elapsed_millis < next)
            }) {
                cache[..=pos].rotate_right(1);
                0
            } else {
                let entry = shape_caption(
                    &item.text,
                    elapsed_millis,
                    style.font,
                    font_size,
                    wrap_width,
                    style.h_align,
                    vertical,
                );
                if cache.len() >= CAPTION_CACHE_LIMIT {
                    cache.pop();
                }
                cache.insert(0, entry);
                0
            };
            let shape = &cache[index];
            if shape.text_size.min_element() <= 0.0 {
                continue;
            }
            let automatic_bottom = style.h_align == HorizontalAlign::Center
                && style.v_align == VerticalAlign::Bottom
                && style.position_x == 50
                && style.position_y == 90;
            let inset = if automatic_bottom { bottom_stack } else { 0.0 };
            let text_pos = caption_position(
                style,
                preview_rect,
                margin,
                shape.text_size,
                automatic_bottom,
                inset,
                scale,
            );
            let background_rect =
                Rect::from_min_max(text_pos - pad, text_pos + shape.text_size + pad);
            if automatic_bottom {
                bottom_stack += background_rect.height();
            }
            let caret = split
                .filter(|(address, _, _)| {
                    address.item_id() == item.id && item.start < position && position < item.end
                })
                .and_then(|(_, point, color)| {
                    split_caret(item, shape, text_pos, elapsed_millis, point)
                        .map(|rect| (rect, color))
                });
            draw_caption(
                canvas,
                style,
                shape,
                text_pos,
                background_rect,
                scale,
                caret,
            );
        }
    });
}

fn draw_caption(
    canvas: &PreviewCanvas,
    style: CaptionStyle,
    shape: &CachedShape,
    text_pos: Vec2,
    background_rect: Rect,
    scale: f32,
    caret: Option<(Rect, Color)>,
) {
    if style.background_color.a > 0 {
        canvas.rect(
            path_rect(background_rect),
            Corners::Round(0.0),
            style.background_color.into(),
        );
    }
    let paint = |offset: Vec2, color: Color| {
        let origin = text_pos + offset * scale;
        canvas.save();
        canvas.translate(origin + Vec2::Y * shape.baseline);
        canvas.fill(&shape.path, color, FillRule::NonZero);
        canvas.restore();
        for &rect in &shape.underlines {
            canvas.rect(
                path_rect(rect.translated(origin)),
                Corners::Round(0.0),
                color,
            );
        }
    };
    let offsets: &[Vec2] = match style.edge_style {
        CaptionEdgeStyle::None => &[],
        CaptionEdgeStyle::HardShadow => &[Vec2::splat(2.0)],
        CaptionEdgeStyle::Bevel => &[Vec2::splat(-1.0), Vec2::ONE],
        CaptionEdgeStyle::Glow => &[Vec2::NEG_X, Vec2::X, Vec2::NEG_Y, Vec2::Y],
        CaptionEdgeStyle::SoftShadow => &[Vec2::ONE, Vec2::splat(2.0)],
    };
    for &offset in offsets {
        paint(offset, style.edge_color.into());
    }
    paint(Vec2::ZERO, style.text_color.into());
    if let Some((rect, color)) = caret {
        canvas.rect(path_rect(rect), Corners::Round(0.0), color);
    }
}

fn split_caret(
    item: &CaptionItem,
    shape: &CachedShape,
    text_pos: Vec2,
    elapsed_millis: u32,
    point: Vec2,
) -> Option<Rect> {
    let local = point - text_pos;
    let hit = Cursor::from_point(&shape.paragraph, local.x, local.y);
    let rendered_byte = hit.index().min(shape.rendered.len());
    let visible_byte = if shape.vertical {
        shape.rendered[..rendered_byte]
            .chars()
            .filter(|c| *c != '\n')
            .map(char::len_utf8)
            .sum()
    } else {
        rendered_byte
    };
    let text_byte =
        markup::plain_text_byte_at_visible_byte(&item.text, elapsed_millis, visible_byte)?;
    markup::split_at_plain_text_byte(&item.text, text_byte)?;
    let caret = hit.geometry(&shape.paragraph, CAPTION_SPLIT_CARET_WIDTH);
    Some(Rect::from_xywh(
        text_pos.x + caret.x0 as f32,
        text_pos.y + caret.y0 as f32 - CAPTION_SPLIT_CARET_PADDING,
        CAPTION_SPLIT_CARET_WIDTH,
        (caret.y1 - caret.y0) as f32 + CAPTION_SPLIT_CARET_PADDING * 2.0,
    ))
}

fn caption_position(
    style: CaptionStyle,
    preview_rect: Rect,
    margin: f32,
    size: Vec2,
    automatic_bottom: bool,
    bottom_inset: f32,
    scale: f32,
) -> Vec2 {
    let align_x = match style.h_align {
        HorizontalAlign::Left => 0.0,
        HorizontalAlign::Center => 0.5,
        HorizontalAlign::Right => 1.0,
    };
    let x = preview_rect.left() + preview_rect.width() * f32::from(style.position_x) / 100.0
        - size.x * align_x;
    let y = if automatic_bottom {
        preview_rect.bottom()
            - (PREVIEW_CAPTION_BOTTOM_PADDING + PREVIEW_CAPTION_PADDING_Y) * scale
            - size.y
            - bottom_inset.max(0.0)
    } else {
        let align_y = match style.v_align {
            VerticalAlign::Top => 0.0,
            VerticalAlign::Middle => 0.5,
            VerticalAlign::Bottom => 1.0,
        };
        preview_rect.top() + preview_rect.height() * f32::from(style.position_y) / 100.0
            - size.y * align_y
    };
    let min = preview_rect.min + Vec2::splat(margin);
    let max =
        (preview_rect.max - Vec2::splat(margin) - vec2(0.0, bottom_inset.max(0.0)) - size).max(min);
    vec2(x, y).clamp(min, max)
}
