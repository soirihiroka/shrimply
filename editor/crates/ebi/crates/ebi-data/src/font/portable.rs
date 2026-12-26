//! Ebi text recipes, budgets, caret mapping, and immutable shape caching.

use super::{Font, FontEpoch, Fraction, ShapedText, bounds};
use ebi_core::{Element, Geometry, cache::SharedCache, math::to_f64, text::Recipe};
use ika_fonts::portable::{self, LayoutOptions, first_baseline, outlines};
use parley::{FontStyle, FontWeight, Layout, StyleProperty, style::OverflowWrap};
use std::sync::Arc;

pub use portable::{family_available, validate};

pub fn system_font_epoch() -> Option<FontEpoch> {
    Some(portable::epoch())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn register_application_font(path: impl AsRef<std::path::Path>) -> Result<(), String> {
    register_font_faces(&[Arc::new(
        std::fs::read(path).map_err(|error| error.to_string())?,
    )])
}

pub fn register_font_faces(faces: &[Arc<Vec<u8>>]) -> Result<(), String> {
    portable::register_font_faces(faces, Some(crate::Limits::DEFAULT.max_bytes))
}

/// Official catalog faces share the registry but never consume project asset limits.
pub fn register_google_font_faces(faces: &[Arc<Vec<u8>>]) -> Result<(), String> {
    portable::register_font_faces(faces, None)
}

#[cfg(target_arch = "wasm32")]
pub fn configure_web_fonts() {
    portable::configure_web_fonts(WebFont::Fallback.family(), WebFont::Monospace.family());
}

#[cfg(target_arch = "wasm32")]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum WebFont {
    Sans,
    Monospace,
    Fallback,
}

#[cfg(target_arch = "wasm32")]
thread_local! {
    static SANS_FALLBACK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(target_arch = "wasm32")]
impl WebFont {
    pub const fn family(self) -> &'static str {
        match self {
            Self::Sans => Font::DEFAULT_SANS_SERIF_FAMILY,
            Self::Monospace => "JetBrains Mono",
            Self::Fallback => "Noto Sans",
        }
    }

    fn requirement(self) -> &'static str {
        match self {
            Self::Sans => "Urbanist is required to shape this text",
            Self::Monospace => "JetBrains Mono is required to shape this text",
            Self::Fallback => "Noto Sans is required to shape this text",
        }
    }

    pub fn required_by(message: &str) -> Option<Self> {
        [Self::Sans, Self::Monospace, Self::Fallback]
            .into_iter()
            .find(|font| message.contains(font.requirement()))
    }

    pub fn use_sans_fallback() {
        SANS_FALLBACK.set(true);
    }

    fn sans() -> Self {
        if SANS_FALLBACK.get() {
            Self::Fallback
        } else {
            Self::Sans
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn require_web_fallback(font: &Font, error: String) -> String {
    if matches!(font, Font::Family(_))
        && (error.contains("font has a missing glyph")
            || error.contains("no font is available to shape this text"))
        && let Some(required) = [WebFont::sans(), WebFont::Fallback]
            .into_iter()
            .find(|font| matches!(family_available(font.family()), Ok(false)))
    {
        return required.requirement().into();
    }
    error
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize)]
pub(crate) enum FontKey {
    // Cached entries retain the asset, preventing address reuse under a hit.
    Asset(usize),
    Family(Arc<[String]>),
}
impl FontKey {
    pub(crate) fn of(font: &Font) -> Self {
        match font {
            Font::Asset(bytes) => Self::Asset(Arc::as_ptr(bytes) as usize),
            Font::Family(names) => Self::Family(names.clone()),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct ShapeKey {
    font: FontKey,
    text: String,
    size: Fraction,
    weight: Fraction,
    italic: bool,
    recipe: Option<Recipe>,
}

struct CachedShape {
    // Keep pointer-based asset keys alive until eviction.
    _font: Font,
    epoch: Option<FontEpoch>,
    outline_key: Option<String>,
    shape: Arc<ShapedText>,
}

/// Registering a family for a later scene changes the global epoch. Always
/// lay text out again, but avoid tracing a whole paragraph when Parley
/// resolves exactly the same faces, variations, metrics and glyph positions.
fn paragraph_outline_key(layout: &Layout<()>) -> String {
    use std::io::Write;
    // Blob IDs are unique, but different layout threads can load the same face.
    static FONTS: SharedCache<u64, [u8; 32]> = SharedCache::new(usize::MAX, 256);
    ebi_core::digest_with(|out| -> std::io::Result<()> {
        for value in [first_baseline(layout), layout.full_width(), layout.height()] {
            out.write_all(&value.to_le_bytes())?;
        }
        let mut last: Option<(u64, Arc<[u8; 32]>)> = None;
        for glyphs in portable::glyph_runs(layout, None) {
            let run = glyphs.run();
            let font = run.font();
            let id = font.data.id();
            if last.as_ref().is_none_or(|(previous, _)| *previous != id) {
                let digest = FONTS.get(&id).unwrap_or_else(|| {
                    let key = ebi_core::digest_bytes(font.data.as_ref());
                    FONTS.insert(id, Arc::new(key), size_of_val(&key))
                });
                last = Some((id, digest));
            }
            out.write_all(last.as_ref().expect("resolved font").1.as_ref())?;
            out.write_all(&font.index.to_le_bytes())?;
            out.write_all(&run.font_size().to_le_bytes())?;
            out.write_all(&run.synthesis().skew().unwrap_or_default().to_le_bytes())?;
            out.write_all(&[run.synthesis().embolden().into()])?;
            out.write_all(&run.normalized_coords().len().to_le_bytes())?;
            for coord in run.normalized_coords() {
                out.write_all(&coord.to_bits().to_le_bytes())?;
            }
            for glyph in glyphs.positioned_glyphs() {
                out.write_all(&[1])?;
                out.write_all(&glyph.id.to_le_bytes())?;
                out.write_all(&glyph.x.to_le_bytes())?;
                out.write_all(&glyph.y.to_le_bytes())?;
            }
            out.write_all(&[0])?;
        }
        Ok(())
    })
    .expect("paragraph digest")
}

fn shape_outlines(
    font: &Font,
    layout: &Layout<()>,
    max_bytes: usize,
) -> Result<Arc<ShapedText>, String> {
    let shape = outlines(layout, max_bytes);
    #[cfg(target_arch = "wasm32")]
    let shape = shape.map_err(|error| require_web_fallback(font, error));
    #[cfg(not(target_arch = "wasm32"))]
    let _ = font;
    shape
}

pub(super) fn shape(
    font: &Font,
    text: &str,
    size: Fraction,
    weight: Fraction,
    italic: bool,
    recipe: Option<Recipe>,
) -> Result<Arc<ShapedText>, String> {
    static CACHE: SharedCache<ShapeKey, CachedShape> =
        SharedCache::new(crate::Limits::DEFAULT.max_bytes, 2048);
    let max_bytes = crate::Limits::DEFAULT.max_bytes;
    if text.len() > max_bytes {
        return Err("text exceeds its source byte budget".into());
    }
    let recipe = recipe.map(|mut r| {
        if !r.white_space.wraps() {
            r.width = None;
        }
        r
    });
    let font_key = FontKey::of(font);
    let epoch = matches!(font, Font::Family(_)).then(portable::epoch);
    let lookup_or_shape = |target_recipe: Option<Recipe>| -> Result<Arc<ShapedText>, String> {
        let key = ShapeKey {
            font: font_key.clone(),
            text: text.to_owned(),
            size,
            weight,
            italic,
            recipe: target_recipe,
        };
        let previous = CACHE.get(&key);
        if let Some(hit) = &previous
            && hit.epoch == epoch
        {
            return Ok(hit.shape.clone());
        }
        let layout = paragraph_layout(font, text, size, weight, italic, target_recipe, &mut [])?;
        let outline_key =
            (epoch.is_some() && layout.len() > 1).then(|| paragraph_outline_key(&layout));
        let shape = match previous {
            Some(hit) if outline_key.is_some() && hit.outline_key == outline_key => {
                hit.shape.clone()
            }
            _ => shape_outlines(font, &layout, max_bytes)?,
        };
        let retained = text.len()
            + std::mem::size_of_val(shape.outline.as_slice())
            + font_retained_bytes(font)
            + size_of::<CachedShape>()
            + outline_key.as_ref().map_or(0, String::capacity);
        let entry = Arc::new(CachedShape {
            _font: font.clone(),
            epoch,
            outline_key,
            shape: shape.clone(),
        });
        let mut cache = CACHE.lock();
        if let Some(hit) = cache.peek(&key)
            && hit.epoch == epoch
        {
            return Ok(hit.shape.clone());
        }
        if epoch.is_none_or(|e| e == portable::epoch()) {
            cache.insert(key, entry, retained);
        }
        Ok(shape)
    };
    if let Some(r) = recipe
        && let Some(max_w) = r.width
    {
        let max_w_f32 = to_f64(max_w)? as f32;
        let unconstrained = lookup_or_shape(Some(Recipe { width: None, ..r }))?;
        if unconstrained.advance as f32 + 1e-3 <= max_w_f32 {
            return Ok(unconstrained);
        }
    }
    lookup_or_shape(recipe)
}

fn font_retained_bytes(font: &Font) -> usize {
    match font {
        Font::Asset(bytes) => bytes.len(),
        Font::Family(names) => names.iter().map(String::len).sum(),
    }
}

// Parley shapes tabs as missing glyphs. Plain text uses eight-column tab stops.
fn expand_tabs(
    text: &str,
    max_bytes: usize,
    mut on_char: impl FnMut(usize, char, usize),
) -> Result<String, String> {
    const TEXT_TAB_SIZE: usize = 8;
    let mut line_column = 0;
    let mut output = String::with_capacity(text.len());
    for (offset, ch) in text.char_indices() {
        if ch == '\t' {
            let columns = ebi_core::text::tab_columns(TEXT_TAB_SIZE, line_column);
            if output.len() + columns > max_bytes {
                return Err("tab expansion exceeds the text byte budget".into());
            }
            output.extend(std::iter::repeat_n(' ', columns));
            on_char(offset, ch, columns);
            line_column += columns;
        } else {
            let start = output.len();
            output.push(ch);
            on_char(offset, ch, output.len() - start);
            if matches!(ch, '\n' | '\r') {
                line_column = 0;
            } else {
                line_column += 1;
            }
        }
    }
    Ok(output)
}

fn paragraph_layout(
    font: &Font,
    text: &str,
    size: Fraction,
    weight: Fraction,
    italic: bool,
    recipe: Option<Recipe>,
    carets: &mut [usize],
) -> Result<Layout<()>, String> {
    let max_bytes = crate::Limits::default().max_bytes;
    let width = recipe
        .and_then(|recipe| recipe.width)
        .map(to_f64)
        .transpose()?;
    let expanded;
    let displayed = if text.contains('\t') {
        let mut tabs = Vec::new();
        expanded = expand_tabs(text, max_bytes, |offset, _, columns| {
            if !carets.is_empty() && columns > 1 {
                tabs.push((offset, columns - 1));
            }
        })?;
        for caret in carets {
            *caret += tabs
                .iter()
                .take_while(|(at, _)| *at < *caret)
                .map(|(_, extra)| *extra)
                .sum::<usize>();
        }
        &expanded
    } else {
        text
    };
    let weight = FontWeight::new(to_f64(weight)? as f32);
    layout(font, displayed, size, width, recipe, |builder| {
        builder.push_default(StyleProperty::FontWeight(weight));
        if italic {
            builder.push_default(StyleProperty::FontStyle(FontStyle::Italic));
        }
    })
}

pub(crate) fn layout(
    font: &Font,
    text: &str,
    size: Fraction,
    width: Option<f64>,
    recipe: Option<Recipe>,
    style: impl FnOnce(&mut parley::RangedBuilder<'_, ()>),
) -> Result<Layout<()>, String> {
    #[cfg(target_arch = "wasm32")]
    if let Font::Family(names) = font {
        for name in names.iter() {
            let required = match name.to_ascii_lowercase().as_str() {
                "sans-serif" => Some(WebFont::sans()),
                "monospace" => Some(WebFont::Monospace),
                "serif" | "system-ui" => Some(WebFont::Fallback),
                _ => None,
            };
            if let Some(required) = required {
                if !family_available(required.family())? {
                    return Err(required.requirement().into());
                }
                break;
            }
            if family_available(name)? {
                break;
            }
        }
    }
    let size = to_f64(size).or_else(|error| {
        font.validate()?;
        Err(error)
    })?;
    let options = LayoutOptions {
        size: size as f32,
        width: width.map(|width| width as f32),
        overflow_wrap: recipe.map(|recipe| match recipe.overflow_wrap {
            ebi_core::text::OverflowWrap::Normal => OverflowWrap::Normal,
            ebi_core::text::OverflowWrap::BreakWord => OverflowWrap::BreakWord,
            ebi_core::text::OverflowWrap::Anywhere => OverflowWrap::Anywhere,
        }),
        max_bytes: crate::Limits::default().max_bytes,
    };
    let layout = portable::layout(font, text, options, style);
    #[cfg(target_arch = "wasm32")]
    let layout = layout.map_err(|error| require_web_fallback(font, error));
    layout
}

pub(crate) fn caret_element(
    layout: &Layout<()>,
    cursor: &ebi_core::text::Cursor,
    (id, index): (&str, usize),
    offset: usize,
    row: Option<(f64, f64, f64)>,
) -> Result<Element, String> {
    use crate::code::view::{box_element, length, length_f64};
    use ebi_core::{math, text::CursorShape};
    use parley::{Affinity, Cursor};
    let caret = Cursor::from_byte_index(layout, offset, Affinity::Downstream);
    let bounds = caret.geometry(layout, 0.);
    let (left, top, height) = row.unwrap_or((
        0.,
        bounds.y0 - f64::from(first_baseline(layout)),
        bounds.y1 - bounds.y0,
    ));
    let cluster = caret.downstream_cluster(layout);
    let width = match cursor.width {
        Some(width) => width,
        None if cursor.shape == CursorShape::Bar => 2.into(),
        None => {
            let advance = cluster.as_ref().map(|cluster| f64::from(cluster.advance()));
            math::from_f64(
                advance
                    .filter(|width| *width > 0.)
                    .unwrap_or(height / 2.)
                    .max(1.),
            )?
        }
    };
    let x = match cursor.shape {
        CursorShape::Bar => bounds.x0 - math::to_f64(width)? / 2.,
        CursorShape::Block if cluster.is_some_and(|cluster| cluster.is_rtl()) => {
            bounds.x0 - math::to_f64(width)?
        }
        CursorShape::Block => bounds.x0,
    };
    Ok(box_element(
        format!("{id}/@cursor/{index}"),
        [left + x, top],
        [length(width), length_f64(height.max(1.))?],
        cursor.color.clone(),
        cursor.radius.into(),
        Default::default(),
    ))
}

pub(super) fn resolve_pending(element: &mut Element) -> Result<(), String> {
    resolve_text(element)?;
    let Geometry::Text {
        edit: Some(edit), ..
    } = element.geometry.as_ref()
    else {
        return Ok(());
    };
    let fragments = crate::code::view::text_edit_fragments(element, edit)?;
    let edited_bounds = fragments
        .iter()
        .filter_map(|fragment| match fragment.geometry.as_ref() {
            Geometry::Text { bounds, .. } => Some(*bounds),
            _ => None,
        })
        .reduce(ebi_core::verify::Bounds::union);
    let Geometry::Text {
        edit: Some(edit),
        bounds,
        ..
    } = Arc::make_mut(&mut element.geometry)
    else {
        unreachable!("resolved text edit");
    };
    let empty = ebi_core::Vec2::zero(ebi_core::Unit::Length);
    *bounds = edited_bounds.unwrap_or(ebi_core::verify::Bounds {
        min: empty,
        max: empty,
    });
    Arc::make_mut(edit).fragments = fragments;
    Ok(())
}

pub(crate) fn resolve_text(element: &mut Element) -> Result<f64, String> {
    let recipe = element.layout.text.recipe(false);
    let Geometry::Text {
        text,
        font,
        size,
        outline,
        bounds: current,
        pending,
        ..
    } = Arc::make_mut(&mut element.geometry)
    else {
        return Err("native text resolution requires Text geometry".into());
    };
    let style = &mut element.layout.text;
    let weight = style.font_weight();
    let (shaped, cursor_elements) = if style.cursors.is_empty() {
        let normalized = normalized_text(text, recipe.white_space)?;
        (
            shape(font, &normalized, *size, weight, false, Some(recipe))?,
            Default::default(),
        )
    } else {
        let mut source = ebi_core::code::view::SourceIndex::new(text);
        let mut locations: Vec<_> = style
            .cursors
            .iter()
            .enumerate()
            .filter_map(|(index, cursor)| {
                let at = source.at(cursor.line, cursor.column).ok()?;
                Some((at, index))
            })
            .collect();
        locations.sort_unstable();
        let mut next = 0;
        let mut offsets = Vec::with_capacity(locations.len());
        let displayed =
            ebi_core::text::normalize_with(text, recipe.white_space, |original, byte| {
                while locations.get(next).is_some_and(|(at, _)| *at <= original) {
                    offsets.push(byte);
                    next += 1;
                }
            });
        offsets.resize(locations.len(), displayed.len());
        let layout = paragraph_layout(
            font,
            &displayed,
            *size,
            weight,
            false,
            Some(recipe),
            &mut offsets,
        )?;
        let cursors = locations
            .into_iter()
            .zip(offsets)
            .map(|((_, index), offset)| {
                caret_element(
                    &layout,
                    &style.cursors[index],
                    (&element.id, index),
                    offset,
                    None,
                )
            })
            .collect::<Result<_, _>>()?;
        (
            shape_outlines(font, &layout, crate::Limits::DEFAULT.max_bytes)?,
            cursors,
        )
    };
    style.resolved = Some(recipe);
    style.cursor_elements = cursor_elements;
    *current = bounds(&shaped);
    *outline = shaped.outline.clone();
    *pending = false;
    Ok(shaped.advance)
}

fn normalized_text(
    source: &Arc<str>,
    mode: ebi_core::text::WhiteSpace,
) -> Result<Arc<str>, String> {
    use ebi_core::text;
    static CACHE: SharedCache<(usize, text::WhiteSpace), (Arc<str>, Arc<str>)> =
        SharedCache::new(crate::Limits::DEFAULT.max_bytes, 256);
    let max_bytes = crate::Limits::DEFAULT.max_bytes;
    let key = (Arc::as_ptr(source) as *const () as usize, mode);
    CACHE
        .get_or_try_insert_with(key, || {
            let normalized: Arc<str> = text::normalize_plain(source, mode).into();
            let bytes = std::mem::size_of_val(&key) + source.len() + normalized.len();
            if bytes > max_bytes {
                return Err("normalized text exceeds its retained byte budget".into());
            }
            Ok((Arc::new((source.clone(), normalized)), bytes))
        })
        .map(|entry| entry.1.clone())
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct ShapedTextKey {
    font: FontKey,
    epoch: Option<FontEpoch>,
    text: String,
    options: super::ShapeTextOptions,
}

pub(super) fn shape_text(
    font: &Font,
    text: &str,
    options: &super::ShapeTextOptions,
    max_bytes: usize,
) -> Result<Arc<super::ShapedTextResult>, String> {
    static CACHE: SharedCache<ShapedTextKey, (Font, Arc<super::ShapedTextResult>)> =
        SharedCache::new(crate::Limits::DEFAULT.max_bytes, 512);
    let budget = max_bytes.min(crate::Limits::DEFAULT.max_bytes);
    if text.len() > budget {
        return Err("text exceeds its source byte budget".into());
    }
    let mut opts = options.clone();
    if !opts.recipe.white_space.wraps() {
        opts.recipe.width = None;
        opts.recipe.overflow_wrap = ebi_core::text::OverflowWrap::Normal;
    }
    let key = ShapedTextKey {
        font: FontKey::of(font),
        epoch: matches!(font, Font::Family(_)).then(portable::epoch),
        text: text.to_owned(),
        options: opts.clone(),
    };
    CACHE
        .get_or_try_insert_with(key, || {
            let result = compute_shape_text(font, text, &opts, budget)?;
            let mut retained = text.len()
                + font_retained_bytes(font)
                + std::mem::size_of::<super::ShapedTextResult>()
                + result.glyphs.len() * std::mem::size_of::<super::ShapedGlyph>()
                + result.parts.len() * std::mem::size_of::<super::ShapedGlyphPart>() * 2;
            for g in &result.glyphs {
                retained = retained.saturating_add(g.path.len() + g.text.len());
            }
            for p in &result.parts {
                retained = retained.saturating_add(p.path.len());
            }
            Ok((Arc::new((font.clone(), Arc::new(result))), retained))
        })
        .map(|entry| entry.1.clone())
}

fn compute_shape_text(
    font: &Font,
    text: &str,
    options: &super::ShapeTextOptions,
    max_bytes: usize,
) -> Result<super::ShapedTextResult, String> {
    use ebi_core::math::outline::{self, TextAlign};
    use parley::{Alignment, LineHeight};

    // Map each original UTF-8 byte boundary to its 0-based Unicode scalar index.
    let mut byte_to_char = vec![0usize; text.len() + 1];
    let mut char_count = 0usize;
    for (byte, ch) in text.char_indices() {
        for slot in &mut byte_to_char[byte..byte + ch.len_utf8()] {
            *slot = char_count;
        }
        char_count += 1;
    }
    byte_to_char[text.len()] = char_count;

    // Normalize whitespace while preserving each emitted character's original char index.
    let mut norm_chars = Vec::with_capacity(text.len());
    let normalized = ebi_core::text::normalize_with(text, options.recipe.white_space, |orig, _| {
        norm_chars.push(byte_to_char[orig]);
    });

    let mut norm_idx = 0usize;
    let mut disp_byte_to_char = Vec::with_capacity(normalized.len() + 1);
    let displayed = expand_tabs(&normalized, max_bytes, |_, _, byte_len| {
        let orig_char = norm_chars.get(norm_idx).copied().unwrap_or(char_count);
        norm_idx += 1;
        disp_byte_to_char.extend(std::iter::repeat_n(orig_char, byte_len));
    })?;
    disp_byte_to_char.push(char_count);

    let width = options.recipe.width.map(to_f64).transpose()?;
    let weight = FontWeight::new(to_f64(options.weight)? as f32);
    let tracking = to_f64(options.tracking)? as f32;
    let line_spacing = to_f64(options.line_spacing)?;
    if !tracking.is_finite() {
        return Err("tracking must be finite and within renderer range".into());
    }
    if !line_spacing.is_finite() || line_spacing <= 0. || line_spacing > 1000. {
        return Err("line_spacing must be positive and at most 1000".into());
    }
    let alignment = match options.align {
        TextAlign::Left => Alignment::Left,
        TextAlign::Center => Alignment::Center,
        TextAlign::Right => Alignment::Right,
    };

    let mut para = layout(
        font,
        &displayed,
        options.size,
        width,
        Some(options.recipe),
        |builder| {
            builder.push_default(StyleProperty::FontWeight(weight));
            if options.italic {
                builder.push_default(StyleProperty::FontStyle(FontStyle::Italic));
            }
            if tracking != 0. {
                builder.push_default(StyleProperty::LetterSpacing(tracking));
            }
            if (line_spacing - 1.).abs() > f64::EPSILON {
                builder.push_default(StyleProperty::LineHeight(LineHeight::FontSizeRelative(
                    line_spacing as f32,
                )));
            }
        },
    )?;
    if alignment != Alignment::Left {
        let align_w = width
            .map(|w| w as f32)
            .unwrap_or_else(|| para.calculate_content_widths().max.ceil() + 1.);
        para.set_alignment(alignment, Default::default());
        para.break_all_lines(Some(align_w));
    }

    let block_width = width.unwrap_or_else(|| f64::from(para.full_width()));
    let block_height = f64::from(para.height());
    let baseline = f64::from(first_baseline(&para));
    let block_center = [block_width * 0.5, block_height * 0.5];

    let mut glyphs = Vec::new();
    let mut all_parts = Vec::new();
    let mut path_bytes = 0usize;

    for (line_idx, line) in para.lines().enumerate() {
        for item in line.items() {
            let parley::PositionedLayoutItem::GlyphRun(run) = item else {
                continue;
            };
            let mut raw_glyphs = run.positioned_glyphs();
            let visit_result = portable::visit_clusters(&run, |range, positioned| {
                let raw = raw_glyphs
                    .next()
                    .ok_or_else(|| "missing positioned glyph metadata".to_owned())?;
                if raw.id == 0 {
                    return Err(
                        "font has a missing glyph; choose an outline font with the necessary glyphs"
                            .into(),
                    );
                }
                let advance = f64::from(raw.advance);
                let glyph = match positioned {
                    portable::PositionedGlyph::Outline(glyph) => glyph,
                    portable::PositionedGlyph::Raster(_) => {
                        return Err("color and bitmap glyphs require an outline font".into());
                    }
                };
                let local_outline = glyph.outline()?;
                if local_outline.is_empty() {
                    return Ok(());
                }
                let shifted = outline::translate(
                    &local_outline,
                    [
                        f64::from(glyph.position[0]) - block_center[0],
                        f64::from(glyph.position[1]) - block_center[1],
                    ],
                );
                let decomposed = outline::decompose(&shifted, options.split)?;
                if decomposed.is_empty() {
                    return Ok(());
                }
                let (glyph_centered, glyph_center, glyph_size) = outline::center_segments(&shifted);
                let glyph_d: Arc<str> = outline::format_svg_path(&glyph_centered).into();
                path_bytes = path_bytes.saturating_add(glyph_d.len());
                if path_bytes > max_bytes {
                    return Err("shaped text outlines exceed the host byte budget".into());
                }

                let cluster_text: Arc<str> =
                    displayed.get(range.clone()).unwrap_or_default().into();
                let character = disp_byte_to_char.get(range.start).copied().unwrap_or(0);
                let glyph_index = glyphs.len();
                let mut glyph_parts = Vec::with_capacity(decomposed.len());
                for (part_index, part) in decomposed.into_iter().enumerate() {
                    let part_d: Arc<str> = outline::format_svg_path(&part.segments).into();
                    path_bytes = path_bytes.saturating_add(part_d.len());
                    if path_bytes > max_bytes {
                        return Err("shaped text outlines exceed the host byte budget".into());
                    }
                    let [w, h] = part.size;
                    let record = super::ShapedGlyphPart {
                        text: cluster_text.clone(),
                        glyph_index,
                        part_index,
                        position: part.center,
                        size: part.size,
                        bounds_min: [part.center[0] - w * 0.5, part.center[1] - h * 0.5],
                        bounds_max: [part.center[0] + w * 0.5, part.center[1] + h * 0.5],
                        path: part_d,
                        contours: part.contours,
                    };
                    all_parts.push(record.clone());
                    glyph_parts.push(record);
                }

                glyphs.push(super::ShapedGlyph {
                    text: cluster_text,
                    index: glyph_index,
                    character,
                    line: line_idx,
                    position: glyph_center,
                    size: glyph_size,
                    advance,
                    path: glyph_d,
                    parts: glyph_parts,
                });
                Ok(())
            });
            #[cfg(target_arch = "wasm32")]
            let visit_result = visit_result.map_err(|error| require_web_fallback(font, error));
            visit_result?;
        }
    }

    Ok(super::ShapedTextResult {
        width: block_width,
        height: block_height,
        baseline,
        glyphs,
        parts: all_parts,
    })
}

#[cfg(all(test, feature = "native-text"))]
mod normalization_tests {
    use super::*;
    #[test]
    fn label_width_changes_share_normalization_without_allocating_source_maps() {
        let source: Arc<str> = "  A   paragraph\nwith source spaces  ".into();
        let first = normalized_text(&source, ebi_core::text::WhiteSpace::Normal).unwrap();
        assert_eq!(first.as_ref(), "A paragraph with source spaces");
        for _ in 0..20 {
            assert!(Arc::ptr_eq(
                &first,
                &normalized_text(&source, ebi_core::text::WhiteSpace::Normal).unwrap()
            ));
        }
        let preserved = normalized_text(&source, ebi_core::text::WhiteSpace::PreWrap).unwrap();
        assert_ne!(first.as_ref(), preserved.as_ref());
    }
}
