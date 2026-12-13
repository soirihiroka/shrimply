//! Font assets, shaping, and immutable glyph outlines.
#[cfg(any(feature = "native-text", target_arch = "wasm32"))]
pub(crate) mod portable;
#[cfg(all(not(feature = "native-text"), not(target_arch = "wasm32")))]
mod portable {
    use super::{Arc, Font, FontEpoch, Fraction, ShapedText};
    const UNAVAILABLE: &str = "text layout is unavailable in this build; enable Ebi's native-text feature to shape or validate font assets";
    pub(super) fn system_font_epoch() -> Option<FontEpoch> {
        None
    }
    pub(super) fn register_application_font(_: impl AsRef<std::path::Path>) -> Result<(), String> {
        Err(UNAVAILABLE.into())
    }
    pub(super) fn validate(_: &[u8]) -> Result<(), String> {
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
}
use ebi_core::{Font, Fraction, Geometry, TextSegment, Vec2, verify::Bounds};
pub use ika_fonts::{FontChange, FontEpoch, ShapedText, subscribe};
#[cfg(target_arch = "wasm32")]
pub use portable::{WebFont, configure_web_fonts};
#[cfg(any(feature = "native-text", target_arch = "wasm32"))]
pub use portable::{family_available, register_font_faces};
use std::sync::Arc;

pub fn system_font_epoch() -> Option<FontEpoch> {
    portable::system_font_epoch()
}
#[cfg(not(target_arch = "wasm32"))]
pub fn register_application_font(path: impl AsRef<std::path::Path>) -> Result<(), String> {
    portable::register_application_font(path)
}
pub fn validate(bytes: &[u8]) -> Result<(), String> {
    portable::validate(bytes)
}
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
