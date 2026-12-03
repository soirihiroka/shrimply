use shrimply_editing_api::protocol::RenderProjectRequest;
use shrimply_export_core::video::settings::{
    DEFAULT_AUDIO_BITRATE_KBPS, DEFAULT_AUDIO_SAMPLE_RATE, DEFAULT_VIDEO_BITRATE_KBPS, VideoEncoder,
};
use shrimply_export_core::video::{
    ExportAudioEncoder, ExportContainer, extension_for_container, video_frame_rate, video_time_base,
};
use shrimply_math_core::{Fraction, fraction_new};
use std::path::PathBuf;

pub struct Options {
    pub project: PathBuf,
    pub output: PathBuf,
    pub format: String,
    pub container: ExportContainer,
    pub fps: Option<Fraction>,
    pub video_bitrate: u32,
    pub audio_encoder: ExportAudioEncoder,
    pub include_audio: bool,
    pub include_subtitles: bool,
    pub audio_bitrate: u32,
    pub audio_sample_rate: u32,
    pub overwrite: bool,
    pub if_revision: Option<String>,
}

pub fn from_request(
    project: PathBuf,
    request: RenderProjectRequest,
    if_revision: Option<String>,
) -> Result<Options, String> {
    if !project
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            ["shrimp", "sjson", "json"]
                .iter()
                .any(|supported| extension.eq_ignore_ascii_case(supported))
        })
    {
        return Err("Render requires a .shrimp, .sjson, or .json project. Convert imported timelines in the editor first.".into());
    }
    if request.output.is_empty() {
        return Err("output path must not be empty".into());
    }
    let mut output = PathBuf::from(request.output);
    let explicit_container = request
        .container
        .as_deref()
        .map(parse_container)
        .transpose()?;
    let container = match output.extension() {
        Some(extension) => {
            let inferred = parse_container(&extension.to_string_lossy().to_ascii_lowercase())?;
            if explicit_container.is_some_and(|container| container != inferred) {
                return Err("output extension conflicts with container".into());
            }
            inferred
        }
        None => {
            let container = explicit_container
                .ok_or("Use a supported video file extension or specify a container")?;
            output.set_extension(extension_for_container(container));
            container
        }
    };
    let format = request.codec.unwrap_or_else(|| {
        match container {
            ExportContainer::Mp4 | ExportContainer::Mkv => "h265",
            ExportContainer::Mov => "prores",
            ExportContainer::Webm => "vp9",
            ExportContainer::Avi => "ffv1",
            ExportContainer::Apng => "apng",
            ExportContainer::Gif => "gif",
        }
        .into()
    });
    let codec =
        VideoEncoder::request_codec(&format).ok_or("Unknown video codec for this platform")?;
    if !container.accepts(codec) {
        return Err("The video codec is incompatible with this container".into());
    }
    let fps = request
        .fps
        .map(|fps| {
            if fps.numerator <= 0 || fps.denominator <= 0 {
                return Err("frame rate must be positive".to_string());
            }
            let rate = fraction_new(fps.numerator, fps.denominator);
            video_frame_rate(rate)?;
            video_time_base(rate)?;
            Ok(rate)
        })
        .transpose()?;
    let video_bitrate = request.video_bitrate.unwrap_or(DEFAULT_VIDEO_BITRATE_KBPS);
    let audio_bitrate = request.audio_bitrate.unwrap_or(DEFAULT_AUDIO_BITRATE_KBPS);
    let audio_sample_rate = request
        .audio_sample_rate
        .unwrap_or(DEFAULT_AUDIO_SAMPLE_RATE);
    for (name, value) in [
        ("video bitrate", video_bitrate),
        ("audio bitrate", audio_bitrate),
        ("audio sample rate", audio_sample_rate),
    ] {
        if value == 0 || value > i32::MAX as u32 {
            return Err(format!(
                "{name} must be positive and fit a signed 32-bit integer"
            ));
        }
    }
    let audio_encoder = match request.audio_encoder.as_deref() {
        None => container
            .audio_codecs()
            .first()
            .copied()
            .unwrap_or_default(),
        Some("aac") => ExportAudioEncoder::Aac,
        Some("shrimply-aac") => ExportAudioEncoder::ShrimplyAac,
        Some("opus") => ExportAudioEncoder::Opus,
        Some("pcm") => ExportAudioEncoder::Pcm,
        Some("flac") => ExportAudioEncoder::Flac,
        Some("mp3") => ExportAudioEncoder::Mp3,
        Some("vorbis") => ExportAudioEncoder::Vorbis,
        #[cfg(target_os = "macos")]
        Some("audiotoolbox-aac") => ExportAudioEncoder::AudioToolboxAac,
        Some(name) => return Err(format!("unsupported audio encoder: {name}")),
    };
    Ok(Options {
        project,
        output,
        format,
        container,
        fps,
        video_bitrate,
        audio_encoder,
        include_audio: !container.audio_codecs().is_empty()
            && request.include_audio.unwrap_or(true),
        include_subtitles: container.subtitle_codec().is_some()
            && request.include_subtitles.unwrap_or(false),
        audio_bitrate,
        audio_sample_rate,
        overwrite: request.overwrite,
        if_revision,
    })
}

fn parse_container(value: &str) -> Result<ExportContainer, String> {
    ExportContainer::ALL
        .into_iter()
        .find(|container| extension_for_container(*container) == value)
        .ok_or_else(|| format!("Unsupported video container: {value}"))
}
