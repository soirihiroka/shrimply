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
    portable::register_font_faces(faces, crate::Limits::DEFAULT.max_bytes)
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
    epoch: Option<FontEpoch>,
    text: String,
    size: Fraction,
    weight: Fraction,
    italic: bool,
    recipe: Option<Recipe>,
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
    static CACHE: SharedCache<ShapeKey, (Font, Arc<ShapedText>, f32)> =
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
    let lookup_or_shape =
        |target_recipe: Option<Recipe>| -> Result<Arc<(Font, Arc<ShapedText>, f32)>, String> {
            let key = ShapeKey {
                font: font_key.clone(),
                epoch,
                text: text.to_owned(),
                size,
                weight,
                italic,
                recipe: target_recipe,
            };
            CACHE.get_or_try_insert_with(key, || {
                let layout =
                    paragraph_layout(font, text, size, weight, italic, target_recipe, &mut [])?;
                let full_width = layout.full_width();
                let shape = shape_outlines(font, &layout, max_bytes)?;
                let retained = text.len()
                    + std::mem::size_of_val(shape.outline.as_slice())
                    + match font {
                        Font::Asset(bytes) => bytes.len(),
                        Font::Family(names) => names.iter().map(String::len).sum(),
                    };
                Ok((Arc::new((font.clone(), shape, full_width)), retained))
            })
        };
    if let Some(r) = recipe
        && let Some(max_w) = r.width
    {
        let max_w_f32 = to_f64(max_w)? as f32;
        let unconstrained = lookup_or_shape(Some(Recipe { width: None, ..r }))?;
        if unconstrained.2 + 1e-3 <= max_w_f32 {
            return Ok(unconstrained.1.clone());
        }
    }
    lookup_or_shape(recipe).map(|entry| entry.1.clone())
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
    // Parley shapes tabs as missing glyphs. Plain text uses eight-column tab
    // stops. Code measures its own tab widths before calling the same layout.
    const TEXT_TAB_SIZE: usize = 8;
    let expanded;
    let displayed = if text.contains('\t') {
        let mut line_column = 0;
        let mut output = String::with_capacity(text.len());
        let mut tabs = Vec::new();
        for (offset, character) in text.char_indices() {
            if character == '\t' {
                let columns = ebi_core::text::tab_columns(TEXT_TAB_SIZE, line_column);
                if output.len() + columns > max_bytes {
                    return Err("tab expansion exceeds the text byte budget".into());
                }
                if !carets.is_empty() {
                    tabs.push((offset, columns - 1));
                }
                output.extend(std::iter::repeat_n(' ', columns));
                line_column += columns;
            } else {
                output.push(character);
                if matches!(character, '\n' | '\r') {
                    line_column = 0;
                } else {
                    line_column += 1;
                }
            }
        }
        for caret in carets {
            *caret += tabs
                .iter()
                .take_while(|(at, _)| *at < *caret)
                .map(|(_, extra)| *extra)
                .sum::<usize>();
        }
        expanded = output;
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
