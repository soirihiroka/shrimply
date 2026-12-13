//! Shared font descriptors, native fallback, and application font registration.
pub mod typography;

#[cfg(any(feature = "catalog", all(target_arch = "wasm32", feature = "portable")))]
pub mod catalog;
#[cfg(feature = "native")]
pub mod native;
#[cfg(feature = "portable")]
pub mod portable;

use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex, Weak};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FontEpoch {
    pub revision: u64,
    pub serial: u32,
}

pub type FontChange = Arc<dyn Fn() + Send + Sync>;

static SUBSCRIBERS: Mutex<Vec<Weak<dyn Fn() + Send + Sync>>> = Mutex::new(Vec::new());

/// Keep the returned handle alive to receive registry changes.
pub fn subscribe(callback: FontChange) -> FontChange {
    let mut subscribers = SUBSCRIBERS
        .lock()
        .expect("font change subscribers lock died");
    subscribers.retain(|cb| cb.strong_count() > 0);
    subscribers.push(Arc::downgrade(&callback));
    callback
}

#[cfg(any(feature = "native", feature = "portable"))]
pub(crate) fn notify_subscribers() {
    let callbacks = {
        let mut subscribers = SUBSCRIBERS
            .lock()
            .expect("font change subscribers lock died");
        let mut live = Vec::new();
        subscribers.retain(|cb| match cb.upgrade() {
            Some(cb) => {
                live.push(cb);
                true
            }
            None => false,
        });
        live
    };
    for callback in callbacks {
        callback();
    }
}

#[cfg(any(feature = "native", all(feature = "portable", not(target_arch = "wasm32"))))]
pub(crate) static APPLICATION_FILES: std::sync::RwLock<Vec<std::path::PathBuf>> =
    std::sync::RwLock::new(Vec::new());
#[cfg(any(feature = "native", feature = "portable"))]
pub(crate) static APPLICATION_REVISION: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
#[cfg(any(feature = "fontconfig", all(feature = "portable", not(target_arch = "wasm32"))))]
static SYSTEM_DIRECTORIES: std::sync::OnceLock<Vec<std::path::PathBuf>> =
    std::sync::OnceLock::new();
#[cfg(feature = "native")]
static CACHE_DIRECTORY: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

#[cfg(feature = "portable")]
pub(crate) fn application_font_revision() -> u64 {
    APPLICATION_REVISION.load(std::sync::atomic::Ordering::Acquire)
}

#[cfg(all(feature = "portable", not(target_arch = "wasm32")))]
pub(crate) fn application_font_files(from: usize) -> Vec<std::path::PathBuf> {
    APPLICATION_FILES
        .read()
        .expect("application font registry poisoned")[from..]
        .to_vec()
}

#[cfg(feature = "fontconfig")]
pub(crate) fn set_host_font_resources(
    directories: &[std::path::PathBuf],
    cache: &std::path::Path,
) {
    let updated = SYSTEM_DIRECTORIES.set(directories.to_vec()).is_ok()
        | CACHE_DIRECTORY.set(cache.to_path_buf()).is_ok();
    if updated {
        APPLICATION_REVISION.fetch_add(1, std::sync::atomic::Ordering::Release);
        notify_subscribers();
    }
}

#[cfg(all(feature = "portable", not(target_arch = "wasm32")))]
pub(crate) fn system_font_directories() -> Option<&'static [std::path::PathBuf]> {
    SYSTEM_DIRECTORIES.get().map(Vec::as_slice)
}

#[cfg(feature = "native")]
pub(crate) fn font_cache_directory() -> Option<&'static std::path::Path> {
    CACHE_DIRECTORY.get().map(std::path::PathBuf::as_path)
}

/// Explicit font assets or ordered native family fallbacks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Font {
    Asset(Arc<Vec<u8>>),
    Family(Arc<[String]>),
}

impl Default for Font {
    fn default() -> Self {
        Self::Family(vec![Self::DEFAULT_FAMILY.to_owned()].into())
    }
}

impl From<Vec<String>> for Font {
    fn from(families: Vec<String>) -> Self {
        if families.is_empty() {
            Self::default()
        } else {
            Self::Family(families.into())
        }
    }
}

impl Font {
    pub const DEFAULT_FAMILY: &'static str = "sans-serif";
    pub const DEFAULT_SANS_SERIF_FAMILY: &'static str = "Urbanist";
    pub const DEFAULT_MONOSPACE_FAMILY: &'static str = "JetBrains Mono";

    pub fn family(preferred: &str, fallback: &str) -> Result<Self, String> {
        let mut families: Vec<String> = Vec::new();
        for name in [preferred, fallback]
            .into_iter()
            .flat_map(|list| list.split(','))
        {
            let name = name.trim();
            let name = if let Some(quote) = name.chars().next().filter(|&c| c == '\'' || c == '"')
            {
                name.strip_prefix(quote)
                    .and_then(|s| s.strip_suffix(quote))
                    .ok_or("font family has an unclosed quote")?
            } else {
                name
            };
            validate_family(name)?;
            if !families.iter().any(|f| f.eq_ignore_ascii_case(name)) {
                families.push(name.to_owned());
            }
        }
        let font = Self::Family(families.into());
        font.validate()?;
        Ok(font)
    }

    pub fn validate(&self) -> Result<(), String> {
        if let Self::Family(families) = self {
            if families.is_empty() {
                return Err(
                    "Font requires a family name, such as Font([\"Google Sans\", \"sans-serif\"])"
                        .into(),
                );
            }
            for family in families.iter() {
                validate_family(family)?;
            }
        }
        Ok(())
    }
}

pub(crate) fn validate_family(family: &str) -> Result<(), String> {
    if family.trim().is_empty() || family != family.trim() {
        return Err("font family names must be nonempty without surrounding whitespace".into());
    }
    if family.chars().any(|c| c.is_control() || c == ',') {
        return Err("font family names cannot contain control characters or commas; pass fallback names as separate list items".into());
    }
    Ok(())
}

/// Native outline commands shared by Ebi and the editor's 2D/3D text paths.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum TextSegment {
    Move([f64; 2]),
    Line([f64; 2]),
    Curve([f64; 2], [f64; 2], [f64; 2]),
    Close,
}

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
    pub outline: Arc<Vec<TextSegment>>,
    pub advance: f64,
    /// Translation from the layout's top-left coordinate system to these outlines.
    pub origin: [f64; 2],
    pub missing_glyphs: i32,
    pub color_glyphs: bool,
    #[cfg(feature = "native")]
    pub(crate) asset: Option<Weak<Vec<u8>>>,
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
            outline: Arc::new(outline),
            advance,
            origin,
            missing_glyphs: 0,
            color_glyphs: false,
            #[cfg(feature = "native")]
            asset: None,
        }
    }
}
