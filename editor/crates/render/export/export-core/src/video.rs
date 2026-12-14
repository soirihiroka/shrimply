use ffmpeg::{format::Pixel, sys};
use ffmpeg_next as ffmpeg;
pub use ika_video::{VideoEncoder as OpenVideoEncoder, open_video_encoder};
use libc::EAGAIN;
use panko_core::{Fraction, frame_count, time_from_frame};
use serde::{Deserialize, Serialize};
use shrimply_dependency_queue::{Progress, Scheduler, TaskContext};
use shrimply_preview_render_vulkan::{Compositor, Rendered};
use shrimply_project_document::project::{self, AssetSnapshot, Project, Time};
use std::borrow::Cow;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

const EXPORT_DEBUG_FRAME_PERIOD: u64 = 300;
const STALL_TIMEOUT: Duration = Duration::from_secs(5);
const AVC_HEVC_REORDER_CAPACITY: u32 = 16;

pub(crate) mod mux;
mod packets;
pub mod progress;
pub mod settings;
use settings::VideoEncoder;
mod software;
mod subtitles;

pub(crate) use software::rgba_to_yuv;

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

type ContainerInfo = (
    &'static str,
    &'static str,
    &'static str,
    &'static [ExportVideoCodec],
    &'static [ExportAudioEncoder],
    Option<ffmpeg::codec::Id>,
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
        use {ExportAudioEncoder as A, ExportVideoCodec as V, ffmpeg::codec::Id};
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

    fn info(self) -> ContainerInfo {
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

    pub fn label(self) -> &'static str {
        self.info().0
    }
    pub fn accepts(self, codec: ExportVideoCodec) -> bool {
        self.info().3.contains(&codec)
    }
    pub fn audio_codecs(self) -> &'static [ExportAudioEncoder] {
        self.info().4
    }
    pub fn subtitle_codec(self) -> Option<ffmpeg::codec::Id> {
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

pub(crate) trait VideoBackend {
    fn name(&self) -> &'static str;
    fn validate(&self, project: &Project, settings: &ExportSettings) -> Result<(), String>;
    fn open_video_encoder(
        &mut self,
        project: &Project,
        settings: &ExportSettings,
        global_header: bool,
    ) -> Result<OpenVideoEncoder, String>;
    fn encode_frame(
        &mut self,
        compositor: &mut Compositor,
        rendered: &Rendered,
        settings: &ExportSettings,
    ) -> Result<ffmpeg::frame::Video, String>;
}

#[derive(Default, Serialize)]
struct StageBench {
    audio_mix_ns: u128,
    setup_ns: u128,
    audio_encode_ns: u128,
    video_encode_ns: u128,
    finalize_ns: u128,
}

#[derive(Serialize)]
struct FrameBench {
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

pub(crate) type OpenStream<'a> =
    &'a mut dyn FnMut() -> Result<ffmpeg::format::context::StreamIo, String>;

#[derive(Clone, Copy)]
struct ExportCtx<'a> {
    project: &'a Project,
    settings: &'a ExportSettings,
    global_header: bool,
    staging_dir: &'a Path,
    cancelled: &'a AtomicBool,
    assets: &'a [AssetSnapshot],
    total_frames: u64,
    benchmark: bool,
}

impl ExportCtx<'_> {
    fn open_target(
        &self,
        stream: Option<OpenStream<'_>>,
    ) -> Result<(ffmpeg::format::context::Output, Option<tempfile::TempPath>), String> {
        let temp = stream
            .is_none()
            .then(|| {
                crate::output::temporary_sibling(&self.settings.path)
                    .map_err(|e| format!("Could not prepare video export: {e}"))
            })
            .transpose()?;
        Ok((open_output(stream, temp.as_deref(), self.settings)?, temp))
    }

    fn commit(&self, temp: Option<tempfile::TempPath>) -> Result<(), String> {
        crate::verify_assets_current(self.assets)?;
        check_cancelled(self.cancelled)?;
        if let Some(temp) = temp {
            let res = if self.settings.overwrite {
                temp.persist(&self.settings.path)
            } else {
                temp.persist_noclobber(&self.settings.path)
            };
            res.map_err(|e| format!("Could not save video export: {e}"))?;
        }
        Ok(())
    }
}

pub(crate) fn export_project_to<B: VideoBackend, F: FnMut(ExportProgress) + Send>(
    project: Project,
    settings: ExportSettings,
    mut backend: B,
    decoder_limit: usize,
    stream: Option<OpenStream<'_>>,
    cancelled: Arc<AtomicBool>,
    mut progress: F,
) -> Result<(), String> {
    let export_started = Instant::now();
    check_cancelled(&cancelled)?;
    ffmpeg::init().map_err(|e| e.to_string())?;
    project.validate()?;
    if project.has_unrecorded_live_clips() {
        return Err("Record all live clips before exporting".into());
    }
    shrimply_visual_core::sam2::validate_cache(&project)?;
    shrimply_visual_core::transparent_fill::validate_cache(&project)?;
    validate_settings(&project, &settings)?;
    let mut duration = export_duration(&project);
    if settings.include_subtitles {
        duration = project
            .caption_tracks
            .iter()
            .filter(|t| t.enabled)
            .flat_map(|t| &t.items)
            .map(|i| i.end)
            .fold(duration, Time::max);
    }
    let total_frames = frame_count(duration, settings.fps)
        .filter(|&f| i64::try_from(f).is_ok())
        .ok_or("Export duration and frame rate exceed the exact range")?;
    if !settings.video_encoder.is_software() {
        backend.validate(&project, &settings)?;
    }
    if stream.is_none() {
        crate::ensure_output_is_not_an_asset(&project, &settings.path)?;
    }
    let assets = crate::snapshot_assets(&project)?;

    progress(ExportProgress::SettingUp("Stabilizing source video"));
    shrimply_visual_core::stabilization::ensure_project(&project)?;
    crate::ensure_assets_current(&assets)?;
    check_cancelled(&cancelled)?;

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

    let gif = settings.container == ExportContainer::Gif;
    let (has_audio, has_subs) = (
        !gif && settings.include_audio,
        !gif && settings.include_subtitles,
    );
    let remux = has_audio || has_subs;
    let (v_stream, r_stream) = if remux {
        (None, stream)
    } else {
        (stream, None)
    };
    let cx = ExportCtx {
        project: &project,
        settings: &settings,
        global_header: crate::output::needs_global_header(settings.container.info().2)?,
        staging_dir: crate::output::destination_directory(&settings.path),
        cancelled: &cancelled,
        assets: &assets,
        total_frames,
        benchmark: r_stream.is_none() && v_stream.is_none() && settings.benchmark,
    };

    let mut jobs = Scheduler::default();
    let render_backend = &mut backend;
    let video = jobs.on_caller(progress::VIDEO, [], move |task| {
        run_video_stage(cx, render_backend, decoder_limit, remux, v_stream, task)
    });
    let audio =
        has_audio.then(|| jobs.on_worker("Audio", [], move |task| run_audio_stage(cx, task)));
    let subtitles = has_subs.then(|| {
        jobs.on_worker("Subtitles", [], move |task| {
            subtitles::stage(
                cx.project,
                cx.settings.container,
                cx.staging_dir,
                cx.cancelled,
                task,
            )
        })
    });
    let finished = if remux {
        let deps: Vec<_> = std::iter::once(video.completion())
            .chain(audio.as_ref().map(|a| a.completion()))
            .chain(subtitles.as_ref().map(|s| s.completion()))
            .collect();
        jobs.on_caller("Remux", deps, move |task| {
            let t = Instant::now();
            check_cancelled(cx.cancelled)?;
            crate::verify_assets_current(cx.assets)?;
            let (staged, mut stages, frames) = video.take();
            let (v_enc, v_pkts, hdr) = staged.expect("staged video track");
            let (mut output, temp) = cx.open_target(r_stream)?;
            let v_idx = add_video_stream(
                &mut output,
                v_enc.info().as_ref(),
                cx.settings,
                hdr.as_deref(),
            )?;
            let mut tracks = Vec::new();
            if let Some(a) = audio {
                let (enc, packets, mix_ns, encode_ns) = a.take();
                tracks.push(mux::StagedTrack {
                    index: enc.add_stream(&mut output)?,
                    time_base: enc.time_base(),
                    packets,
                });
                (stages.audio_mix_ns, stages.audio_encode_ns) = (mix_ns, encode_ns);
            }
            tracks.push(mux::StagedTrack {
                index: v_idx,
                time_base: v_enc.info().time_base(),
                packets: v_pkts,
            });
            if let Some(s) = subtitles {
                for track in s.take() {
                    tracks.push(track.add_to(&mut output)?);
                }
            }
            mux::remux(output, tracks, cx.cancelled, |current, total| {
                task.progress(progress::Work::Items { current, total })
            })?;
            cx.commit(temp)?;
            stages.finalize_ns = t.elapsed().as_nanos();
            Ok((None, stages, frames))
        })
    } else {
        video
    };
    jobs.run(NonZeroUsize::new(2).unwrap(), |j| {
        progress(ExportProgress::Jobs(j.to_vec()))
    })?;
    let (_, stages, frames) = finished.take();
    if cx.benchmark {
        write_benchmark(
            &project,
            &settings,
            backend.name(),
            duration,
            export_started,
            &stages,
            &frames,
        );
    }
    tracing::info!("video export finished");
    Ok(())
}

type StagedVideo = (OpenVideoEncoder, packets::PacketReader, Option<Vec<u8>>);

fn run_video_stage<B: VideoBackend>(
    cx: ExportCtx<'_>,
    backend: &mut B,
    decoder_limit: usize,
    remux: bool,
    video_stream: Option<OpenStream<'_>>,
    task: &TaskContext<'_, progress::Work>,
) -> Result<(Option<StagedVideo>, StageBench, Vec<FrameBench>), String> {
    let setup_started = Instant::now();
    check_cancelled(cx.cancelled)?;
    let mut compositor = Compositor::new()?;
    compositor.set_decoder_limit(decoder_limit);
    check_cancelled(cx.cancelled)?;
    let mut encoder = if cx.settings.container == ExportContainer::Gif {
        open_video_encoder(cx.settings.video_encoder.format().ffmpeg, |e, _| {
            configure_video_encoder(e, cx.project, cx.settings, Pixel::PAL8, cx.global_header)
        })?
    } else if cx.settings.video_encoder.is_software() {
        software::open(cx.project, cx.settings, cx.global_header)?
    } else {
        backend.open_video_encoder(cx.project, cx.settings, cx.global_header)?
    };
    let (dest, temp) = if remux {
        (
            mux::VideoDestination::Staged(packets::PacketWriter::new(cx.staging_dir)?),
            None,
        )
    } else {
        let (mut output, temp) = cx.open_target(video_stream)?;
        let idx = add_video_stream(&mut output, encoder.info().as_ref(), cx.settings, None)?;
        (mux::VideoDestination::Direct(output, idx), temp)
    };
    let h26x = matches!(
        cx.settings.video_encoder.codec(),
        ExportVideoCodec::H264 | ExportVideoCodec::H265
    );
    let wait_hdr = h26x && unsafe { (*encoder.info().as_ref().as_ptr()).extradata_size == 0 };
    let order = h26x.then(|| {
        crate::math::decode_order::DecodeOrder::new(cx.total_frames, AVC_HEVC_REORDER_CAPACITY)
    });
    let mut output = mux::Muxer::new(dest, wait_hdr, order)?;
    let mut stages = StageBench {
        setup_ns: setup_started.elapsed().as_nanos(),
        ..Default::default()
    };
    let started = Instant::now();
    let frames = encode_video_packets(
        cx,
        &mut compositor,
        backend,
        &mut encoder,
        &mut output,
        |c| task.progress(c),
    )?;
    let (dest, header) = output.finish_video()?;
    stages.video_encode_ns = started.elapsed().as_nanos();
    let staged = match dest {
        mux::VideoDestination::Staged(pkts) => Some((encoder, pkts, header)),
        mux::VideoDestination::Direct(mut output, _) => {
            let t = Instant::now();
            check_cancelled(cx.cancelled)?;
            crate::verify_assets_current(cx.assets)?;
            mux::write_trailer(&mut output)?;
            drop(output);
            cx.commit(temp)?;
            stages.finalize_ns = t.elapsed().as_nanos();
            None
        }
    };
    Ok((staged, stages, frames))
}

fn run_audio_stage(
    cx: ExportCtx<'_>,
    task: &TaskContext<'_, progress::Work>,
) -> Result<(crate::audio::Encoder, packets::PacketReader, u128, u128), String> {
    check_cancelled(cx.cancelled)?;
    let s = cx.settings;
    let encoder = s.audio_encoder.open(
        s.audio_sample_rate,
        s.audio_bitrate_kbps,
        s.opus_bitrate_mode,
        cx.global_header,
    )?;
    let mut audio = crate::audio::AudioPackets::new(encoder, cx.project, cx.assets);
    let mut writer = packets::PacketWriter::new(cx.staging_dir)?;
    let mut rate = progress::Rate::new();
    while let Some(packet) = audio.next(|cur, tot| {
        !cx.cancelled.load(Ordering::Relaxed)
            && task
                .progress(progress::Work::Audio {
                    samples: rate.count(cur, tot),
                    sample_rate: s.audio_sample_rate,
                })
                .is_ok()
    })? {
        check_cancelled(cx.cancelled)?;
        writer.write(&packet)?;
    }
    Ok((
        audio.encoder,
        writer.finish()?,
        audio.mix_ns,
        audio.encode_ns,
    ))
}

fn open_output(
    stream: Option<OpenStream<'_>>,
    temporary: Option<&Path>,
    settings: &ExportSettings,
) -> Result<ffmpeg::format::context::Output, String> {
    let container = settings.container;
    let format = container.info().2;
    let (mut output, seekable) = if let Some(open) = stream {
        let mut s = open()?;
        let seekable = unsafe { (*s.as_mut_ptr()).seekable } != 0;
        let out =
            ffmpeg::format::output_to_stream(s, None, Some(format)).map_err(|e| e.to_string())?;
        (out, seekable)
    } else {
        (
            ffmpeg::format::output_as(temporary.expect("temp file"), format)
                .map_err(|e| e.to_string())?,
            true,
        )
    };
    let loop_anim = settings.format_options.loop_animation;
    let repeat = match container {
        ExportContainer::Gif => Some((c"loop", if loop_anim { 0 } else { -1 })),
        ExportContainer::Apng => Some((c"plays", if loop_anim { 0 } else { 1 })),
        _ => None,
    };
    if let Some((opt, val)) = repeat {
        ffmpeg_check(
            unsafe { sys::av_opt_set_int((*output.as_mut_ptr()).priv_data, opt.as_ptr(), val, 0) },
            "Configure animation looping",
        )?;
    }
    if !seekable && matches!(container, ExportContainer::Mp4 | ExportContainer::Mov) {
        let flags = c"delay_moov+frag_keyframe+default_base_moof";
        ffmpeg_check(
            unsafe {
                sys::av_opt_set(
                    (*output.as_mut_ptr()).priv_data,
                    c"movflags".as_ptr(),
                    flags.as_ptr(),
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
    let mut stream = output.add_stream_with(encoder).map_err(|e| e.to_string())?;
    if let Some(h) = header {
        mux::set_video_header(&mut stream, h)?;
    }
    if matches!(
        settings.container,
        ExportContainer::Mp4 | ExportContainer::Mov
    ) && settings.video_encoder.codec() == ExportVideoCodec::H265
    {
        unsafe { (*stream.parameters().as_mut_ptr()).codec_tag = u32::from_le_bytes(*b"hvc1") };
    }
    let rate = video_frame_rate(settings.fps)?;
    stream.set_time_base(video_time_base(settings.fps)?);
    stream.set_rate(rate);
    stream.set_avg_frame_rate(rate);
    Ok(stream.index())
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

fn validate_settings(project: &Project, s: &ExportSettings) -> Result<(), String> {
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

macro_rules! set_bt709_fields {
    ($ptr:expr, $chroma:ident) => {{
        let t = &mut *($ptr);
        t.color_primaries = sys::AVColorPrimaries::AVCOL_PRI_BT709;
        t.color_trc = sys::AVColorTransferCharacteristic::AVCOL_TRC_BT709;
        t.colorspace = sys::AVColorSpace::AVCOL_SPC_BT709;
        t.color_range = sys::AVColorRange::AVCOL_RANGE_MPEG;
        t.$chroma = sys::AVChromaLocation::AVCHROMA_LOC_LEFT;
    }};
}

pub(crate) fn configure_video_encoder(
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
    let target = settings::bitrate_control(settings.video_encoder, settings.rate_control)
        .is_some_and(|c| c.target_bitrate);
    encoder.set_bit_rate(if target {
        settings.bitrate_kbps as usize * 1_000
    } else {
        0
    });
    unsafe {
        set_bt709_fields!(encoder.as_mut_ptr(), chroma_sample_location);
        if global_header {
            (*encoder.as_mut_ptr()).flags |= sys::AV_CODEC_FLAG_GLOBAL_HEADER as i32;
        }
    }
    Ok(())
}

pub(crate) fn probe_encoder(
    name: &str,
    pixel: Pixel,
    configure: impl FnOnce(
        &mut ffmpeg::codec::encoder::video::Video,
        &mut ffmpeg::Dictionary<'static>,
    ) -> Result<(), String>,
) -> Result<OpenVideoEncoder, String> {
    open_video_encoder(name, |e, opts| {
        e.set_width(256);
        e.set_height(256);
        e.set_format(pixel);
        e.set_time_base(ffmpeg::Rational(1, 30));
        e.set_frame_rate(Some(ffmpeg::Rational(30, 1)));
        e.set_bit_rate(1_000_000);
        configure(e, opts)
    })
}

pub(crate) fn readback_rgba(
    compositor: &Compositor,
    rendered: &Rendered,
) -> Result<ffmpeg::frame::Video, String> {
    rendered.wait()?;
    let bytes = compositor.renderer.readback(&rendered.buffer)?;
    let (w, h) = (rendered.width, rendered.height);
    let row_bytes = (w as usize)
        .checked_mul(size_of::<u32>())
        .ok_or("RGBA row size overflow")?;
    if row_bytes.checked_mul(h as usize) != Some(bytes.len()) || row_bytes == 0 || h == 0 {
        return Err("RGBA readback does not match the frame dimensions".into());
    }
    let mut frame = ffmpeg::frame::Video::new(Pixel::RGBA, w, h);
    let stride = frame.stride(0);
    copy_rows(
        &bytes,
        row_bytes,
        frame.data_mut(0),
        stride,
        row_bytes,
    );
    Ok(frame)
}

fn copy_rows(src: &[u8], src_stride: usize, dst: &mut [u8], dst_stride: usize, row_bytes: usize) {
    if src_stride == dst_stride && src_stride == row_bytes {
        dst[..src.len()].copy_from_slice(src);
    } else {
        for (s, d) in src.chunks_exact(src_stride).zip(dst.chunks_mut(dst_stride)) {
            d[..row_bytes].copy_from_slice(&s[..row_bytes]);
        }
    }
}

fn encode_video_packets<B: VideoBackend>(
    cx: ExportCtx<'_>,
    compositor: &mut Compositor,
    backend: &mut B,
    encoder: &mut OpenVideoEncoder,
    output: &mut mux::Muxer,
    mut progress: impl FnMut(progress::Work) -> Result<(), String>,
) -> Result<Vec<FrameBench>, String> {
    let (s, total) = (cx.settings, cx.total_frames);
    let (mut r_rate, mut e_rate, mut encoded) = (progress::Rate::new(), progress::Rate::new(), 0);
    let mut report = |r, e| {
        progress(progress::Work::Video {
            rendered: r_rate.count(r, total),
            encoded: e_rate.count(e, total),
        })
    };
    report(0, 0)?;
    let mut benches = Vec::with_capacity(if cx.benchmark { total as usize } else { 0 });
    let mut scaler = None;
    let bg = u32::from_le_bytes([0, 0, 0, s.background_alpha]);
    for index in 0..total {
        check_cancelled(cx.cancelled)?;
        crate::ensure_assets_current(cx.assets)?;
        let started = Instant::now();
        let position =
            time_from_frame(index, s.fps).ok_or("export frame exceeds the exact range")?;
        let r_start = Instant::now();
        let rendered = compositor.render_accurate(cx.project, position, bg, cx.cancelled)?;
        let mut frame = if s.video_encoder == VideoEncoder::Gif {
            rgba_to_gif_frame(
                &readback_rgba(compositor, &rendered)?,
                s.format_options.gif_palette_colors,
            )?
        } else if s.video_encoder.is_software() {
            let rgba = readback_rgba(compositor, &rendered)?;
            let px = encoder.info().format();
            if px == Pixel::RGBA {
                rgba
            } else {
                rgba_to_yuv(&mut scaler, &rgba, px, ffmpeg::color::Space::BT709)?
            }
        } else {
            backend.encode_frame(compositor, &rendered, s)?
        };
        let render_ns = r_start.elapsed().as_nanos();
        frame.set_pts(Some(index as i64));
        unsafe { (*frame.as_mut_ptr()).duration = 1 };
        let s_start = Instant::now();
        let drained = send_video_frame(encoder, output, Some(&frame), cx.cancelled)?;
        let encoder_send_ns = s_start.elapsed().as_nanos();
        let p_start = Instant::now();
        let packets_received =
            drained + receive_video_packets(encoder, output, cx.cancelled, false, |_| Ok(()))?;
        let current = index + 1;
        encoded += packets_received as u64;
        report(current, encoded.min(current))?;
        if index < 3 || current == total || current.is_multiple_of(EXPORT_DEBUG_FRAME_PERIOD) {
            tracing::debug!(
                frame = current,
                total,
                position = position.as_label(),
                packets_received,
                "export frame encoded"
            );
        }
        if cx.benchmark {
            benches.push(FrameBench {
                index,
                position,
                render_ns,
                compositor_gpu_ns: None,
                conversion_gpu_ns: None,
                encoder_send_ns,
                packet_drain_and_mux_ns: p_start.elapsed().as_nanos(),
                packets_received,
                total_ns: started.elapsed().as_nanos(),
            });
        }
    }
    crate::ensure_assets_current(cx.assets)?;
    encoded += send_video_frame(encoder, output, None, cx.cancelled)? as u64;
    receive_video_packets(encoder, output, cx.cancelled, true, |d| {
        report(total, (encoded + d as u64).min(total))
    })?;
    Ok(benches)
}

fn rgba_to_gif_frame(
    source: &ffmpeg::frame::Video,
    colors: u16,
) -> Result<ffmpeg::frame::Video, String> {
    let (w, h) = (source.width() as usize, source.height() as usize);
    let row_bytes = w * size_of::<u32>();
    let rgba: Cow<'_, [u8]> = if source.stride(0) == row_bytes {
        Cow::Borrowed(&source.data(0)[..row_bytes * h])
    } else {
        let mut packed = vec![0; row_bytes * h];
        copy_rows(
            source.data(0),
            source.stride(0),
            &mut packed,
            row_bytes,
            row_bytes,
        );
        Cow::Owned(packed)
    };
    let q = panko::quantize_gif_rgba(&rgba, w, h, colors);
    let mut frame = ffmpeg::frame::Video::new(Pixel::PAL8, source.width(), source.height());
    let stride = frame.stride(0);
    copy_rows(&q.indices, w, frame.data_mut(0), stride, w);
    let pal = unsafe { (*frame.as_mut_ptr()).data[1] };
    if pal.is_null() {
        return Err("FFmpeg did not allocate a GIF palette".into());
    }
    let pal = unsafe { std::slice::from_raw_parts_mut(pal, sys::AVPALETTE_SIZE as usize) };
    for (color, entry) in q
        .palette
        .into_iter()
        .zip(pal.as_chunks_mut::<{ size_of::<u32>() }>().0.iter_mut())
    {
        entry.copy_from_slice(&color.to_ne_bytes());
    }
    Ok(frame)
}

fn stall_wait(last: Instant, msg: &str) -> Result<(), String> {
    if last.elapsed() >= STALL_TIMEOUT {
        return Err(msg.into());
    }
    std::thread::sleep(Duration::from_millis(1));
    Ok(())
}

fn send_video_frame(
    encoder: &mut OpenVideoEncoder,
    output: &mut mux::Muxer,
    frame: Option<&ffmpeg::frame::Video>,
    cancelled: &AtomicBool,
) -> Result<usize, String> {
    let (mut written, mut last) = (0, Instant::now());
    loop {
        check_cancelled(cancelled)?;
        match encoder.submit(frame) {
            Ok(()) => return Ok(written),
            Err(ffmpeg::Error::Eof) if frame.is_none() => return Ok(written),
            Err(ffmpeg::Error::Other { errno }) if errno == EAGAIN => {
                let d = receive_video_packets(encoder, output, cancelled, false, |_| Ok(()))?;
                written += d;
                if d != 0 {
                    last = Instant::now();
                } else {
                    stall_wait(last, "Video encoder stalled while accepting frames")?;
                }
            }
            Err(e) => return Err(e.to_string()),
        }
    }
}

fn receive_video_packets(
    encoder: &mut OpenVideoEncoder,
    output: &mut mux::Muxer,
    cancelled: &AtomicBool,
    draining: bool,
    mut progress: impl FnMut(usize) -> Result<(), String>,
) -> Result<usize, String> {
    let (mut written, mut last) = (0, Instant::now());
    loop {
        check_cancelled(cancelled)?;
        match encoder.receive() {
            Ok(packet) => {
                output.write_video(packet, encoder.info().as_ref())?;
                written += 1;
                last = Instant::now();
                progress(written)?;
            }
            Err(ffmpeg::Error::Other { errno }) if errno == EAGAIN => {
                if !draining {
                    return Ok(written);
                }
                stall_wait(last, "Video encoder stalled while draining packets")?;
            }
            Err(ffmpeg::Error::Eof) if draining => return Ok(written),
            Err(e) => return Err(format!("Receive encoded video: {e}")),
        }
    }
}

pub fn video_time_base(fps: Fraction) -> Result<ffmpeg::Rational, String> {
    let r = video_frame_rate(fps)?;
    Ok(ffmpeg::Rational(r.1, r.0))
}

pub fn video_frame_rate(fps: Fraction) -> Result<ffmpeg::Rational, String> {
    Ok(ffmpeg::Rational(
        i32::try_from(project::fraction_numerator(fps))
            .map_err(|_| "frame-rate numerator is out of range")?,
        i32::try_from(project::fraction_denominator(fps))
            .map_err(|_| "frame-rate denominator is out of range")?,
    ))
}

pub(crate) fn video_gop(s: &ExportSettings) -> u32 {
    if s.keyframe_interval_seconds == 0 {
        return 250;
    }
    let num = project::fraction_numerator(s.fps).max(1) as u128;
    let den = project::fraction_denominator(s.fps).max(1) as u128;
    ((s.keyframe_interval_seconds as u128 * num) / den).clamp(1, u32::MAX as u128) as u32
}

pub(crate) fn set_bt709_frame_metadata(frame: &mut ffmpeg::frame::Video) {
    unsafe { set_bt709_fields!(frame.as_mut_ptr(), chroma_location) }
}

pub(crate) fn ffmpeg_check(result: i32, operation: &str) -> Result<(), String> {
    (result >= 0)
        .then_some(())
        .ok_or_else(|| format!("{operation}: {}", ffmpeg::Error::from(result)))
}

fn check_cancelled(c: &AtomicBool) -> Result<(), String> {
    if c.load(Ordering::Relaxed) {
        Err("Export cancelled".into())
    } else {
        Ok(())
    }
}

fn write_benchmark(
    project: &Project,
    settings: &ExportSettings,
    backend: &str,
    duration: Time,
    started: Instant,
    stages: &StageBench,
    frames: &[FrameBench],
) {
    let mut path = settings.path.as_os_str().to_os_string();
    path.push(".benchmark.json");
    let path = PathBuf::from(path);
    let data = serde_json::json!({
        "version": 4,
        "output": settings.path,
        "backend": backend,
        "encoder": settings.video_encoder.format().ffmpeg,
        "canvas_width": project.canvas_size.width,
        "canvas_height": project.canvas_size.height,
        "project_duration": duration,
        "fps_numerator": project::fraction_numerator(settings.fps),
        "fps_denominator": project::fraction_denominator(settings.fps),
        "video_codec": format!("{:?}", settings.video_encoder.codec()),
        "decoder_sessions": Option::<usize>::None,
        "frame_count": frames.len() as u64,
        "total_elapsed_ns": started.elapsed().as_nanos(),
        "stages": stages,
        "frames": frames,
    });
    match serde_json::to_vec_pretty(&data)
        .map_err(|e| e.to_string())
        .and_then(|d| std::fs::write(&path, d).map_err(|e| e.to_string()))
    {
        Ok(()) => tracing::info!(path = %path.display(), "export benchmark written"),
        Err(error) => {
            tracing::warn!(path = %path.display(), %error, "could not write export benchmark")
        }
    }
}
