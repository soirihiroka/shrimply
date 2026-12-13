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

const SAFE_MARGIN: f32 = 24.0;
const BOTTOM_PADDING: f32 = 24.0;
const PADDING_X: f32 = 8.0;
const PADDING_Y: f32 = 3.0;
const LAYOUT_EPSILON: f32 = 1.0;
const SPLIT_CARET_WIDTH: f32 = 2.0;
const SPLIT_CARET_PADDING: f32 = 2.0;
const TEXT_BUDGET: usize = 8 * 1024 * 1024;
const CACHE_LIMIT: usize = 32;

#[derive(Clone, Copy)]
pub struct CaptionAppearance {
    pub preview_rect: Rect,
    pub font_size: f32,
    pub background_color: Color<u8>,
    pub bottom_inset: f32,
}

#[derive(Clone, Copy)]
struct Style {
    text_color: Color<u8>,
    bg_color: Color<u8>,
    edge_color: Color<u8>,
    edge_style: CaptionEdgeStyle,
    font: CaptionFont,
    font_scale: u16,
    h_align: HorizontalAlign,
    v_align: VerticalAlign,
    pos: (u8, u8),
}

fn resolve_style(item: &CaptionItem, default_bg: Color<u8>) -> Style {
    let (text_color, bg_color, edge_color, edge_style, font, font_scale) = if item.styling_enabled {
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
            Color::WHITE,
            default_bg,
            Color::from_rgb(34, 34, 34),
            CaptionEdgeStyle::None,
            CaptionFont::Roboto,
            100,
        )
    };
    let (h_align, v_align, pos) = if item.layout_enabled {
        (
            item.h_align,
            item.v_align,
            (item.position_x, item.position_y),
        )
    } else {
        (HorizontalAlign::Center, VerticalAlign::Bottom, (50, 90))
    };
    Style {
        text_color,
        bg_color,
        edge_color,
        edge_style,
        font,
        font_scale,
        h_align,
        v_align,
        pos,
    }
}

#[derive(Clone, Copy, PartialEq)]
struct ShapeKey {
    font: CaptionFont,
    font_size: u32,
    wrap_width: u32,
    align: HorizontalAlign,
    vertical: bool,
    epoch: ika::fonts::FontEpoch,
}

struct CachedShape {
    key: ShapeKey,
    text: String,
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

fn shape_caption(text: &str, elapsed: u32, key: ShapeKey) -> CachedShape {
    let (mut min_step, mut next_step, mut spans) = (0u32, None::<u32>, Vec::<Span>::new());
    for mut span in markup::parse(text) {
        if span.start_millis <= elapsed {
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
    if key.vertical {
        rendered = rendered.chars().flat_map(|c| [c, '\n']).collect();
    }
    let family = match key.font {
        CaptionFont::Roboto => "Roboto",
        CaptionFont::MonospaceSerif => "Courier New",
        CaptionFont::Serif => "Times New Roman",
        CaptionFont::MonospaceSans => "Lucida Console",
        CaptionFont::Casual => "Comic Sans MS",
        CaptionFont::Cursive => "Monotype Corsiva",
        CaptionFont::SmallCapitals => "Arial",
    };
    let font = Font::family(family, Font::DEFAULT_FAMILY).expect("load caption font");
    let style_spans: &[Span] = if key.vertical { &[] } else { &spans };
    let mut paragraph = portable::layout(
        &font,
        &rendered,
        LayoutOptions {
            size: f32::from_bits(key.font_size).max(1.0),
            width: None,
            overflow_wrap: Some(OverflowWrap::Anywhere),
            max_bytes: TEXT_BUDGET,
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
    let width = (paragraph.calculate_content_widths().max + LAYOUT_EPSILON)
        .min(f32::from_bits(key.wrap_width))
        .max(1.0);
    paragraph.set_alignment(
        match key.align {
            HorizontalAlign::Left => Alignment::Left,
            HorizontalAlign::Center => Alignment::Center,
            HorizontalAlign::Right => Alignment::Right,
        },
        AlignmentOptions::default(),
    );
    paragraph.break_all_lines(Some(width));
    let text_size = vec2(width, paragraph.height());
    let path = draw::outline(
        &portable::outlines(&paragraph, TEXT_BUDGET)
            .expect("outline caption")
            .outline,
    );
    let baseline = portable::first_baseline(&paragraph);
    let mut underlines = Vec::new();
    for line in paragraph.lines() {
        for item in line.items() {
            if let PositionedLayoutItem::GlyphRun(run) = item
                && let Some(u) = &run.style().underline
            {
                let m = run.run().font_metrics();
                underlines.push(Rect::from_min_size(
                    vec2(
                        run.offset(),
                        run.baseline() + u.offset.unwrap_or(-m.underline_offset),
                    ),
                    vec2(run.advance(), u.size.unwrap_or(m.underline_size).max(1.0)),
                ));
            }
        }
    }
    CachedShape {
        key,
        text: text.to_owned(),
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
    let rect = appearance.preview_rect;
    if rect.width() <= 1.0 || rect.height() <= 1.0 {
        return;
    }
    let mut active: Vec<_> = project
        .caption_tracks
        .iter()
        .rev()
        .filter(|t| t.enabled)
        .flat_map(|t| &t.items)
        .filter(|i| position >= i.start && position < i.end)
        .map(|i| (i, resolve_style(i, appearance.background_color)))
        .collect();
    if active.is_empty() {
        return;
    }
    active.sort_by_key(|(item, s)| (s.pos.1, item.start));
    let scale = math::caption_preview_scale(rect.size());
    let margin = SAFE_MARGIN * scale;
    let wrap_width = (rect.width() - margin * 2.0).max(1.0);
    let pad = vec2(PADDING_X, PADDING_Y) * scale;
    let mut bottom_stack = appearance.bottom_inset;
    CAPTION_CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        for (item, style) in active {
            if item.text.trim().is_empty() || style.text_color.a == 0 {
                continue;
            }
            let elapsed = ((position.as_nanos_i128() - item.start.as_nanos_i128()).max(0)
                / 1_000_000)
                .min(i128::from(u32::MAX)) as u32;
            let key = ShapeKey {
                font: style.font,
                font_size: (appearance.font_size * scale * f32::from(style.font_scale) / 100.0)
                    .to_bits(),
                wrap_width: wrap_width.to_bits(),
                align: style.h_align,
                vertical: item.writing_direction != CaptionWritingDirection::Horizontal,
                epoch: portable::epoch(),
            };
            if let Some(pos) = cache.iter().position(|e| {
                e.key == key
                    && e.text == item.text
                    && elapsed >= e.min_step
                    && e.next_step.is_none_or(|n| elapsed < n)
            }) {
                cache[..=pos].rotate_right(1);
            } else {
                let entry = shape_caption(&item.text, elapsed, key);
                if cache.len() >= CACHE_LIMIT {
                    cache.pop();
                }
                cache.insert(0, entry);
            }
            let shape = &cache[0];
            if shape.text_size.min_element() <= 0.0 {
                continue;
            }
            let auto_bottom = style.h_align == HorizontalAlign::Center
                && style.v_align == VerticalAlign::Bottom
                && style.pos == (50, 90);
            let inset = if auto_bottom { bottom_stack } else { 0.0 };
            let text_pos = caption_position(
                style,
                rect,
                margin,
                shape.text_size,
                auto_bottom,
                inset,
                scale,
            );
            let bg_rect = Rect::from_min_max(text_pos - pad, text_pos + shape.text_size + pad);
            if auto_bottom {
                bottom_stack += bg_rect.height();
            }
            if style.bg_color.a > 0 {
                canvas.rect(
                    path_rect(bg_rect),
                    Corners::Round(0.0),
                    style.bg_color.into(),
                );
            }
            let paint = |offset: Vec2, color: Color| {
                let origin = text_pos + offset * scale;
                canvas.save();
                canvas.translate(origin + Vec2::Y * shape.baseline);
                canvas.fill(&shape.path, color, FillRule::NonZero);
                canvas.restore();
                for &u in &shape.underlines {
                    canvas.rect(path_rect(u.translated(origin)), Corners::Round(0.0), color);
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
            if let Some((_, point, color)) = split.filter(|(a, _, _)| {
                a.item_id() == item.id && item.start < position && position < item.end
            }) && let Some(caret) = split_caret(item, shape, text_pos, elapsed, point)
            {
                canvas.rect(path_rect(caret), Corners::Round(0.0), color);
            }
        }
    });
}

fn split_caret(
    item: &CaptionItem,
    shape: &CachedShape,
    pos: Vec2,
    elapsed: u32,
    point: Vec2,
) -> Option<Rect> {
    let local = point - pos;
    let hit = Cursor::from_point(&shape.paragraph, local.x, local.y);
    let rendered_byte = hit.index().min(shape.rendered.len());
    let visible_byte = if shape.key.vertical {
        shape.rendered[..rendered_byte]
            .chars()
            .filter(|&c| c != '\n')
            .map(char::len_utf8)
            .sum()
    } else {
        rendered_byte
    };
    let text_byte = markup::plain_text_byte_at_visible_byte(&item.text, elapsed, visible_byte)?;
    markup::split_at_plain_text_byte(&item.text, text_byte)?;
    let c = hit.geometry(&shape.paragraph, SPLIT_CARET_WIDTH);
    Some(Rect::from_xywh(
        pos.x + c.x0 as f32,
        pos.y + c.y0 as f32 - SPLIT_CARET_PADDING,
        SPLIT_CARET_WIDTH,
        (c.y1 - c.y0) as f32 + SPLIT_CARET_PADDING * 2.0,
    ))
}

fn caption_position(
    style: Style,
    rect: Rect,
    margin: f32,
    size: Vec2,
    auto_bottom: bool,
    inset: f32,
    scale: f32,
) -> Vec2 {
    let align_x = match style.h_align {
        HorizontalAlign::Left => 0.0,
        HorizontalAlign::Center => 0.5,
        HorizontalAlign::Right => 1.0,
    };
    let x = rect.left() + rect.width() * f32::from(style.pos.0) / 100.0 - size.x * align_x;
    let y = if auto_bottom {
        rect.bottom() - (BOTTOM_PADDING + PADDING_Y) * scale - size.y - inset.max(0.0)
    } else {
        let align_y = match style.v_align {
            VerticalAlign::Top => 0.0,
            VerticalAlign::Middle => 0.5,
            VerticalAlign::Bottom => 1.0,
        };
        rect.top() + rect.height() * f32::from(style.pos.1) / 100.0 - size.y * align_y
    };
    let min = rect.min + Vec2::splat(margin);
    let max = (rect.max - Vec2::splat(margin) - vec2(0.0, inset.max(0.0)) - size).max(min);
    vec2(x, y).clamp(min, max)
}
