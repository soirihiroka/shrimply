//! Unified pure-Rust shaping pipeline for editor 2D text, 3D text, and SVG text.
use super::{
    LayoutOptions, Paragraph, Pen, ShapedParagraph, epoch, first_baseline, glyph_runs, layout,
    parley_style, parse_face, vertical,
};
use crate::{
    Font, FontEpoch, ShapedText, TextSegment,
    typography::{FontStyle, InlineStyle},
};
use parley::{
    Alignment, FontVariations, FontWeight, LineHeight, StyleProperty, style::OverflowWrap,
};
use shrimply_resource_pipeline::cache::Cache;
use skrifa::{
    MetadataProvider,
    instance::{LocationRef, NormalizedCoord, Size},
};
use std::{
    borrow::Cow,
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
    sync::{Arc, Mutex, OnceLock},
};

pub const MAX_TEXT_BYTES: usize = 1_048_576;
const MAX_SHAPED_BYTES: usize = 64 * 1024 * 1024;
const MAX_SHAPED_ENTRIES: usize = 4096;

#[derive(Clone, Debug)]
pub struct Options {
    pub size: f64,
    pub weight: i32,
    pub style: FontStyle,
    pub variations: Vec<(String, f32)>,
    pub inline_styles: Arc<[InlineStyle]>,
    pub vertical: bool,
    pub alignment: Alignment,
    pub tracking: f64,
    pub word_spacing: f64,
    pub line_spacing: f64,
    pub width: Option<f64>,
    pub overflow_wrap: Option<OverflowWrap>,
}

impl Options {
    pub fn new(size: f64) -> Self {
        Self {
            size,
            weight: 400,
            style: FontStyle::Normal,
            variations: Vec::new(),
            inline_styles: Arc::default(),
            vertical: false,
            alignment: Alignment::Left,
            tracking: 0.,
            word_spacing: 0.,
            line_spacing: 1.,
            width: None,
            overflow_wrap: None,
        }
    }
}

/// One visually ordered glyph outline from a shaped Parley layout. `cluster` is a UTF-8 byte offset.
pub struct GlyphOutline {
    pub cluster: usize,
    pub position: [f64; 2],
    pub advance: f64,
    pub outline: Vec<TextSegment>,
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum FontKey {
    Asset([u8; 32]),
    Family(Arc<[String]>),
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    font: FontKey,
    epoch: Option<FontEpoch>,
    text_hash: u64,
    text: Arc<str>,
    size: u64,
    weight: i32,
    style: FontStyle,
    variations: Arc<[(String, u32)]>,
    inline_styles: Arc<[InlineStyle]>,
    vertical: bool,
    alignment: u8,
    tracking: u64,
    word_spacing: u64,
    line_spacing: u64,
    width: Option<u64>,
    wrap: u8,
}

fn alignment_tag(alignment: Alignment) -> u8 {
    match alignment {
        Alignment::Start => 0,
        Alignment::End => 1,
        Alignment::Left => 2,
        Alignment::Center => 3,
        Alignment::Right => 4,
        Alignment::Justify => 5,
    }
}

fn wrap_tag(wrap: Option<OverflowWrap>) -> u8 {
    match wrap {
        None => 0,
        Some(OverflowWrap::Normal) => 1,
        Some(OverflowWrap::Anywhere) => 2,
        Some(OverflowWrap::BreakWord) => 3,
    }
}

fn validate_options(options: &Options) -> Result<(), String> {
    if !options.size.is_finite() || options.size <= 0. || options.size > f64::from(f32::MAX) {
        return Err("font size must be finite and positive".into());
    }
    if !(options.tracking as f32).is_finite() || !(options.word_spacing as f32).is_finite() {
        return Err("letter and word spacing must be finite".into());
    }
    if !options.line_spacing.is_finite()
        || options.line_spacing <= 0.
        || options.line_spacing > 1000.
    {
        return Err("line spacing is outside supported layout range".into());
    }
    if options
        .width
        .is_some_and(|w| !w.is_finite() || w < 0. || w > f64::from(f32::MAX))
    {
        return Err("wrapping width is outside supported layout range".into());
    }
    Ok(())
}

pub fn apply_styles(
    builder: &mut parley::RangedBuilder<'_, ()>,
    text: &str,
    styles: &[InlineStyle],
) {
    for style in styles {
        let range = &style.range;
        if range.is_empty() || text.get(range.clone()).is_none() {
            continue;
        }
        if style.bold {
            builder.push(StyleProperty::FontWeight(FontWeight::BOLD), range.clone());
        }
        if style.italic {
            builder.push(
                StyleProperty::FontStyle(parley::FontStyle::Italic),
                range.clone(),
            );
        }
        if style.underline {
            builder.push(StyleProperty::Underline(true), range.clone());
        }
    }
}

/// Build a Parley paragraph with full typography options (weight, slant, variable axes, tracking, line spacing, alignment).
pub fn paragraph(font: &Font, text: &str, options: &Options) -> Result<Paragraph, String> {
    validate_options(options)?;
    if text.len() > MAX_TEXT_BYTES {
        return Err("text content exceeds its byte budget".into());
    }
    let variations_css = (!options.variations.is_empty()).then(|| {
        options
            .variations
            .iter()
            .filter(|(tag, val)| tag.len() == 4 && val.is_finite())
            .map(|(tag, val)| format!("'{tag}' {val}"))
            .collect::<Vec<_>>()
            .join(", ")
    });
    let mut para = layout(
        font,
        text,
        LayoutOptions {
            size: options.size as f32,
            width: options.width.map(|w| w as f32),
            overflow_wrap: options.overflow_wrap,
            max_bytes: MAX_TEXT_BYTES,
        },
        |builder| {
            builder.push_default(StyleProperty::FontWeight(FontWeight::new(
                options.weight.clamp(1, 1000) as f32,
            )));
            builder.push_default(StyleProperty::FontStyle(parley_style(options.style)));
            apply_styles(builder, text, &options.inline_styles);
            if options.tracking != 0. {
                builder.push_default(StyleProperty::LetterSpacing(options.tracking as f32));
            }
            if options.word_spacing != 0. {
                builder.push_default(StyleProperty::WordSpacing(options.word_spacing as f32));
            }
            if (options.line_spacing - 1.).abs() > f64::EPSILON {
                builder.push_default(StyleProperty::LineHeight(LineHeight::FontSizeRelative(
                    options.line_spacing as f32,
                )));
            }
            if let Some(css) = &variations_css
                && !css.is_empty()
            {
                builder.push_default(StyleProperty::FontVariations(FontVariations::Source(
                    Cow::Borrowed(css),
                )));
            }
        },
    )?;
    if options.alignment != Alignment::Left || options.width.is_some() {
        let width = options
            .width
            .map(|w| w as f32)
            .unwrap_or_else(|| para.calculate_content_widths().max + 0.01);
        para.set_alignment(options.alignment, Default::default());
        para.break_all_lines(Some(width));
    }
    Ok(para)
}

/// Shape a horizontal (Parley) or native vertical (HarfRust) paragraph.
pub fn shaped_paragraph(
    font: &Font,
    text: &str,
    options: &Options,
) -> Result<ShapedParagraph, String> {
    validate_options(options)?;
    if text.len() > MAX_TEXT_BYTES {
        return Err("text content exceeds its byte budget".into());
    }
    if options.vertical {
        vertical::shape_vertical(font, text, options).map(ShapedParagraph::Vertical)
    } else {
        paragraph(font, text, options).map(ShapedParagraph::Horizontal)
    }
}

/// Shape text into cached immutable outlines shared across render threads.
pub fn shape(font: &Font, text: &str, options: &Options) -> Result<Arc<ShapedText>, String> {
    validate_options(options)?;
    if text.len() > MAX_TEXT_BYTES {
        return Err("text content exceeds its byte budget".into());
    }
    font.validate()?;
    let font_key = match font {
        Font::Asset(bytes) => {
            FontKey::Asset(shrimply_resource_pipeline::fingerprint::digest_bytes(bytes))
        }
        Font::Family(families) => FontKey::Family(families.clone()),
    };
    let epoch = Some(epoch());
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    let key = Key {
        font: font_key,
        epoch,
        text_hash: hasher.finish(),
        text: Arc::from(text),
        size: options.size.to_bits(),
        weight: options.weight,
        style: options.style,
        inline_styles: options.inline_styles.clone(),
        variations: options
            .variations
            .iter()
            .map(|(t, v)| (t.clone(), v.to_bits()))
            .collect(),
        vertical: options.vertical,
        alignment: alignment_tag(options.alignment),
        tracking: options.tracking.to_bits(),
        word_spacing: options.word_spacing.to_bits(),
        line_spacing: options.line_spacing.to_bits(),
        width: options.width.map(f64::to_bits),
        wrap: wrap_tag(options.overflow_wrap),
    };
    static CACHE: OnceLock<Mutex<Cache<Key, ShapedText>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(Cache::new(MAX_SHAPED_BYTES, MAX_SHAPED_ENTRIES)));
    if let Some(hit) = cache.lock().expect("shaped text cache poisoned").get(&key) {
        return Ok(hit);
    }

    let para = shaped_paragraph(font, text, options)?;
    let shaped = Arc::new(extract_shaped(&para)?);
    let bytes = size_of::<ShapedText>()
        + std::mem::size_of_val(key.inline_styles.as_ref())
        + shaped.outline.len() * size_of::<TextSegment>();
    cache
        .lock()
        .expect("shaped text cache poisoned")
        .insert(key, shaped.clone(), bytes);
    Ok(shaped)
}

#[allow(clippy::too_many_arguments)]
fn draw_shaped_glyph(
    face: &skrifa::FontRef<'_>,
    glyph_id: u32,
    position: [f64; 2],
    font_size: f32,
    skew: f32,
    embolden: bool,
    coords: &[NormalizedCoord],
    pen: &mut Pen,
    missing_glyphs: &mut i32,
    color_glyphs: &mut bool,
) -> Result<(), String> {
    let size = Size::new(font_size);
    let id = glyph_id.into();
    if glyph_id == 0 {
        *missing_glyphs += 1;
    }
    if face.color_glyphs().get(id).is_some()
        || face.bitmap_strikes().glyph_for_size(size, id).is_some()
    {
        *color_glyphs = true;
    }
    if let Some(outline) = face.outline_glyphs().get(id) {
        pen.offset = position;
        pen.skew = skew;
        pen.draw(&outline, size, LocationRef::new(coords), "glyph outline")?;
        if embolden {
            pen.offset[0] += f64::from(font_size) / 24.;
            pen.draw(
                &outline,
                size,
                LocationRef::new(coords),
                "bold glyph outline",
            )?;
        }
    }
    Ok(())
}

fn extract_shaped(shaped: &ShapedParagraph) -> Result<ShapedText, String> {
    let mut missing_glyphs = 0i32;
    let mut color_glyphs = false;
    let (mut pen, advance, origin) = match shaped {
        ShapedParagraph::Horizontal(para) => {
            let baseline = first_baseline(para);
            let advance = f64::from(para.full_width());
            let height = f64::from(para.height());
            let mut pen = Pen {
                bounds: [
                    0.,
                    f64::from(-baseline),
                    advance,
                    height - f64::from(baseline),
                ],
                ..Pen::default()
            };
            for glyphs in glyph_runs(para, None) {
                let run = glyphs.run();
                let face = parse_face(run.font())?;
                let synthesis = run.synthesis();
                let skew = synthesis.skew().map_or(0., |a| a.to_radians().tan());
                let embolden = synthesis.embolden();
                let coords: Vec<NormalizedCoord> = run
                    .normalized_coords()
                    .iter()
                    .map(|c| NormalizedCoord::from_bits(c.to_bits()))
                    .collect();
                for glyph in glyphs.positioned_glyphs() {
                    draw_shaped_glyph(
                        &face,
                        glyph.id,
                        [f64::from(glyph.x), f64::from(glyph.y - baseline)],
                        run.font_size(),
                        skew,
                        embolden,
                        &coords,
                        &mut pen,
                        &mut missing_glyphs,
                        &mut color_glyphs,
                    )?;
                }
            }
            (pen, advance, [0., f64::from(-baseline)])
        }
        ShapedParagraph::Vertical(vlayout) => {
            let advance = f64::from(vlayout.height);
            let mut pen = Pen {
                bounds: [0., 0., f64::from(vlayout.width), advance],
                ..Pen::default()
            };
            let mut cached: Option<(u64, u32, skrifa::FontRef<'_>)> = None;
            for glyph in &vlayout.glyphs {
                let font_id = glyph.font.data.id();
                let face_index = glyph.font.index;
                let face = match &cached {
                    Some((id, idx, f)) if *id == font_id && *idx == face_index => f,
                    _ => {
                        let parsed = parse_face(&glyph.font)?;
                        &cached.insert((font_id, face_index, parsed)).2
                    }
                };
                draw_shaped_glyph(
                    face,
                    glyph.id,
                    [f64::from(glyph.position[0]), f64::from(glyph.position[1])],
                    glyph.size,
                    glyph.skew,
                    glyph.embolden,
                    &glyph.coords,
                    &mut pen,
                    &mut missing_glyphs,
                    &mut color_glyphs,
                )?;
            }
            (pen, advance, [0., 0.])
        }
    };
    Ok(ShapedText {
        bounds: pen.bounds,
        outline: Arc::new(std::mem::take(&mut pen.outline)),
        advance,
        origin,
        missing_glyphs,
        color_glyphs,
    })
}

/// Extract per-glyph outlines with UTF-8 cluster offsets and advances (e.g. for SVG textPath).
pub fn glyph_outlines(
    font: &Font,
    text: &str,
    options: &Options,
) -> Result<(Vec<GlyphOutline>, f64), String> {
    let para = paragraph(font, text, options)?;
    let baseline = first_baseline(&para);
    let total_advance = f64::from(para.full_width());
    let mut result = Vec::new();
    for glyphs in glyph_runs(&para, None) {
        let run = glyphs.run();
        let face = parse_face(run.font())?;
        let outlines = face.outline_glyphs();
        let size = Size::new(run.font_size());
        let colors = face.color_glyphs();
        let bitmaps = face.bitmap_strikes();
        let synthesis = run.synthesis();
        let skew = synthesis.skew().map_or(0., |a| a.to_radians().tan());
        let embolden = synthesis.embolden();
        let coords: Vec<NormalizedCoord> = run
            .normalized_coords()
            .iter()
            .map(|c| NormalizedCoord::from_bits(c.to_bits()))
            .collect();
        let mut cursor_x = glyphs.offset();
        let run_baseline = glyphs.baseline();
        for cluster in run.visual_clusters() {
            let byte_offset = cluster.text_range().start;
            for glyph in cluster.glyphs() {
                let id = glyph.id.into();
                if colors.get(id).is_some() || bitmaps.glyph_for_size(size, id).is_some() {
                    return Err(
                        "SVG text with colored glyphs cannot be represented by outlines".into(),
                    );
                }
                let mut pen = Pen {
                    skew,
                    ..Pen::default()
                };
                if let Some(outline) = outlines.get(id) {
                    pen.draw(&outline, size, LocationRef::new(&coords), "glyph outline")?;
                    if embolden {
                        pen.offset[0] += f64::from(run.font_size()) / 24.;
                        pen.draw(
                            &outline,
                            size,
                            LocationRef::new(&coords),
                            "bold glyph outline",
                        )?;
                    }
                }
                result.push(GlyphOutline {
                    cluster: byte_offset,
                    position: [
                        f64::from(cursor_x + glyph.x),
                        f64::from(run_baseline + glyph.y - baseline),
                    ],
                    advance: f64::from(glyph.advance),
                    outline: pen.outline,
                });
                cursor_x += glyph.advance;
            }
        }
    }
    Ok((result, total_advance))
}
