#![cfg(target_os = "macos")]

use std::{
    path::PathBuf,
    sync::{Arc, atomic::AtomicBool},
};

use core::settings::VideoEncoder;
use ffmpeg::format::Pixel;
use ffmpeg_next as ffmpeg;
use panko_core::Fraction;
use shrimply_export_core::video::{
    self as core, ExportAudioEncoder, ExportContainer, ExportProgress, ExportVideoCodec,
    FrameTiming, RenderedFrame, VideoBackend,
};
use shrimply_preview_render_metal::ExportRenderer;
use shrimply_project_document::project::{Project, Time};
use shrimply_render_metal::VideoToolboxFrames;

pub fn settings_backend() -> &'static core::settings::Encoders {
    use core::settings::Encoders;
    static ENCODERS: std::sync::OnceLock<Encoders> = std::sync::OnceLock::new();
    ENCODERS.get_or_init(|| {
        Encoders::probe(|encoder| {
            core::hardware_encoder_opens(
                encoder.format().ffmpeg,
                Pixel::VIDEOTOOLBOX,
                |encoder, options| {
                    encoder.set_flags(ffmpeg::codec::Flags::GLOBAL_HEADER);
                    options.set("allow_sw", "0");
                    VideoToolboxFrames::new([encoder.width(), encoder.height()], Pixel::NV12)?
                        .attach(encoder)
                },
            )
        })
    })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VideoToolboxRateControl {
    AverageBitrate,
    ConstantBitrate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VideoToolboxProfile {
    H264Baseline,
    H264Main,
    H264High,
    HevcMain,
    HevcMain10,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum H264Entropy {
    Cavlc,
    Cabac,
}

#[derive(Clone, Debug)]
pub struct ExportSettings {
    pub maximum_temporal_decoders: usize,
    pub path: PathBuf,
    pub overwrite: bool,
    pub benchmark: bool,
    pub video_encoder: VideoEncoder,
    pub container: ExportContainer,
    pub fps: Fraction,
    pub background_alpha: u8,
    pub format_options: core::settings::FormatOptions,
    pub rate_control: VideoToolboxRateControl,
    pub profile: VideoToolboxProfile,
    pub bitrate_kbps: u32,
    pub keyframe_interval_seconds: u32,
    pub b_frames: u32,
    pub h264_entropy: H264Entropy,
    pub prioritize_speed: bool,
    pub power_efficient: bool,
    pub spatial_aq: bool,
    pub max_reference_frames: u32,
    pub include_audio: bool,
    pub include_subtitles: bool,
    pub audio_encoder: ExportAudioEncoder,
    pub audio_sample_rate: u32,
    pub audio_bitrate_kbps: u32,
    pub opus_bitrate_mode: shrimply_export_core::audio::OpusBitrateMode,
}

struct VideoToolboxConfig {
    maximum_temporal_decoders: usize,
    rate_control: VideoToolboxRateControl,
    profile: VideoToolboxProfile,
    h264_entropy: H264Entropy,
    prioritize_speed: bool,
    power_efficient: bool,
    spatial_aq: bool,
    max_reference_frames: u32,
}

pub fn export_project<F: FnMut(ExportProgress) + Send>(
    project: Project,
    s: ExportSettings,
    cancelled: Arc<AtomicBool>,
    progress: F,
) -> Result<(), String> {
    let core_settings = core::ExportSettings {
        path: s.path,
        overwrite: s.overwrite,
        benchmark: s.benchmark,
        video_encoder: s.video_encoder,
        container: s.container,
        fps: s.fps,
        background_alpha: s.background_alpha,
        format_options: s.format_options,
        rate_control: match s.rate_control {
            VideoToolboxRateControl::AverageBitrate => core::ExportRateControl::VariableBitrate,
            VideoToolboxRateControl::ConstantBitrate => core::ExportRateControl::ConstantBitrate,
        },
        constant_qp: 0,
        crf: 0,
        bitrate_kbps: s.bitrate_kbps,
        max_bitrate_kbps: 0,
        target_quality: 0,
        keyframe_interval_seconds: s.keyframe_interval_seconds,
        b_frames: s.b_frames,
        include_audio: s.include_audio,
        include_subtitles: s.include_subtitles,
        audio_encoder: s.audio_encoder,
        audio_sample_rate: s.audio_sample_rate,
        audio_bitrate_kbps: s.audio_bitrate_kbps,
        opus_bitrate_mode: s.opus_bitrate_mode,
    };
    let config = VideoToolboxConfig {
        maximum_temporal_decoders: s.maximum_temporal_decoders,
        rate_control: s.rate_control,
        profile: s.profile,
        h264_entropy: s.h264_entropy,
        prioritize_speed: s.prioritize_speed,
        power_efficient: s.power_efficient,
        spatial_aq: s.spatial_aq,
        max_reference_frames: s.max_reference_frames,
    };
    core::export_project(
        project,
        core_settings,
        VideoToolboxBackend::new(config),
        cancelled,
        progress,
    )
}

pub fn export_configured(
    project: Project,
    configuration: core::settings::Configuration,
    maximum_temporal_decoders: usize,
    cancelled: Arc<AtomicBool>,
    progress: &mut shrimply_export_core::job::ProgressCallback<'_>,
) -> Result<(), String> {
    let common = configuration.common;
    let enc = configuration.encoder;
    let config = VideoToolboxConfig {
        maximum_temporal_decoders,
        rate_control: if common.rate_control == core::ExportRateControl::ConstantBitrate {
            VideoToolboxRateControl::ConstantBitrate
        } else {
            VideoToolboxRateControl::AverageBitrate
        },
        profile: if common.video_encoder.codec() == ExportVideoCodec::H264 {
            match enc.videotoolbox_h264_profile.as_str() {
                "baseline" => VideoToolboxProfile::H264Baseline,
                "main" => VideoToolboxProfile::H264Main,
                _ => VideoToolboxProfile::H264High,
            }
        } else if enc.profile == core::settings::ExportProfile::Main10 {
            VideoToolboxProfile::HevcMain10
        } else {
            VideoToolboxProfile::HevcMain
        },
        h264_entropy: if enc.videotoolbox_cabac {
            H264Entropy::Cabac
        } else {
            H264Entropy::Cavlc
        },
        prioritize_speed: enc.prioritize_speed,
        power_efficient: enc.power_efficient,
        spatial_aq: enc.spatial_aq,
        max_reference_frames: enc.max_reference_frames,
    };
    core::export_project(
        project,
        common,
        VideoToolboxBackend::new(config),
        cancelled,
        progress,
    )
}

struct VideoToolboxBackend {
    config: VideoToolboxConfig,
    renderer: Option<ExportRenderer>,
    hardware_frames: Option<VideoToolboxFrames>,
}

impl VideoToolboxBackend {
    fn new(config: VideoToolboxConfig) -> Self {
        Self {
            config,
            renderer: None,
            hardware_frames: None,
        }
    }
}

impl VideoBackend for VideoToolboxBackend {
    fn name(&self) -> &'static str {
        "metal"
    }

    fn validate(&self, _project: &Project, settings: &core::ExportSettings) -> Result<(), String> {
        match (settings.video_encoder.codec(), self.config.profile) {
            (
                ExportVideoCodec::H264,
                VideoToolboxProfile::HevcMain | VideoToolboxProfile::HevcMain10,
            ) => Err("An HEVC profile cannot be used for H.264 export".into()),
            (
                ExportVideoCodec::H265,
                VideoToolboxProfile::H264Baseline
                | VideoToolboxProfile::H264Main
                | VideoToolboxProfile::H264High,
            ) => Err("An H.264 profile cannot be used for HEVC export".into()),
            _ => Ok(()),
        }
    }

    fn prepare(
        &mut self,
        _project: &Project,
        settings: &core::ExportSettings,
        _cancelled: &AtomicBool,
    ) -> Result<(), String> {
        self.renderer = Some(ExportRenderer::new(
            settings.background_alpha,
            self.config.maximum_temporal_decoders,
        ));
        Ok(())
    }

    fn open_video_encoder(
        &mut self,
        project: &Project,
        settings: &core::ExportSettings,
        global_header: bool,
    ) -> Result<core::OpenVideoEncoder, String> {
        let pixel = if self.config.profile == VideoToolboxProfile::HevcMain10 {
            Pixel::P010LE
        } else {
            Pixel::NV12
        };
        let mut hardware_frames = None;
        let encoder = core::open_video_encoder(
            settings.video_encoder.format().ffmpeg,
            |encoder, options| {
                core::configure_video_encoder(
                    encoder,
                    project,
                    settings,
                    Pixel::VIDEOTOOLBOX,
                    global_header,
                )?;
                let size = project.canvas_size;
                let frames = VideoToolboxFrames::new([size.width, size.height], pixel)?;
                frames.attach(encoder)?;
                hardware_frames = Some(frames);
                let flag = |b| if b { "1" } else { "0" };
                let profile = match self.config.profile {
                    VideoToolboxProfile::H264Baseline => "baseline",
                    VideoToolboxProfile::H264Main | VideoToolboxProfile::HevcMain => "main",
                    VideoToolboxProfile::H264High => "high",
                    VideoToolboxProfile::HevcMain10 => "main10",
                };
                for (k, v) in [
                    ("allow_sw", "0"),
                    ("require_sw", "0"),
                    ("profile", profile),
                    ("prio_speed", flag(self.config.prioritize_speed)),
                    ("power_efficient", flag(self.config.power_efficient)),
                    ("spatial_aq", flag(self.config.spatial_aq)),
                ] {
                    options.set(k, v);
                }
                options.set(
                    "max_ref_frames",
                    &self.config.max_reference_frames.to_string(),
                );
                if settings.video_encoder.codec() == ExportVideoCodec::H264 {
                    options.set(
                        "coder",
                        match self.config.h264_entropy {
                            H264Entropy::Cavlc => "cavlc",
                            H264Entropy::Cabac => "cabac",
                        },
                    );
                }
                if self.config.rate_control == VideoToolboxRateControl::ConstantBitrate {
                    options.set("constant_bit_rate", "1");
                } else if settings.max_bitrate_kbps != 0 {
                    encoder.set_max_bit_rate(settings.max_bitrate_kbps as usize * 1_000);
                }
                Ok(())
            },
        )?;
        self.hardware_frames = hardware_frames;
        Ok(encoder)
    }

    fn render_video_frame(
        &mut self,
        project: &Project,
        _settings: &core::ExportSettings,
        position: Time,
        cancelled: &AtomicBool,
    ) -> Result<RenderedFrame, String> {
        let mut frame = self
            .hardware_frames
            .as_ref()
            .ok_or("VideoToolbox frame pool was not prepared")?
            .allocate()?;
        self.renderer
            .as_mut()
            .ok_or("Metal export renderer was not prepared")?
            .render_to_video_frame(project, position, cancelled, &frame)?;
        core::set_bt709_frame_metadata(&mut frame);
        Ok(RenderedFrame {
            frame,
            timing: FrameTiming::default(),
        })
    }

    fn render_rgba_frame(
        &mut self,
        project: &Project,
        _settings: &core::ExportSettings,
        position: Time,
        cancelled: &AtomicBool,
    ) -> Result<RenderedFrame, String> {
        let pixels = self
            .renderer
            .as_mut()
            .ok_or("Metal export renderer was not prepared")?
            .render_rgba(project, position, cancelled)?;
        Ok(RenderedFrame {
            frame: core::rgba_frame(
                project.canvas_size.width,
                project.canvas_size.height,
                &pixels,
            )?,
            timing: FrameTiming::default(),
        })
    }
}
