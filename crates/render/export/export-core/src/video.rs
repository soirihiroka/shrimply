use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use ffmpeg::format::Pixel;
use ffmpeg::sys;
use ffmpeg_next as ffmpeg;
use libc::EAGAIN;
use panko_core::{Fraction, frame_count, time_from_frame};
use serde::{Deserialize, Serialize};
use shrimply_dependency_queue::{Progress, Scheduler, TaskContext};
use shrimply_project_document::project::{self, Project, Time};

const EXPORT_DEBUG_FRAME_PERIOD: u64 = 300;
const VIDEO_ENCODER_STALL_TIMEOUT: Duration = Duration::from_secs(5);
// AVC and HEVC bound decoded-picture buffering to 16 pictures.
const AVC_HEVC_REORDER_CAPACITY: u32 = 16;
pub(crate) mod mux;
mod packets;
pub mod progress;
pub mod settings;
use settings::VideoEncoder;
mod software;
mod subtitles;

pub use software::rgba_to_yuv;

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

struct Container {
    label: &'static str,
    extension: &'static str,
    muxer: &'static str,
    mime: &'static str,
    video: &'static [ExportVideoCodec],
    audio: &'static [ExportAudioEncoder],
    subtitles: Option<ffmpeg::codec::Id>,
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

    fn container(self) -> Container {
        use ExportAudioEncoder::*;
        use ExportVideoCodec::*;
        use ffmpeg::codec::Id;
        let (label, extension, muxer, mime, video, audio, subtitles): (
            _,
            _,
            _,
            _,
            &'static [ExportVideoCodec],
            &'static [ExportAudioEncoder],
            Option<Id>,
        ) = match self {
            Self::Mp4 => (
                "MP4",
                "mp4",
                "mp4",
                "video/mp4",
                &[H264, H265, Vp9, Av1, Ffv1],
                &[
                    Opus,
                    ShrimplyAac,
                    Aac,
                    #[cfg(target_os = "macos")]
                    AudioToolboxAac,
                    Pcm,
                ],
                Some(Id::MOV_TEXT),
            ),
            Self::Mov => (
                "MOV",
                "mov",
                "mov",
                "video/quicktime",
                &[H264, H265, ProRes, Png, Animation, Ffv1],
                &[
                    Pcm,
                    ShrimplyAac,
                    Aac,
                    #[cfg(target_os = "macos")]
                    AudioToolboxAac,
                ],
                Some(Id::MOV_TEXT),
            ),
            Self::Mkv => (
                "MKV",
                "mkv",
                "matroska",
                "video/x-matroska",
                &[H264, H265, Vp8, Vp9, Av1, ProRes, Png, Ffv1],
                &[
                    Opus,
                    ShrimplyAac,
                    Aac,
                    #[cfg(target_os = "macos")]
                    AudioToolboxAac,
                    Pcm,
                    Flac,
                    Mp3,
                    Vorbis,
                ],
                Some(Id::SUBRIP),
            ),
            Self::Webm => (
                "WebM",
                "webm",
                "webm",
                "video/webm",
                &[Vp8, Vp9, Av1],
                &[Opus, Vorbis],
                Some(Id::WEBVTT),
            ),
            Self::Avi => (
                "AVI",
                "avi",
                "avi",
                "video/x-msvideo",
                &[Ffv1, H264, H265, Vp8, Vp9, Av1, Png, ProRes],
                &[Pcm, Mp3, Aac, ShrimplyAac, Flac],
                None,
            ),
            Self::Gif => ("GIF", "gif", "gif", "image/gif", &[Gif], &[], None),
            Self::Apng => ("APNG", "apng", "apng", "image/apng", &[Apng], &[], None),
        };
        Container {
            label,
            extension,
            muxer,
            mime,
            video,
            audio,
            subtitles,
        }
    }

    pub fn label(self) -> &'static str {
        self.container().label
    }

    pub fn accepts(self, codec: ExportVideoCodec) -> bool {
        self.container().video.contains(&codec)
    }

    pub fn audio_codecs(self) -> &'static [ExportAudioEncoder] {
        self.container().audio
    }

    pub fn subtitle_codec(self) -> Option<ffmpeg::codec::Id> {
        self.container().subtitles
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

#[derive(Clone, Debug)]
pub struct ExportSettings {
    pub path: PathBuf,
    pub overwrite: bool,
    pub benchmark: bool,
    pub video_encoder: VideoEncoder,
    pub container: ExportContainer,
    pub fps: Fraction,
    pub background_alpha: u8,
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

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "phase", content = "details", rename_all = "snake_case")]
pub enum ExportProgress {
    SettingUp(&'static str),
    EncodingAudio {
        samples: progress::Count,
        sample_rate: u32,
    },
    Jobs(Vec<Progress<progress::Work>>),
    Finalizing,
}

impl ExportProgress {
    pub fn video_frames(&self) -> Option<(u64, u64, u64)> {
        let Self::Jobs(jobs) = self else { return None };
        let progress::Work::Video { rendered, .. } = jobs
            .iter()
            .find(|job| job.label == progress::VIDEO)?
            .value?
        else {
            return None;
        };
        Some((rendered.current, rendered.total, rendered.rate_milli))
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct FrameTiming {
    pub compositor_ns: Option<u64>,
    pub conversion_ns: Option<u64>,
}

pub struct RenderedFrame {
    pub frame: ffmpeg::frame::Video,
    pub timing: FrameTiming,
}

pub trait VideoBackend {
    fn name(&self) -> &'static str;

    fn validate(&self, project: &Project, settings: &ExportSettings) -> Result<(), String>;

    fn prepare(
        &mut self,
        project: &Project,
        settings: &ExportSettings,
        cancelled: &AtomicBool,
    ) -> Result<(), String>;

    fn open_video_encoder(
        &mut self,
        project: &Project,
        settings: &ExportSettings,
        global_header: bool,
    ) -> Result<ffmpeg::codec::encoder::video::Encoder, String>;

    fn render_video_frame(
        &mut self,
        project: &Project,
        settings: &ExportSettings,
        position: Time,
        cancelled: &AtomicBool,
    ) -> Result<RenderedFrame, String>;

    fn render_rgba_frame(
        &mut self,
        project: &Project,
        settings: &ExportSettings,
        position: Time,
        cancelled: &AtomicBool,
    ) -> Result<RenderedFrame, String>;

    fn decoder_session_count(&self) -> Option<usize> {
        None
    }

    fn shutdown(&mut self) {}
}

#[derive(Serialize)]
struct ExportBenchmark {
    version: u32,
    output: PathBuf,
    backend: String,
    encoder: String,
    canvas_width: u32,
    canvas_height: u32,
    project_duration: Time,
    fps_numerator: i64,
    fps_denominator: i64,
    video_codec: String,
    decoder_sessions: Option<usize>,
    frame_count: u64,
    total_elapsed_ns: u128,
    stages: ExportStageBenchmark,
    frames: Vec<ExportFrameBenchmark>,
}

#[derive(Default, Serialize)]
struct ExportStageBenchmark {
    audio_mix_ns: u128,
    setup_ns: u128,
    audio_encode_ns: u128,
    video_encode_ns: u128,
    finalize_ns: u128,
}

#[derive(Serialize)]
struct ExportFrameBenchmark {
    index: u64,
    position: Time,
    render_ns: u128,
    compositor_gpu_ns: Option<u64>,
    conversion_gpu_ns: Option<u64>,
    encoder_send_ns: u128,
    packet_drain_and_mux_ns: u128,
    packets_received: usize,
    total_ns: u128,
}

pub fn export_project<B, F>(
    project: Project,
    settings: ExportSettings,
    backend: B,
    cancelled: Arc<AtomicBool>,
    progress: F,
) -> Result<(), String>
where
    B: VideoBackend,
    F: FnMut(ExportProgress) + Send,
{
    export_project_to(project, settings, backend, None, cancelled, progress)
}

type OpenStream<'a> = &'a mut dyn FnMut() -> Result<ffmpeg::format::context::StreamIo, String>;

pub(crate) fn export_project_to<B, F>(
    project: Project,
    settings: ExportSettings,
    mut backend: B,
    stream: Option<OpenStream<'_>>,
    cancelled: Arc<AtomicBool>,
    progress: F,
) -> Result<(), String>
where
    B: VideoBackend,
    F: FnMut(ExportProgress) + Send,
{
    let result = export_project_inner(
        &project,
        &settings,
        &mut backend,
        stream,
        &cancelled,
        progress,
    );
    backend.shutdown();
    result
}

fn export_project_inner<B, F>(
    project: &Project,
    settings: &ExportSettings,
    backend: &mut B,
    stream: Option<OpenStream<'_>>,
    cancelled: &AtomicBool,
    mut progress: F,
) -> Result<(), String>
where
    B: VideoBackend,
    F: FnMut(ExportProgress) + Send,
{
    let export_started = Instant::now();
    check_cancelled(cancelled)?;
    ffmpeg::init().map_err(|error| error.to_string())?;
    project.validate()?;
    if project.has_unrecorded_live_clips() {
        return Err("Record all live clips before exporting".into());
    }
    shrimply_visual_core::sam2::validate_cache(project)?;
    shrimply_visual_core::transparent_fill::validate_cache(project)?;
    validate_settings(project, settings)?;
    let mut duration = export_duration(project);
    if settings.include_subtitles {
        duration = project
            .caption_tracks
            .iter()
            .filter(|track| track.enabled)
            .flat_map(|track| &track.items)
            .map(|item| item.end)
            .fold(duration, Time::max);
    }
    let total_frames = frame_count(duration, settings.fps)
        .filter(|&frames| i64::try_from(frames).is_ok())
        .ok_or("Export duration and frame rate exceed the exact range")?;
    let software = settings.video_encoder.is_software();
    if !software {
        backend.validate(project, settings)?;
    }
    if stream.is_none() {
        crate::ensure_output_is_not_an_asset(project, &settings.path)?;
    }
    let assets = crate::snapshot_assets(project)?;

    progress(ExportProgress::SettingUp("Stabilizing source video"));
    shrimply_visual_core::stabilization::ensure_project(project)?;
    crate::ensure_assets_current(&assets)?;
    check_cancelled(cancelled)?;

    let _span = tracing::info_span!(
        "video_export",
        path = %settings.path.display(),
        backend = backend.name(),
        duration = %duration.as_label(),
        fps.numerator = project::fraction_numerator(settings.fps),
        fps.denominator = project::fraction_denominator(settings.fps),
        video_codec = ?settings.video_encoder.codec(),
        audio_encoder = ?settings.audio_encoder,
    )
    .entered();
    tracing::info!("video export started");

    let format = settings.container.container().muxer;
    let global_header = crate::output::needs_global_header(format)?;
    let staging_directory = crate::output::destination_directory(&settings.path);
    let gif = settings.container == ExportContainer::Gif;
    let has_audio = !gif && settings.include_audio;
    let has_subtitles = !gif && settings.include_subtitles;
    let remux = has_audio || has_subtitles;
    let write_benchmark_file = stream.is_none() && settings.benchmark;
    let (video_stream, remux_stream) = if remux {
        (None, stream)
    } else {
        (stream, None)
    };
    let assets = assets.as_slice();
    let open = |stream: Option<OpenStream<'_>>| {
        let temporary = if stream.is_none() {
            Some(
                crate::output::temporary_sibling(&settings.path)
                    .map_err(|error| format!("Could not prepare video export: {error}"))?,
            )
        } else {
            None
        };
        let output = open_output(stream, temporary.as_deref(), settings)?;
        Ok::<_, String>((output, temporary))
    };
    let commit = |temporary: Option<tempfile::TempPath>| {
        crate::verify_assets_current(assets)?;
        check_cancelled(cancelled)?;
        if let Some(temporary) = temporary {
            if settings.overwrite {
                temporary.persist(&settings.path)
            } else {
                temporary.persist_noclobber(&settings.path)
            }
            .map_err(|error| format!("Could not save video export: {error}"))?;
        }
        Ok::<(), String>(())
    };

    let mut jobs = Scheduler::default();
    let render_backend = &mut *backend;
    let video = jobs.on_caller(
        progress::VIDEO,
        [],
        move |context: &TaskContext<'_, progress::Work>| {
            let setup_started = Instant::now();
            check_cancelled(cancelled)?;
            render_backend.prepare(project, settings, cancelled)?;
            check_cancelled(cancelled)?;
            let mut encoder = if gif {
                open_gif_encoder(project, settings, global_header)?
            } else if software {
                software::open(project, settings, global_header)?
            } else {
                render_backend.open_video_encoder(project, settings, global_header)?
            };
            let encoder_label = settings.video_encoder.format().ffmpeg.to_owned();
            let (destination, temporary) = if remux {
                (
                    mux::VideoDestination::Staged(packets::PacketWriter::new(staging_directory)?),
                    None,
                )
            } else {
                let (mut output, temporary) = open(video_stream)?;
                let index = add_video_stream(&mut output, encoder.as_ref(), settings, None)?;
                (mux::VideoDestination::Direct(output, index), temporary)
            };
            // MediaCodec can provide global headers with the first real packet.
            let h26x = matches!(
                settings.video_encoder.codec(),
                ExportVideoCodec::H264 | ExportVideoCodec::H265
            );
            let wait_for_header =
                h26x && unsafe { (*encoder.as_ref().as_ptr()).extradata_size == 0 };
            let mut output = mux::Muxer::new(
                destination,
                wait_for_header,
                h26x.then(|| {
                    crate::math::decode_order::DecodeOrder::new(
                        total_frames,
                        AVC_HEVC_REORDER_CAPACITY,
                    )
                }),
            )?;
            let mut stages = ExportStageBenchmark {
                setup_ns: setup_started.elapsed().as_nanos(),
                ..Default::default()
            };
            let started = Instant::now();
            // Renderers resolve source audio at each frame's timeline position.
            // The concurrent audio job only builds the soundtrack for the container.
            let frames = encode_video_packets(
                project,
                settings,
                render_backend,
                &mut encoder,
                &mut output,
                total_frames,
                cancelled,
                assets,
                write_benchmark_file,
                |count| context.progress(count),
            )?;
            let (destination, header) = output.finish_video()?;
            stages.video_encode_ns = started.elapsed().as_nanos();

            let staged = match destination {
                mux::VideoDestination::Staged(packets) => Some((encoder, packets, header)),
                mux::VideoDestination::Direct(mut output, _) => {
                    let started = Instant::now();
                    check_cancelled(cancelled)?;
                    crate::verify_assets_current(assets)?;
                    mux::write_trailer(&mut output)?;
                    drop(output);
                    commit(temporary)?;
                    stages.finalize_ns = started.elapsed().as_nanos();
                    None
                }
            };
            Ok((staged, encoder_label, stages, frames))
        },
    );

    let audio = has_audio.then(|| {
        jobs.on_worker(
            "Audio",
            [],
            move |context: &TaskContext<'_, progress::Work>| {
                check_cancelled(cancelled)?;
                let encoder = settings.audio_encoder.open(
                    settings.audio_sample_rate,
                    settings.audio_bitrate_kbps,
                    settings.opus_bitrate_mode,
                    global_header,
                )?;
                let mut audio = crate::audio::AudioPackets::new(encoder, project, assets);
                let mut writer = packets::PacketWriter::new(staging_directory)?;
                let mut rate = progress::Rate::new();
                while let Some(packet) = audio.next(|current, total| {
                    !cancelled.load(Ordering::Relaxed)
                        && context
                            .progress(progress::Work::Audio {
                                samples: rate.count(current, total),
                                sample_rate: settings.audio_sample_rate,
                            })
                            .is_ok()
                })? {
                    check_cancelled(cancelled)?;
                    writer.write(&packet)?;
                }
                Ok((
                    audio.encoder,
                    writer.finish()?,
                    audio.mix_ns,
                    audio.encode_ns,
                ))
            },
        )
    });
    let subtitles = has_subtitles.then(|| {
        jobs.on_worker(
            "Subtitles",
            [],
            move |context: &TaskContext<'_, progress::Work>| {
                subtitles::stage(
                    project,
                    settings.container,
                    staging_directory,
                    cancelled,
                    context,
                )
            },
        )
    });
    let finished = if remux {
        let dependencies = std::iter::once(video.completion())
            .chain(audio.as_ref().map(|audio| audio.completion()))
            .chain(subtitles.as_ref().map(|subtitles| subtitles.completion()));
        jobs.on_caller(
            "Remux",
            dependencies.collect::<Vec<_>>(),
            move |context: &TaskContext<'_, progress::Work>| {
                let started = Instant::now();
                check_cancelled(cancelled)?;
                crate::verify_assets_current(assets)?;
                let (staged, encoder_label, mut stages, frames) = video.take();
                let (video_encoder, video_packets, header) = staged.expect("staged video track");
                let (mut output, temporary) = open(remux_stream)?;
                let video_index = add_video_stream(
                    &mut output,
                    video_encoder.as_ref(),
                    settings,
                    header.as_deref(),
                )?;
                let mut tracks = Vec::new();
                if let Some(audio) = audio {
                    let (encoder, packets, mix_ns, encode_ns) = audio.take();
                    tracks.push(mux::StagedTrack {
                        index: encoder.add_stream(&mut output)?,
                        time_base: encoder.time_base(),
                        packets,
                    });
                    stages.audio_mix_ns = mix_ns;
                    stages.audio_encode_ns = encode_ns;
                }
                tracks.push(mux::StagedTrack {
                    index: video_index,
                    time_base: video_encoder.time_base(),
                    packets: video_packets,
                });
                if let Some(subtitles) = subtitles {
                    for track in subtitles.take() {
                        tracks.push(track.add_to(&mut output)?);
                    }
                }
                mux::remux(output, tracks, cancelled, |current, total| {
                    context.progress(progress::Work::Items { current, total })
                })?;
                commit(temporary)?;
                stages.finalize_ns = started.elapsed().as_nanos();
                Ok((None, encoder_label, stages, frames))
            },
        )
    } else {
        video
    };
    jobs.run(NonZeroUsize::new(2).unwrap(), |jobs| {
        progress(ExportProgress::Jobs(jobs.to_vec()))
    })?;
    let (_, encoder_label, stages, frames) = finished.take();
    if write_benchmark_file {
        let benchmark = ExportBenchmark {
            version: 4,
            output: settings.path.clone(),
            backend: backend.name().to_string(),
            encoder: encoder_label,
            canvas_width: project.canvas_size.width,
            canvas_height: project.canvas_size.height,
            project_duration: duration,
            fps_numerator: project::fraction_numerator(settings.fps),
            fps_denominator: project::fraction_denominator(settings.fps),
            video_codec: format!("{:?}", settings.video_encoder.codec()),
            decoder_sessions: backend.decoder_session_count(),
            frame_count: frames.len() as u64,
            total_elapsed_ns: export_started.elapsed().as_nanos(),
            stages,
            frames,
        };
        write_benchmark(settings, &benchmark);
    }
    tracing::info!("video export finished");
    Ok(())
}

fn open_output(
    stream: Option<OpenStream<'_>>,
    temporary: Option<&Path>,
    settings: &ExportSettings,
) -> Result<ffmpeg::format::context::Output, String> {
    let container = settings.container;
    let format = container.container().muxer;
    let (mut output, seekable) = if let Some(open) = stream {
        let mut stream = open()?;
        let seekable = unsafe { (*stream.as_mut_ptr()).seekable } != 0;
        let output = ffmpeg::format::output_to_stream(stream, None, Some(format))
            .map_err(|error| error.to_string())?;
        (output, seekable)
    } else {
        let output = ffmpeg::format::output_as(temporary.expect("temporary export file"), format)
            .map_err(|error| error.to_string())?;
        (output, true)
    };
    let animation_repeat = match container {
        ExportContainer::Gif => Some((
            c"loop",
            if settings.format_options.loop_animation {
                0
            } else {
                -1
            },
        )),
        ExportContainer::Apng => Some((
            c"plays",
            if settings.format_options.loop_animation {
                0
            } else {
                1
            },
        )),
        _ => None,
    };
    if let Some((option, repeat)) = animation_repeat {
        ffmpeg_check(
            unsafe {
                sys::av_opt_set_int((*output.as_mut_ptr()).priv_data, option.as_ptr(), repeat, 0)
            },
            "Configure animation looping",
        )?;
    }
    if !seekable && matches!(container, ExportContainer::Mp4 | ExportContainer::Mov) {
        // Delay the first fragment's header so it can account for
        // video decode lead and audio encoder priming in the edit lists.
        ffmpeg_check(
            unsafe {
                sys::av_opt_set(
                    (*output.as_mut_ptr()).priv_data,
                    c"movflags".as_ptr(),
                    c"delay_moov+frag_keyframe+default_base_moof".as_ptr(),
                    0,
                )
            },
            "Configure streaming MP4",
        )?;
    }
    Ok(output)
}

fn add_video_stream(
    output: &mut ffmpeg::format::context::Output,
    encoder: &ffmpeg::codec::Context,
    settings: &ExportSettings,
    header: Option<&[u8]>,
) -> Result<usize, String> {
    let mut stream = output
        .add_stream_with(encoder)
        .map_err(|error| error.to_string())?;
    if let Some(header) = header {
        mux::set_video_header(&mut stream, header)?;
    }
    if matches!(
        settings.container,
        ExportContainer::Mp4 | ExportContainer::Mov
    ) && settings.video_encoder.codec() == ExportVideoCodec::H265
    {
        // FFmpeg defaults to `hev1`; `hvc1` is required for reliable QuickTime playback.
        unsafe {
            (*stream.parameters().as_mut_ptr()).codec_tag = u32::from_le_bytes(*b"hvc1");
        }
    }
    let frame_rate = video_frame_rate(settings.fps)?;
    stream.set_time_base(video_time_base(settings.fps)?);
    stream.set_rate(frame_rate);
    stream.set_avg_frame_rate(frame_rate);
    Ok(stream.index())
}

pub fn extension_for_container(container: ExportContainer) -> &'static str {
    container.container().extension
}

pub fn mime_type(container: ExportContainer) -> &'static str {
    container.container().mime
}

pub fn export_duration(project: &Project) -> Time {
    project
        .video_tracks
        .iter()
        .flat_map(|track| track.items.iter().map(|item| item.end))
        .chain(
            project
                .audio_tracks
                .iter()
                .flat_map(|track| track.items.iter().map(|item| item.end)),
        )
        .max()
        .unwrap_or(Time::ZERO)
}

fn validate_settings(project: &Project, settings: &ExportSettings) -> Result<(), String> {
    settings::validate_rate_control(settings)?;
    if project.canvas_size.width == 0 || project.canvas_size.height == 0 {
        return Err("Project canvas size must be larger than zero".to_string());
    }
    if !matches!(
        settings.video_encoder.codec(),
        ExportVideoCodec::Gif
            | ExportVideoCodec::Png
            | ExportVideoCodec::Animation
            | ExportVideoCodec::Ffv1
            | ExportVideoCodec::Apng
    ) && (!project.canvas_size.width.is_multiple_of(2)
        || !project.canvas_size.height.is_multiple_of(2))
    {
        return Err("This video codec requires an even canvas width and height".to_string());
    }
    if settings.container == ExportContainer::Gif
        && !(2..=256).contains(&settings.format_options.gif_palette_colors)
    {
        return Err("GIF palette must contain between 2 and 256 colors".into());
    }
    if settings.include_audio && settings.audio_sample_rate == 0 {
        return Err("Audio sample rate must be larger than zero".to_string());
    }
    if project::fraction_numerator(settings.fps) <= 0
        || project::fraction_denominator(settings.fps) <= 0
    {
        return Err("Frame rate must be larger than zero".to_string());
    }
    if !settings.container.accepts(settings.video_encoder.codec()) {
        return Err("The video codec is incompatible with this container".into());
    }
    if settings.include_audio
        && !settings
            .container
            .audio_codecs()
            .contains(&settings.audio_encoder)
    {
        return Err("The audio codec is incompatible with this container".into());
    }
    if settings.include_subtitles && settings.container.subtitle_codec().is_none() {
        return Err("This container cannot include subtitle tracks".into());
    }
    Ok(())
}

fn open_gif_encoder(
    project: &Project,
    settings: &ExportSettings,
    global_header: bool,
) -> Result<ffmpeg::codec::encoder::video::Encoder, String> {
    let codec = ffmpeg::codec::encoder::find_by_name(settings.video_encoder.format().ffmpeg)
        .ok_or_else(|| "FFmpeg encoder gif was not found".to_string())?;
    let mut encoder = ffmpeg::codec::Context::new_with_codec(codec)
        .encoder()
        .video()
        .map_err(|error| error.to_string())?;
    configure_video_encoder(&mut encoder, project, settings, Pixel::PAL8, global_header)?;
    encoder
        .open_as_with(codec, ffmpeg::Dictionary::new())
        .map_err(|error| format!("Could not open gif: {error}"))
}

pub fn configure_video_encoder(
    encoder: &mut ffmpeg::codec::encoder::video::Video,
    project: &Project,
    settings: &ExportSettings,
    pixel: Pixel,
    global_header: bool,
) -> Result<(), String> {
    encoder.set_width(project.canvas_size.width);
    encoder.set_height(project.canvas_size.height);
    encoder.set_time_base(video_time_base(settings.fps)?);
    encoder.set_frame_rate(Some(video_frame_rate(settings.fps)?));
    encoder.set_format(pixel);
    encoder.set_gop(video_gop(settings));
    encoder.set_max_b_frames(settings.b_frames as usize);
    let bitrate = if settings::bitrate_control(settings.video_encoder, settings.rate_control)
        .is_some_and(|control| control.target_bitrate)
    {
        settings.bitrate_kbps as usize * 1_000
    } else {
        0
    };
    encoder.set_bit_rate(bitrate);
    unsafe {
        set_bt709_video_metadata(encoder.as_mut_ptr());
        if global_header {
            (*encoder.as_mut_ptr()).flags |= sys::AV_CODEC_FLAG_GLOBAL_HEADER as i32;
        }
    }
    Ok(())
}

/// Open a small native encoding session to detect drivers and encoder devices,
/// rather than relying on the names compiled into FFmpeg.
pub fn hardware_encoder_opens(
    name: &str,
    pixel: Pixel,
    configure: impl FnOnce(
        &mut ffmpeg::codec::encoder::video::Video,
        &mut ffmpeg::Dictionary<'static>,
    ) -> Result<(), String>,
) -> bool {
    let Ok(mut encoder) = probe_encoder(name, pixel) else {
        return false;
    };
    let mut options = ffmpeg::Dictionary::new();
    configure(&mut encoder, &mut options).is_ok() && encoder.open_with(options).is_ok()
}

pub(crate) fn probe_encoder(
    name: &str,
    pixel: Pixel,
) -> Result<ffmpeg::codec::encoder::video::Video, String> {
    let codec = ffmpeg::codec::encoder::find_by_name(name)
        .ok_or_else(|| format!("FFmpeg encoder {name} is unavailable"))?;
    let mut encoder = ffmpeg::codec::Context::new_with_codec(codec)
        .encoder()
        .video()
        .map_err(|error| error.to_string())?;
    encoder.set_width(256);
    encoder.set_height(256);
    encoder.set_format(pixel);
    encoder.set_time_base(ffmpeg::Rational(1, 30));
    encoder.set_frame_rate(Some(ffmpeg::Rational(30, 1)));
    encoder.set_bit_rate(1_000_000);
    Ok(encoder)
}

#[allow(clippy::too_many_arguments)]
fn encode_video_packets<B: VideoBackend>(
    project: &Project,
    settings: &ExportSettings,
    backend: &mut B,
    encoder: &mut ffmpeg::codec::encoder::video::Encoder,
    output: &mut mux::Muxer,
    total: u64,
    cancelled: &AtomicBool,
    assets: &[project::AssetSnapshot],
    benchmark: bool,
    mut progress: impl FnMut(progress::Work) -> Result<(), String>,
) -> Result<Vec<ExportFrameBenchmark>, String> {
    let mut render_rate = progress::Rate::new();
    let mut encode_rate = progress::Rate::new();
    let mut report = |rendered, encoded| {
        progress(progress::Work::Video {
            rendered: render_rate.count(rendered, total),
            encoded: encode_rate.count(encoded, total),
        })
    };
    let mut encoded = 0;
    report(0, encoded)?;
    let mut benchmarks = Vec::new();
    let mut scaler = None;
    for frame_index in 0..total {
        check_cancelled(cancelled)?;
        crate::ensure_assets_current(assets)?;
        let started = Instant::now();
        let position = time_from_frame(frame_index, settings.fps)
            .ok_or_else(|| "export frame exceeds the exact range".to_string())?;
        let render_started = Instant::now();
        let RenderedFrame { mut frame, timing } = if settings.video_encoder == VideoEncoder::Gif {
            let rendered = backend.render_rgba_frame(project, settings, position, cancelled)?;
            RenderedFrame {
                frame: rgba_to_gif_frame(
                    &rendered.frame,
                    settings.format_options.gif_palette_colors,
                )?,
                timing: rendered.timing,
            }
        } else if settings.video_encoder.is_software() {
            let mut rendered = backend.render_rgba_frame(project, settings, position, cancelled)?;
            let pixel = encoder.format();
            if pixel != Pixel::RGBA {
                rendered.frame = rgba_to_yuv(
                    &mut scaler,
                    &rendered.frame,
                    pixel,
                    ffmpeg::color::Space::BT709,
                )?;
            }
            rendered
        } else {
            backend.render_video_frame(project, settings, position, cancelled)?
        };
        let render_ns = render_started.elapsed().as_nanos();
        frame.set_pts(Some(frame_index as i64));
        unsafe { (*frame.as_mut_ptr()).duration = 1 };
        let encoder_send_started = Instant::now();
        let drained = send_video_frame(encoder, output, Some(&frame), cancelled)?;
        let encoder_send_ns = encoder_send_started.elapsed().as_nanos();
        let packet_started = Instant::now();
        let packets_received =
            drained + receive_video_packets(encoder, output, cancelled, false, |_| Ok(()))?;
        let current_frame = frame_index + 1;
        encoded += packets_received as u64;
        report(current_frame, encoded.min(current_frame))?;
        if should_log_export_frame(frame_index, total) {
            tracing::debug!(
                frame = current_frame,
                total,
                position = position.as_label(),
                packets_received,
                "export frame encoded"
            );
        }
        if benchmark {
            benchmarks.push(ExportFrameBenchmark {
                index: frame_index,
                position,
                render_ns,
                compositor_gpu_ns: timing.compositor_ns,
                conversion_gpu_ns: timing.conversion_ns,
                encoder_send_ns,
                packet_drain_and_mux_ns: packet_started.elapsed().as_nanos(),
                packets_received,
                total_ns: started.elapsed().as_nanos(),
            });
        }
    }
    crate::ensure_assets_current(assets)?;
    encoded += send_video_frame(encoder, output, None, cancelled)? as u64;
    receive_video_packets(encoder, output, cancelled, true, |drained| {
        report(total, (encoded + drained as u64).min(total))
    })?;
    Ok(benchmarks)
}

pub fn rgba_to_gif_frame(
    source: &ffmpeg::frame::Video,
    palette_colors: u16,
) -> Result<ffmpeg::frame::Video, String> {
    if source.format() != Pixel::RGBA {
        return Err("GIF conversion requires an RGBA frame".to_string());
    }
    let width = source.width() as usize;
    let height = source.height() as usize;
    let row_bytes = width * std::mem::size_of::<u32>();
    let mut rgba = Vec::with_capacity(row_bytes * height);
    for row in source.data(0).chunks_exact(source.stride(0)).take(height) {
        rgba.extend_from_slice(&row[..row_bytes]);
    }
    let quantized = panko::quantize_gif_rgba(&rgba, width, height, palette_colors);
    let mut frame = ffmpeg::frame::Video::new(Pixel::PAL8, source.width(), source.height());
    let destination_stride = frame.stride(0);
    for (source_row, destination_row) in quantized
        .indices
        .chunks_exact(width)
        .zip(frame.data_mut(0).chunks_exact_mut(destination_stride))
    {
        destination_row[..width].copy_from_slice(source_row);
    }
    let palette = unsafe { (*frame.as_mut_ptr()).data[1] };
    if palette.is_null() {
        return Err("FFmpeg did not allocate a GIF palette".to_string());
    }
    let palette = unsafe { std::slice::from_raw_parts_mut(palette, sys::AVPALETTE_SIZE as usize) };
    for (color, entry) in quantized.palette.into_iter().zip(
        palette
            .as_chunks_mut::<{ std::mem::size_of::<u32>() }>()
            .0
            .iter_mut(),
    ) {
        entry.copy_from_slice(&color.to_ne_bytes());
    }
    Ok(frame)
}

/// Package an explicit GPU readback for CPU-only image encoders such as GIF.
pub fn rgba_frame(width: u32, height: u32, bytes: &[u8]) -> Result<ffmpeg::frame::Video, String> {
    let row_bytes = (width as usize)
        .checked_mul(size_of::<u32>())
        .ok_or("RGBA row size overflow")?;
    if row_bytes.checked_mul(height as usize) != Some(bytes.len()) || row_bytes == 0 || height == 0
    {
        return Err("RGBA readback does not match the frame dimensions".into());
    }
    let mut frame = ffmpeg::frame::Video::new(Pixel::RGBA, width, height);
    let stride = frame.stride(0);
    for (destination, source) in frame
        .data_mut(0)
        .chunks_mut(stride)
        .zip(bytes.chunks_exact(row_bytes))
    {
        destination[..row_bytes].copy_from_slice(source);
    }
    Ok(frame)
}

fn send_video_frame(
    encoder: &mut ffmpeg::codec::encoder::video::Encoder,
    output: &mut mux::Muxer,
    frame: Option<&ffmpeg::frame::Video>,
    cancelled: &AtomicBool,
) -> Result<usize, String> {
    let mut written = 0;
    let mut last_progress = Instant::now();
    loop {
        check_cancelled(cancelled)?;
        let result = match frame {
            Some(frame) => encoder.send_frame(frame),
            None => encoder.send_eof(),
        };
        match result {
            Ok(()) => return Ok(written),
            Err(ffmpeg::Error::Eof) if frame.is_none() => return Ok(written),
            Err(ffmpeg::Error::Other { errno }) if errno == EAGAIN => {
                let drained = receive_video_packets(encoder, output, cancelled, false, |_| Ok(()))?;
                written += drained;
                if drained != 0 {
                    last_progress = Instant::now();
                } else if last_progress.elapsed() >= VIDEO_ENCODER_STALL_TIMEOUT {
                    return Err("Video encoder stalled while accepting frames".into());
                } else {
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
            Err(error) => return Err(error.to_string()),
        }
    }
}

fn receive_video_packets(
    encoder: &mut ffmpeg::codec::encoder::video::Encoder,
    output: &mut mux::Muxer,
    cancelled: &AtomicBool,
    draining: bool,
    mut progress: impl FnMut(usize) -> Result<(), String>,
) -> Result<usize, String> {
    let mut written = 0;
    let mut last_packet = Instant::now();
    loop {
        check_cancelled(cancelled)?;
        let mut packet = ffmpeg::Packet::empty();
        match encoder.receive_packet(&mut packet) {
            Ok(()) => {
                output.write_video(packet, encoder.as_ref())?;
                written += 1;
                last_packet = Instant::now();
                progress(written)?;
            }
            Err(ffmpeg::Error::Other { errno }) if errno == EAGAIN => {
                if !draining {
                    return Ok(written);
                }
                if last_packet.elapsed() >= VIDEO_ENCODER_STALL_TIMEOUT {
                    return Err("Video encoder stalled while draining packets".into());
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            Err(ffmpeg::Error::Eof) if draining => return Ok(written),
            Err(error) => return Err(format!("Receive encoded video: {error}")),
        }
    }
}

pub fn video_time_base(fps: Fraction) -> Result<ffmpeg::Rational, String> {
    Ok(ffmpeg::Rational(
        checked_i32(project::fraction_denominator(fps), "frame-rate denominator")?,
        checked_i32(project::fraction_numerator(fps), "frame-rate numerator")?,
    ))
}

pub fn video_frame_rate(fps: Fraction) -> Result<ffmpeg::Rational, String> {
    Ok(ffmpeg::Rational(
        checked_i32(project::fraction_numerator(fps), "frame-rate numerator")?,
        checked_i32(project::fraction_denominator(fps), "frame-rate denominator")?,
    ))
}

fn checked_i32(value: i64, label: &str) -> Result<i32, String> {
    i32::try_from(value).map_err(|_| format!("{label} is out of range"))
}

pub fn video_gop(settings: &ExportSettings) -> u32 {
    if settings.keyframe_interval_seconds == 0 {
        return 250;
    }
    let fps_num = project::fraction_numerator(settings.fps).max(1) as u128;
    let fps_den = project::fraction_denominator(settings.fps).max(1) as u128;
    ((settings.keyframe_interval_seconds as u128 * fps_num) / fps_den)
        .max(1)
        .min(u32::MAX as u128) as u32
}

fn set_bt709_video_metadata(ctx: *mut sys::AVCodecContext) {
    unsafe {
        (*ctx).color_primaries = sys::AVColorPrimaries::AVCOL_PRI_BT709;
        (*ctx).color_trc = sys::AVColorTransferCharacteristic::AVCOL_TRC_BT709;
        (*ctx).colorspace = sys::AVColorSpace::AVCOL_SPC_BT709;
        (*ctx).color_range = sys::AVColorRange::AVCOL_RANGE_MPEG;
        (*ctx).chroma_sample_location = sys::AVChromaLocation::AVCHROMA_LOC_LEFT;
    }
}

pub fn set_bt709_frame_metadata(frame: &mut ffmpeg::frame::Video) {
    unsafe {
        let raw = frame.as_mut_ptr();
        (*raw).color_primaries = sys::AVColorPrimaries::AVCOL_PRI_BT709;
        (*raw).color_trc = sys::AVColorTransferCharacteristic::AVCOL_TRC_BT709;
        (*raw).colorspace = sys::AVColorSpace::AVCOL_SPC_BT709;
        (*raw).color_range = sys::AVColorRange::AVCOL_RANGE_MPEG;
        (*raw).chroma_location = sys::AVChromaLocation::AVCHROMA_LOC_LEFT;
    }
}

pub fn ffmpeg_check(result: i32, operation: &str) -> Result<(), String> {
    if result >= 0 {
        Ok(())
    } else {
        Err(format!("{operation}: {}", ffmpeg::Error::from(result)))
    }
}

fn check_cancelled(cancelled: &AtomicBool) -> Result<(), String> {
    if cancelled.load(Ordering::Relaxed) {
        Err("Export cancelled".to_string())
    } else {
        Ok(())
    }
}

fn should_log_export_frame(frame_index: u64, frame_count: u64) -> bool {
    frame_index < 3
        || frame_index + 1 == frame_count
        || (frame_index + 1).is_multiple_of(EXPORT_DEBUG_FRAME_PERIOD)
}

fn write_benchmark(settings: &ExportSettings, benchmark: &ExportBenchmark) {
    let mut path = settings.path.as_os_str().to_os_string();
    path.push(".benchmark.json");
    let path = PathBuf::from(path);
    let result = serde_json::to_vec_pretty(benchmark)
        .map_err(|error| error.to_string())
        .and_then(|data| std::fs::write(&path, data).map_err(|error| error.to_string()));
    match result {
        Ok(()) => tracing::info!(path = %path.display(), "export benchmark written"),
        Err(error) => {
            tracing::warn!(path = %path.display(), %error, "could not write export benchmark")
        }
    }
}
