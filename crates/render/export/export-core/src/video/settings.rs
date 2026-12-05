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

#[derive(Clone, Copy, Debug, Eq, PartialEq, strum::EnumIter)]
pub enum VideoEncoder {
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    H264Nvenc,
    #[cfg(target_os = "linux")]
    H264Vaapi,
    #[cfg(target_os = "macos")]
    H264VideoToolbox,
    #[cfg(target_os = "android")]
    H264MediaCodecHardware,
    X264,
    #[cfg(target_os = "android")]
    H264MediaCodecSoftware,
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    H265Nvenc,
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    Av1Nvenc,
    #[cfg(target_os = "linux")]
    H265Vaapi,
    #[cfg(target_os = "macos")]
    H265VideoToolbox,
    #[cfg(target_os = "android")]
    H265MediaCodecHardware,
    X265,
    #[cfg(target_os = "android")]
    H265MediaCodecSoftware,
    Vp8,
    Vp9,
    Av1,
    ProRes,
    Png,
    Animation,
    Ffv1,
    Apng,
    Gif,
}

pub struct Format {
    pub codec: ExportVideoCodec,
    pub value: &'static str,
    pub label: &'static str,
    pub ffmpeg: &'static str,
    pub hardware: bool,
}

impl VideoEncoder {
    pub fn format(self) -> Format {
        use ExportVideoCodec::*;
        let (codec, value, label, ffmpeg, hardware) = match self {
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            Self::H264Nvenc => (
                H264,
                "h264-nvenc",
                "H.264 (NVIDIA NVENC)",
                "h264_nvenc",
                true,
            ),
            #[cfg(target_os = "linux")]
            Self::H264Vaapi => (
                H264,
                "h264-vaapi",
                "H.264 (Intel VA-API)",
                "h264_vaapi",
                true,
            ),
            #[cfg(target_os = "macos")]
            Self::H264VideoToolbox => (
                H264,
                "h264-videotoolbox",
                "H.264 (VideoToolbox)",
                "h264_videotoolbox",
                true,
            ),
            #[cfg(target_os = "android")]
            Self::H264MediaCodecHardware => (
                H264,
                "h264-mediacodec-hw",
                "H.264 (MediaCodec HW)",
                "h264_mediacodec",
                true,
            ),
            Self::X264 => (H264, "h264-cpu", "H.264 (x264 CPU)", "libx264", false),
            #[cfg(target_os = "android")]
            Self::H264MediaCodecSoftware => (
                H264,
                "h264-mediacodec-cpu",
                "H.264 (MediaCodec CPU)",
                "h264_mediacodec",
                false,
            ),
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            Self::H265Nvenc => (
                H265,
                "h265-nvenc",
                "H.265 (NVIDIA NVENC)",
                "hevc_nvenc",
                true,
            ),
            #[cfg(target_os = "linux")]
            Self::H265Vaapi => (
                H265,
                "h265-vaapi",
                "H.265 (Intel VA-API)",
                "hevc_vaapi",
                true,
            ),
            #[cfg(target_os = "macos")]
            Self::H265VideoToolbox => (
                H265,
                "h265-videotoolbox",
                "H.265 (VideoToolbox)",
                "hevc_videotoolbox",
                true,
            ),
            #[cfg(target_os = "android")]
            Self::H265MediaCodecHardware => (
                H265,
                "h265-mediacodec-hw",
                "H.265 (MediaCodec HW)",
                "hevc_mediacodec",
                true,
            ),
            Self::X265 => (H265, "h265-cpu", "H.265 (x265 CPU)", "libx265", false),
            #[cfg(target_os = "android")]
            Self::H265MediaCodecSoftware => (
                H265,
                "h265-mediacodec-cpu",
                "H.265 (MediaCodec CPU)",
                "hevc_mediacodec",
                false,
            ),
            Self::Vp8 => (Vp8, "vp8", "VP8 (CPU)", "libvpx", false),
            Self::Vp9 => (Vp9, "vp9", "VP9 (CPU)", "libvpx-vp9", false),
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            Self::Av1Nvenc => (Av1, "av1-nvenc", "AV1 (NVIDIA NVENC)", "av1_nvenc", true),
            Self::Av1 => (Av1, "av1-cpu", "AV1 (CPU)", "libaom-av1", false),
            Self::ProRes => (ProRes, "prores", "Apple ProRes", "prores_ks", false),
            Self::Png => (Png, "png", "PNG", "png", false),
            Self::Animation => (Animation, "qtrle", "QuickTime Animation", "qtrle", false),
            Self::Ffv1 => (Ffv1, "ffv1", "FFV1", "ffv1", false),
            Self::Apng => (Apng, "apng", "Animated PNG", "apng", false),
            Self::Gif => (Gif, "gif", "GIF (Software)", "gif", false),
        };
        Format {
            codec,
            value,
            label,
            ffmpeg,
            hardware,
        }
    }

    pub fn codec(self) -> ExportVideoCodec {
        self.format().codec
    }

    pub fn is_software(self) -> bool {
        !self.format().hardware && !self.is_mediacodec() && self != Self::Gif
    }

    pub fn is_nvenc(self) -> bool {
        match self {
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            Self::H264Nvenc | Self::H265Nvenc | Self::Av1Nvenc => true,
            _ => false,
        }
    }

    fn is_vaapi(self) -> bool {
        match self {
            #[cfg(target_os = "linux")]
            Self::H264Vaapi | Self::H265Vaapi => true,
            _ => false,
        }
    }

    fn is_mediacodec(self) -> bool {
        match self {
            #[cfg(target_os = "android")]
            Self::H264MediaCodecHardware
            | Self::H265MediaCodecHardware
            | Self::H264MediaCodecSoftware
            | Self::H265MediaCodecSoftware => true,
            _ => false,
        }
    }

    pub fn request_codec(value: &str) -> Option<ExportVideoCodec> {
        use strum::IntoEnumIterator;
        match value {
            "h264" => Some(ExportVideoCodec::H264),
            "h265" => Some(ExportVideoCodec::H265),
            "av1" => Some(ExportVideoCodec::Av1),
            value => Self::iter()
                .find(|encoder| encoder.format().value == value)
                .map(Self::codec),
        }
    }
}

pub struct Encoders(Vec<VideoEncoder>);

impl Encoders {
    pub fn probe(mut supported: impl FnMut(VideoEncoder) -> bool) -> Self {
        use strum::IntoEnumIterator;
        Self(
            VideoEncoder::iter()
                .filter(|encoder| match encoder {
                    VideoEncoder::Gif => true,
                    encoder if encoder.is_software() => {
                        ffmpeg_next::codec::encoder::find_by_name(encoder.format().ffmpeg).is_some()
                    }
                    encoder => supported(*encoder),
                })
                .collect(),
        )
    }

    pub fn formats(&self) -> &[VideoEncoder] {
        &self.0
    }

    pub fn preferred(&self, codec: ExportVideoCodec) -> VideoEncoder {
        let mut matching = self
            .0
            .iter()
            .copied()
            .filter(|encoder| encoder.codec() == codec);
        matching
            .clone()
            .find(|encoder| encoder.format().hardware)
            .or_else(|| matching.next())
            .expect("built-in export encoder")
    }

    pub fn default_encoder(&self) -> VideoEncoder {
        self.preferred(ExportVideoCodec::H265)
    }

    pub fn resolve(&self, value: &str) -> Option<VideoEncoder> {
        match value {
            "h264" => Some(self.preferred(ExportVideoCodec::H264)),
            "h265" => Some(self.preferred(ExportVideoCodec::H265)),
            "av1" => self
                .0
                .iter()
                .any(|encoder| encoder.codec() == ExportVideoCodec::Av1)
                .then(|| self.preferred(ExportVideoCodec::Av1)),
            value => self
                .0
                .iter()
                .copied()
                .find(|encoder| encoder.format().value == value),
        }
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

pub(super) fn rate_controls(encoder: VideoEncoder) -> &'static [RateMode] {
    use ExportRateControl::*;
    const CBR: RateMode = RateMode {
        id: ConstantBitrate,
        label: "Constant Bitrate (CBR)",
        target_bitrate: true,
        peak_bitrate_min: None,
        quality: None,
    };
    const VBR: RateMode = RateMode {
        id: VariableBitrate,
        label: "Variable Bitrate (VBR)",
        ..CBR
    };
    const CAPPED_VBR: RateMode = RateMode {
        peak_bitrate_min: Some(0),
        ..VBR
    };
    const QP: RateMode = RateMode {
        id: ConstantQp,
        label: "Constant QP",
        target_bitrate: false,
        quality: Some(("constant_qp", [0, MAX_CONSTANT_QP])),
        ..CBR
    };
    const CRF: RateMode = RateMode {
        id: ConstantQuality,
        label: "Constant Quality (CRF)",
        quality: Some(("crf", [0, 63])),
        ..QP
    };
    const X26X_CRF: RateMode = RateMode {
        peak_bitrate_min: Some(0),
        quality: Some(("crf", [0, 51])),
        ..CRF
    };
    const CONSTRAINED_QUALITY: RateMode = RateMode {
        id: VariableBitrateTargetQuality,
        label: "Constrained Quality (CQ)",
        target_bitrate: true,
        ..CRF
    };
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    const NVENC_QUALITY: RateMode = RateMode {
        id: VariableBitrateTargetQuality,
        label: "Variable Bitrate with Target Quality",
        peak_bitrate_min: Some(0),
        quality: Some(("target_quality", [1, MAX_CONSTANT_QP])),
        ..QP
    };
    const LOSSLESS: RateMode = RateMode {
        id: Lossless,
        label: "Lossless encoding (YUV 4:2:0)",
        quality: None,
        ..QP
    };
    match encoder {
        VideoEncoder::Gif
        | VideoEncoder::Apng
        | VideoEncoder::ProRes
        | VideoEncoder::Png
        | VideoEncoder::Animation
        | VideoEncoder::Ffv1 => &[],
        VideoEncoder::X264 | VideoEncoder::X265 => &[QP, CBR, CAPPED_VBR, X26X_CRF, LOSSLESS],
        VideoEncoder::Vp8 => &[VBR, CBR, CONSTRAINED_QUALITY],
        VideoEncoder::Vp9 | VideoEncoder::Av1 => &[CRF, VBR, CBR, CONSTRAINED_QUALITY],
        #[cfg(target_os = "macos")]
        VideoEncoder::H264VideoToolbox | VideoEncoder::H265VideoToolbox => &[CBR, CAPPED_VBR],
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        VideoEncoder::Av1Nvenc => &[
            RateMode {
                quality: Some(("constant_qp", [0, 255])),
                ..QP
            },
            CBR,
            CAPPED_VBR,
            RateMode {
                quality: Some(("target_quality", [1, 63])),
                ..NVENC_QUALITY
            },
            LOSSLESS,
        ],
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        VideoEncoder::H264Nvenc | VideoEncoder::H265Nvenc => {
            &[QP, CBR, CAPPED_VBR, NVENC_QUALITY, LOSSLESS]
        }
        #[cfg(target_os = "linux")]
        VideoEncoder::H264Vaapi | VideoEncoder::H265Vaapi => &[
            QP,
            CBR,
            RateMode {
                peak_bitrate_min: Some(50),
                ..VBR
            },
        ],
        #[cfg(target_os = "android")]
        VideoEncoder::H264MediaCodecHardware
        | VideoEncoder::H264MediaCodecSoftware
        | VideoEncoder::H265MediaCodecHardware
        | VideoEncoder::H265MediaCodecSoftware => &[QP, CBR, VBR],
    }
}

pub(super) fn bitrate_control(
    encoder: VideoEncoder,
    mode: ExportRateControl,
) -> Option<&'static RateMode> {
    rate_controls(encoder)
        .iter()
        .find(|control| control.id == mode)
}

pub fn validate_rate_control(settings: &ExportSettings) -> Result<(), String> {
    let encoder = settings.video_encoder;
    if rate_controls(encoder).is_empty() {
        return Ok(());
    }
    let control = bitrate_control(encoder, settings.rate_control)
        .ok_or("The selected rate control is not supported by this encoder")?;
    if let Some((field, [min, max])) = control.quality {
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
    if control.target_bitrate && settings.bitrate_kbps == 0 {
        return Err("Video bitrate must be larger than zero".into());
    }
    if let Some(min) = control.peak_bitrate_min {
        let max = settings.max_bitrate_kbps;
        if max < min || (control.target_bitrate && max != 0 && max < settings.bitrate_kbps) {
            return Err("Maximum video bitrate is too low for this rate control".into());
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProResProfile {
    Proxy,
    Lt,
    Standard,
    #[default]
    Hq,
    Rgba,
    RgbaXq,
}

impl ProResProfile {
    pub(super) fn has_alpha(self) -> bool {
        matches!(self, Self::Rgba | Self::RgbaXq)
    }
}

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
            prores_profile: ProResProfile::default(),
            loop_animation: true,
            gif_palette_colors: 256,
        }
    }
}

pub(super) fn transparency(
    container: ExportContainer,
    codec: ExportVideoCodec,
    profile: ProResProfile,
) -> bool {
    match codec {
        ExportVideoCodec::Gif
        | ExportVideoCodec::Png
        | ExportVideoCodec::Animation
        | ExportVideoCodec::Ffv1
        | ExportVideoCodec::Apng => true,
        ExportVideoCodec::ProRes => profile.has_alpha(),
        ExportVideoCodec::Vp8 | ExportVideoCodec::Vp9 => {
            matches!(container, ExportContainer::Webm | ExportContainer::Mkv)
        }
        _ => false,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportPreset {
    P1,
    P2,
    P3,
    P4,
    P5,
    P6,
    P7,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportTuning {
    UltraHighQuality,
    HighQuality,
    LowLatency,
    UltraLowLatency,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportMultipass {
    SinglePass,
    QuarterResolution,
    FullResolution,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportProfile {
    Main,
    Main10,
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

#[derive(Default, Deserialize)]
struct Input {
    container: Option<ExportContainer>,
    fps: Option<String>,
    background_alpha: Option<u8>,
    transparent_background: Option<bool>,
    rate_control: Option<ExportRateControl>,
    constant_qp: Option<u32>,
    crf: Option<u32>,
    bitrate_kbps: Option<u32>,
    max_bitrate_kbps: Option<u32>,
    target_quality: Option<u32>,
    keyframe_interval_seconds: Option<u32>,
    b_frames: Option<u32>,
    include_audio: Option<bool>,
    include_subtitles: Option<bool>,
    audio_encoder: Option<ExportAudioEncoder>,
    audio_sample_rate: Option<u32>,
    audio_bitrate_kbps: Option<u32>,
    opus_bitrate_mode: Option<crate::audio::OpusBitrateMode>,
    #[serde(flatten)]
    format_options: FormatOptions,
}

pub fn parse_configuration(
    project: &Project,
    path: PathBuf,
    request: &Value,
    encoders: &Encoders,
) -> Result<Configuration, String> {
    let values = normalize(project, encoders, request)?;
    if values["kind"] != "video" {
        return Err("Expected a video file type".into());
    }
    let video_encoder = values["video_codec"]
        .as_str()
        .and_then(|value| encoders.resolve(value))
        .ok_or("The selected video encoder is unavailable")?;
    let input: Input = serde_json::from_value(values.clone())
        .map_err(|error| format!("Invalid export settings: {error}"))?;
    let encoder: EncoderOptions = serde_json::from_value(values)
        .map_err(|error| format!("Invalid encoder settings: {error}"))?;
    let codec = video_encoder.codec();
    let rate_control = input.rate_control.unwrap_or(ExportRateControl::ConstantQp);
    let control = bitrate_control(video_encoder, rate_control);
    let settings = ExportSettings {
        path,
        overwrite: false,
        benchmark: true,
        video_encoder,
        container: if codec == ExportVideoCodec::Gif {
            ExportContainer::Gif
        } else {
            input.container.unwrap_or(ExportContainer::Mp4)
        },
        fps: input.fps.map_or(Ok(project.fps), |value| {
            value.parse().map_err(|_| "Invalid exact export frame rate")
        })?,
        background_alpha: if codec == ExportVideoCodec::Gif {
            input.background_alpha.unwrap_or(0)
        } else if input.transparent_background == Some(true)
            && transparency(
                input.container.unwrap_or(ExportContainer::Mp4),
                codec,
                input.format_options.prores_profile,
            )
        {
            0
        } else {
            u8::MAX
        },
        format_options: input.format_options,
        rate_control,
        constant_qp: input.constant_qp.unwrap_or(DEFAULT_CONSTANT_QP),
        crf: input.crf.unwrap_or(DEFAULT_CONSTANT_QP),
        bitrate_kbps: input.bitrate_kbps.unwrap_or(DEFAULT_VIDEO_BITRATE_KBPS),
        max_bitrate_kbps: if control.is_some_and(|mode| mode.peak_bitrate_min.is_some()) {
            input.max_bitrate_kbps.unwrap_or_default()
        } else {
            0
        },
        target_quality: input.target_quality.unwrap_or(DEFAULT_CONSTANT_QP),
        keyframe_interval_seconds: input.keyframe_interval_seconds.unwrap_or(0),
        b_frames: input.b_frames.unwrap_or(0),
        include_audio: codec != ExportVideoCodec::Gif && input.include_audio.unwrap_or(true),
        include_subtitles: codec != ExportVideoCodec::Gif
            && input.include_subtitles.unwrap_or(false),
        audio_encoder: input.audio_encoder.unwrap_or_default(),
        audio_sample_rate: input.audio_sample_rate.unwrap_or(DEFAULT_AUDIO_SAMPLE_RATE),
        audio_bitrate_kbps: input
            .audio_bitrate_kbps
            .unwrap_or(DEFAULT_AUDIO_BITRATE_KBPS),
        opus_bitrate_mode: input.opus_bitrate_mode.unwrap_or_default(),
    };
    super::validate_settings(project, &settings)?;
    if settings.video_encoder.format().hardware
        && settings.video_encoder.codec() == ExportVideoCodec::H264
        && encoder.profile == ExportProfile::Main10
    {
        return Err("H.264 encoding does not support Main10; use H.265".into());
    }
    Ok(Configuration {
        common: settings,
        encoder,
    })
}
