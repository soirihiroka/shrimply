//! Color grading, highlight recovery, transfer conversions, and `.cube` LUT loading.

pub use shrimply_braw::{CubeLut, kelvin_tint_relative_gains};

use std::collections::HashMap;
use std::io::{Read, Seek};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

mod spi;

macro_rules! grading_spaces {
    ($name:ident { $($(#[$attribute:meta])* $variant:ident = $id:literal => $key:literal, $label:literal;)+ }) => {
        #[repr(u32)]
        #[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, serde::Deserialize, serde::Serialize)]
        pub enum $name {
            $($(#[$attribute])* #[serde(rename = $key)] $variant = $id,)+
        }

        impl $name {
            pub const CHOICES: &'static [(&'static str, &'static str)] = &[$(($key, $label),)+];
        }
    };
}

grading_spaces! {
    ColorGradingTransfer {
        #[default]
        Srgb = 0 => "srgb", "sRGB";
        Linear = 1 => "linear", "Linear";
        BmdFilmGen5 = 2 => "bmd_film_gen5", "Blackmagic Film Gen 5";
        BmdFilmGen4 = 3 => "bmd_film_gen4", "Blackmagic Film Gen 4";
        BmdExtendedVideo = 4 => "bmd_extended_video", "Blackmagic Extended Video (curve)";
        AcesCct = 5 => "aces_cct", "ACEScct";
        RedLog3G10 = 6 => "red_log3g10", "RED Log3G10";
        Rec709 = 7 => "rec709", "Rec.709 (camera)";
        Gamma22 = 8 => "gamma_2_2", "Gamma 2.2";
        Gamma24 = 9 => "gamma_2_4", "Gamma 2.4";
        ArriLogC3 = 10 => "arri_log_c3", "ARRI LogC3 (EI 800)";
        ArriLogC4 = 11 => "arri_log_c4", "ARRI LogC4";
        SonySLog3 = 12 => "sony_s_log3", "Sony S-Log3";
        PanasonicVLog = 13 => "panasonic_v_log", "Panasonic V-Log";
        CanonLog2 = 14 => "canon_log2", "Canon Log 2";
        CanonLog3 = 15 => "canon_log3", "Canon Log 3";
        AppleLog = 16 => "apple_log", "Apple Log / Apple Log 2";
        DavinciIntermediate = 17 => "davinci_intermediate", "DaVinci Intermediate";
        Pq = 18 => "pq", "PQ (100-nit linear reference)";
        Hlg = 19 => "hlg", "HLG (scene)";
    }
}

grading_spaces! {
    ColorGradingGamut {
        #[default]
        Rec709 = 0 => "rec709", "sRGB / Rec.709";
        Rec2020 = 1 => "rec2020", "Rec.2020";
        RedWideGamutRgb = 2 => "red_wide_gamut_rgb", "REDWideGamutRGB";
        BmdWideGamutGen5 = 3 => "bmd_wide_gamut_gen5", "Blackmagic Wide Gamut Gen 5";
        P3D65 = 4 => "p3_d65", "P3-D65 (Display P3 primaries)";
        AcesAp0 = 5 => "aces_ap0", "ACES AP0 (ACES2065-1)";
        AcesAp1 = 6 => "aces_ap1", "ACES AP1 (ACEScg / ACEScct)";
        ArriWideGamut3 = 7 => "arri_wide_gamut_3", "ARRI Wide Gamut 3";
        ArriWideGamut4 = 8 => "arri_wide_gamut_4", "ARRI Wide Gamut 4";
        SonySGamut3 = 9 => "sony_s_gamut3", "Sony S-Gamut3";
        SonySGamut3Cine = 10 => "sony_s_gamut3_cine", "Sony S-Gamut3.Cine";
        PanasonicVGamut = 11 => "panasonic_v_gamut", "Panasonic V-Gamut";
        CanonCinemaGamut = 12 => "canon_cinema_gamut", "Canon Cinema Gamut (D65)";
        DavinciWideGamut = 13 => "davinci_wide_gamut", "DaVinci Wide Gamut";
        AppleWideGamut = 14 => "apple_wide_gamut", "Apple Wide Gamut (Apple Log 2)";
    }
}

/// Resolved per-frame color grading parameters evaluated by Ika's compositing shaders.
#[derive(Clone, Debug, PartialEq)]
pub struct ColorGradingSpec {
    pub input_transfer: ColorGradingTransfer,
    pub output_transfer: ColorGradingTransfer,
    pub input_gamut: ColorGradingGamut,
    pub output_gamut: ColorGradingGamut,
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
    pub hue_shift: f32,
    pub vibrance: f32,
    pub mix: f32,
    pub hue_center: f32,
    pub hue_range: f32,
    pub luma_min: f32,
    pub luma_max: f32,
    pub lut: Option<Arc<CubeLut>>,
    pub lut_intensity: f32,
    pub lut_before_grade: bool,
}

impl Default for ColorGradingSpec {
    fn default() -> Self {
        Self {
            input_transfer: ColorGradingTransfer::Srgb,
            output_transfer: ColorGradingTransfer::Srgb,
            input_gamut: ColorGradingGamut::Rec709,
            output_gamut: ColorGradingGamut::Rec709,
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
            hue_shift: 0.0,
            vibrance: 0.0,
            mix: 1.0,
            hue_center: 0.0,
            hue_range: 1.0,
            luma_min: 0.0,
            luma_max: 1.0,
            lut: None,
            lut_intensity: 1.0,
            lut_before_grade: false,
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

struct CachedLut {
    modified: Option<SystemTime>,
    len: u64,
    lut: Result<Arc<CubeLut>, &'static str>,
}

static LUT_CACHE: OnceLock<Mutex<HashMap<PathBuf, CachedLut>>> = OnceLock::new();

/// Load a Cube or Sony Pictures Imageworks LUT, caching the result by file metadata.
pub fn load_lut_cached(path: &str) -> Result<Option<Arc<CubeLut>>, String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let path_buf = PathBuf::from(trimmed);
    let lut_error = |error: &dyn std::fmt::Display| format!("LUT {trimmed}: {error}");
    let meta = std::fs::metadata(&path_buf).map_err(|error| lut_error(&error))?;
    let modified = meta.modified().ok();
    let len = meta.len();

    let cache = LUT_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock()
        && let Some(entry) = guard.get(&path_buf)
        && entry.modified == modified
        && entry.len == len
    {
        return entry
            .lut
            .clone()
            .map(Some)
            .map_err(|error| lut_error(&error));
    }

    let text = std::fs::read_to_string(&path_buf).map_err(|error| lut_error(&error))?;
    let parsed = match path_buf.extension().and_then(|ext| ext.to_str()) {
        Some(ext) if ext.eq_ignore_ascii_case("spi1d") => spi::parse_1d(&text),
        Some(ext) if ext.eq_ignore_ascii_case("spi3d") => spi::parse_3d(&text),
        _ => CubeLut::parse(&text),
    }
    .map(Arc::new);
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
    parsed.map(Some).map_err(|error| lut_error(&error))
}
