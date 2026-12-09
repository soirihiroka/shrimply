use ika::{
    draw::{self, Corners, FillRule},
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
use shrimply_preview_provider_nori::{PreviewCanvas, Rect, drawing::path_rect};
use shrimply_project_document::caption::markup::{self, Span};
use shrimply_project_document::project::{
    CaptionFont, CaptionItem, HorizontalAlign, ItemAddress, Project, Time, VerticalAlign,
};

const PREVIEW_CAPTION_SAFE_MARGIN: f32 = 24.0;
const PREVIEW_CAPTION_BOTTOM_PADDING: f32 = 24.0;
const PREVIEW_CAPTION_PADDING_X: f32 = 8.0;
const PREVIEW_CAPTION_PADDING_Y: f32 = 3.0;
const PARAGRAPH_LAYOUT_EPSILON: f32 = 1.0;
const CAPTION_SPLIT_CARET_WIDTH: f32 = 2.0;
const CAPTION_SPLIT_CARET_PADDING: f32 = 2.0;

const CAPTION_TEXT_BUDGET: usize = 8 * 1024 * 1024;

struct CaptionLayout {
    paragraph: Layout<()>,
    rendered: String,
    text_pos: Vec2,
    background_rect: Rect,
    scale: f32,
    elapsed_millis: u32,
    vertical: bool,
}

struct CaptionSplit {
    text_byte: usize,
    caret: Rect,
}

#[derive(Clone, Copy)]
pub struct CaptionAppearance {
    pub preview_rect: Rect,
    pub font_size: f32,
    pub background_color: Color<u8>,
    pub bottom_inset: f32,
}

fn caption_paragraph(
    rendered: &str,
    spans: &[Span],
    font: CaptionFont,
    size: f32,
    width: f32,
    align: HorizontalAlign,
) -> Result<(Layout<()>, f32), String> {
    let family = match font {
        CaptionFont::Roboto => "Roboto",
        CaptionFont::MonospaceSerif => "Courier New",
        CaptionFont::Serif => "Times New Roman",
        CaptionFont::MonospaceSans => "Lucida Console",
        CaptionFont::Casual => "Comic Sans MS",
        CaptionFont::Cursive => "Monotype Corsiva",
        CaptionFont::SmallCapitals => "Arial",
    };
    let font = Font::family(family, Font::DEFAULT_FAMILY)?;
    let mut layout = portable::layout(
        &font,
        rendered,
        LayoutOptions {
            size: size.max(1.0),
            width: None,
            overflow_wrap: Some(OverflowWrap::Anywhere),
            max_bytes: CAPTION_TEXT_BUDGET,
        },
        |builder| {
            let mut start = 0;
            for span in spans {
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
    )?;
    let natural = layout.calculate_content_widths().max + PARAGRAPH_LAYOUT_EPSILON;
    let width = natural.min(width).max(1.0);
    layout.set_alignment(
        match align {
            HorizontalAlign::Left => Alignment::Left,
            HorizontalAlign::Center => Alignment::Center,
            HorizontalAlign::Right => Alignment::Right,
        },
        AlignmentOptions::default(),
    );
    layout.break_all_lines(Some(width));
    Ok((layout, width))
}

pub fn draw_captions(
    canvas: &PreviewCanvas,
    project: &Project,
    position: Time,
    appearance: CaptionAppearance,
    split: Option<(&ItemAddress, Vec2, Color)>,
) {
    let active = active_captions(project, position, appearance.background_color);
    draw_active_captions(canvas, &active, position, appearance, split);
}

/// A worker can send only the active immutable cues to its GPU surface, rather
/// than copying the project or accessing the editing model on the draw thread.
pub fn draw_active_captions(
    canvas: &PreviewCanvas,
    active: &[CaptionItem],
    position: Time,
    appearance: CaptionAppearance,
    split: Option<(&ItemAddress, Vec2, Color)>,
) {
    let CaptionAppearance {
        preview_rect,
        font_size,
        bottom_inset,
        ..
    } = appearance;
    if preview_rect.width() <= 1.0 || preview_rect.height() <= 1.0 {
        return;
    }

    let mut bottom_stack = bottom_inset;
    for item in active {
        let automatic_bottom = item.h_align == HorizontalAlign::Center
            && item.v_align == VerticalAlign::Bottom
            && item.position_x == 50
            && item.position_y == 90;
        let layout = caption_layout(
            item,
            position,
            preview_rect,
            font_size,
            automatic_bottom,
            if automatic_bottom { bottom_stack } else { 0.0 },
        );
        let height = layout
            .as_ref()
            .map_or(0.0, |layout| layout.background_rect.height());
        if let Some(layout) = layout {
            let split = split
                .filter(|(address, _, _)| {
                    address.item_id() == item.id && item.start < position && position < item.end
                })
                .and_then(|(_, point, color)| {
                    split_for_layout(item, &layout, point).map(|split| (split, color))
                });
            draw_caption(canvas, item, layout, split);
        }
        if automatic_bottom {
            bottom_stack += height;
        }
    }
}

pub fn split_at_position(
    project: &Project,
    address: &ItemAddress,
    position: Time,
    appearance: CaptionAppearance,
    point: Vec2,
) -> Option<usize> {
    let CaptionAppearance {
        preview_rect,
        font_size,
        background_color,
        bottom_inset,
    } = appearance;
    let selected = project.caption_item(address)?;
    if !(selected.start < position && position < selected.end) {
        return None;
    }
    let mut bottom_stack = bottom_inset;
    for item in active_captions(project, position, background_color) {
        let automatic_bottom = item.h_align == HorizontalAlign::Center
            && item.v_align == VerticalAlign::Bottom
            && item.position_x == 50
            && item.position_y == 90;
        let layout = caption_layout(
            &item,
            position,
            preview_rect,
            font_size,
            automatic_bottom,
            if automatic_bottom { bottom_stack } else { 0.0 },
        );
        if automatic_bottom {
            bottom_stack += layout
                .as_ref()
                .map_or(0.0, |layout| layout.background_rect.height());
        }
        if item.id == address.item_id() {
            return split_for_layout(&item, &layout?, point).map(|split| split.text_byte);
        }
    }
    None
}

pub fn active_captions(
    project: &Project,
    position: Time,
    caption_background_color: Color<u8>,
) -> Vec<CaptionItem> {
    let mut active = project
        .caption_tracks
        .iter()
        .rev()
        .filter(|track| track.enabled)
        .flat_map(|track| &track.items)
        .filter(|item| position >= item.start && position < item.end)
        .cloned()
        .collect::<Vec<_>>();
    active.sort_by_key(|item| {
        (
            if item.layout_enabled {
                item.position_y
            } else {
                90
            },
            item.start,
        )
    });
    active
        .into_iter()
        .map(|mut item| {
            let defaults = (!item.styling_enabled || !item.layout_enabled)
                .then(|| CaptionItem::new(item.start, item.end, item.text.clone()));
            if let Some(defaults) = defaults {
                if !item.styling_enabled {
                    item.text_color = defaults.text_color;
                    item.background_color = caption_background_color;
                    item.edge_color = defaults.edge_color;
                    item.edge_style = defaults.edge_style;
                    item.font = defaults.font;
                    item.font_scale = defaults.font_scale;
                }
                if !item.layout_enabled {
                    item.h_align = defaults.h_align;
                    item.v_align = defaults.v_align;
                    item.position_x = defaults.position_x;
                    item.position_y = defaults.position_y;
                }
            }
            item
        })
        .collect()
}

fn caption_layout(
    item: &CaptionItem,
    playback_position: Time,
    preview_rect: Rect,
    caption_font_size: f32,
    automatic_bottom: bool,
    caption_bottom_inset: f32,
) -> Option<CaptionLayout> {
    if item.text.trim().is_empty() || item.text_color.a == 0 {
        return None;
    }

    let scale = crate::geometry::caption_preview_scale(preview_rect.size());
    let margin = PREVIEW_CAPTION_SAFE_MARGIN * scale;
    let wrap_width = (preview_rect.width() - margin * 2.0).max(1.0);
    // A compact preview shrinks the whole overlay together. Logical pixels keep
    // the same proportions on high-density surfaces without changing cue style.
    let font_size = caption_font_size * scale * f32::from(item.font_scale) / 100.0;
    let elapsed_millis =
        (playback_position.as_nanos_i128() - item.start.as_nanos_i128()).max(0) / 1_000_000;
    let elapsed_millis = elapsed_millis.min(i128::from(u32::MAX)) as u32;
    let mut spans = markup::visible_spans(&item.text, elapsed_millis);
    for span in &mut spans {
        if let Some(ruby) = span.ruby.take() {
            span.text = format!("{}({})", ruby.base, ruby.annotation);
        }
    }
    let vertical = item.writing_direction
        != shrimply_project_document::project::CaptionWritingDirection::Horizontal;
    let mut rendered = markup::plain_text_from_spans(&spans);
    if vertical {
        rendered = rendered
            .chars()
            .flat_map(|character| [character, '\n'])
            .collect();
        spans = vec![Span {
            text: rendered.clone(),
            bold: false,
            italic: false,
            underline: false,
            start_millis: 0,
            ruby: None,
        }];
    }
    let (paragraph, width) = caption_paragraph(
        &rendered,
        &spans,
        item.font,
        font_size,
        wrap_width,
        item.h_align,
    )
    .expect("shape preview caption");
    let text_size = Vec2::new(width, paragraph.height());
    if text_size.x <= 0.0 || text_size.y <= 0.0 {
        return None;
    }
    let text_pos = caption_position(
        item,
        preview_rect,
        margin,
        text_size,
        automatic_bottom,
        caption_bottom_inset,
        scale,
    );
    let background_rect = Rect::from_min_max(
        vec2(
            text_pos.x - PREVIEW_CAPTION_PADDING_X * scale,
            text_pos.y - PREVIEW_CAPTION_PADDING_Y * scale,
        ),
        vec2(
            text_pos.x + text_size.x + PREVIEW_CAPTION_PADDING_X * scale,
            text_pos.y + text_size.y + PREVIEW_CAPTION_PADDING_Y * scale,
        ),
    );
    Some(CaptionLayout {
        paragraph,
        rendered,
        text_pos,
        background_rect,
        scale,
        elapsed_millis,
        vertical,
    })
}

fn draw_caption(
    canvas: &PreviewCanvas,
    item: &CaptionItem,
    layout: CaptionLayout,
    split: Option<(CaptionSplit, Color)>,
) {
    canvas.rect(
        path_rect(layout.background_rect),
        Corners::Round(0.0),
        item.background_color.into(),
    );
    let shaped = portable::outlines(&layout.paragraph, CAPTION_TEXT_BUDGET)
        .expect("outline preview caption");
    let path = draw::outline(&shaped.outline);
    let baseline = portable::first_baseline(&layout.paragraph);
    let paint = |offset: Vec2, color: Color| {
        let origin = layout.text_pos + offset * layout.scale;
        canvas.save();
        canvas.translate(origin + Vec2::Y * baseline);
        canvas.fill(&path, color, FillRule::NonZero);
        canvas.restore();
        for line in layout.paragraph.lines() {
            for item in line.items() {
                let PositionedLayoutItem::GlyphRun(run) = item else {
                    continue;
                };
                let Some(underline) = &run.style().underline else {
                    continue;
                };
                let metrics = run.run().font_metrics();
                let offset = underline.offset.unwrap_or(-metrics.underline_offset);
                let thickness = underline.size.unwrap_or(metrics.underline_size).max(1.0);
                let position = origin + Vec2::new(run.offset(), run.baseline() + offset);
                canvas.rect(
                    path_rect(Rect::from_min_size(
                        position,
                        Vec2::new(run.advance(), thickness),
                    )),
                    Corners::Round(0.0),
                    color,
                );
            }
        }
    };

    use shrimply_project_document::project::CaptionEdgeStyle;
    let offsets: &[Vec2] = match item.edge_style {
        CaptionEdgeStyle::None => &[],
        CaptionEdgeStyle::HardShadow => &[Vec2::splat(2.0)],
        CaptionEdgeStyle::Bevel => &[Vec2::splat(-1.0), Vec2::ONE],
        CaptionEdgeStyle::Glow => &[Vec2::NEG_X, Vec2::X, Vec2::NEG_Y, Vec2::Y],
        CaptionEdgeStyle::SoftShadow => &[Vec2::ONE, Vec2::splat(2.0)],
    };
    for &offset in offsets {
        paint(offset, item.edge_color.into());
    }
    paint(Vec2::ZERO, item.text_color.into());
    if let Some((split, color)) = split {
        canvas.rect(path_rect(split.caret), Corners::Round(0.0), color);
    }
}

fn split_for_layout(
    item: &CaptionItem,
    layout: &CaptionLayout,
    point: Vec2,
) -> Option<CaptionSplit> {
    let local = point - layout.text_pos;
    let hit = Cursor::from_point(&layout.paragraph, local.x, local.y);
    let rendered = &layout.rendered;
    let rendered_byte = hit.index().min(rendered.len());
    let visible_byte = if layout.vertical {
        rendered[..rendered_byte]
            .chars()
            .filter(|character| *character != '\n')
            .map(char::len_utf8)
            .sum()
    } else {
        rendered_byte
    };
    let text_byte = shrimply_project_document::caption::markup::plain_text_byte_at_visible_byte(
        &item.text,
        layout.elapsed_millis,
        visible_byte,
    )?;
    shrimply_project_document::caption::markup::split_at_plain_text_byte(&item.text, text_byte)?;

    let caret = hit.geometry(&layout.paragraph, CAPTION_SPLIT_CARET_WIDTH);
    Some(CaptionSplit {
        text_byte,
        caret: Rect::from_xywh(
            layout.text_pos.x + caret.x0 as f32,
            layout.text_pos.y + caret.y0 as f32 - CAPTION_SPLIT_CARET_PADDING,
            CAPTION_SPLIT_CARET_WIDTH,
            (caret.y1 - caret.y0) as f32 + CAPTION_SPLIT_CARET_PADDING * 2.0,
        ),
    })
}

fn caption_position(
    item: &CaptionItem,
    preview_rect: Rect,
    margin: f32,
    size: Vec2,
    automatic_bottom: bool,
    bottom_inset: f32,
    scale: f32,
) -> Vec2 {
    let anchor_x = preview_rect.left() + preview_rect.width() * f32::from(item.position_x) / 100.0;
    let x = match item.h_align {
        HorizontalAlign::Left => anchor_x,
        HorizontalAlign::Center => anchor_x - size.x / 2.0,
        HorizontalAlign::Right => anchor_x - size.x,
    };
    // Default captions keep overlay padding; explicit layouts use percentage positions.
    let y = if automatic_bottom {
        preview_rect.bottom()
            - PREVIEW_CAPTION_BOTTOM_PADDING * scale
            - PREVIEW_CAPTION_PADDING_Y * scale
            - size.y
            - bottom_inset.max(0.0)
    } else {
        let anchor_y =
            preview_rect.top() + preview_rect.height() * f32::from(item.position_y) / 100.0;
        match item.v_align {
            VerticalAlign::Top => anchor_y,
            VerticalAlign::Middle => anchor_y - size.y / 2.0,
            VerticalAlign::Bottom => anchor_y - size.y,
        }
    };

    let min_x = preview_rect.left() + margin;
    let max_x = (preview_rect.right() - margin - size.x).max(min_x);
    let min_y = preview_rect.top() + margin;
    let max_y = (preview_rect.bottom() - margin - bottom_inset.max(0.0) - size.y).max(min_y);
    vec2(x.clamp(min_x, max_x), y.clamp(min_y, max_y))
}
