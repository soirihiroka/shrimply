//! Color grading, highlight recovery, transfer conversions, and `.cube` LUT loading.

pub use shrimply_braw::{CubeLut, kelvin_tint_relative_gains};

use shrimply_resource_pipeline::cache::Cache;
use std::io::{Read, Seek};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

mod spi;

pub use shrimply_project_types::{ColorGradingGamut, ColorGradingTransfer};

/// Resolved per-frame Color Space Transform (transfer curve + gamut matrix).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColorSpaceTransformSpec {
    pub input_transfer: ColorGradingTransfer,
    pub input_gamut: ColorGradingGamut,
    pub output_transfer: ColorGradingTransfer,
    pub output_gamut: ColorGradingGamut,
}

impl Default for ColorSpaceTransformSpec {
    fn default() -> Self {
        Self {
            input_transfer: ColorGradingTransfer::Srgb,
            input_gamut: ColorGradingGamut::Rec709,
            output_transfer: ColorGradingTransfer::Srgb,
            output_gamut: ColorGradingGamut::Rec709,
        }
    }
}

impl ColorSpaceTransformSpec {
    pub fn is_identity(self) -> bool {
        self.input_transfer == self.output_transfer && self.input_gamut == self.output_gamut
    }
}

/// Resolved per-frame 1D/3D LUT application.
#[derive(Clone, Debug, PartialEq)]
pub struct LutSpec {
    pub lut: Option<Arc<CubeLut>>,
    pub intensity: f32,
}

impl Default for LutSpec {
    fn default() -> Self {
        Self {
            lut: None,
            intensity: 1.0,
        }
    }
}

impl LutSpec {
    pub fn is_identity(&self) -> bool {
        self.lut.is_none() || self.intensity <= 1e-4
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

/// Resolved per-frame color grading parameters evaluated by Ika's compositing shaders.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColorGradingSpec {
    pub kelvin: f32,
    pub tint: f32,
    pub exposure: f32,
    pub highlight_recovery: f32,
    pub contrast: f32,
    pub midpoint: f32,
    pub highlights: f32,
    pub shadows: f32,
    pub saturation: f32,
    pub lift: [f32; 3],
    pub gamma: [f32; 3],
    pub gain: [f32; 3],
    pub offset: [f32; 3],
    pub lift_saturation: f32,
    pub gamma_saturation: f32,
    pub gain_saturation: f32,
    pub hue_shift: f32,
    pub vibrance: f32,
    pub mix: f32,
    pub hue_center: f32,
    pub hue_range: f32,
    pub luma_min: f32,
    pub luma_max: f32,
}

impl Default for ColorGradingSpec {
    fn default() -> Self {
        Self {
            kelvin: 5600.0,
            tint: 0.0,
            exposure: 0.0,
            highlight_recovery: 0.0,
            contrast: 1.0,
            midpoint: 0.5,
            highlights: 0.0,
            shadows: 0.0,
            saturation: 1.0,
            lift: [0.0; 3],
            gamma: [1.0; 3],
            gain: [1.0; 3],
            offset: [0.0; 3],
            lift_saturation: 1.0,
            gamma_saturation: 1.0,
            gain_saturation: 1.0,
            hue_shift: 0.0,
            vibrance: 0.0,
            mix: 1.0,
            hue_center: 0.0,
            hue_range: 1.0,
            luma_min: 0.0,
            luma_max: 1.0,
        }
    }
}

impl ColorGradingSpec {
    /// White balance RGB multipliers derived from Kelvin and Tint relative to 5600K.
    pub fn wb_gains(&self) -> [f32; 3] {
        kelvin_tint_relative_gains(self.kelvin, self.tint, 5600.0)
    }

    pub fn is_identity(&self) -> bool {
        let d = Self::default();
        self.mix <= 1e-4
            || ((self.kelvin - d.kelvin).abs() < 1e-3
                && self.tint.abs() < 1e-4
                && self.exposure.abs() < 1e-4
                && self.highlight_recovery.abs() < 1e-4
                && (self.contrast - 1.0).abs() < 1e-4
                && self.highlights.abs() < 1e-4
                && self.shadows.abs() < 1e-4
                && (self.saturation - 1.0).abs() < 1e-4
                && (self.lift_saturation - 1.0).abs() < 1e-4
                && (self.gamma_saturation - 1.0).abs() < 1e-4
                && (self.gain_saturation - 1.0).abs() < 1e-4
                && self.lift.iter().all(|&v| v.abs() < 1e-4)
                && self.gamma.iter().all(|&v| (v - 1.0).abs() < 1e-4)
                && self.gain.iter().all(|&v| (v - 1.0).abs() < 1e-4)
                && self.offset.iter().all(|&v| v.abs() < 1e-4)
                && self.hue_shift.abs() < 1e-4
                && self.vibrance.abs() < 1e-4)
    }
}

/// Read the embedded look. An empty result means the decoder already applies it.
pub fn read_braw_grading_lut(
    reader: &mut (impl Read + Seek),
) -> Result<Option<CubeLut>, &'static str> {
    let metadata = shrimply_braw::ClipIndex::parse(reader)?.metadata;
    let applied = metadata.apply_embedded_lut();
    metadata
        .embedded_lut
        .map(|lut| (!applied).then_some(lut))
        .ok_or("This BRAW clip has no embedded LUT")
}

/// Identify the look or technical conversion for a new BRAW grade.
pub fn read_braw_input_transform(
    reader: &mut (impl Read + Seek),
) -> Result<BrawInputTransform, &'static str> {
    use shrimply_braw::{DevelopOptions, Gamut, TransferCurve};

    let metadata = shrimply_braw::ClipIndex::parse(reader)?.metadata;
    if metadata.embedded_lut.is_some() {
        return Ok(BrawInputTransform::Embedded);
    }
    let options = DevelopOptions::from_clip_metadata(&metadata);
    let transfer = match options.transfer {
        TransferCurve::Linear => ColorGradingTransfer::Linear,
        TransferCurve::BmdFilmGen4 => ColorGradingTransfer::BmdFilmGen4,
        TransferCurve::BmdFilmGen5 => ColorGradingTransfer::BmdFilmGen5,
        TransferCurve::AcesCct => ColorGradingTransfer::AcesCct,
        TransferCurve::BmdExtendedVideo => ColorGradingTransfer::BmdExtendedVideo,
        TransferCurve::Rec709 => ColorGradingTransfer::Rec709,
        TransferCurve::BmdCustom => return Ok(BrawInputTransform::AsShot),
    };
    let gamut = match options.gamut {
        Gamut::Rec709 => ColorGradingGamut::Rec709,
        Gamut::BmdWideGamutGen5 => ColorGradingGamut::BmdWideGamutGen5,
        Gamut::P3D65 => ColorGradingGamut::P3D65,
        Gamut::Rec2020 => ColorGradingGamut::Rec2020,
    };
    if gamut == ColorGradingGamut::Rec709
        && matches!(
            transfer,
            ColorGradingTransfer::BmdExtendedVideo | ColorGradingTransfer::Rec709
        )
    {
        return Ok(BrawInputTransform::AsShot);
    }
    Ok(BrawInputTransform::Convert { transfer, gamut })
}

pub enum BrawInputTransform {
    Embedded,
    Convert {
        transfer: ColorGradingTransfer,
        gamut: ColorGradingGamut,
    },
    AsShot,
}

type LutCacheKey = (PathBuf, Option<SystemTime>, u64);
type LutCacheEntry = Result<Arc<CubeLut>, &'static str>;

static LUT_CACHE: OnceLock<Mutex<Cache<LutCacheKey, (), LutCacheEntry>>> = OnceLock::new();

/// Load a Cube or Sony Pictures Imageworks LUT, caching the result by file metadata.
pub fn load_lut_cached(path: &str) -> Result<Option<Arc<CubeLut>>, String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let path_buf = PathBuf::from(trimmed);
    let lut_error = |error: &dyn std::fmt::Display| format!("LUT {trimmed}: {error}");
    let meta = std::fs::metadata(&path_buf).map_err(|error| lut_error(&error))?;
    let key = (path_buf.clone(), meta.modified().ok(), meta.len());

    let cache = LUT_CACHE.get_or_init(|| Mutex::new(Cache::new(usize::MAX, 32)));
    if let Ok(mut guard) = cache.lock()
        && let Some(entry) = guard.get(&key)
    {
        return entry.map(Some).map_err(|error| lut_error(&error));
    }

    let text = std::fs::read_to_string(&path_buf).map_err(|error| lut_error(&error))?;
    let parsed = parse_lut(&path_buf, &text);
    if let Ok(mut guard) = cache.lock() {
        guard.insert(key, parsed.clone(), 0);
    }
    parsed.map(Some).map_err(|error| lut_error(&error))
}

pub fn parse_lut(path: &std::path::Path, text: &str) -> Result<Arc<CubeLut>, &'static str> {
    match path.extension().and_then(|ext| ext.to_str()) {
        Some(ext) if ext.eq_ignore_ascii_case("spi1d") => spi::parse_1d(text),
        Some(ext) if ext.eq_ignore_ascii_case("spi3d") => spi::parse_3d(text),
        _ => CubeLut::parse(text),
    }
    .map(Arc::new)
}
