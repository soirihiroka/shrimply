use crate::err_str;
use panko_core::fraction_new;
use serde_json::{Value, json};
use shrimply_editing_api::preview;
use shrimply_editing_api::protocol::{PlayerBenchmarkRequest, RenderProjectRequest};
use shrimply_export_core::video::settings::{
    Configuration, DEFAULT_AUDIO_BITRATE_KBPS, DEFAULT_AUDIO_SAMPLE_RATE, DEFAULT_CONSTANT_QP,
    DEFAULT_VIDEO_BITRATE_KBPS, VideoEncoder, parse_configuration,
};
use shrimply_export_core::video::{
    ExportAudioEncoder, ExportContainer, ExportProgress, ExportRateControl, ExportSettings,
    ExportVideoCodec, extension_for_container, video_frame_rate, video_time_base,
};
use shrimply_export_core::vulkan::{self, RenderResourceConfig, settings_backend};
use shrimply_preferences_core as preferences;
use shrimply_preview_render_core::benchmark;
use shrimply_project_document::project;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const PROGRESS_INTERVAL: Duration = Duration::from_secs(1);

fn parse_container(value: &str) -> Result<ExportContainer, String> {
    ExportContainer::ALL
        .into_iter()
        .find(|&c| extension_for_container(c) == value)
        .ok_or_else(|| format!("Unsupported video container: {value}"))
}

fn check_revision(project: &project::Project, expected: Option<&str>) -> Result<(), String> {
    if let Some(expected) = expected
        && preview::revision(project)? != expected
    {
        return Err("revision conflict: project changed; inspect it and retry".into());
    }
    Ok(())
}

fn configure_vulkan(
    config: Configuration,
    prefs: &preferences::PreferencesSnapshot,
) -> vulkan::ExportSettings {
    vulkan::configure(config, render_resources(prefs))
}

fn render_resources(prefs: &preferences::PreferencesSnapshot) -> RenderResourceConfig {
    RenderResourceConfig {
        maximum_temporal_decoders: prefs.temporal_decoder_pool_size as usize,
        gpu_host_memory_gib: prefs.gpu_host_memory_gib,
    }
}

pub fn export_ebi(job: ebi_cli::VideoExport<'_>) -> Result<String, String> {
    use project::{
        Asset, CanvasSize, EbiItem, Project, Time, VideoItem, VisualSource, VisualTrack,
    };

    let encoders = settings_backend();
    let format = encoders
        .formats()
        .iter()
        .map(|e| e.format())
        .find(|f| f.codec == ExportVideoCodec::H264 && f.hardware)
        .ok_or("No usable hardware H.264 encoder")?;
    let source = std::path::absolute(job.source).map_err(err_str)?;
    let anim = &job.prepared.animation;
    let fps = anim.rate;
    let canvas_size = CanvasSize {
        width: anim.width,
        height: anim.height,
    };
    let end = panko_core::time_from_frame(job.frames, fps)
        .ok_or("Ebi export timeline exceeds the exact time range")?;
    let mut item = VideoItem::background_item(canvas_size, Time::ZERO, end);
    item.file = Asset::new(source);
    item.source_duration = end;
    item.content = VisualSource::Ebi(Box::new(
        EbiItem::default().with_prepared_export(std::sync::Arc::new(job.prepared)),
    ));
    let project = Project {
        fps,
        canvas_size,
        video_tracks: vec![VisualTrack {
            items: vec![item].into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut config = parse_configuration(
        &project,
        job.output.to_owned(),
        &json!({"container":"mp4","video_codec":format.value,"include_audio":false,"include_subtitles":false}),
        encoders,
    )?;
    (config.common.overwrite, config.common.benchmark) = (true, false);
    let prefs = preferences::snapshot(&preferences::open_with_defaults());
    vulkan::export_project(
        project,
        configure_vulkan(config, &prefs),
        Default::default(),
        |_| {},
    )?;
    Ok(format.ffmpeg.to_owned())
}

pub fn execute(
    project_path: PathBuf,
    request: RenderProjectRequest,
    dry_run: bool,
    force_version: bool,
    if_revision: Option<String>,
) -> Result<Value, String> {
    let invalid = |e: String| format!("invalid arguments: {e}");
    if !project::is_project_path(&project_path) {
        return Err(invalid(
            "Render requires a .shrimplydb or shared project. Convert imported timelines in the editor first."
                .into(),
        ));
    }
    if request.output.is_empty() {
        return Err(invalid("output path must not be empty".into()));
    }
    let mut output = PathBuf::from(request.output);
    let explicit = request
        .container
        .as_deref()
        .map(parse_container)
        .transpose()
        .map_err(invalid)?;
    let container = match output.extension() {
        Some(ext) => {
            let inferred =
                parse_container(&ext.to_string_lossy().to_ascii_lowercase()).map_err(invalid)?;
            if explicit.is_some_and(|c| c != inferred) {
                return Err(invalid("output extension conflicts with container".into()));
            }
            inferred
        }
        None => {
            let c = explicit.ok_or_else(|| {
                invalid("Use a supported video file extension or specify a container".into())
            })?;
            output.set_extension(extension_for_container(c));
            c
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
    let codec = VideoEncoder::request_codec(&format)
        .ok_or_else(|| invalid("Unknown video codec for this platform".into()))?;
    if !container.accepts(codec) {
        return Err(invalid(
            "The video codec is incompatible with this container".into(),
        ));
    }
    let fps = request
        .fps
        .map(|f| {
            if f.numerator <= 0 || f.denominator <= 0 {
                return Err("frame rate must be positive".into());
            }
            let rate = fraction_new(f.numerator, f.denominator);
            video_frame_rate(rate)?;
            video_time_base(rate)?;
            Ok(rate)
        })
        .transpose()
        .map_err(invalid)?;
    let video_bitrate = request.video_bitrate.unwrap_or(DEFAULT_VIDEO_BITRATE_KBPS);
    let audio_bitrate = request.audio_bitrate.unwrap_or(DEFAULT_AUDIO_BITRATE_KBPS);
    let audio_sample_rate = request
        .audio_sample_rate
        .unwrap_or(DEFAULT_AUDIO_SAMPLE_RATE);
    for (name, val) in [
        ("video bitrate", video_bitrate),
        ("audio bitrate", audio_bitrate),
        ("audio sample rate", audio_sample_rate),
    ] {
        if val == 0 || val > i32::MAX as u32 {
            return Err(invalid(format!(
                "{name} must be positive and fit a signed 32-bit integer"
            )));
        }
    }
    let audio_encoder: ExportAudioEncoder = match request.audio_encoder.as_deref() {
        None => container
            .audio_codecs()
            .first()
            .copied()
            .unwrap_or_default(),
        Some(name) => {
            let key = match name {
                "audiotoolbox-aac" => "audio_toolbox_aac".to_owned(),
                _ if !name.contains('_') => name.replace('-', "_"),
                _ => return Err(invalid(format!("unsupported audio encoder: {name}"))),
            };
            serde_json::from_value(Value::String(key))
                .map_err(|_| invalid(format!("unsupported audio encoder: {name}")))?
        }
    };

    if !dry_run {
        shrimply_process_reporting::diagnostics::init();
        eprintln!("Loading {}", project_path.display());
    }
    let (path, project) = load(
        &project_path,
        &output,
        request.overwrite,
        force_version,
        if_revision.as_deref(),
    )?;
    let result = if dry_run {
        json!({"success":true,"dry_run":true,"validation":"partial","execution_mode":"headless","project":path,"output":output,"codec":format!("{codec:?}"),"container":format!("{container:?}"),"base_revision":preview::revision(&project)?,"deferred":["GPU setup, source execution, media decoding, encoding, and output creation were not performed"]})
    } else {
        for source in project.executable_sources() {
            shrimply_trust_core::require(&source)?;
        }
        project::set_active_project_path(&path);
        let prefs = preferences::snapshot(&preferences::open_with_defaults());
        shrimply_blender_core::set_binary(prefs.blender_binary.clone());
        shrimply_browser_core::set_binary(prefs.chrome_binary.clone());
        shrimply_audio_engine::pneuma::set_server_urls(&prefs.compute_server_urls);
        shrimply_visual_core::inochi::set_server_urls(&prefs.compute_server_urls);
        let encoder = settings_backend()
            .resolve(&format)
            .ok_or_else(|| format!("Video format {format} is unavailable"))?;
        let config = Configuration {
            common: ExportSettings {
                path: output.clone(),
                overwrite: request.overwrite,
                benchmark: true,
                video_encoder: encoder,
                container,
                fps: fps.unwrap_or(project.fps),
                background_alpha: if encoder.codec() == ExportVideoCodec::Gif {
                    0
                } else {
                    u8::MAX
                },
                rate_control: ExportRateControl::VariableBitrate,
                constant_qp: DEFAULT_CONSTANT_QP,
                crf: DEFAULT_CONSTANT_QP,
                bitrate_kbps: video_bitrate,
                max_bitrate_kbps: video_bitrate,
                target_quality: DEFAULT_CONSTANT_QP,
                format_options: Default::default(),
                keyframe_interval_seconds: 0,
                b_frames: 2,
                include_audio: !container.audio_codecs().is_empty()
                    && request.include_audio.unwrap_or(true),
                include_subtitles: container.subtitle_codec().is_some()
                    && request.include_subtitles.unwrap_or(false),
                audio_encoder,
                audio_sample_rate,
                audio_bitrate_kbps: audio_bitrate,
                opus_bitrate_mode: Default::default(),
            },
            encoder: Default::default(),
        };
        let mut last_progress = Instant::now();
        let mut last_status = Vec::new();
        vulkan::export_project(
            project,
            configure_vulkan(config, &prefs),
            Default::default(),
            |event| {
                let immediate = match &event {
                    ExportProgress::Jobs(jobs) => {
                        let statuses = jobs.iter().map(|j| j.status);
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
                let text: Vec<_> = shrimply_export_core::video::progress::rows(event)
                    .into_iter()
                    .map(|r| r.text)
                    .collect();
                eprintln!("{}", text.join(" | "));
            },
        )?;
        eprintln!("Rendered {}", output.display());
        json!({"rendered":true})
    };
    Ok(json!({"success":true,"command":"shrimply render","project":project_path,"result":result}))
}

pub fn benchmark(
    path: &Path,
    request: PlayerBenchmarkRequest,
    dry_run: bool,
    if_revision: Option<&str>,
) -> Result<Value, String> {
    if request.editor && project::is_snapshot_path(path) && path.is_file() {
        return Err(
            "invalid arguments: import the snapshot as a project before benchmarking the editor"
                .into(),
        );
    }
    if request.editor && request.preview_extent.is_some() {
        return Err("invalid arguments: --preview-extent cannot be used with --editor".into());
    }
    if request.preview_extent.is_some_and(|size| size.contains(&0)) {
        return Err("invalid arguments: preview dimensions must be positive".into());
    }
    let project = shrimply_editing_runtime::attached::load_saved_snapshot(path)?;
    check_revision(&project, if_revision)?;
    let frames = benchmark::frame_count(&project, request.frames)?;
    let mut response = json!({"success":true,"command":"shrimply player benchmark","project":path});
    if dry_run {
        response["dry_run"] = true.into();
        response["planned"] = json!(PlayerBenchmarkRequest {
            frames: Some(frames),
            ..request
        });
        return Ok(response);
    }
    response["result"] = if request.editor {
        use std::process::{Command, Stdio};
        let content_revision = match if_revision {
            Some(revision) => revision.to_owned(),
            None => preview::revision(&project)?,
        };
        drop(project);
        let options = benchmark::EditorBenchmark {
            frames,
            replays: request.replays,
            content_revision,
        };
        let output = Command::new(std::env::current_exe().map_err(err_str)?)
            .arg(path)
            .env(
                benchmark::EDITOR_BENCHMARK_ENV,
                serde_json::to_string(&options).map_err(err_str)?,
            )
            .stderr(Stdio::inherit())
            .output()
            .map_err(|error| format!("Could not start editor benchmark: {error}"))?;
        if !output.status.success() {
            return Err(format!("Editor benchmark failed with {}", output.status));
        }
        serde_json::from_slice(&output.stdout)
            .map_err(|error| format!("Invalid editor benchmark result: {error}"))?
    } else {
        shrimply_process_reporting::diagnostics::init();
        let prefs = preferences::snapshot(&preferences::open_with_defaults());
        let report = benchmark::run(
            project,
            frames,
            request.replays,
            request.preview_extent,
            |project, observer| {
                shrimply_preview_render_vulkan::worker::spawn_worker(
                    project,
                    render_resources(&prefs),
                    Some(observer),
                    None,
                )
            },
        )?;
        json!({"passes":report.passes, "first_play":report.first_play, "replays":report.replays})
    };
    Ok(response)
}

fn load(
    project_path: &Path,
    output: &Path,
    overwrite: bool,
    force_version: bool,
    if_revision: Option<&str>,
) -> Result<(PathBuf, project::Project), String> {
    let path = if project::database_path(project_path).is_some()
        || shrimply_project_service::SharedWorkspace::open(project_path)?.is_some()
    {
        project::normalized_project_path(project_path)
    } else {
        project_path
            .canonicalize()
            .map_err(|e| format!("Could not open {}: {e}", project_path.display()))?
    };
    if !overwrite && output.try_exists().map_err(err_str)? {
        return Err(format!(
            "Output already exists: {}. Use --overwrite to replace it.",
            output.display()
        ));
    }
    let bridge = crate::agent::open_bridge(&path, force_version)?;
    let project = shrimply_editing_runtime::attached::load_snapshot(&path, bridge)?;
    let mut benchmark_path = output.as_os_str().to_os_string();
    benchmark_path.push(".benchmark.json");
    for dest in [output, Path::new(&benchmark_path)] {
        let resolved = dest
            .canonicalize()
            .or_else(|_| std::path::absolute(dest))
            .map_err(|e| format!("Could not resolve {}: {e}", dest.display()))?;
        if resolved == project::database_path(&path).unwrap_or(&path) {
            return Err("Export destination would replace the input project".into());
        }
        shrimply_export_core::ensure_output_is_not_an_asset(&project, dest)?;
    }
    if shrimply_export_core::video::export_duration(&project) <= project::Time::ZERO {
        return Err("Project has no video or audio duration to render".into());
    }
    check_revision(&project, if_revision)?;
    Ok((path, project))
}
