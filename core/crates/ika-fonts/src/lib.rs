//! Shared font descriptors, pure-Rust shaping, and application font registration.
pub mod typography;

#[cfg(any(feature = "catalog", all(target_arch = "wasm32", feature = "portable")))]
pub mod catalog;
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

#[cfg(feature = "portable")]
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

#[cfg(all(feature = "portable", not(target_arch = "wasm32")))]
struct ApplicationFont {
    path: std::path::PathBuf,
    data: parley::fontique::Blob<u8>,
}

#[cfg(all(feature = "portable", not(target_arch = "wasm32")))]
static APPLICATION_FILES: std::sync::RwLock<Vec<ApplicationFont>> =
    std::sync::RwLock::new(Vec::new());
#[cfg(feature = "portable")]
pub(crate) static APPLICATION_REVISION: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
#[cfg(all(feature = "portable", not(target_arch = "wasm32")))]
pub(crate) static SYSTEM_DIRECTORIES: std::sync::OnceLock<Vec<std::path::PathBuf>> =
    std::sync::OnceLock::new();

#[cfg(feature = "portable")]
pub fn system_font_epoch() -> FontEpoch {
    portable::epoch()
}

/// Host-provided system font directories and default sans-serif face (e.g. Android).
#[cfg(all(feature = "portable", not(target_arch = "wasm32")))]
#[derive(Clone, Deserialize, PartialEq, Eq)]
pub struct HostFontResources {
    pub directories: Vec<std::path::PathBuf>,
    pub sans_serif: (std::path::PathBuf, u32),
}

/// Register host system font directories before shaping text on platforms without font discovery.
#[cfg(all(feature = "portable", not(target_arch = "wasm32")))]
pub fn initialize_host_fonts(resources: &HostFontResources) -> Result<(), String> {
    use skrifa::MetadataProvider;
    static CONFIGURED: std::sync::OnceLock<Result<HostFontResources, String>> =
        std::sync::OnceLock::new();
    let configured = CONFIGURED
        .get_or_init(|| {
            if resources.directories.is_empty() {
                return Err("Native font directories are unavailable".into());
            }
            let (path, index) = &resources.sans_serif;
            let bytes = std::fs::read(path)
                .map_err(|e| format!("Read system font {}: {e}", path.display()))?;
            let face = skrifa::FontRef::from_index(&bytes, *index)
                .map_err(|e| format!("Read system font face {}: {e}", path.display()))?;
            let family = [
                skrifa::string::StringId::TYPOGRAPHIC_FAMILY_NAME,
                skrifa::string::StringId::FAMILY_NAME,
            ]
            .into_iter()
            .find_map(|id| {
                face.localized_strings(id)
                    .english_or_first()
                    .map(|s| s.to_string())
            })
            .ok_or_else(|| format!("System font {} has no family name", path.display()))?;
            let _ = SYSTEM_DIRECTORIES.set(resources.directories.clone());
            portable::configure_default_families(&family, Font::DEFAULT_MONOSPACE_FAMILY);
            APPLICATION_REVISION.fetch_add(1, std::sync::atomic::Ordering::Release);
            notify_subscribers();
            Ok(resources.clone())
        })
        .as_ref()
        .map_err(Clone::clone)?;
    if configured != resources {
        return Err("Native font resources cannot change after initialization".into());
    }
    Ok(())
}

#[cfg(all(feature = "portable", not(target_arch = "wasm32")))]
pub fn register_application_font(path: impl AsRef<std::path::Path>) -> Result<(), String> {
    register_application_fonts([path])
}

/// Validate the whole family before publishing any of its files to active render threads.
#[cfg(all(feature = "portable", not(target_arch = "wasm32")))]
pub fn register_application_fonts<P: AsRef<std::path::Path>>(
    paths: impl IntoIterator<Item = P>,
) -> Result<(), String> {
    let mut paths = paths
        .into_iter()
        .map(|p| {
            p.as_ref()
                .canonicalize()
                .map_err(|e| format!("could not open font {}: {e}", p.as_ref().display()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    {
        let mut files = APPLICATION_FILES
            .write()
            .expect("application font registry lock died");
        paths.sort();
        paths.dedup();
        paths.retain(|p| !files.iter().any(|file| file.path == *p));
        if paths.is_empty() {
            return Ok(());
        }
        let mut validated = Vec::with_capacity(paths.len());
        for path in paths {
            let bytes = std::fs::read(&path)
                .map_err(|e| format!("could not read font {}: {e}", path.display()))?;
            portable::validate(&bytes)
                .map_err(|e| format!("could not register font {}: {e}", path.display()))?;
            validated.push(ApplicationFont {
                path,
                data: parley::fontique::Blob::new(Arc::new(bytes)),
            });
        }
        files.extend(validated);
        APPLICATION_REVISION.fetch_add(1, std::sync::atomic::Ordering::Release);
    }
    notify_subscribers();
    Ok(())
}

/// Explicit font assets or ordered family fallbacks.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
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
            let name = if let Some(quote) = name.chars().next().filter(|&c| c == '\'' || c == '"') {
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
        Ok(Self::Family(families.into()))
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

/// Outline commands shared by Ebi and the editor's 2D/3D text paths.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum TextSegment {
    Move([f64; 2]),
    Line([f64; 2]),
    Curve([f64; 2], [f64; 2], [f64; 2]),
    Close,
}

pub fn write_svg_path(
    out: &mut String,
    segments: &[TextSegment],
    at: impl Fn([f64; 2]) -> [f64; 2],
) {
    use std::fmt::Write;
    for seg in segments {
        match *seg {
            TextSegment::Move(p) => {
                let [x, y] = at(p);
                write!(out, "M{x},{y} ")
            }
            TextSegment::Line(p) => {
                let [x, y] = at(p);
                write!(out, "L{x},{y} ")
            }
            TextSegment::Curve(a, b, c) => {
                let ([ax, ay], [bx, by], [cx, cy]) = (at(a), at(b), at(c));
                write!(out, "C{ax},{ay} {bx},{by} {cx},{cy} ")
            }
            TextSegment::Close => write!(out, "Z "),
        }
        .expect("write SVG path commands");
    }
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

/// Immutable text geometry, independent of the shaping backend.
pub struct ShapedText {
    /// Bounds and outline use the first-baseline origin (before any alignment).
    pub bounds: [f64; 4],
    pub outline: Arc<Vec<TextSegment>>,
    pub advance: f64,
    /// Translation from the layout's top-left coordinate system to these outlines.
    pub origin: [f64; 2],
    pub missing_glyphs: i32,
    pub color_glyphs: bool,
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
        }
    }
}
