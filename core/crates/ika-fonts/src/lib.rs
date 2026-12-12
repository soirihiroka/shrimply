//! Shared font descriptors, native fallback, and application font registration.
mod changes;
mod descriptor;
pub mod typography;
pub use changes::{
    FontChange, FontEpoch, application_font_files, application_font_revision, font_cache_directory,
    notify_subscribers, set_host_font_resources, subscribe, system_font_directories,
};
pub use descriptor::Font;

/// Native outline commands shared by Ebi and the editor's 2D/3D text paths.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum TextSegment {
    Move([f64; 2]),
    Line([f64; 2]),
    Curve([f64; 2], [f64; 2], [f64; 2]),
    Close,
}

#[cfg(any(feature = "catalog", all(target_arch = "wasm32", feature = "portable")))]
pub mod catalog;
#[cfg(feature = "native")]
pub mod native;
#[cfg(feature = "portable")]
pub mod portable;

use serde::{Deserialize, Serialize};

/// Font source metadata used by the editor's existing local/Google font picker.
#[derive(Clone, Debug, Serialize, Deserialize, Eq, Hash, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum FontFamily {
    Local { name: String },
    GoogleFonts { name: String },
}

impl FontFamily {
    pub fn name(&self) -> &str {
        match self {
            Self::Local { name } | Self::GoogleFonts { name } => name,
        }
    }
}

/// Immutable native text geometry, independent of the shaping backend.
pub struct ShapedText {
    /// Bounds and outline use the first-baseline origin (before any alignment).
    pub bounds: [f64; 4],
    pub outline: std::sync::Arc<Vec<TextSegment>>,
    pub advance: f64,
    /// Translation from the layout's top-left coordinate system to these outlines.
    pub origin: [f64; 2],
    pub missing_glyphs: i32,
    pub color_glyphs: bool,
    #[cfg(feature = "native")]
    pub(crate) asset: Option<std::sync::Weak<Vec<u8>>>,
}

impl ShapedText {
    pub fn from_outlines(
        bounds: [f64; 4],
        outline: Vec<TextSegment>,
        advance: f64,
        origin: [f64; 2],
    ) -> Self {
        Self {
            bounds,
            outline: std::sync::Arc::new(outline),
            advance,
            origin,
            missing_glyphs: 0,
            color_glyphs: false,
            #[cfg(feature = "native")]
            asset: None,
        }
    }
}
