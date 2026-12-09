//! Font assets, shaping, and immutable glyph outlines.
#[cfg(any(feature = "native-text", target_arch = "wasm32"))]
pub(crate) mod portable;
use ebi_core::{Font, Fraction, Geometry, TextSegment, Unit, Vec2, verify::Bounds};
pub use ika_fonts::{FontChange, FontEpoch, ShapedText, subscribe};
#[cfg(target_arch = "wasm32")]
pub use portable::{WebFont, configure_web_fonts};
#[cfg(any(feature = "native-text", target_arch = "wasm32"))]
pub use portable::{family_available, register_font_faces};
use std::sync::Arc;

#[cfg(all(not(feature = "native-text"), not(target_arch = "wasm32")))]
const UNAVAILABLE: &str = "text layout is unavailable in this build; enable Ebi's native-text feature to shape or validate font assets";

pub fn system_font_epoch() -> Option<FontEpoch> {
    #[cfg(any(feature = "native-text", target_arch = "wasm32"))]
    {
        Some(portable::epoch())
    }
    #[cfg(all(not(feature = "native-text"), not(target_arch = "wasm32")))]
    {
        None
    }
}
#[cfg(not(target_arch = "wasm32"))]
pub fn register_application_font(path: impl AsRef<std::path::Path>) -> Result<(), String> {
    #[cfg(feature = "native-text")]
    {
        portable::register_font_faces(&[Arc::new(
            std::fs::read(path).map_err(|error| error.to_string())?,
        )])
    }
    #[cfg(not(feature = "native-text"))]
    {
        let _ = path;
        Err(UNAVAILABLE.into())
    }
}
pub fn validate(bytes: &[u8]) -> Result<(), String> {
    #[cfg(any(feature = "native-text", target_arch = "wasm32"))]
    {
        ika_fonts::portable::validate(bytes)
    }
    #[cfg(all(not(feature = "native-text"), not(target_arch = "wasm32")))]
    {
        let _ = bytes;
        Err(UNAVAILABLE.into())
    }
}
pub fn cached_shape(
    font: &Font,
    text: &str,
    size: Fraction,
    bold: bool,
    italic: bool,
) -> Result<Arc<ShapedText>, String> {
    weighted_shape(font, text, size, weight_for_bold(bold), italic)
}

pub(crate) fn weight_for_bold(bold: bool) -> Fraction {
    if bold {
        700
    } else {
        ebi_core::text::NORMAL_FONT_WEIGHT
    }
    .into()
}

fn weighted_shape(
    font: &Font,
    text: &str,
    size: Fraction,
    weight: Fraction,
    italic: bool,
) -> Result<Arc<ShapedText>, String> {
    #[cfg(any(feature = "native-text", target_arch = "wasm32"))]
    {
        portable::shape(font, text, size, weight, italic, None)
    }
    #[cfg(all(not(feature = "native-text"), not(target_arch = "wasm32")))]
    {
        let _ = (font, text, size, weight, italic);
        Err(UNAVAILABLE.into())
    }
}
pub fn bounds(shaped: &ShapedText) -> Bounds {
    Bounds {
        min: Vec2 {
            values: [shaped.bounds[0].floor(), shaped.bounds[1].floor()],
            unit: Unit::Length,
        },
        max: Vec2 {
            values: [shaped.bounds[2].ceil(), shaped.bounds[3].ceil()],
            unit: Unit::Length,
        },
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
    let shaped = weighted_shape(font, &text, size, weight, italic)?;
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
    #[cfg(any(feature = "native-text", target_arch = "wasm32"))]
    {
        portable::resolve_pending(element)
    }
    #[cfg(all(not(feature = "native-text"), not(target_arch = "wasm32")))]
    {
        Err(UNAVAILABLE.into())
    }
}
