//! Color grading, highlight recovery, transfer conversions, and `.cube` LUT loading.

pub use shrimply_braw::{CubeLut, kelvin_tint_relative_gains};

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

/// Transfer space for color grading input/output conversion.
#[repr(u32)]
#[derive(
    Clone, Copy, Debug, Default, Eq, Hash, PartialEq, serde::Deserialize, serde::Serialize,
)]
#[serde(rename_all = "snake_case")]
pub enum ColorGradingTransfer {
    #[default]
    Srgb = 0,
    Linear = 1,
    BmdFilmGen5 = 2,
    BmdFilmGen4 = 3,
    BmdExtendedVideo = 4,
    AcesCct = 5,
}

/// Resolved per-frame color grading parameters evaluated by Ika's compositing shaders.
#[derive(Clone, Debug, PartialEq)]
pub struct ColorGradingSpec {
    pub input_transfer: ColorGradingTransfer,
    pub output_transfer: ColorGradingTransfer,
    pub kelvin: f32,
    pub tint: f32,
    pub exposure: f32,
    pub highlight_recovery: f32,
    pub contrast: f32,
    pub midpoint: f32,
    pub highlights: f32,
    pub shadows: f32,
    pub saturation: f32,
    pub lut: Option<Arc<CubeLut>>,
    pub lut_intensity: f32,
}

impl Default for ColorGradingSpec {
    fn default() -> Self {
        Self {
            input_transfer: ColorGradingTransfer::Srgb,
            output_transfer: ColorGradingTransfer::Srgb,
            kelvin: 5600.0,
            tint: 0.0,
            exposure: 0.0,
            highlight_recovery: 0.0,
            contrast: 1.0,
            midpoint: 0.5,
            highlights: 0.0,
            shadows: 0.0,
            saturation: 1.0,
            lut: None,
            lut_intensity: 1.0,
        }
    }
}

impl ColorGradingSpec {
    /// White balance RGB multipliers derived from Kelvin and Tint relative to 5600K.
    pub fn wb_gains(&self) -> [f32; 3] {
        kelvin_tint_relative_gains(self.kelvin, self.tint, 5600.0)
    }

    /// LUT domain bounds and inverse span for GPU shaders.
    pub fn lut_layout(&self) -> (u32, u32, [f32; 3], [f32; 3]) {
        if let Some(lut) = &self.lut {
            let mut inv = [1.0_f32; 3];
            for c in 0..3 {
                inv[c] = 1.0 / (lut.domain_max[c] - lut.domain_min[c]).max(1e-6);
            }
            (lut.size, u32::from(lut.is_3d), lut.domain_min, inv)
        } else {
            (0, 0, [0.0; 3], [1.0; 3])
        }
    }
}

struct CachedLut {
    modified: Option<SystemTime>,
    len: u64,
    lut: Option<Arc<CubeLut>>,
}

static LUT_CACHE: OnceLock<Mutex<HashMap<PathBuf, CachedLut>>> = OnceLock::new();

/// Load and parse an Adobe `.cube` 1D or 3D LUT from disk, caching by file metadata.
///
/// Returns `None` if `path` is empty, missing, unreadable, or invalid `.cube` text.
pub fn load_cube_lut_cached(path: &str) -> Option<Arc<CubeLut>> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return None;
    }
    let path_buf = PathBuf::from(trimmed);
    let meta = std::fs::metadata(&path_buf).ok()?;
    let modified = meta.modified().ok();
    let len = meta.len();

    let cache = LUT_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock()
        && let Some(entry) = guard.get(&path_buf)
        && entry.modified == modified
        && entry.len == len
    {
        return entry.lut.clone();
    }

    let text = std::fs::read_to_string(&path_buf).ok()?;
    let parsed = CubeLut::parse(&text).ok().map(Arc::new);
    if let Ok(mut guard) = cache.lock() {
        if guard.len() >= 32 {
            guard.clear();
        }
        guard.insert(
            path_buf,
            CachedLut {
                modified,
                len,
                lut: parsed.clone(),
            },
        );
    }
    parsed
}
