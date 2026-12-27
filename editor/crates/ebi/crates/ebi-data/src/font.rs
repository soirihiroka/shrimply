//! Font assets, shaping, and immutable glyph outlines.
#[cfg(any(feature = "native-text", target_arch = "wasm32"))]
pub(crate) mod portable;
#[cfg(all(not(feature = "native-text"), not(target_arch = "wasm32")))]
mod portable {
    use super::{Arc, Font, FontEpoch, Fraction, ShapedText};
    const UNAVAILABLE: &str = "native text layout is unavailable in this build; enable Ebi's native-text feature to shape or validate font assets";
    pub fn system_font_epoch() -> Option<FontEpoch> {
        None
    }
    pub fn register_application_font(_: impl AsRef<std::path::Path>) -> Result<(), String> {
        Err(UNAVAILABLE.into())
    }
    pub fn validate(_: &[u8]) -> Result<(), String> {
        Err(UNAVAILABLE.into())
    }
    pub(super) fn shape(
        _: &Font,
        _: &str,
        _: Fraction,
        _: Fraction,
        _: bool,
        _: Option<ebi_core::text::Recipe>,
    ) -> Result<Arc<ShapedText>, String> {
        Err(UNAVAILABLE.into())
    }
    pub(super) fn resolve_pending(_: &mut ebi_core::Element) -> Result<(), String> {
        Err(UNAVAILABLE.into())
    }
    pub(super) fn shape_text(
        _: &Font,
        _: &str,
        _: &super::ShapeTextOptions,
        _: usize,
    ) -> Result<Arc<super::ShapedTextResult>, String> {
        Err(UNAVAILABLE.into())
    }
}
use ebi_core::{Font, Fraction, Geometry, TextSegment, Vec2, verify::Bounds};
pub use ika_fonts::{FontChange, FontEpoch, ShapedText, subscribe};
#[cfg(not(target_arch = "wasm32"))]
pub use portable::register_application_font;
#[cfg(target_arch = "wasm32")]
pub use portable::{WebFont, configure_web_fonts};
#[cfg(any(feature = "native-text", target_arch = "wasm32"))]
pub use portable::{family_available, register_font_faces, register_google_font_faces};
pub use portable::{system_font_epoch, validate};
use std::sync::Arc;

pub fn cached_shape(
    font: &Font,
    text: &str,
    size: Fraction,
    bold: bool,
    italic: bool,
) -> Result<Arc<ShapedText>, String> {
    portable::shape(font, text, size, weight_for_bold(bold), italic, None)
}

pub(crate) fn weight_for_bold(bold: bool) -> Fraction {
    if bold {
        700
    } else {
        ebi_core::text::NORMAL_FONT_WEIGHT
    }
    .into()
}

pub fn bounds(shaped: &ShapedText) -> Bounds {
    Bounds {
        min: Vec2::length(shaped.bounds[0].floor(), shaped.bounds[1].floor()),
        max: Vec2::length(shaped.bounds[2].ceil(), shaped.bounds[3].ceil()),
    }
}
pub fn shape(
    font: &Font,
    text: &str,
    size: Fraction,
) -> Result<(Bounds, Vec<TextSegment>), String> {
    let shaped = cached_shape(font, text, size, false, false)?;
    Ok((bounds(&shaped), shaped.outline.as_ref().clone()))
}
pub fn geometry(
    font: &Font,
    text: Arc<str>,
    size: Fraction,
    weight: Fraction,
    italic: bool,
) -> Result<(Geometry, f64), String> {
    let shaped = portable::shape(font, &text, size, weight, italic, None)?;
    Ok((
        Geometry::Text {
            text,
            font: font.clone(),
            size,
            outline: shaped.outline.clone(),
            bounds: bounds(&shaped),
            pending: false,
            edit: None,
        },
        shaped.advance,
    ))
}
pub fn resolve_pending(element: &mut ebi_core::Element) -> Result<(), String> {
    if !matches!(element.geometry.as_ref(), ebi_core::Geometry::Text { .. })
        || !crate::requires_resolution(element)
    {
        return Ok(());
    }
    portable::resolve_pending(element)
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ShapeTextOptions {
    pub size: Fraction,
    pub weight: Fraction,
    pub italic: bool,
    pub recipe: ebi_core::text::Recipe,
    pub tracking: Fraction,
    pub line_spacing: Fraction,
    pub align: ebi_core::math::outline::TextAlign,
    pub split: ebi_core::math::outline::SplitMode,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShapedGlyphPart {
    pub text: Arc<str>,
    pub glyph_index: usize,
    pub part_index: usize,
    pub position: [f64; 2],
    pub size: [f64; 2],
    pub bounds_min: [f64; 2],
    pub bounds_max: [f64; 2],
    pub path: Arc<str>,
    pub contours: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShapedGlyph {
    pub text: Arc<str>,
    pub index: usize,
    pub character: usize,
    pub line: usize,
    pub position: [f64; 2],
    pub size: [f64; 2],
    pub advance: f64,
    pub path: Arc<str>,
    pub parts: Vec<ShapedGlyphPart>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShapedTextResult {
    pub width: f64,
    pub height: f64,
    pub baseline: f64,
    pub glyphs: Vec<ShapedGlyph>,
    pub parts: Vec<ShapedGlyphPart>,
}

pub fn shape_text(
    font: &Font,
    text: &str,
    options: &ShapeTextOptions,
    max_bytes: usize,
) -> Result<Arc<ShapedTextResult>, String> {
    portable::shape_text(font, text, options, max_bytes)
}
