use super::settings::{self, VideoEncoder};
use panko_core::Fraction;
use serde::{Deserialize, Serialize};
use shrimply_project_document::project::{self, Project, Time};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportVideoCodec {
    H264,
    H265,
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

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportContainer {
    Mp4,
    Mov,
    Mkv,
    Webm,
    Avi,
    Apng,
    Gif,
}

#[cfg(not(target_arch = "wasm32"))]
use ffmpeg_next::codec::Id as SubtitleCodec;
#[cfg(target_arch = "wasm32")]
pub enum SubtitleCodec {
    MovText,
    Subrip,
    Webvtt,
}
#[cfg(target_arch = "wasm32")]
impl SubtitleCodec {
    const MOV_TEXT: Self = Self::MovText;
    const SUBRIP: Self = Self::Subrip;
    const WEBVTT: Self = Self::Webvtt;
}

type ContainerInfo = (
    &'static str,
    &'static str,
    &'static str,
    &'static [ExportVideoCodec],
    &'static [ExportAudioEncoder],
    Option<SubtitleCodec>,
);

const MP4_A: &[ExportAudioEncoder] = &[
    ExportAudioEncoder::Opus,
    ExportAudioEncoder::ShrimplyAac,
    ExportAudioEncoder::Aac,
    #[cfg(target_os = "macos")]
    ExportAudioEncoder::AudioToolboxAac,
    ExportAudioEncoder::Pcm,
];
const MOV_A: &[ExportAudioEncoder] = &[
    ExportAudioEncoder::Pcm,
    ExportAudioEncoder::ShrimplyAac,
    ExportAudioEncoder::Aac,
    #[cfg(target_os = "macos")]
    ExportAudioEncoder::AudioToolboxAac,
];
const MKV_A: &[ExportAudioEncoder] = &[
    ExportAudioEncoder::Opus,
    ExportAudioEncoder::ShrimplyAac,
    ExportAudioEncoder::Aac,
    #[cfg(target_os = "macos")]
    ExportAudioEncoder::AudioToolboxAac,
    ExportAudioEncoder::Pcm,
    ExportAudioEncoder::Flac,
    ExportAudioEncoder::Mp3,
    ExportAudioEncoder::Vorbis,
];
const AVI_A: &[ExportAudioEncoder] = &[
    ExportAudioEncoder::Pcm,
    ExportAudioEncoder::Mp3,
    ExportAudioEncoder::Aac,
    ExportAudioEncoder::ShrimplyAac,
    ExportAudioEncoder::Flac,
];

macro_rules! container_info {
    ($c:expr; $( $v:ident => ($lbl:literal, $ext:literal, $mux:literal, [$($vc:ident),*], $ac:expr, $sub:expr) ),* $(,)?) => {{
        use {ExportAudioEncoder as A, ExportVideoCodec as V, SubtitleCodec as Id};
        match $c { $( ExportContainer::$v => ($lbl, $ext, $mux, &[$(V::$vc),*], $ac, $sub), )* }
    }};
}

impl ExportContainer {
    pub const ALL: [Self; 7] = [
        Self::Mp4,
        Self::Mov,
        Self::Webm,
        Self::Mkv,
        Self::Avi,
        Self::Gif,
        Self::Apng,
    ];

    pub(super) fn info(self) -> ContainerInfo {
        container_info!(self;
            Mp4 => ("MP4", "mp4", "mp4", [H264, H265, Vp9, Av1, Ffv1], MP4_A, Some(Id::MOV_TEXT)),
            Mov => ("MOV", "mov", "mov", [H264, H265, ProRes, Png, Animation, Ffv1], MOV_A, Some(Id::MOV_TEXT)),
            Mkv => ("MKV", "mkv", "matroska", [H264, H265, Vp8, Vp9, Av1, ProRes, Png, Ffv1], MKV_A, Some(Id::SUBRIP)),
            Webm => ("WebM", "webm", "webm", [Vp8, Vp9, Av1], &[A::Opus, A::Vorbis], Some(Id::WEBVTT)),
            Avi => ("AVI", "avi", "avi", [Ffv1, H264, H265, Vp8, Vp9, Av1, Png, ProRes], AVI_A, None),
            Gif => ("GIF", "gif", "gif", [Gif], &[], None),
            Apng => ("APNG", "apng", "apng", [Apng], &[], None),
        )
    }

    pub fn muxer(self) -> &'static str {
        self.info().2
    }
    pub fn label(self) -> &'static str {
        self.info().0
    }
    pub fn accepts(self, codec: ExportVideoCodec) -> bool {
        self.info().3.contains(&codec)
    }
    pub fn audio_codecs(self) -> &'static [ExportAudioEncoder] {
        self.info().4
    }
    pub fn subtitle_codec(self) -> Option<SubtitleCodec> {
        self.info().5
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportRateControl {
    ConstantQp,
    ConstantQuality,
    ConstantBitrate,
    VariableBitrate,
    VariableBitrateTargetQuality,
    Lossless,
}

pub use crate::audio::Codec as ExportAudioEncoder;

#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct ExportSettings {
    #[serde(skip)]
    pub path: PathBuf,
    #[serde(skip)]
    pub overwrite: bool,
    #[serde(skip)]
    pub benchmark: bool,
    #[serde(skip)]
    pub video_encoder: VideoEncoder,
    pub container: ExportContainer,
    #[serde(skip)]
    pub fps: Fraction,
    pub background_alpha: u8,
    #[serde(flatten)]
    pub format_options: settings::FormatOptions,
    pub rate_control: ExportRateControl,
    pub constant_qp: u32,
    pub crf: u32,
    pub bitrate_kbps: u32,
    pub max_bitrate_kbps: u32,
    pub target_quality: u32,
    pub keyframe_interval_seconds: u32,
    pub b_frames: u32,
    pub include_audio: bool,
    pub include_subtitles: bool,
    pub audio_encoder: ExportAudioEncoder,
    pub audio_sample_rate: u32,
    pub audio_bitrate_kbps: u32,
    pub opus_bitrate_mode: crate::audio::OpusBitrateMode,
}

impl Default for ExportSettings {
    fn default() -> Self {
        Self {
            path: PathBuf::new(),
            overwrite: false,
            benchmark: true,
            video_encoder: VideoEncoder::X264,
            container: ExportContainer::Mp4,
            fps: Fraction::from(30u8),
            background_alpha: 0,
            format_options: settings::FormatOptions::default(),
            rate_control: ExportRateControl::ConstantQp,
            constant_qp: settings::DEFAULT_CONSTANT_QP,
            crf: settings::DEFAULT_CONSTANT_QP,
            bitrate_kbps: settings::DEFAULT_VIDEO_BITRATE_KBPS,
            max_bitrate_kbps: 0,
            target_quality: settings::DEFAULT_CONSTANT_QP,
            keyframe_interval_seconds: 0,
            b_frames: 0,
            include_audio: true,
            include_subtitles: false,
            audio_encoder: ExportAudioEncoder::default(),
            audio_sample_rate: settings::DEFAULT_AUDIO_SAMPLE_RATE,
            audio_bitrate_kbps: settings::DEFAULT_AUDIO_BITRATE_KBPS,
            opus_bitrate_mode: Default::default(),
        }
    }
}

pub fn extension_for_container(container: ExportContainer) -> &'static str {
    container.info().1
}

pub fn export_duration(project: &Project) -> Time {
    project
        .video_tracks
        .iter()
        .flat_map(|t| t.items.iter().map(|i| i.end))
        .chain(
            project
                .audio_tracks
                .iter()
                .flat_map(|t| t.items.iter().map(|i| i.end)),
        )
        .max()
        .unwrap_or(Time::ZERO)
}

impl ExportSettings {
    pub fn duration(&self, project: &Project) -> Time {
        let mut duration = export_duration(project);
        if self.include_subtitles {
            duration = project
                .caption_tracks
                .iter()
                .filter(|t| t.enabled)
                .flat_map(|t| &t.items)
                .map(|i| i.end)
                .fold(duration, Time::max);
        }
        duration
    }
}

pub(super) fn validate_settings(project: &Project, s: &ExportSettings) -> Result<(), String> {
    use ExportVideoCodec::*;
    settings::validate_rate_control(s)?;
    let (sz, codec) = (project.canvas_size, s.video_encoder.codec());
    let even = sz.width.is_multiple_of(2) && sz.height.is_multiple_of(2);
    let odd_ok = matches!(codec, Gif | Png | Animation | Ffv1 | Apng);
    let gif_ok = s.container != ExportContainer::Gif
        || (2..=256).contains(&s.format_options.gif_palette_colors);
    let fps_ok = project::fraction_numerator(s.fps) > 0 && project::fraction_denominator(s.fps) > 0;
    let aud_ok = !s.include_audio || s.container.audio_codecs().contains(&s.audio_encoder);
    let checks = [
        (
            sz.width > 0 && sz.height > 0,
            "Project canvas size must be larger than zero",
        ),
        (
            odd_ok || even,
            "This video codec requires an even canvas width and height",
        ),
        (gif_ok, "GIF palette must contain between 2 and 256 colors"),
        (
            !s.include_audio || s.audio_sample_rate > 0,
            "Audio sample rate must be larger than zero",
        ),
        (fps_ok, "Frame rate must be larger than zero"),
        (
            s.container.accepts(codec),
            "The video codec is incompatible with this container",
        ),
        (
            aud_ok,
            "The audio codec is incompatible with this container",
        ),
        (
            !s.include_subtitles || s.container.subtitle_codec().is_some(),
            "This container cannot include subtitle tracks",
        ),
    ];
    for (ok, msg) in checks {
        if !ok {
            return Err(msg.into());
        }
    }
    Ok(())
}

pub fn video_gop(s: &ExportSettings) -> u32 {
    if s.keyframe_interval_seconds == 0 {
        return 250;
    }
    let num = project::fraction_numerator(s.fps).max(1) as u128;
    let den = project::fraction_denominator(s.fps).max(1) as u128;
    ((s.keyframe_interval_seconds as u128 * num) / den).clamp(1, u32::MAX as u128) as u32
}
