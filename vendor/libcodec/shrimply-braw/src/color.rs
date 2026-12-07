// SPDX-License-Identifier: LGPL-3.0-or-later

//! Color science, 12-bit linearization, dual-illuminant DNG colorimetry,
//! highlight recovery, transfer/tone curves, and GPU uniforms.

use crate::container::{ClipMetadata, FrameMetadata};
use crate::lut::CubeLut;
use bytemuck::{Pod, Zeroable};

/// Size of the precomputed 1D transfer + tone curve LUT.
pub const CURVE_LUT_LEN: usize = 4096;
/// Linear scene ceiling represented by `t = 1.0` in the quartic-spaced 1D curve LUT.
/// Covers the full Blackmagic Film Gen 5 linear dynamic range (~222.86).
pub const CURVE_MAX_LINEAR: f32 = 256.0;

/// Target working/output RGB gamut for RAW development.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Gamut {
    /// ITU-R BT.709 / sRGB primaries (D65 white point).
    #[default]
    Rec709,
    /// Blackmagic Wide Gamut Gen 5 primaries (D65 white point).
    BmdWideGamutGen5,
    /// DCI-P3 primaries with D65 white point.
    P3D65,
    /// ITU-R BT.2020 primaries (D65 white point).
    Rec2020,
}

impl Gamut {
    /// Parse a viewing gamut name from clip metadata.
    pub fn from_gamut_name(name: &str) -> Self {
        let lower = name.to_ascii_lowercase();
        if lower.contains("blackmagic") || lower.contains("bmd") {
            Self::BmdWideGamutGen5
        } else if lower.contains("2020") {
            Self::Rec2020
        } else if lower.contains("p3") {
            Self::P3D65
        } else {
            Self::Rec709
        }
    }

    /// CIE XYZ (D65) -> linear RGB 3x3 conversion matrix derived from published primaries.
    pub fn xyz_to_rgb_matrix(self) -> [[f32; 3]; 3] {
        // CIE 1931 (x, y) primaries and D65 white point.
        let (r, g, b, w) = match self {
            Self::Rec709 => (
                (0.6400_f64, 0.3300_f64),
                (0.3000, 0.6000),
                (0.1500, 0.0600),
                (0.3127, 0.3290),
            ),
            Self::BmdWideGamutGen5 => (
                (0.7177215_f64, 0.3171181_f64),
                (0.2280410, 0.8615690),
                (0.1005841, -0.0820452),
                (0.3127170, 0.3290312),
            ),
            Self::P3D65 => (
                (0.6800_f64, 0.3200_f64),
                (0.2650, 0.6900),
                (0.1500, 0.0600),
                (0.3127, 0.3290),
            ),
            Self::Rec2020 => (
                (0.7080_f64, 0.2920_f64),
                (0.1700, 0.7970),
                (0.1310, 0.0460),
                (0.3127, 0.3290),
            ),
        };
        let rgb_to_xyz = rgb_to_xyz_from_chromaticities(r, g, b, w);
        let xyz_to_rgb = invert_3x3_f64(rgb_to_xyz);
        mat_f64_to_f32(xyz_to_rgb)
    }
}

/// Output transfer curve for RAW development.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum TransferCurve {
    /// ITU-R BT.709 display-ready transfer.
    #[default]
    Rec709,
    /// Blackmagic Design Extended Video (filmic highlight rolloff).
    BmdExtendedVideo,
    /// Blackmagic Design Film Gen 5 log encoding.
    BmdFilmGen5,
    /// Blackmagic Design Film Gen 4 log encoding.
    BmdFilmGen4,
    /// Blackmagic Design Custom (Film base with tone curve adjustments).
    BmdCustom,
    /// Scene-linear output.
    Linear,
    /// ACEScct log encoding.
    AcesCct,
}

impl TransferCurve {
    /// Parse a viewing gamma string from clip metadata.
    pub fn from_gamma_name(name: &str, bmd_gen: Option<u32>) -> Self {
        let lower = name.to_ascii_lowercase();
        if lower.contains("linear") {
            Self::Linear
        } else if lower.contains("custom") {
            Self::BmdCustom
        } else if lower.contains("extended") {
            Self::BmdExtendedVideo
        } else if lower.contains("film") {
            if bmd_gen == Some(4) {
                Self::BmdFilmGen4
            } else {
                Self::BmdFilmGen5
            }
        } else if lower.contains("aces") {
            Self::AcesCct
        } else {
            Self::Rec709
        }
    }
}

/// Output resolution divisor for BRAW decoding.
///
/// Reduced scales skip higher-frequency bitstream bands on multi-stream frames
/// and sample proportionally fewer output pixels for fast interactive playback.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum DecodeScale {
    /// Full native sensor resolution.
    #[default]
    Full,
    /// Half width and height (1/4 pixels; skips high-frequency streams 2–3 on multi-stream frames).
    Half,
    /// Quarter width and height (1/16 pixels; decodes only stream 0 on multi-stream frames).
    Quarter,
}

impl DecodeScale {
    pub const fn factor(self) -> u32 {
        match self {
            Self::Full => 1,
            Self::Half => 2,
            Self::Quarter => 4,
        }
    }
}

/// Sensor calibration selected from the BRAW camera type.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CameraModel {
    #[default]
    Generic,
    PocketCinema6K,
}

/// User- and metadata-configurable RAW development settings.
#[derive(Clone, Debug)]
pub struct DevelopOptions {
    pub crop_origin: Option<[u32; 2]>,
    pub crop_size: Option<[u32; 2]>,
    pub scale: DecodeScale,
    pub camera_model: CameraModel,
    pub kelvin: Option<f32>,
    pub tint: Option<f32>,
    pub exposure: f32,
    pub iso: Option<u32>,
    pub highlight_recovery: bool,
    pub highlight_recovery_strength: f32,
    pub gamut: Gamut,
    pub transfer: TransferCurve,
    pub contrast: f32,
    pub midpoint: f32,
    pub highlights: f32,
    pub shadows: f32,
    pub saturation: f32,
    pub video_black_level: bool,
    pub lut: Option<CubeLut>,
    pub lut_intensity: f32,
}

impl Default for DevelopOptions {
    fn default() -> Self {
        Self {
            crop_origin: None,
            crop_size: None,
            scale: DecodeScale::Full,
            camera_model: CameraModel::Generic,
            kelvin: None,
            tint: None,
            exposure: 0.0,
            iso: None,
            highlight_recovery: false,
            highlight_recovery_strength: 1.0,
            gamut: Gamut::Rec709,
            transfer: TransferCurve::BmdExtendedVideo,
            contrast: 1.0,
            midpoint: 0.38356,
            highlights: 1.0,
            shadows: 1.0,
            saturation: 1.0,
            video_black_level: false,
            lut: None,
            lut_intensity: 1.0,
        }
    }
}

impl DevelopOptions {
    /// Derive development options from container clip metadata.
    pub fn from_clip_metadata(meta: &ClipMetadata) -> Self {
        let bmd_gen = meta.viewing_bmdgen.unwrap_or(5);
        let transfer = meta
            .viewing_gamma
            .as_deref()
            .map(|g| TransferCurve::from_gamma_name(g, Some(bmd_gen)))
            .unwrap_or(TransferCurve::BmdExtendedVideo);
        let gamut = meta
            .viewing_gamut
            .as_deref()
            .map(Gamut::from_gamut_name)
            .unwrap_or(Gamut::Rec709);

        let mut opts = Self {
            crop_origin: meta.crop_origin,
            crop_size: meta.crop_size,
            camera_model: match meta.camera_type.as_deref() {
                Some("Blackmagic Pocket Cinema Camera 6K") => CameraModel::PocketCinema6K,
                _ => CameraModel::Generic,
            },
            kelvin: meta.white_balance_kelvin,
            tint: meta.white_balance_tint,
            exposure: meta.exposure.unwrap_or(0.0),
            iso: meta.iso,
            gamut,
            transfer,
            lut: meta
                .embedded_lut
                .as_ref()
                .filter(|_| meta.apply_embedded_lut())
                .cloned(),
            ..Self::default()
        };

        // Custom tone curve fields stored in container metadata apply only when
        // viewing gamma is explicitly set to Blackmagic Design Custom.
        if transfer == TransferCurve::BmdCustom {
            opts.contrast = meta.tone_curve.contrast;
            opts.midpoint = meta.tone_curve.midpoint;
            opts.highlights = meta.tone_curve.highlights;
            opts.shadows = meta.tone_curve.shadows;
            opts.saturation = meta.tone_curve.saturation;
            opts.video_black_level = meta.tone_curve.video_black_level;
        }
        opts
    }

    /// Resolve effective `(crop_origin, output_size)` clamped within coded frame bounds
    /// and scaled by `self.scale`.
    pub fn resolve_viewport(&self, coded_w: u32, coded_h: u32) -> ([u32; 2], [u32; 2]) {
        let [ox, oy] = self.crop_origin.unwrap_or([0, 0]);
        let cx = ox.min(coded_w.saturating_sub(1));
        let cy = oy.min(coded_h.saturating_sub(1));
        let max_w = coded_w - cx;
        let max_h = coded_h - cy;
        let [rw, rh] = self.crop_size.unwrap_or([max_w, max_h]);
        let ow = if rw == 0 { max_w } else { rw.min(max_w) };
        let oh = if rh == 0 { max_h } else { rh.min(max_h) };
        let scale = self.scale.factor();
        ([cx, cy], [(ow / scale).max(1), (oh / scale).max(1)])
    }
}

/// GPU uniform parameters for the BRAW transform, deblock, and develop passes.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct GpuParams {
    pub width: u32,
    pub height: u32,
    pub mb_cols: u32,
    pub mb_rows: u32,

    /// Output viewport: `[crop_x, crop_y, out_width, out_height]`.
    pub crop_rect: [u32; 4],

    /// Packed `[wx, wy]` deblocking weights for the 4 flag levels (`i32` pairs).
    pub deblock_w0: [i32; 4],
    pub deblock_w1: [i32; 4],

    /// Linearization piecewise coefficients: `[knee, lin_slope, lin_offset, inv_range]`.
    pub lin_linear: [f32; 4],
    /// Quadratic segment above knee: `[quad_a, quad_b, quad_c, max_linear]`.
    pub lin_quad: [f32; 4],

    /// White balance gains (`rgb`) + exposure scale (`w`).
    pub wb_gains: [f32; 4],

    /// Highlight recovery settings: `[enabled_strength, clip_scale, clip_offset, ref_channel_f32]`.
    pub hr_params: [f32; 4],
    /// Highlight recovery target channel pairs: `[ch0, nbr0, ratio_ref0, ratio_nbr0]` & second pair.
    pub hr_pair0: [f32; 4],
    pub hr_pair1: [f32; 4],

    /// 3x3 color matrix rows (CameraWB -> target Gamut, each padded to `vec4<f32>`).
    pub mat_row0: [f32; 4],
    pub mat_row1: [f32; 4],
    pub mat_row2: [f32; 4],

    /// Grading / output controls: `[saturation, curve_max_linear, lut_intensity, lut_flags]`.
    /// `lut_flags`: bit 0 = 3D LUT active, bit 1 = 1D LUT active, bit 2 = video_black_level,
    /// bit 3 = linear pass-through (skip 1D transfer curve clamping to `[0, 1]`).
    pub grade: [f32; 4],

    /// 3D/1D LUT metadata: `domain_min.xyz` + `lut_size` in `.w`,
    /// `domain_inv_span.xyz` + `decode_scale` in `.w`.
    pub lut_domain_min: [f32; 4],
    pub lut_domain_inv_span: [f32; 4],
}

/// Cache key identifying the 1D transfer + tone curve LUT parameters.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct CurveCacheKey {
    transfer: TransferCurve,
    contrast: u32,
    midpoint: u32,
    highlights: u32,
    shadows: u32,
    video_black_level: bool,
}

impl CurveCacheKey {
    pub(crate) fn from_options(options: &DevelopOptions) -> Self {
        Self {
            transfer: options.transfer,
            contrast: options.contrast.to_bits(),
            midpoint: options.midpoint.to_bits(),
            highlights: options.highlights.to_bits(),
            shadows: options.shadows.to_bits(),
            video_black_level: options.video_black_level,
        }
    }
}

/// Build the quartic-spaced 1D transfer + tone curve LUT covering `[0, CURVE_MAX_LINEAR]`.
pub(crate) fn build_curve_lut(options: &DevelopOptions) -> Vec<f32> {
    let mut curve_lut = Vec::with_capacity(CURVE_LUT_LEN);
    for i in 0..CURVE_LUT_LEN {
        let t = i as f32 / (CURVE_LUT_LEN - 1) as f32;
        let t2 = t * t;
        let linear = CURVE_MAX_LINEAR * t2 * t2;
        let v = if options.transfer == TransferCurve::BmdCustom {
            apply_custom_tone_curve(linear, options)
        } else {
            let base = apply_transfer_curve(linear, options.transfer);
            apply_tone_curve(base, options)
        };
        curve_lut.push(v);
    }
    curve_lut
}

/// Dual-illuminant DNG camera calibration profile (2856K Illuminant A & 6500K D65).
struct CameraProfile {
    base_iso: f32,
    /// Scene-linear radiance scale at `base_iso` and `0 EV` for `[0..1]` sensor linear values.
    radiance_scale: f32,
    /// 12-bit linearization knee and black-level offset `(v - v_shift)^2 - black_sq`.
    lin_knee: f32,
    lin_v_shift: f32,
    lin_black_sq: f32,
    /// White-balance gains (normalized to G = 1) under Illuminant A (2856K) and D65 (6500K).
    wb_2856: [f64; 3],
    wb_6500: [f64; 3],
    /// DNG ForwardMatrix (`CamWB -> XYZ_D65`) under Illuminant A (2856K) and D65 (6500K).
    fm_2856: [[f64; 3]; 3],
    fm_6500: [[f64; 3]; 3],
}

fn camera_profile(model: CameraModel) -> CameraProfile {
    match model {
        CameraModel::Generic => CameraProfile {
            base_iso: 800.0,
            radiance_scale: 10.880,
            lin_knee: 128.0,
            lin_v_shift: 32.0,
            lin_black_sq: 4096.0,
            wb_2856: [1.08645, 1.0, 1.58810],
            wb_6500: [1.52214, 1.0, 1.12622],
            fm_2856: [
                [0.30243, 0.33021, 0.31783],
                [-0.13743, 1.35037, -0.21294],
                [-1.05870, -1.75613, 3.90367],
            ],
            fm_6500: [
                [0.80828, 0.12863, 0.01356],
                [0.16338, 1.22166, -0.38504],
                [-0.23848, -0.71377, 2.04108],
            ],
        },
        // Fit sensor linearization and D65 forward matrices to scene-linear reference
        // renders of Train and Emerald Lake at tungsten and daylight white balance.
        CameraModel::PocketCinema6K => CameraProfile {
            base_iso: 800.0,
            radiance_scale: 23.67606,
            lin_knee: 0.0,
            lin_v_shift: -35.0,
            lin_black_sq: 17_225.0,
            wb_2856: [1.4470089, 1.0, 1.9748629],
            wb_6500: [2.1034300, 1.0, 1.2323253],
            fm_2856: [
                [0.5124234, 0.2226687, 0.2188199],
                [0.0619564, 1.0821469, -0.1404820],
                [-0.1903117, -1.3826037, 2.6656884],
            ],
            fm_6500: [
                [0.9104219, 0.0172685, 0.0183146],
                [0.2930699, 1.0319078, -0.3296753],
                [-0.0180958, -0.6673618, 1.7691728],
            ],
        },
    }
}

/// Build per-frame GPU uniform parameters without recomputing 1D or 3D LUT payloads.
#[allow(clippy::too_many_arguments)]
pub(crate) fn build_gpu_params(
    width: u32,
    height: u32,
    mb_cols: u32,
    mb_rows: u32,
    crop_origin: [u32; 2],
    out_size: [u32; 2],
    deblock_weights: [[i8; 2]; 4],
    frame_meta: FrameMetadata,
    options: &DevelopOptions,
) -> GpuParams {
    let profile = camera_profile(options.camera_model);

    // C1-continuous piecewise linear-quadratic 12-bit linearization:
    // Above knee: q(v) = (v - s)^2 - black_sq = v^2 - 2*s*v + (s^2 - black_sq).
    // Below knee: linear tangent matching q(knee) and q'(knee).
    let knee = profile.lin_knee;
    let shift = profile.lin_v_shift;
    let black_sq = profile.lin_black_sq;
    let quad_a = 1.0_f32;
    let quad_b = -2.0 * shift;
    let quad_c = shift * shift - black_sq;
    let lin_slope = 2.0 * (knee - shift);
    let q_at_knee = (knee - shift) * (knee - shift) - black_sq;
    let lin_offset = q_at_knee - lin_slope * knee;
    let max_linear = (4095.0 - shift) * (4095.0 - shift) - black_sq;
    let inv_range = 1.0 / max_linear;

    // Effective white balance & ISO / exposure.
    let kelvin = options
        .kelvin
        .or(frame_meta.white_balance_kelvin)
        .unwrap_or(5600.0)
        .clamp(2000.0, 15000.0);
    let tint = options
        .tint
        .or(frame_meta.white_balance_tint)
        .unwrap_or(0.0)
        .clamp(-100.0, 100.0);
    let iso = options
        .iso
        .or(frame_meta.iso)
        .unwrap_or(profile.base_iso as u32)
        .clamp(100, 25600);
    let exposure_ev = options.exposure + frame_meta.exposure.unwrap_or(0.0);
    let exposure_gain =
        profile.radiance_scale * (iso as f32 / profile.base_iso) * 2.0_f32.powf(exposure_ev);

    let (wb, forward_matrix) = eval_dng_colorimetry(&profile, kelvin, tint);

    // Determine reference (minimum-gain) channel and highlight recovery ratios.
    let ref_ch = if wb[1] <= wb[0] && wb[1] <= wb[2] {
        1_usize
    } else if wb[0] <= wb[2] {
        0_usize
    } else {
        2_usize
    };
    let others: [usize; 2] = match ref_ch {
        0 => [1, 2],
        1 => [0, 2],
        _ => [0, 1],
    };
    let clip_lo = 0.85_f32;
    let clip_hi = 0.99_f32;
    let clip_scale = 1.0 / (clip_hi - clip_lo);
    let clip_offset = -clip_lo * clip_scale;
    let hr_strength = if options.highlight_recovery {
        options.highlight_recovery_strength.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let pair0 = [
        others[0] as f32,
        others[1] as f32,
        wb[ref_ch] / wb[others[0]].max(1e-4),
        wb[others[1]] / wb[others[0]].max(1e-4),
    ];
    let pair1 = [
        others[1] as f32,
        others[0] as f32,
        wb[ref_ch] / wb[others[1]].max(1e-4),
        wb[others[0]] / wb[others[1]].max(1e-4),
    ];

    // Compose CameraWB -> XYZ_D65 -> Target Gamut 3x3 matrix.
    let xyz_to_gamut = options.gamut.xyz_to_rgb_matrix();
    let cam_to_gamut = mul_3x3_f32(xyz_to_gamut, forward_matrix);
    let mat_row0 = [
        cam_to_gamut[0][0],
        cam_to_gamut[0][1],
        cam_to_gamut[0][2],
        0.0,
    ];
    let mat_row1 = [
        cam_to_gamut[1][0],
        cam_to_gamut[1][1],
        cam_to_gamut[1][2],
        0.0,
    ];
    let mat_row2 = [
        cam_to_gamut[2][0],
        cam_to_gamut[2][1],
        cam_to_gamut[2][2],
        0.0,
    ];

    let scale_f = options.scale.factor() as f32;
    let (lut_flags_bits, lut_domain_min, lut_domain_inv_span) = if let Some(lut) = &options.lut {
        let mut inv_span = [1.0_f32; 3];
        for c in 0..3 {
            inv_span[c] = 1.0 / (lut.domain_max[c] - lut.domain_min[c]).max(1e-6);
        }
        let flag = if lut.is_3d { 1_u32 } else { 2_u32 };
        (
            flag,
            [
                lut.domain_min[0],
                lut.domain_min[1],
                lut.domain_min[2],
                lut.size as f32,
            ],
            [inv_span[0], inv_span[1], inv_span[2], scale_f],
        )
    } else {
        (0_u32, [0.0, 0.0, 0.0, 0.0], [1.0, 1.0, 1.0, scale_f])
    };
    let mut flags_bits = lut_flags_bits;
    if options.video_black_level && options.transfer != TransferCurve::BmdCustom {
        flags_bits |= 4;
    }
    if options.transfer == TransferCurve::Linear {
        flags_bits |= 8;
    }

    GpuParams {
        width,
        height,
        mb_cols,
        mb_rows,
        crop_rect: [crop_origin[0], crop_origin[1], out_size[0], out_size[1]],
        deblock_w0: [
            i32::from(deblock_weights[0][0]),
            i32::from(deblock_weights[0][1]),
            i32::from(deblock_weights[1][0]),
            i32::from(deblock_weights[1][1]),
        ],
        deblock_w1: [
            i32::from(deblock_weights[2][0]),
            i32::from(deblock_weights[2][1]),
            i32::from(deblock_weights[3][0]),
            i32::from(deblock_weights[3][1]),
        ],
        lin_linear: [knee, lin_slope, lin_offset, inv_range],
        lin_quad: [quad_a, quad_b, quad_c, max_linear],
        wb_gains: [wb[0], wb[1], wb[2], exposure_gain],
        hr_params: [hr_strength, clip_scale, clip_offset, ref_ch as f32],
        hr_pair0: pair0,
        hr_pair1: pair1,
        mat_row0,
        mat_row1,
        mat_row2,
        grade: [
            options.saturation.clamp(0.0, 3.0),
            CURVE_MAX_LINEAR,
            options.lut_intensity.clamp(0.0, 1.0),
            flags_bits as f32,
        ],
        lut_domain_min,
        lut_domain_inv_span,
    }
}

/// Compute dual-illuminant DNG white balance gains and interpolated `ForwardMatrix`
/// (`CamWB -> XYZ_D65`) for any `(kelvin, tint)` using mired interpolation and Bradford
/// chromatic adaptation.
fn eval_dng_colorimetry(
    profile: &CameraProfile,
    kelvin: f32,
    tint: f32,
) -> ([f32; 3], [[f32; 3]; 3]) {
    let mired_a = 1_000_000.0 / 2856.0_f64;
    let mired_d65 = 1_000_000.0 / 6500.0_f64;
    let mired = 1_000_000.0 / f64::from(kelvin.clamp(2000.0, 15000.0));
    let t = ((mired - mired_a) / (mired_d65 - mired_a)).clamp(0.0, 1.0);

    let mut fm = [[0.0_f64; 3]; 3];
    for r in 0..3 {
        for c in 0..3 {
            fm[r][c] = profile.fm_2856[r][c] * (1.0 - t) + profile.fm_6500[r][c] * t;
        }
    }

    // Build per-illuminant ColorMatrix (XYZ -> Camera) consistent with `wb_i` and `fm_i`:
    // CM_D65 * XYZ_6500 = 1 / wb_6500, CM_A * XYZ_2856 = 1 / wb_2856.
    let xyz_a = planckian_xyz(2856.0, 0.0);
    let xyz_6500 = planckian_xyz(6500.0, 0.0);
    let xyz_d65 = [0.95047_f64, 1.0, 1.08883];
    let adapt_a_to_d65 = bradford_adaptation(xyz_a, xyz_d65);
    let adapt_6500_to_d65 = bradford_adaptation(xyz_6500, xyz_d65);

    let cm_6500 = scale_rows_3x3(
        mul_3x3_f64(invert_3x3_f64(profile.fm_6500), adapt_6500_to_d65),
        [
            1.0 / profile.wb_6500[0],
            1.0 / profile.wb_6500[1],
            1.0 / profile.wb_6500[2],
        ],
    );
    let cm_2856 = scale_rows_3x3(
        mul_3x3_f64(invert_3x3_f64(profile.fm_2856), adapt_a_to_d65),
        [
            1.0 / profile.wb_2856[0],
            1.0 / profile.wb_2856[1],
            1.0 / profile.wb_2856[2],
        ],
    );

    let mut cm = [[0.0_f64; 3]; 3];
    for r in 0..3 {
        for c in 0..3 {
            cm[r][c] = cm_2856[r][c] * (1.0 - t) + cm_6500[r][c] * t;
        }
    }

    let illum_xyz = planckian_xyz(kelvin, tint);
    let cam_neutral = mul_mat_vec_f64(cm, illum_xyz);
    let raw_wb = [
        1.0 / cam_neutral[0].max(1e-5),
        1.0 / cam_neutral[1].max(1e-5),
        1.0 / cam_neutral[2].max(1e-5),
    ];
    let norm = raw_wb[1].max(1e-5);
    let wb = [
        (raw_wb[0] / norm) as f32,
        1.0_f32,
        (raw_wb[2] / norm) as f32,
    ];
    (wb, mat_f64_to_f32(fm))
}

/// Compute neutral white-balance multipliers relative to a reference Kelvin (e.g. 5600K).
pub fn kelvin_tint_relative_gains(kelvin: f32, tint: f32, reference_kelvin: f32) -> [f32; 3] {
    let target = bradford_lms(planckian_xyz(kelvin.clamp(2000.0, 15000.0), tint));
    let reference = bradford_lms(planckian_xyz(reference_kelvin, 0.0));
    let raw = [
        reference[0] / target[0].max(1e-5),
        reference[1] / target[1].max(1e-5),
        reference[2] / target[2].max(1e-5),
    ];
    let norm = raw[1].max(1e-5);
    [(raw[0] / norm) as f32, 1.0_f32, (raw[2] / norm) as f32]
}

fn planckian_uv(kelvin: f64) -> (f64, f64) {
    // Krystek (1985) CIE 1960 UCS (u, v) Planckian locus approximation.
    let t = kelvin.clamp(1500.0, 25000.0);
    let t2 = t * t;
    let u = (0.860117757 + 1.54118254e-4 * t + 1.28641212e-7 * t2)
        / (1.0 + 8.42420235e-4 * t + 7.08145163e-7 * t2);
    let v = (0.317398726 + 4.22806245e-5 * t + 4.20481691e-8 * t2)
        / (1.0 - 2.89741816e-5 * t + 1.61456053e-7 * t2);
    (u, v)
}

fn planckian_xyz(kelvin: f32, tint: f32) -> [f64; 3] {
    let k = f64::from(kelvin.clamp(1500.0, 25000.0));
    let (u0, v0) = planckian_uv(k);
    let (u1, v1) = planckian_uv(k + 1.0);
    let du = u1 - u0;
    let dv = v1 - v0;
    let len = du.hypot(dv).max(1e-12);
    // Unit normal perpendicular to the Planckian locus pointing toward +v (+Duv / greener illuminant).
    // Positive tint compensates a greener illuminant (+Duv), boosting R/B relative to G (magenta).
    let (mut nu, mut nv) = (-dv / len, du / len);
    if nv < 0.0 {
        nu = -nu;
        nv = -nv;
    }
    let duv = f64::from(tint) * 0.00032;
    let u = (u0 + nu * duv).clamp(0.05, 0.55);
    let v = (v0 + nv * duv).clamp(0.1, 0.45);

    let denom = 2.0 * u - 8.0 * v + 4.0;
    let x = (3.0 * u) / denom;
    let y = (2.0 * v) / denom;
    let y_safe = y.max(1e-5);
    [x / y_safe, 1.0, (1.0 - x - y) / y_safe]
}

const BRADFORD: [[f64; 3]; 3] = [
    [0.8951, 0.2664, -0.1614],
    [-0.7502, 1.7135, 0.0367],
    [0.0389, -0.0685, 1.0296],
];

fn bradford_lms(xyz: [f64; 3]) -> [f64; 3] {
    mul_mat_vec_f64(BRADFORD, xyz)
}

fn bradford_adaptation(src_white: [f64; 3], dst_white: [f64; 3]) -> [[f64; 3]; 3] {
    let src = bradford_lms(src_white);
    let dst = bradford_lms(dst_white);
    let scale = [
        dst[0] / src[0].max(1e-6),
        dst[1] / src[1].max(1e-6),
        dst[2] / src[2].max(1e-6),
    ];
    let inv_b = invert_3x3_f64(BRADFORD);
    mul_3x3_f64(inv_b, scale_rows_3x3(BRADFORD, scale))
}

fn rgb_to_xyz_from_chromaticities(
    r: (f64, f64),
    g: (f64, f64),
    b: (f64, f64),
    w: (f64, f64),
) -> [[f64; 3]; 3] {
    let prim = [
        [r.0 / r.1, g.0 / g.1, b.0 / b.1],
        [1.0, 1.0, 1.0],
        [
            (1.0 - r.0 - r.1) / r.1,
            (1.0 - g.0 - g.1) / g.1,
            (1.0 - b.0 - b.1) / b.1,
        ],
    ];
    let white_xyz = [w.0 / w.1, 1.0, (1.0 - w.0 - w.1) / w.1];
    let s = mul_mat_vec_f64(invert_3x3_f64(prim), white_xyz);
    [
        [prim[0][0] * s[0], prim[0][1] * s[1], prim[0][2] * s[2]],
        [prim[1][0] * s[0], prim[1][1] * s[1], prim[1][2] * s[2]],
        [prim[2][0] * s[0], prim[2][1] * s[1], prim[2][2] * s[2]],
    ]
}

fn scale_rows_3x3(m: [[f64; 3]; 3], s: [f64; 3]) -> [[f64; 3]; 3] {
    [
        [m[0][0] * s[0], m[0][1] * s[0], m[0][2] * s[0]],
        [m[1][0] * s[1], m[1][1] * s[1], m[1][2] * s[1]],
        [m[2][0] * s[2], m[2][1] * s[2], m[2][2] * s[2]],
    ]
}

fn mul_mat_vec_f64(m: [[f64; 3]; 3], v: [f64; 3]) -> [f64; 3] {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

fn mul_3x3_f64(a: [[f64; 3]; 3], b: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let mut out = [[0.0_f64; 3]; 3];
    for r in 0..3 {
        for c in 0..3 {
            out[r][c] = a[r][0] * b[0][c] + a[r][1] * b[1][c] + a[r][2] * b[2][c];
        }
    }
    out
}

fn mul_3x3_f32(a: [[f32; 3]; 3], b: [[f32; 3]; 3]) -> [[f32; 3]; 3] {
    let mut out = [[0.0_f32; 3]; 3];
    for r in 0..3 {
        for c in 0..3 {
            out[r][c] = a[r][0] * b[0][c] + a[r][1] * b[1][c] + a[r][2] * b[2][c];
        }
    }
    out
}

fn invert_3x3_f64(m: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let c00 = m[1][1] * m[2][2] - m[1][2] * m[2][1];
    let c01 = m[1][2] * m[2][0] - m[1][0] * m[2][2];
    let c02 = m[1][0] * m[2][1] - m[1][1] * m[2][0];
    let det = m[0][0] * c00 + m[0][1] * c01 + m[0][2] * c02;
    let inv_det = if det.abs() > 1e-12 { 1.0 / det } else { 1.0 };
    [
        [
            c00 * inv_det,
            (m[0][2] * m[2][1] - m[0][1] * m[2][2]) * inv_det,
            (m[0][1] * m[1][2] - m[0][2] * m[1][1]) * inv_det,
        ],
        [
            c01 * inv_det,
            (m[0][0] * m[2][2] - m[0][2] * m[2][0]) * inv_det,
            (m[0][2] * m[1][0] - m[0][0] * m[1][2]) * inv_det,
        ],
        [
            c02 * inv_det,
            (m[0][1] * m[2][0] - m[0][0] * m[2][1]) * inv_det,
            (m[0][0] * m[1][1] - m[0][1] * m[1][0]) * inv_det,
        ],
    ]
}

fn mat_f64_to_f32(m: [[f64; 3]; 3]) -> [[f32; 3]; 3] {
    [
        [m[0][0] as f32, m[0][1] as f32, m[0][2] as f32],
        [m[1][0] as f32, m[1][1] as f32, m[1][2] as f32],
        [m[2][0] as f32, m[2][1] as f32, m[2][2] as f32],
    ]
}

/// Evaluate a transfer curve on scene-linear light `x >= 0`.
pub fn apply_transfer_curve(x: f32, curve: TransferCurve) -> f32 {
    let x = x.max(0.0);
    match curve {
        TransferCurve::Linear => x.clamp(0.0, 1.0),
        TransferCurve::BmdFilmGen5 | TransferCurve::BmdCustom => {
            const LIN_CUT: f32 = 0.005;
            const A: f32 = 0.08692876;
            const B: f32 = 0.0054940724;
            const C: f32 = 0.5300133;
            const D: f32 = 8.283606;
            const E: f32 = 0.09246575;
            if x < LIN_CUT {
                D * x + E
            } else {
                (A * (x + B).ln() + C).clamp(0.0, 1.0)
            }
        }
        TransferCurve::BmdFilmGen4 => {
            const LIN_CUT: f32 = 0.005;
            const A: f32 = 0.156944;
            const B: f32 = 0.029400;
            const C: f32 = 0.626999;
            if x < LIN_CUT {
                let slope = A / (LIN_CUT + B);
                let y_cut = A * (LIN_CUT + B).ln() + C;
                (y_cut + slope * (x - LIN_CUT)).clamp(0.0, 1.0)
            } else {
                (A * (x + B).ln() + C).clamp(0.0, 1.0)
            }
        }
        TransferCurve::BmdExtendedVideo => {
            let xp = x.powf(0.85);
            ((1.10745 * xp) / (xp + 0.40)).clamp(0.0, 1.0)
        }
        TransferCurve::Rec709 => rec709_oetf(x).clamp(0.0, 1.0),
        TransferCurve::AcesCct => {
            if x <= 0.0078125 {
                10.540238 * x + 0.07290553
            } else {
                ((x.log2() + 9.72) / 17.52).clamp(0.0, 1.0)
            }
        }
    }
}

#[inline]
fn rec709_oetf(v: f32) -> f32 {
    if v < 0.018 {
        4.5 * v
    } else {
        1.099 * v.powf(0.45) - 0.099
    }
}

/// Photographic scene-linear S-curve pivoted at 18% middle grey (`x = 0.18 -> midpoint`)
/// with separate highlight rolloff and shadow lift exponents.
fn apply_custom_tone_curve(x: f32, opts: &DevelopOptions) -> f32 {
    let x = x.max(0.0);
    if x <= 1e-7 {
        return if opts.video_black_level {
            0.0
        } else {
            16.0 / 255.0
        };
    }
    let mid = opts.midpoint.clamp(0.05, 0.95);
    let contrast = opts.contrast.clamp(0.1, 3.0);
    let hi = opts.highlights.clamp(0.1, 3.0);
    let sh = opts.shadows.clamp(0.1, 3.0);
    let u = x / 0.18;
    let p = if u < 1.0 {
        contrast * sh.powf(-0.6)
    } else {
        contrast * hi.powf(0.5)
    };
    let up = u.powf(p);
    let y = (mid * up) / (mid * up + (1.0 - mid));
    if opts.video_black_level {
        y.clamp(0.0, 1.0)
    } else {
        (y * (219.0 / 255.0) + (16.0 / 255.0)).clamp(0.0, 1.0)
    }
}

fn apply_tone_curve(v: f32, opts: &DevelopOptions) -> f32 {
    let mut y = v.clamp(0.0, 1.0);
    let pivot = opts.midpoint.clamp(0.05, 0.95);
    let contrast = opts.contrast.clamp(0.0, 2.0);
    if (contrast - 1.0).abs() > 1e-4 {
        y = ((y - pivot) * contrast + pivot).clamp(0.0, 1.0);
    }
    let hi_delta = (opts.highlights - 1.0).clamp(-1.0, 1.0);
    if hi_delta.abs() > 1e-4 {
        let mask = ((y - pivot) / (1.0 - pivot)).clamp(0.0, 1.0);
        y = (y + hi_delta * 0.25 * mask * mask * (1.0 - y)).clamp(0.0, 1.0);
    }
    let sh_delta = (opts.shadows - 1.0).clamp(-1.0, 1.0);
    if sh_delta.abs() > 1e-4 {
        let mask = ((pivot - y) / pivot).clamp(0.0, 1.0);
        y = (y + sh_delta * 0.25 * mask * mask * y).clamp(0.0, 1.0);
    }
    y
}
