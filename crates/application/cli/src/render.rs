use crate::render_options::Options;
use shrimply_export_core::video::{ExportProgress, ExportVideoCodec, settings::VideoEncoder};
#[cfg(not(target_os = "macos"))]
use shrimply_export_cuda::settings_backend;
#[cfg(target_os = "macos")]
use shrimply_export_metal::settings_backend;
use shrimply_preferences_core as preferences;
use shrimply_project_document::project;
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

const PROGRESS_INTERVAL: Duration = Duration::from_secs(1);

pub fn export_ebi(job: ebi_cli::VideoExport<'_>) -> Result<String, String> {
    use project::{
        Asset, CanvasSize, EbiExportViewport, EbiItem, Project, Time, VideoItem, VisualSource,
        VisualTrack,
    };
    use shrimply_export_core::video::settings::parse_configuration;
    use std::path::Path;

    #[cfg(target_os = "linux")]
    shrimply_export_cuda::configure_gtk_backend()?;
    let encoders = settings_backend();
    let format = encoders
        .formats()
        .iter()
        .map(|encoder| encoder.format())
        .find(|format| format.codec == ExportVideoCodec::H264 && format.hardware)
        .ok_or("No usable hardware H.264 encoder")?;
    let source = job
        .source
        .canonicalize()
        .map_err(|error| error.to_string())?;
    let canvas_size = CanvasSize {
        width: job.size[0],
        height: job.size[1],
    };
    let end = panko_core::time_from_frame(job.frames, job.rate)
        .ok_or("Ebi export timeline exceeds the exact time range")?;
    let mut item = VideoItem::background_item(canvas_size, Time::ZERO, end);
    item.file = Asset::new(source);
    item.source_duration = end;
    item.content = VisualSource::Ebi(Box::new(EbiItem {
        parameters: job.inputs.clone(),
        export_viewport: Some(EbiExportViewport {
            size: CanvasSize {
                width: job.viewport.width,
                height: job.viewport.height,
            },
            rate: job.viewport.rate,
            dpi: job.viewport.dpi,
            duration: job.time_extent.map(|seconds| Time { seconds }),
        }),
    }));
    let project = Project {
        fps: job.rate,
        canvas_size,
        video_tracks: vec![VisualTrack {
            items: vec![item],
            ..Default::default()
        }],
        ..Default::default()
    };
    let parent = job
        .output
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let temporary =
        tempfile::tempdir_in(parent).map_err(|error| format!("Prepare Ebi export: {error}"))?;
    let staged = temporary.path().join("video.mp4");
    let configuration = parse_configuration(
        &project,
        staged.clone(),
        &serde_json::json!({
            "container":"mp4", "video_codec":format.value, "include_audio":false, "include_subtitles":false
        }),
        encoders,
    )?;
    let preferences = preferences::snapshot(&preferences::open_with_defaults());
    #[cfg(target_os = "macos")]
    shrimply_export_metal::export_configured(
        project,
        configuration,
        preferences.temporal_decoder_pool_size as usize,
        Default::default(),
        &mut |_| {},
    )?;
    #[cfg(not(target_os = "macos"))]
    {
        let settings = shrimply_export_cuda::configure(
            configuration,
            shrimply_export_cuda::RenderResourceConfig {
                maximum_temporal_decoders: preferences.temporal_decoder_pool_size as usize,
                gpu_host_memory_gib: preferences.gpu_host_memory_gib,
            },
        );
        shrimply_export_cuda::export_project(project, settings, Default::default(), |_| {})?;
    }
    std::fs::rename(&staged, job.output).map_err(|error| format!("Publish Ebi video: {error}"))?;
    Ok(format.ffmpeg.to_owned())
}

pub fn run(options: Options, force_version: bool) -> Result<(), String> {
    eprintln!("Loading {}", options.project.display());
    let (path, project) = load(&options, force_version)?;
    for source in project.executable_sources() {
        shrimply_trust_core::require(&source)?;
    }
    project::set_active_project_path(&path);
    #[cfg(target_os = "linux")]
    shrimply_export_cuda::configure_gtk_backend()?;
    let preferences = preferences::snapshot(&preferences::open_with_defaults());
    shrimply_blender_core::set_binary(preferences.blender_binary.clone());
    shrimply_audio_engine::pneuma::set_server_url(&preferences.compute_server_url);
    let encoder = settings_backend()
        .resolve(&options.format)
        .ok_or_else(|| format!("Video format {} is unavailable", options.format))?;
    let settings = settings(
        &options,
        options.fps.unwrap_or(project.fps),
        &preferences,
        encoder,
    );
    let mut last_progress = Instant::now();
    let mut last_status = Vec::new();
    #[cfg(not(target_os = "macos"))]
    use shrimply_export_cuda::export_project;
    #[cfg(target_os = "macos")]
    use shrimply_export_metal::export_project;
    export_project(project, settings, Default::default(), |event| {
        let immediate = match &event {
            ExportProgress::Jobs(jobs) => {
                let statuses = jobs.iter().map(|job| job.status);
                if statuses.clone().eq(last_status.iter().copied()) {
                    false
                } else {
                    last_status.clear();
                    last_status.extend(statuses);
                    true
                }
            }
            _ => true,
        };
        if !immediate && last_progress.elapsed() < PROGRESS_INTERVAL {
            return;
        }
        last_progress = Instant::now();
        let rows = shrimply_export_core::video::progress::rows(event);
        let text = rows
            .into_iter()
            .map(|row| row.text)
            .collect::<Vec<_>>()
            .join(" | ");
        eprintln!("{text}");
    })?;
    eprintln!("Rendered {}", options.output.display());
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn settings(
    options: &Options,
    fps: panko_core::Fraction,
    preferences: &preferences::PreferencesSnapshot,
    encoder: VideoEncoder,
) -> shrimply_export_cuda::ExportSettings {
    use shrimply_export_cuda::{
        ExportMultipass, ExportPreset, ExportProfile, ExportRateControl, ExportSettings,
        ExportTuning,
    };
    ExportSettings {
        path: options.output.clone(),
        overwrite: options.overwrite,
        video_encoder: encoder,
        container: options.container,
        fps,
        background_alpha: if encoder.codec() == ExportVideoCodec::Gif {
            0
        } else {
            u8::MAX
        },
        rate_control: ExportRateControl::VariableBitrate,
        constant_qp: 20,
        crf: 20,
        bitrate_kbps: options.video_bitrate,
        max_bitrate_kbps: options.video_bitrate,
        target_quality: 20,
        format_options: Default::default(),
        keyframe_interval_seconds: 0,
        preset: ExportPreset::P6,
        tuning: ExportTuning::HighQuality,
        multipass: ExportMultipass::QuarterResolution,
        profile: ExportProfile::Main,
        look_ahead: true,
        adaptive_quantization: true,
        b_frames: 2,
        b_frame_as_reference: false,
        include_audio: options.include_audio,
        include_subtitles: options.include_subtitles,
        audio_encoder: options.audio_encoder,
        audio_sample_rate: options.audio_sample_rate,
        audio_bitrate_kbps: options.audio_bitrate,
        opus_bitrate_mode: Default::default(),
        maximum_temporal_decoders: preferences.temporal_decoder_pool_size as usize,
        gpu_host_memory_gib: preferences.gpu_host_memory_gib,
    }
}

#[cfg(target_os = "macos")]
fn settings(
    options: &Options,
    fps: panko_core::Fraction,
    preferences: &preferences::PreferencesSnapshot,
    encoder: VideoEncoder,
) -> shrimply_export_metal::ExportSettings {
    use shrimply_export_metal::{
        ExportSettings, H264Entropy, VideoToolboxProfile, VideoToolboxRateControl,
    };
    ExportSettings {
        path: options.output.clone(),
        overwrite: options.overwrite,
        video_encoder: encoder,
        container: options.container,
        fps,
        background_alpha: if encoder.codec() == ExportVideoCodec::Gif {
            0
        } else {
            u8::MAX
        },
        rate_control: VideoToolboxRateControl::AverageBitrate,
        format_options: Default::default(),
        profile: if encoder.codec() == ExportVideoCodec::H264 {
            VideoToolboxProfile::H264Baseline
        } else {
            VideoToolboxProfile::HevcMain
        },
        bitrate_kbps: options.video_bitrate,
        keyframe_interval_seconds: 2,
        b_frames: 0,
        h264_entropy: H264Entropy::Cabac,
        prioritize_speed: false,
        power_efficient: false,
        spatial_aq: false,
        max_reference_frames: 0,
        include_audio: options.include_audio,
        include_subtitles: options.include_subtitles,
        audio_encoder: options.audio_encoder,
        audio_sample_rate: options.audio_sample_rate,
        audio_bitrate_kbps: options.audio_bitrate,
        opus_bitrate_mode: Default::default(),
        maximum_temporal_decoders: preferences.temporal_decoder_pool_size as usize,
    }
}

/// Validate the session snapshot and output paths without initializing the exporter.
pub fn dry_run(options: &Options, force_version: bool) -> Result<serde_json::Value, String> {
    let (path, project) = load(options, force_version)?;
    Ok(
        serde_json::json!({"success":true,"dry_run":true,"validation":"partial","execution_mode":"headless","project":path,"output":options.output,"codec":format!("{:?}",VideoEncoder::request_codec(&options.format).expect("validated format")),"container":format!("{:?}",options.container),"base_revision":shrimply_editing_api::preview::revision(&project)?,"deferred":["GPU setup, source execution, media decoding, encoding, and output creation were not performed"]}),
    )
}

fn load(options: &Options, force_version: bool) -> Result<(PathBuf, project::Project), String> {
    let path = options
        .project
        .canonicalize()
        .map_err(|error| format!("Could not open {}: {error}", options.project.display()))?;
    if !options.overwrite
        && options
            .output
            .try_exists()
            .map_err(|error| error.to_string())?
    {
        return Err(format!(
            "Output already exists: {}. Use --overwrite to replace it.",
            options.output.display()
        ));
    }
    let bridge = crate::agent::open_bridge(&path, force_version)?;
    let project = shrimply_editing_runtime::attached::load_snapshot(&path, bridge)?;
    // The exporter also writes a benchmark sidecar; neither path may replace a source.
    let mut benchmark_path = options.output.as_os_str().to_os_string();
    benchmark_path.push(".benchmark.json");
    for output in [&options.output, &PathBuf::from(benchmark_path)] {
        let resolved = output
            .canonicalize()
            .or_else(|_| std::path::absolute(output))
            .map_err(|error| format!("Could not resolve {}: {error}", output.display()))?;
        if resolved == path {
            return Err("Export destination would replace the input project".into());
        }
        shrimply_export_core::ensure_output_is_not_an_asset(&project, output)?;
    }
    if shrimply_export_core::video::export_duration(&project) <= project::Time::ZERO {
        return Err("Project has no video or audio duration to render".into());
    }
    if let Some(expected) = &options.if_revision
        && shrimply_editing_api::preview::revision(&project)? != *expected
    {
        return Err("revision conflict: project changed; inspect it and retry".into());
    }
    Ok((path, project))
}
