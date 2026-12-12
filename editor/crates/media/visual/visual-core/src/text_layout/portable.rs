use super::*;
use panko::Vec2;
pub(super) fn build(key: &Key) -> TextLayout {
    let font_size = f32::from_bits(key.font_size);
    let tracking = f32::from_bits(key.tracking);
    let line_height = f32::from_bits(key.line_height);
    let content = if key.text.is_empty() { " " } else { &key.text };
    use ika_fonts::{
        Font,
        portable::{self, LayoutOptions},
    };
    use parley::{FontWeight, LineHeight, StyleProperty};
    let families: Vec<_> = key
        .font_families
        .iter()
        .map(|family| family.name().to_owned())
        .collect();
    let mut layout = portable::layout(
        &Font::from(families),
        &content,
        LayoutOptions {
            size: font_size,
            width: None,
            overflow_wrap: None,
            max_bytes: usize::MAX,
        },
        |builder| {
            builder.push_default(StyleProperty::FontWeight(FontWeight::new(
                key.font_weight as f32,
            )));
            builder.push_default(StyleProperty::FontStyle(match key.font_style {
                TextFontStyle::Normal => parley::FontStyle::Normal,
                TextFontStyle::Italic => parley::FontStyle::Italic,
                TextFontStyle::Oblique => parley::FontStyle::Oblique(None),
            }));
            builder.push_default(StyleProperty::LetterSpacing(tracking));
            builder.push_default(StyleProperty::LineHeight(LineHeight::FontSizeRelative(
                line_height,
            )));
        },
    )
    .expect("configured browser font");

    layout.set_alignment(
        match key.h_align {
            TextHorizontalAlign::Left => parley::Alignment::Left,
            TextHorizontalAlign::Right => parley::Alignment::Right,
            TextHorizontalAlign::Center => parley::Alignment::Center,
            TextHorizontalAlign::Fill => parley::Alignment::Justify,
        },
        Default::default(),
    );
    let width = layout.calculate_content_widths().max + 0.01;
    layout.break_all_lines(Some(width));
    let outlines = portable::outlines(&layout, usize::MAX).expect("text outlines");
    let origin = Vec2::new(outlines.origin[0] as f32, outlines.origin[1] as f32);
    let path = draw::transform_path(
        draw::outline(&outlines.outline),
        panko::Affine2::from_translation(-origin),
    );
    let subpaths = draw::contours(&path);
    TextLayout {
        revision: NEXT_LAYOUT.fetch_add(1, Ordering::Relaxed),
        mask_units: subpaths
            .iter()
            .map(|p| TextMaskUnit { path: p.clone() })
            .collect(),
        word_subpaths: subpaths.clone(),
        subpaths,
        path,
        size: Vec2::new(layout.width(), layout.height()),
    }
}
