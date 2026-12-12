use crate::{
    audio,
    job::{Job, ProgressCallback},
    output,
    video::{
        self, ExportProgress,
        settings::{self, Configuration, Encoders},
    },
};
use serde_json::Value;
use shrimply_caption_export_core::{self as captions, CaptionFormat, ExportMode};
use shrimply_project_document::Project;
use std::{
    path::PathBuf,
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

pub enum Request {
    Video(Configuration),
    Audio(audio::ExportSettings),
    Subtitles(captions::ExportSettings),
}

impl Request {
    pub fn parse(project: &Project, values: &Value, encoders: &Encoders) -> Result<Self, String> {
        match values["kind"].as_str().unwrap_or("video") {
            "video" => settings::parse_configuration(project, PathBuf::new(), values, encoders)
                .map(Self::Video),
            "audio" => {
                let format = if let Some(extension) = values.get("audio_format") {
                    audio::Format::ALL
                        .into_iter()
                        .find(|format| extension == format.extension())
                        .ok_or("Unknown audio format")?
                } else {
                    audio::Format::default()
                };
                let values = settings::normalize(project, encoders, values)?;
                Ok(Self::Audio(audio::ExportSettings {
                    format,
                    codec: serde_json::from_value(values["audio_encoder"].clone())
                        .map_err(|_| "No audio encoder is available for this file type")?,
                    sample_rate: serde_json::from_value(values["audio_sample_rate"].clone())
                        .map_err(|_| "Invalid audio sample rate")?,
                    bitrate_kbps: serde_json::from_value(values["audio_bitrate_kbps"].clone())
                        .map_err(|_| "Invalid audio bitrate")?,
                    opus_bitrate_mode: serde_json::from_value(values["opus_bitrate_mode"].clone())
                        .map_err(|_| "Invalid Opus bitrate mode")?,
                }))
            }
            "captions" => {
                if captions::exportable_tracks(project).next().is_none() {
                    return Err(
                        "There are no nonempty captions on enabled tracks to export.".into(),
                    );
                }
                let format = CaptionFormat::ALL
                    .into_iter()
                    .find(|format| values["subtitle_format"] == format.extension())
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

    fn kind(&self) -> &'static str {
        match self {
            Self::Video(_) => "video",
            Self::Audio(_) => "audio",
            Self::Subtitles(_) => "captions",
        }
    }

    pub fn extension(&self) -> &'static str {
        match self {
            Self::Video(configuration) => {
                video::extension_for_container(configuration.common.container)
            }
            Self::Audio(settings) => settings.format.extension(),
            Self::Subtitles(settings) => settings.format.extension(),
        }
    }

    pub fn title(&self) -> &'static str {
        match self {
            Self::Video(_) => "Export Video",
            Self::Audio(_) => "Export Audio",
            Self::Subtitles(_) => "Export Subtitles",
        }
    }

    pub fn start(
        self,
        project: Project,
        selected_audio: Option<Project>,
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
        Job::spawn(
            move |cancelled, progress| {
                let started = Instant::now();
                let path = output::ensure_extension(path, self.extension());
                crate::ensure_output_is_not_an_asset(&project, &path)?;
                let project = match &self {
                    Self::Audio(_) => selected_audio.unwrap_or(project),
                    _ => project,
                };
                let kind = self.kind();
                let path = self
                    .write(project, path, cancelled, progress, video)?
                    .into_iter()
                    .next()
                    .ok_or("The export produced no files.")?;
                let title = match kind {
                    "video" => shrimply_i18n::text_args(
                        "Video exported in %{duration}",
                        &[(
                            "duration",
                            crate::time_format::human_duration(started.elapsed()),
                        )],
                    ),
                    "audio" => shrimply_i18n::text("Audio exported").into_owned(),
                    _ => shrimply_i18n::text("Subtitles exported").into_owned(),
                };
                Ok(Completion { path, title })
            },
            wake,
        )
    }

    fn write(
        self,
        project: Project,
        path: PathBuf,
        cancelled: Arc<AtomicBool>,
        progress: &mut ProgressCallback<'_>,
        video: impl FnOnce(
            Project,
            Configuration,
            Arc<AtomicBool>,
            &mut ProgressCallback<'_>,
        ) -> Result<(), String>,
    ) -> Result<Vec<PathBuf>, String> {
        match self {
            Self::Video(mut configuration) => {
                configuration.common.path = path.clone();
                configuration.common.overwrite = true;
                video(project, configuration, cancelled, progress)?;
                Ok(vec![path])
            }
            Self::Audio(format) => {
                audio::export_with_progress(&project, &path, format, |event| {
                    progress(event);
                    !cancelled.load(Ordering::Acquire)
                })?;
                Ok(vec![path])
            }
            Self::Subtitles(settings) => {
                progress(ExportProgress::SettingUp("Preparing subtitles"));
                let outputs = captions::prepare_export(&project, &path, settings)?;
                if cancelled.load(Ordering::Acquire) {
                    return Err("Export cancelled".into());
                }
                for output in &outputs {
                    crate::ensure_output_is_not_an_asset(&project, &output.path)?;
                    if output.path != path && output.path.exists() {
                        return Err(format!(
                            "A subtitle file already exists at {}",
                            output.path.display()
                        ));
                    }
                }
                progress(ExportProgress::Finalizing);
                captions::write_export(outputs)
            }
        }
    }
}
