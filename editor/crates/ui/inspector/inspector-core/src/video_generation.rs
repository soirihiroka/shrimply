//! Shared multi-server + Google AI video and audio generation owner.
mod controls;
mod google_ai;
mod output;

use crate::{
    InspectorController, InspectorTarget,
    model_catalog::{GenerationJob, GenerationTask, ModelCatalog},
};
use output::Generated;
use shrimply_compute_client::{
    install_option_icon, matches_model_id, parse_compute_model, parse_google_ai_model,
    qualified_compute_model, qualified_google_ai_model, qualified_label, server_display_name,
    sort_model_options,
};
use shrimply_project_document::project::ItemAddress;
use shrimply_video_generation::{
    InputDefinition, VideoGenerationModel, VideoGenerationSettings, VideoGenerationValue,
};
use std::{
    collections::{HashMap, hash_map::DefaultHasher},
    hash::{Hash, Hasher},
    path::Path,
};

pub const MODEL_PATH: &str = "/@video-generation/model";
const INPUT_PREFIX: &str = "/@video-generation/input/";

#[derive(Clone, Debug)]
pub(super) struct CatalogEntry {
    pub model: VideoGenerationModel,
    pub installed: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum GenerationKind {
    Video,
    Audio,
}

impl GenerationKind {
    fn from_target(target: &InspectorTarget) -> Result<Self, String> {
        match target {
            InspectorTarget::Item(ItemAddress::Video { .. }) => Ok(Self::Video),
            InspectorTarget::Item(ItemAddress::Audio { .. }) => Ok(Self::Audio),
            _ => Err("Generation requires a video or audio item".into()),
        }
    }

    fn matches(self, model: &VideoGenerationModel) -> bool {
        match self {
            Self::Video => model.output.video,
            Self::Audio => !model.output.video && model.output.audio,
        }
    }

    fn commit_name(self) -> &'static str {
        match self {
            Self::Video => "edit-video-generation",
            Self::Audio => "edit-audio-generation",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Video => "Video Generation",
            Self::Audio => "Audio Generation",
        }
    }
}

#[derive(Default)]
pub(crate) struct Runtime {
    catalog: ModelCatalog<CatalogEntry>,
    servers: Vec<String>,
    google_ai_key: Option<String>,
    recent_items: Vec<String>,
    recent_servers: Vec<String>,
    jobs: HashMap<InspectorTarget, GenerationJob<Generated, JobMeta>>,
}

struct JobMeta {
    settings: VideoGenerationSettings,
    inputs: Vec<shrimply_project_document::project::AssetSnapshot>,
}

pub(super) struct AggregatedModels {
    pub entries: Vec<CatalogEntry>,
    pub loading: bool,
    pub errors: Vec<(String, String)>,
}

fn generation_analysis(
    job: Option<&GenerationJob<Generated, JobMeta>>,
    generated: bool,
    can_run: bool,
) -> crate::AnalysisControlPresentation {
    use shrimply_resource_pipeline::process::ProcessState;
    let idle_label = if generated { "Regenerate" } else { "Generate" };
    let state = job.map(|job| job.state.clone()).unwrap_or(if generated {
        ProcessState::Ready
    } else {
        ProcessState::Idle
    });
    crate::AnalysisControlPresentation::from_process(
        state,
        "",
        can_run,
        idle_label,
        "Regenerate",
        idle_label,
    )
}

fn signature(value: impl std::fmt::Debug) -> u64 {
    let mut hash = DefaultHasher::new();
    format!("{value:?}").hash(&mut hash);
    hash.finish()
}

fn google_ai_catalog_key(api_key: &str) -> String {
    format!("google_ai:{:016x}", signature(api_key))
}

async fn server_models(server: String) -> Result<Vec<CatalogEntry>, String> {
    let status = shrimply_compute_client::server_status(&server).await?;
    let mut advertised = Vec::new();
    for cap in &status.capabilities {
        if let Some(id) = cap
            .strip_prefix("video-generation:")
            .or_else(|| cap.strip_prefix("audio-generation:"))
        {
            advertised.push(id.to_owned());
        }
    }
    if advertised.is_empty() {
        return Ok(Vec::new());
    }
    let entries = shrimply_video_generation::models(&server)
        .await?
        .into_iter()
        .filter(|m| advertised.contains(&m.id))
        .map(|model| {
            let installed = status.is_capability_installed("video-generation:", &model.id)
                || status.is_capability_installed("audio-generation:", &model.id);
            CatalogEntry { model, installed }
        })
        .collect();
    Ok(entries)
}

fn find_model<'a>(
    entries: &'a [CatalogEntry],
    saved: Option<&str>,
) -> Option<&'a VideoGenerationModel> {
    saved
        .and_then(|id| entries.iter().find(|e| matches_model_id(&e.model.id, id)))
        .or_else(|| entries.first())
        .map(|e| &e.model)
}

impl Runtime {
    pub(super) fn configure(
        &mut self,
        servers: &[String],
        google_ai_key: Option<String>,
        recent_items: &[String],
        recent_servers: &[String],
    ) {
        self.servers = servers.to_vec();
        self.google_ai_key = google_ai_key;
        self.recent_items = recent_items.to_vec();
        self.recent_servers = recent_servers.to_vec();
    }

    pub(super) fn aggregated(&mut self, kind: GenerationKind) -> AggregatedModels {
        let mut entries = Vec::new();
        let mut loading = false;
        let mut errors = Vec::new();
        let servers = self.servers.clone();
        for server in &servers {
            match self.catalog.request(server, None, server_models) {
                None => loading = true,
                Some(Err(error)) => errors.push((server_display_name(server).to_owned(), error)),
                Some(Ok(server_list)) => {
                    let host = server_display_name(server);
                    for mut entry in server_list {
                        if kind.matches(&entry.model) {
                            entry.model.id = qualified_compute_model(server, &entry.model.id);
                            entry.model.label = qualified_label(&entry.model.label, host);
                            entries.push(entry);
                        }
                    }
                }
            }
        }
        if let Some(api_key) = self.google_ai_key.clone() {
            let cache_key = google_ai_catalog_key(&api_key);
            match self
                .catalog
                .request(&cache_key, None, move |_| google_ai::list_models(api_key))
            {
                None => loading = true,
                Some(Err(error)) => errors.push(("Google AI".to_owned(), error)),
                Some(Ok(google_list)) => {
                    for mut entry in google_list {
                        if kind.matches(&entry.model) {
                            entry.model.id = qualified_google_ai_model(&entry.model.id);
                            entry.model.label = qualified_label(&entry.model.label, "Google AI");
                            entries.push(entry);
                        }
                    }
                }
            }
        }
        sort_model_options(
            &mut entries,
            &self.recent_items,
            &self.recent_servers,
            |e| (&e.model.id, e.installed),
        );
        AggregatedModels {
            entries,
            loading,
            errors,
        }
    }
}

impl InspectorController {
    fn generation_settings(
        &self,
        target: &InspectorTarget,
    ) -> Result<(GenerationKind, VideoGenerationSettings, bool), String> {
        let InspectorTarget::Item(address) = target else {
            return Err("Generation requires a video or audio item".into());
        };
        let project = self.project.borrow();
        match address {
            ItemAddress::Video { .. } => {
                let item = project
                    .video_item(address)
                    .ok_or("Video-generation item is no longer available")?;
                Ok((
                    GenerationKind::Video,
                    item.video_generation
                        .as_deref()
                        .ok_or("Item no longer uses video generation")?
                        .clone(),
                    !item.file.as_os_str().is_empty(),
                ))
            }
            ItemAddress::Audio { .. } => {
                let item = project
                    .audio_item(address)
                    .ok_or("Audio-generation item is no longer available")?;
                Ok((
                    GenerationKind::Audio,
                    item.audio_generation
                        .as_deref()
                        .ok_or("Item no longer uses audio generation")?
                        .clone(),
                    !item.file.as_os_str().is_empty(),
                ))
            }
            _ => Err("Generation requires a video or audio item".into()),
        }
    }

    fn generation_model(
        &self,
        target: &InspectorTarget,
        expected: Option<u64>,
    ) -> Result<
        (
            GenerationKind,
            VideoGenerationModel,
            VideoGenerationSettings,
        ),
        String,
    > {
        let (kind, mut settings, _) = self.generation_settings(target)?;
        let mut runtime = self.video_generation_runtime.borrow_mut();
        if runtime.jobs.get(target).is_some_and(GenerationJob::running) {
            return Err("Generation is running".into());
        }
        let catalog = runtime.aggregated(kind);
        if catalog.entries.is_empty() {
            if catalog.loading {
                return Err("Generation models are still loading".into());
            }
            return Err("No generation models are available".into());
        }
        let model = find_model(&catalog.entries, settings.model.as_deref())
            .ok_or("Select a generation model")?
            .clone();
        if expected.is_some_and(|e| e != signature(&model)) {
            return Err("Generation model changed; refresh the inspector".into());
        }
        shrimply_video_generation::sync_settings(&mut settings, &model);
        Ok((kind, model, settings))
    }

    fn set_generation_settings(
        &self,
        target: &InspectorTarget,
        kind: GenerationKind,
        settings: VideoGenerationSettings,
        live: bool,
    ) -> Result<(), String> {
        let InspectorTarget::Item(address) = target else {
            return Err("Generation requires a video or audio item".into());
        };
        let commit = if live {
            crate::InspectorCommit::Coalesced(kind.commit_name())
        } else {
            crate::InspectorCommit::Immediate(kind.commit_name())
        };
        self.edit_project_if_changed(
            target,
            crate::model::EditKind::Live,
            false,
            Some(shrimply_editor_state::player_state::ProjectChange {
                inspector: !live,
                ..Default::default()
            }),
            commit,
            |project| {
                let current = match address {
                    ItemAddress::Video { .. } => project
                        .video_item_mut(address)
                        .ok_or("Video-generation item is no longer available")?
                        .video_generation
                        .as_mut()
                        .ok_or("Item no longer uses video generation")?,
                    ItemAddress::Audio { .. } => project
                        .audio_item_mut(address)
                        .ok_or("Audio-generation item is no longer available")?
                        .audio_generation
                        .as_mut()
                        .ok_or("Item no longer uses audio generation")?,
                    _ => return Err("Generation requires a video or audio item".into()),
                };
                if **current == settings {
                    return Ok(false);
                }
                **current = settings;
                Ok(true)
            },
        )
    }

    pub(crate) fn set_video_generation_field(
        &self,
        target: &InspectorTarget,
        path: &str,
        value: &str,
    ) -> Option<Result<(), String>> {
        if path != MODEL_PATH && !path.starts_with(INPUT_PREFIX) {
            return None;
        }
        Some((|| {
            let (kind, model, mut settings) = self.generation_model(target, None)?;
            if path == MODEL_PATH {
                let mut runtime = self.video_generation_runtime.borrow_mut();
                let catalog = runtime.aggregated(kind);
                let selected = catalog
                    .entries
                    .iter()
                    .find(|e| e.model.id == value)
                    .ok_or("Generation model is unavailable")?;
                let selected_id = selected.model.id.clone();
                shrimply_video_generation::sync_settings(&mut settings, &selected.model);
                drop(runtime);
                self.record_compute_usage(&selected_id);
                return self.set_generation_settings(target, kind, settings, false);
            }
            let (model_id, index) = path
                .strip_prefix(INPUT_PREFIX)
                .expect("generation input path")
                .split_once('/')
                .ok_or("Invalid generation input")?;
            if model_id.parse::<u64>().ok() != Some(signature(&model)) {
                return Err("Generation model changed; refresh the inspector".into());
            }
            let definition = model
                .inputs
                .get(
                    index
                        .parse::<usize>()
                        .map_err(|_| "Invalid generation input")?,
                )
                .ok_or("Generation input is unavailable")?;
            if !shrimply_video_generation::is_visible(definition, &settings.inputs) {
                return Err("Generation input is no longer visible".into());
            }
            let input = match definition {
                InputDefinition::Text { max_length, .. } => {
                    if value.chars().count() > *max_length {
                        return Err("Generation text exceeds the model limit".into());
                    }
                    VideoGenerationValue::Text {
                        value: value.into(),
                    }
                }
                InputDefinition::Select { options, .. } => {
                    if !options.iter().any(|o| o.value == value) {
                        return Err("Generation choice is unavailable".into());
                    }
                    VideoGenerationValue::Select {
                        value: value.into(),
                    }
                }
                InputDefinition::Number {
                    minimum,
                    maximum,
                    step,
                    ..
                } => {
                    let v: panko_core::Fraction =
                        value.parse().map_err(|_| "Invalid generation number")?;
                    if !panko_core::fraction_is_finite(v) {
                        return Err("Generation number must be finite".into());
                    }
                    VideoGenerationValue::Number {
                        value: panko_core::fraction_snapped(
                            panko_core::fraction_as_f64(v.clamp(*minimum, *maximum)),
                            *minimum,
                            *step,
                        ),
                    }
                }
                InputDefinition::Media { .. } => {
                    return Err("Media requires the native file picker".into());
                }
            };
            settings.inputs.insert(definition.key().into(), input);
            self.set_generation_settings(
                target,
                kind,
                settings,
                !matches!(definition, InputDefinition::Select { .. }),
            )
        })())
    }

    pub(crate) fn video_generation_action(
        &self,
        target: &InspectorTarget,
        action: crate::InspectorControlAction,
    ) -> Result<(), String> {
        use crate::InspectorControlAction as A;
        match action {
            A::RetryVideoGenerationModels => {
                {
                    let mut runtime = self.video_generation_runtime.borrow_mut();
                    let servers = runtime.servers.clone();
                    for server in &servers {
                        runtime.catalog.retry_failed(server);
                    }
                    if let Some(api_key) = runtime.google_ai_key.clone() {
                        runtime
                            .catalog
                            .retry_failed(&google_ai_catalog_key(&api_key));
                    }
                }
                self.refresh_inspector();
            }
            A::CancelVideoGeneration => {
                self.video_generation_runtime
                    .borrow_mut()
                    .jobs
                    .get_mut(target)
                    .ok_or("Generation is not running")?
                    .cancel("Generation is not running")?;
                self.refresh_inspector();
            }
            A::GenerateVideo { model } => {
                let (kind, model, settings) = self.generation_model(target, Some(model))?;
                self.finish_live_edit();
                self.set_generation_settings(target, kind, settings.clone(), false)?;
                let mut runtime = self.video_generation_runtime.borrow_mut();
                let inputs = model
                    .inputs
                    .iter()
                    .filter(|i| shrimply_video_generation::is_visible(i, &settings.inputs))
                    .filter_map(|i| match settings.inputs.get(i.key()) {
                        Some(VideoGenerationValue::Media { items }) => Some(items),
                        _ => None,
                    })
                    .flatten()
                    .map(|item| item.value.snapshot())
                    .collect::<Result<Vec<_>, _>>()?;
                let task_settings = settings.clone();
                let task = if let Some(google_model) = parse_google_ai_model(&model.id) {
                    let api_key = runtime
                        .google_ai_key
                        .clone()
                        .ok_or("Configure a Google AI API key in Preferences")?;
                    let google_model = google_model.to_owned();
                    match kind {
                        GenerationKind::Video => {
                            let destination =
                                shrimply_project_document::project::project_directory()
                                    .join("media/video-generation")
                                    .join(format!("{}.mp4", uuid::Uuid::new_v4()));
                            GenerationTask::spawn_local(move |token, progress| async move {
                                let metadata = google_ai::generate_video(
                                    &api_key,
                                    &google_model,
                                    &task_settings,
                                    &token,
                                    &destination,
                                    |m| progress(m),
                                )
                                .await?;
                                Ok(Generated::new(destination, metadata))
                            })?
                        }
                        GenerationKind::Audio => {
                            let directory = shrimply_project_document::project::project_directory()
                                .join("media/audio-generation");
                            let stem = uuid::Uuid::new_v4().to_string();
                            GenerationTask::spawn_local(move |token, progress| async move {
                                let (path, metadata) = google_ai::generate_audio(
                                    &api_key,
                                    &google_model,
                                    &task_settings,
                                    &token,
                                    &directory,
                                    &stem,
                                    |m| progress(m),
                                )
                                .await?;
                                Ok(Generated::new(path, metadata))
                            })?
                        }
                    }
                } else if let Some((server, _)) = parse_compute_model(&model.id) {
                    let server = server.to_owned();
                    let (subdir, ext) = match kind {
                        GenerationKind::Video => ("media/video-generation", "mp4"),
                        GenerationKind::Audio => ("media/audio-generation", "wav"),
                    };
                    let destination = shrimply_project_document::project::project_directory()
                        .join(subdir)
                        .join(format!("{}.{ext}", uuid::Uuid::new_v4()));
                    let spawn_server = server.clone();
                    GenerationTask::spawn(&spawn_server, move |token, progress| async move {
                        let req =
                            shrimply_video_generation::generation_request(&model, &task_settings)?;
                        let metadata = shrimply_video_generation::generate(
                            &server,
                            &token,
                            &req,
                            &destination,
                            |m| progress(m),
                        )
                        .await?;
                        Ok(Generated::new(destination, metadata))
                    })?
                } else {
                    return Err("Unknown generation model provider".into());
                };
                let model_id = settings.model.clone();
                runtime.jobs.insert(
                    target.clone(),
                    GenerationJob::new(task, JobMeta { settings, inputs }),
                );
                drop(runtime);
                if let Some(id) = model_id {
                    self.record_compute_usage(&id);
                }
                self.refresh_inspector();
            }
            A::SelectVideoGenerationMedia { .. } => {
                return Err("Generation media requires a native file picker".into());
            }
            A::RemoveVideoGenerationMedia {
                model,
                input,
                index,
                items,
            } => {
                self.edit_generation_media(target, model, input, Some(items), |values, _| {
                    if index >= values.len() {
                        return Err("Generation media changed".into());
                    }
                    values.remove(index);
                    Ok(())
                })?;
            }
            A::MoveVideoGenerationMedia {
                model,
                input,
                index,
                offset,
                items,
            } => {
                self.edit_generation_media(
                    target,
                    model,
                    input,
                    Some(items),
                    |values, ordered| {
                        if !ordered {
                            return Err("This media input is unordered".into());
                        }
                        let next = index
                            .checked_add_signed(offset)
                            .filter(|&n| n < values.len())
                            .ok_or("Generation media position is unavailable")?;
                        if index >= values.len() {
                            return Err("Generation media changed".into());
                        }
                        values.swap(index, next);
                        Ok(())
                    },
                )?;
            }
            _ => return Err("Not a generation action".into()),
        }
        Ok(())
    }

    fn edit_generation_media(
        &self,
        target: &InspectorTarget,
        expected: u64,
        input: usize,
        expected_items: Option<u64>,
        edit: impl FnOnce(&mut Vec<shrimply_video_generation::MediaAsset>, bool) -> Result<(), String>,
    ) -> Result<(), String> {
        let (kind, model, mut settings) = self.generation_model(target, Some(expected))?;
        let definition = model
            .inputs
            .get(input)
            .filter(|i| shrimply_video_generation::is_visible(i, &settings.inputs))
            .ok_or("Generation media input is unavailable")?;
        let InputDefinition::Media {
            accepted,
            maximum_items,
            ordered,
            ..
        } = definition
        else {
            return Err("Input does not accept media".into());
        };
        let Some(VideoGenerationValue::Media { items }) = settings.inputs.get_mut(definition.key())
        else {
            return Err("Generation media settings are invalid".into());
        };
        if expected_items.is_some_and(|e| e != signature(&items)) {
            return Err("Generation media changed; refresh the inspector".into());
        }
        edit(items, *ordered)?;
        if items.len() > *maximum_items || items.iter().any(|i| !accepted.contains(&i.kind)) {
            return Err("Generation media is not accepted by this input".into());
        }
        self.set_generation_settings(target, kind, settings, false)
    }

    pub fn add_video_generation_media(
        &self,
        target: &InspectorTarget,
        model: u64,
        input: usize,
        path: &Path,
    ) -> Result<(), String> {
        let kind = shrimply_video_generation::media_kind(path)
            .ok_or("Unsupported generation media file")?;
        self.edit_generation_media(target, model, input, None, |items, _| {
            items.push(shrimply_video_generation::MediaAsset {
                kind,
                value: path.into(),
            });
            Ok(())
        })
    }

    pub(crate) fn video_generation_analysis_control(
        &self,
        target: &InspectorTarget,
        can_run: bool,
    ) -> Result<crate::AnalysisControlPresentation, String> {
        let (_, _, generated) = self.generation_settings(target)?;
        let runtime = self.video_generation_runtime.borrow();
        Ok(generation_analysis(
            runtime.jobs.get(target),
            generated,
            can_run,
        ))
    }

    pub(crate) fn poll_video_generation(&self) -> bool {
        let mut runtime = self.video_generation_runtime.borrow_mut();
        let mut changed = runtime.catalog.poll();
        for (target, job) in &mut runtime.jobs {
            changed |= job.poll(|meta, generated| {
                for input in &meta.inputs {
                    input.verify_current()?;
                }
                match GenerationKind::from_target(target)? {
                    GenerationKind::Video => {
                        self.apply_generated_video(target, &meta.settings, generated)
                    }
                    GenerationKind::Audio => {
                        self.apply_generated_audio(target, &meta.settings, generated)
                    }
                }
            });
        }
        changed
    }
}
