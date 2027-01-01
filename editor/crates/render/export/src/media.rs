use crate::captions::{self as captions, CaptionFormat, ExportMode};
use crate::{
    audio,
    video::{
        self,
        settings::{self, Configuration, Encoders},
    },
};
#[cfg(not(target_arch = "wasm32"))]
use crate::{
    job::{Job, ProgressCallback},
    output,
    video::ExportProgress,
};
use serde::de::DeserializeOwned;
use serde_json::Value;
use shrimply_project_document::Project;
use std::path::PathBuf;
#[cfg(not(target_arch = "wasm32"))]
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};

pub struct Completion {
    pub path: PathBuf,
    pub title: String,
}

/// Keep measurements separate so the dialog can align changing values without
/// parsing the translated summary used by the CLI and accessibility clients.
#[derive(Default)]
pub struct ProgressRow {
    pub label: String,
    pub fraction: Option<f64>,
    pub detail: String,
    pub timing: Option<Timing>,
}

pub struct Timing {
    pub video: bool,
    pub speed: String,
    pub remaining: String,
}

impl ProgressRow {
    pub fn percent(&self) -> String {
        self.fraction
            .map_or_else(String::new, |f| format!("{:.0}%", f * 100.))
    }
}

impl std::fmt::Display for ProgressRow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)?;
        if !self.detail.is_empty() {
            write!(f, " · {}", self.detail)?;
        }
        if let Some(timing) = &self.timing {
            if timing.video {
                f.write_str(" frames")?;
            }
            write!(f, " ({})", self.percent())?;
            if !timing.speed.is_empty() {
                write!(f, " · {}", timing.speed)?;
                if !timing.video {
                    f.write_str(" realtime")?;
                }
                write!(f, " · {}", timing.remaining)?;
            }
        } else if self.detail.is_empty() && self.fraction.is_some() {
            write!(f, " · {}", self.percent())?;
        }
        Ok(())
    }
}

/// The full project protects all input files from overwrite. Every output
/// format uses the same timeline, even if the user changes formats in the dialog.
pub struct Source {
    pub timeline: Project,
    pub original: Option<Project>,
}

impl Source {
    pub fn project(&self) -> &Project {
        self.original.as_ref().unwrap_or(&self.timeline)
    }
}

pub enum Request {
    Video(Configuration),
    Audio(audio::ExportSettings),
    Subtitles(captions::ExportSettings),
    #[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
    Timeline(crate::timeline::Format),
}

fn parse_field<T: DeserializeOwned>(values: &Value, key: &str, err: &str) -> Result<T, String> {
    serde_json::from_value(values[key].clone()).map_err(|_| err.into())
}

impl Request {
    pub fn parse(project: &Project, values: &Value, encoders: &Encoders) -> Result<Self, String> {
        match values["kind"].as_str().unwrap_or("video") {
            "video" => settings::parse_configuration(project, PathBuf::new(), values, encoders)
                .map(Self::Video),
            "audio" => {
                if let Some(ext) = values.get("audio_format")
                    && !audio::Format::ALL.iter().any(|f| ext == f.extension())
                {
                    return Err("Unknown audio format".into());
                }
                let values = settings::normalize(project, encoders, values)?;
                let format = audio::Format::ALL
                    .into_iter()
                    .find(|f| values["audio_format"] == f.extension())
                    .unwrap_or_default();
                Ok(Self::Audio(audio::ExportSettings {
                    format,
                    codec: parse_field(
                        &values,
                        "audio_encoder",
                        "No audio encoder is available for this file type",
                    )?,
                    sample_rate: parse_field(
                        &values,
                        "audio_sample_rate",
                        "Invalid audio sample rate",
                    )?,
                    bitrate_kbps: parse_field(
                        &values,
                        "audio_bitrate_kbps",
                        "Invalid audio bitrate",
                    )?,
                    opus_bitrate_mode: parse_field(
                        &values,
                        "opus_bitrate_mode",
                        "Invalid Opus bitrate mode",
                    )?,
                }))
            }
            #[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
            "timeline" => crate::timeline::Format::ALL
                .into_iter()
                .find(|f| values["file_type"] == f.extension())
                .map(Self::Timeline)
                .ok_or_else(|| "Unknown timeline format".into()),
            "captions" => {
                if captions::exportable_tracks(project).next().is_none() {
                    return Err(
                        "There are no nonempty captions on enabled tracks to export.".into(),
                    );
                }
                let format = CaptionFormat::ALL
                    .into_iter()
                    .find(|f| values["subtitle_format"] == f.extension())
                    .ok_or("Unknown subtitle format")?;
                let mode = match values["subtitle_tracks"].as_str() {
                    Some("merge") => ExportMode::Merge,
                    Some("separate") => ExportMode::Separate,
                    _ => return Err("Unknown subtitle track mode".into()),
                };
                Ok(Self::Subtitles(captions::ExportSettings { format, mode }))
            }
            _ => Err("Unknown export type".into()),
        }
    }

    pub fn extension(&self) -> &'static str {
        match self {
            Self::Video(c) => video::extension_for_container(c.common.container),
            Self::Audio(s) => s.format.extension(),
            #[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
            Self::Timeline(format) => format.extension(),
            Self::Subtitles(s) => s.format.extension(),
        }
    }

    pub fn title(&self) -> &'static str {
        match self {
            Self::Video(_) => "Export Video",
            Self::Audio(_) => "Export Audio",
            #[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
            Self::Timeline(_) => "Export Timeline",
            Self::Subtitles(_) => "Export Subtitles",
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn start(
        self,
        source: Source,
        path: PathBuf,
        wake: impl Fn() + Send + Sync + 'static,
        video: impl FnOnce(
            Project,
            Configuration,
            Arc<AtomicBool>,
            &mut ProgressCallback<'_>,
        ) -> Result<(), String>
        + Send
        + 'static,
    ) -> Result<Job<Completion>, String> {
        let started = Instant::now();
        let path = output::ensure_extension(path, self.extension());
        let include_audio = match &self {
            Self::Video(cfg) => cfg.common.include_audio,
            Self::Audio(_) => true,
            _ => false,
        };
        Job::spawn_after(
            move |cancelled| async move {
                let (mut source, path) = tokio::task::spawn_blocking(move || {
                    crate::ensure_output_is_not_an_asset(source.project(), &path)?;
                    Ok::<_, String>((source, path))
                })
                .await
                .map_err(|e| e.to_string())??;
                if include_audio {
                    shrimply_audio_engine::streaming::prepare_offline(
                        &mut source.timeline,
                        cancelled,
                    )
                    .await?;
                }
                Ok((source, path))
            },
            move |(source, path), cancelled, progress| {
                #[cfg(target_os = "android")]
                let direct = matches!(self, Self::Video(_));
                let (paths, title) = match self {
                    Self::Video(mut cfg) => {
                        cfg.common.path = path.clone();
                        cfg.common.overwrite = true;
                        video(source.timeline, cfg, cancelled, progress)?;
                        let title = shrimply_i18n::text_args(
                            "Video exported in %{duration}",
                            &[(
                                "duration",
                                crate::time_format::human_duration(started.elapsed()),
                            )],
                        );
                        (vec![path], title)
                    }
                    Self::Audio(format) => {
                        audio::export_with_progress(&source.timeline, &path, format, |event| {
                            progress(event);
                            !cancelled.load(Ordering::Acquire)
                        })?;
                        (
                            vec![path],
                            shrimply_i18n::text("Audio exported").into_owned(),
                        )
                    }
                    #[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
                    Self::Timeline(format) => {
                        let content = format.export(&source.timeline)?;
                        progress(ExportProgress::Finalizing);
                        output::save_bytes(&path, content.as_bytes(), &cancelled)?;
                        (
                            vec![path],
                            shrimply_i18n::text("Timeline exported").into_owned(),
                        )
                    }
                    Self::Subtitles(settings) => {
                        progress(ExportProgress::SettingUp("Preparing subtitles"));
                        let outputs = captions::prepare_export(&source.timeline, &path, settings)?;
                        #[cfg(target_os = "android")]
                        if outputs.len() != 1 || outputs[0].path != path {
                            return Err("Choose a single subtitle file for Android export".into());
                        }
                        if cancelled.load(Ordering::Acquire) {
                            return Err("Export cancelled".into());
                        }
                        for out in &outputs {
                            crate::ensure_output_is_not_an_asset(source.project(), &out.path)?;
                            if out.path != path && out.path.exists() {
                                return Err(format!(
                                    "A subtitle file already exists at {}",
                                    out.path.display()
                                ));
                            }
                        }
                        progress(ExportProgress::Finalizing);
                        (
                            captions::write_export(outputs)?,
                            shrimply_i18n::text("Subtitles exported").into_owned(),
                        )
                    }
                };
                let path = paths
                    .into_iter()
                    .next()
                    .ok_or("The export produced no files.")?;
                #[cfg(target_os = "android")]
                if !direct {
                    shrimply_project_document::project::publish_document(&path)?;
                }
                Ok(Completion { path, title })
            },
            wake,
        )
    }
}
