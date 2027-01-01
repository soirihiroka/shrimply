//! Common native-host settings, exact frame-rate parsing, and field choices.
use super::{
    ExportAudioEncoder, ExportContainer, ExportRateControl, ExportSettings, ExportVideoCodec,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use shrimply_project_document::project::Project;
pub use shrimply_project_document::project::frame_rate_choices as frame_rates;
use std::path::PathBuf;

pub const DEFAULT_VIDEO_BITRATE_KBPS: u32 = 10_000;
pub use crate::audio::{
    DEFAULT_BITRATE_KBPS as DEFAULT_AUDIO_BITRATE_KBPS,
    DEFAULT_SAMPLE_RATE as DEFAULT_AUDIO_SAMPLE_RATE,
};
pub const DEFAULT_CONSTANT_QP: u32 = 20;
pub const MAX_CONSTANT_QP: u32 = 51;

mod form;
pub(crate) use form::normalize;
pub use form::schema as schema_for;

#[allow(dead_code)]
#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum EncoderKind {
    Nvenc,
    Qsv,
    Amf,
    Vaapi,
    VideoToolbox,
    MediaCodecHw,
    MediaCodecSw,
    WebCodecs,
    Software,
    Gif,
}

impl EncoderKind {
    pub(crate) fn is_hardware(self) -> bool {
        !matches!(
            self,
            Self::WebCodecs | Self::MediaCodecSw | Self::Software | Self::Gif
        )
    }
}

macro_rules! define_encoders {
    ($( $(#[$m:meta])* $v:ident => ($c:ident, $val:literal, $lbl:literal, $ff:literal, $k:ident) ),* $(,)?) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq, strum::EnumIter)]
        pub enum VideoEncoder { $( $(#[$m])* $v, )* }
        impl VideoEncoder {
            fn meta(self) -> (ExportVideoCodec, &'static str, &'static str, &'static str, EncoderKind) {
                match self { $( $(#[$m])* Self::$v => (ExportVideoCodec::$c, $val, $lbl, $ff, EncoderKind::$k), )* }
            }
        }
    };
}

define_encoders! {
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    H264Nvenc => (H264, "h264-nvenc", "H.264 (NVIDIA NVENC)", "h264_nvenc", Nvenc),
    #[cfg(target_os = "windows")]
    H264Qsv => (H264, "h264-qsv", "H.264 (Intel Quick Sync)", "h264_qsv", Qsv),
    #[cfg(target_os = "windows")]
    H264Amf => (H264, "h264-amf", "H.264 (AMD AMF)", "h264_amf", Amf),
    #[cfg(target_os = "linux")]
    H264Vaapi => (H264, "h264-vaapi", "H.264 (VA-API)", "h264_vaapi", Vaapi),
    #[cfg(target_os = "macos")]
    H264VideoToolbox => (H264, "h264-videotoolbox", "H.264 (VideoToolbox)", "h264_videotoolbox", VideoToolbox),
    #[cfg(target_os = "android")]
    H264MediaCodecHardware => (H264, "h264-mediacodec-hw", "H.264 (MediaCodec HW)", "h264_mediacodec", MediaCodecHw),
    X264 => (H264, "h264-cpu", "H.264 (x264 CPU)", "libx264", Software),
    #[cfg(target_os = "android")]
    H264MediaCodecSoftware => (H264, "h264-mediacodec-cpu", "H.264 (MediaCodec CPU)", "h264_mediacodec", MediaCodecSw),
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    H265Nvenc => (H265, "h265-nvenc", "H.265 (NVIDIA NVENC)", "hevc_nvenc", Nvenc),
    #[cfg(target_os = "windows")]
    H265Qsv => (H265, "h265-qsv", "H.265 (Intel Quick Sync)", "hevc_qsv", Qsv),
    #[cfg(target_os = "windows")]
    H265Amf => (H265, "h265-amf", "H.265 (AMD AMF)", "hevc_amf", Amf),
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    Av1Nvenc => (Av1, "av1-nvenc", "AV1 (NVIDIA NVENC)", "av1_nvenc", Nvenc),
    #[cfg(target_os = "windows")]
    Av1Qsv => (Av1, "av1-qsv", "AV1 (Intel Quick Sync)", "av1_qsv", Qsv),
    #[cfg(target_os = "windows")]
    Av1Amf => (Av1, "av1-amf", "AV1 (AMD AMF)", "av1_amf", Amf),
    #[cfg(target_os = "linux")]
    H265Vaapi => (H265, "h265-vaapi", "H.265 (VA-API)", "hevc_vaapi", Vaapi),
    #[cfg(target_os = "macos")]
    H265VideoToolbox => (H265, "h265-videotoolbox", "H.265 (VideoToolbox)", "hevc_videotoolbox", VideoToolbox),
    #[cfg(target_os = "android")]
    H265MediaCodecHardware => (H265, "h265-mediacodec-hw", "H.265 (MediaCodec HW)", "hevc_mediacodec", MediaCodecHw),
    X265 => (H265, "h265-cpu", "H.265 (x265 CPU)", "libx265", Software),
    #[cfg(target_os = "android")]
    H265MediaCodecSoftware => (H265, "h265-mediacodec-cpu", "H.265 (MediaCodec CPU)", "hevc_mediacodec", MediaCodecSw),
    Vp8 => (Vp8, "vp8", "VP8 (CPU)", "libvpx", Software),
    Vp9 => (Vp9, "vp9", "VP9 (CPU)", "libvpx-vp9", Software),
    Av1 => (Av1, "av1-cpu", "AV1 (CPU)", "libaom-av1", Software),
    #[cfg(target_arch = "wasm32")]
    H264WebCodecs => (H264, "h264-webcodecs", "H.264 (WebCodecs)", "h264", WebCodecs),
    #[cfg(target_arch = "wasm32")]
    H265WebCodecs => (H265, "h265-webcodecs", "H.265 (WebCodecs)", "hevc", WebCodecs),
    #[cfg(target_arch = "wasm32")]
    Vp8WebCodecs => (Vp8, "vp8-webcodecs", "VP8 (WebCodecs)", "vp8", WebCodecs),
    #[cfg(target_arch = "wasm32")]
    Vp9WebCodecs => (Vp9, "vp9-webcodecs", "VP9 (WebCodecs)", "vp9", WebCodecs),
    #[cfg(target_arch = "wasm32")]
    Av1WebCodecs => (Av1, "av1-webcodecs", "AV1 (WebCodecs)", "av1", WebCodecs),
    #[cfg(target_arch = "wasm32")]
    ProRes => (ProRes, "prores", "Apple ProRes", "prores_ks", Software),
    #[cfg(not(target_arch = "wasm32"))]
    ProRes => (ProRes, "prores", "Apple ProRes", "shrimply-prores", Software),
    Png => (Png, "png", "PNG", "png", Software),
    Animation => (Animation, "qtrle", "QuickTime Animation", "qtrle", Software),
    Ffv1 => (Ffv1, "ffv1", "FFV1", "ffv1", Software),
    Apng => (Apng, "apng", "Animated PNG", "apng", Software),
    Gif => (Gif, "gif", "GIF (Software)", "gif", Gif),
}

pub struct Format {
    pub codec: ExportVideoCodec,
    pub value: &'static str,
    pub label: &'static str,
    pub ffmpeg: &'static str,
    pub hardware: bool,
}

fn alias_codec(v: &str) -> Option<ExportVideoCodec> {
    match v {
        "h264" => Some(ExportVideoCodec::H264),
        "h265" => Some(ExportVideoCodec::H265),
        "av1" => Some(ExportVideoCodec::Av1),
        _ => None,
    }
}

impl VideoEncoder {
    pub fn format(self) -> Format {
        let (codec, value, label, ffmpeg, kind) = self.meta();
        Format {
            codec,
            value,
            label,
            ffmpeg,
            hardware: kind.is_hardware(),
        }
    }
    pub fn codec(self) -> ExportVideoCodec {
        self.meta().0
    }
    pub(crate) fn kind(self) -> EncoderKind {
        self.meta().4
    }
    pub fn is_software(self) -> bool {
        self.kind() == EncoderKind::Software
    }
    pub(crate) fn is_mediacodec(self) -> bool {
        matches!(
            self.kind(),
            EncoderKind::MediaCodecHw | EncoderKind::MediaCodecSw
        )
    }

    pub fn request_codec(value: &str) -> Option<ExportVideoCodec> {
        use strum::IntoEnumIterator;
        alias_codec(value).or_else(|| {
            Self::iter()
                .find(|e| e.format().value == value)
                .map(Self::codec)
        })
    }
}

pub struct Encoders(Vec<VideoEncoder>, #[cfg(target_arch = "wasm32")] Value);

impl Encoders {
    pub fn probe(mut supported: impl FnMut(VideoEncoder) -> bool) -> Self {
        use strum::IntoEnumIterator;
        Self(
            VideoEncoder::iter()
                .filter(|&e| match e.kind() {
                    EncoderKind::Gif => true,
                    #[cfg(not(target_arch = "wasm32"))]
                    EncoderKind::Software => {
                        e == VideoEncoder::ProRes
                            || ffmpeg_next::codec::encoder::find_by_name(e.format().ffmpeg)
                                .is_some()
                    }
                    _ => supported(e),
                })
                .collect(),
            #[cfg(target_arch = "wasm32")]
            Value::Null,
        )
    }

    #[cfg(target_arch = "wasm32")]
    pub fn browser(capabilities: Value) -> Self {
        let mut encoders =
            Self::probe(|e| e.is_software() || capabilities[e.format().ffmpeg].is_array());
        encoders.1 = capabilities;
        encoders
    }

    pub fn formats(&self) -> &[VideoEncoder] {
        &self.0
    }

    pub fn preferred(&self, codec: ExportVideoCodec) -> VideoEncoder {
        let mut m = self.0.iter().copied().filter(|e| e.codec() == codec);
        m.clone()
            .find(|e| e.format().hardware)
            .or_else(|| m.next())
            .expect("built-in export encoder")
    }

    pub fn default_encoder(&self) -> VideoEncoder {
        self.preferred(ExportVideoCodec::H265)
    }

    pub fn resolve(&self, value: &str) -> Option<VideoEncoder> {
        if let Some(codec) = alias_codec(value) {
            return self
                .0
                .iter()
                .any(|e| e.codec() == codec)
                .then(|| self.preferred(codec));
        }
        self.0.iter().copied().find(|e| e.format().value == value)
    }
}

#[derive(Clone, Copy)]
pub(super) struct RateMode {
    pub id: ExportRateControl,
    pub label: &'static str,
    pub target_bitrate: bool,
    pub peak_bitrate_min: Option<u32>,
    pub quality: Option<(&'static str, [u32; 2])>,
}

const fn rm(
    id: ExportRateControl,
    label: &'static str,
    target_bitrate: bool,
    peak_bitrate_min: Option<u32>,
    quality: Option<(&'static str, [u32; 2])>,
) -> RateMode {
    RateMode {
        id,
        label,
        target_bitrate,
        peak_bitrate_min,
        quality,
    }
}

pub(super) fn rate_controls(encoder: VideoEncoder) -> &'static [RateMode] {
    use {EncoderKind::*, ExportRateControl::*, ExportVideoCodec::*};
    const CBR: RateMode = rm(ConstantBitrate, "Constant Bitrate (CBR)", true, None, None);
    const VBR: RateMode = rm(VariableBitrate, "Variable Bitrate (VBR)", true, None, None);
    const CVBR: RateMode = RateMode {
        peak_bitrate_min: Some(0),
        ..VBR
    };
    const VVBR: RateMode = RateMode {
        peak_bitrate_min: Some(50),
        ..VBR
    };
    const QP: RateMode = rm(
        ConstantQp,
        "Constant QP",
        false,
        None,
        Some(("constant_qp", [0, MAX_CONSTANT_QP])),
    );
    const AQP: RateMode = RateMode {
        quality: Some(("constant_qp", [0, 255])),
        ..QP
    };
    const CRF: RateMode = rm(
        ConstantQuality,
        "Constant Quality (CRF)",
        false,
        None,
        Some(("crf", [0, 63])),
    );
    const XCRF: RateMode = RateMode {
        peak_bitrate_min: Some(0),
        quality: Some(("crf", [0, 51])),
        ..CRF
    };
    const CQ: RateMode = rm(
        VariableBitrateTargetQuality,
        "Constrained Quality (CQ)",
        true,
        None,
        Some(("crf", [0, 63])),
    );
    const NVQ: RateMode = rm(
        VariableBitrateTargetQuality,
        "Variable Bitrate with Target Quality",
        false,
        Some(0),
        Some(("target_quality", [1, MAX_CONSTANT_QP])),
    );
    const ANVQ: RateMode = RateMode {
        quality: Some(("target_quality", [1, 63])),
        ..NVQ
    };
    const LL: RateMode = rm(Lossless, "Lossless encoding (YUV 4:2:0)", false, None, None);
    match (encoder.kind(), encoder.codec()) {
        (Nvenc, Av1) => &[AQP, CBR, CVBR, ANVQ, LL],
        (Nvenc, _) => &[QP, CBR, CVBR, NVQ, LL],
        (Qsv | Amf, _) => &[QP, CBR, CVBR],
        (Vaapi, _) => &[QP, CBR, VVBR],
        (VideoToolbox, _) => &[CBR, CVBR],
        (MediaCodecHw | MediaCodecSw, _) => &[QP, CBR, VBR],
        (WebCodecs, _) => &[VBR, CBR],
        (Software, H264 | H265) => &[QP, CBR, CVBR, XCRF, LL],
        (Software, Vp8) => &[VBR, CBR, CQ],
        (Software, Vp9 | Av1) => &[CRF, VBR, CBR, CQ],
        _ => &[],
    }
}

pub(super) fn bitrate_control(
    encoder: VideoEncoder,
    mode: ExportRateControl,
) -> Option<&'static RateMode> {
    rate_controls(encoder).iter().find(|c| c.id == mode)
}

pub fn validate_rate_control(settings: &ExportSettings) -> Result<(), String> {
    let encoder = settings.video_encoder;
    if rate_controls(encoder).is_empty() {
        return Ok(());
    }
    let c = bitrate_control(encoder, settings.rate_control)
        .ok_or("The selected rate control is not supported by this encoder")?;
    if let Some((field, [min, max])) = c.quality {
        let (label, value) = match field {
            "constant_qp" => ("Constant QP", settings.constant_qp),
            "crf" => ("CRF", settings.crf),
            "target_quality" => ("Target quality", settings.target_quality),
            _ => unreachable!("known rate control field"),
        };
        if !(min..=max).contains(&value) {
            return Err(format!("{label} must be between {min} and {max}"));
        }
    }
    if c.target_bitrate && settings.bitrate_kbps == 0 {
        return Err("Video bitrate must be larger than zero".into());
    }
    if let Some(min) = c.peak_bitrate_min
        && (settings.max_bitrate_kbps < min
            || (c.target_bitrate
                && settings.max_bitrate_kbps != 0
                && settings.max_bitrate_kbps < settings.bitrate_kbps))
    {
        return Err("Maximum video bitrate is too low for this rate control".into());
    }
    Ok(())
}

macro_rules! ffmpeg_enum {
    ($name:ident { $( $v:ident => $s:literal ),* $(,)? }) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
        #[serde(rename_all = "snake_case")]
        pub enum $name { $( $v, )* }
        impl $name {
            #[cfg_attr(target_os = "android", allow(dead_code))]
            pub(crate) fn as_ffmpeg(self) -> &'static str {
                match self { $( Self::$v => $s, )* }
            }
        }
    };
}

ffmpeg_enum!(ProResProfile { Proxy => "proxy", Lt => "lt", Standard => "standard", Hq => "hq", Rgba => "4444", RgbaXq => "4444xq" });
impl ProResProfile {
    pub(super) fn has_alpha(self) -> bool {
        matches!(self, Self::Rgba | Self::RgbaXq)
    }
}

ffmpeg_enum!(ExportPreset { P1 => "p1", P2 => "p2", P3 => "p3", P4 => "p4", P5 => "p5", P6 => "p6", P7 => "p7" });
ffmpeg_enum!(ExportTuning { UltraHighQuality => "uhq", HighQuality => "hq", LowLatency => "ll", UltraLowLatency => "ull" });
ffmpeg_enum!(ExportMultipass { SinglePass => "disabled", QuarterResolution => "qres", FullResolution => "fullres" });
ffmpeg_enum!(ExportProfile { Main => "main", Main10 => "main10" });

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(default)]
pub struct FormatOptions {
    pub prores_profile: ProResProfile,
    pub loop_animation: bool,
    pub gif_palette_colors: u16,
}

impl Default for FormatOptions {
    fn default() -> Self {
        Self {
            prores_profile: ProResProfile::Hq,
            loop_animation: true,
            gif_palette_colors: 256,
        }
    }
}

pub(super) fn transparency(c: ExportContainer, codec: ExportVideoCodec, p: ProResProfile) -> bool {
    use ExportVideoCodec::*;
    match codec {
        Gif | Png | Animation | Ffv1 | Apng => true,
        ProRes => p.has_alpha(),
        Vp8 | Vp9 => matches!(c, ExportContainer::Webm | ExportContainer::Mkv),
        _ => false,
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct EncoderOptions {
    pub preset: ExportPreset,
    pub tuning: ExportTuning,
    pub multipass: ExportMultipass,
    pub profile: ExportProfile,
    pub look_ahead: bool,
    pub adaptive_quantization: bool,
    pub b_frame_as_reference: bool,
    #[cfg(target_os = "macos")]
    pub videotoolbox_h264_profile: String,
    #[cfg(target_os = "macos")]
    pub videotoolbox_cabac: bool,
    #[cfg(target_os = "macos")]
    pub prioritize_speed: bool,
    #[cfg(target_os = "macos")]
    pub power_efficient: bool,
    #[cfg(target_os = "macos")]
    pub spatial_aq: bool,
    #[cfg(target_os = "macos")]
    pub max_reference_frames: u32,
}

impl Default for EncoderOptions {
    fn default() -> Self {
        Self {
            preset: ExportPreset::P6,
            tuning: ExportTuning::HighQuality,
            multipass: ExportMultipass::QuarterResolution,
            profile: ExportProfile::Main,
            look_ahead: true,
            adaptive_quantization: true,
            b_frame_as_reference: false,
            #[cfg(target_os = "macos")]
            videotoolbox_h264_profile: "high".into(),
            #[cfg(target_os = "macos")]
            videotoolbox_cabac: true,
            #[cfg(target_os = "macos")]
            prioritize_speed: false,
            #[cfg(target_os = "macos")]
            power_efficient: false,
            #[cfg(target_os = "macos")]
            spatial_aq: false,
            #[cfg(target_os = "macos")]
            max_reference_frames: 0,
        }
    }
}

pub struct Configuration {
    pub common: ExportSettings,
    pub encoder: EncoderOptions,
}

pub fn parse_configuration(
    project: &Project,
    path: PathBuf,
    request: &Value,
    encoders: &Encoders,
) -> Result<Configuration, String> {
    let mut values = normalize(project, encoders, request)?;
    if values["kind"] != "video" {
        return Err("Expected a video file type".into());
    }
    let video_encoder = values["video_codec"]
        .as_str()
        .and_then(|v| encoders.resolve(v))
        .ok_or("The selected video encoder is unavailable")?;
    if let Some(map) = values.as_object_mut() {
        map.retain(|_, v| !v.is_null());
    }
    let mut settings: ExportSettings = serde_json::from_value(values.clone())
        .map_err(|e| format!("Invalid export settings: {e}"))?;
    let encoder: EncoderOptions = serde_json::from_value(values.clone())
        .map_err(|e| format!("Invalid encoder settings: {e}"))?;
    let codec = video_encoder.codec();
    let gif = codec == ExportVideoCodec::Gif;
    settings.path = path;
    settings.video_encoder = video_encoder;
    if gif {
        settings.container = ExportContainer::Gif;
    }
    settings.fps = values
        .get("fps")
        .and_then(Value::as_str)
        .map_or(Ok(project.fps), |v| {
            v.parse().map_err(|_| "Invalid exact export frame rate")
        })?;
    if !gif {
        let transparent = values.get("transparent_background") == Some(&Value::Bool(true))
            && video_encoder.kind() != EncoderKind::WebCodecs
            && transparency(
                settings.container,
                codec,
                settings.format_options.prores_profile,
            );
        settings.background_alpha = if transparent { 0 } else { u8::MAX };
    }
    if !bitrate_control(video_encoder, settings.rate_control)
        .is_some_and(|m| m.peak_bitrate_min.is_some())
    {
        settings.max_bitrate_kbps = 0;
    }
    settings.include_audio &= !gif;
    settings.include_subtitles &= !gif;
    super::validate_settings(project, &settings)?;
    Ok(Configuration {
        common: settings,
        encoder,
    })
}
