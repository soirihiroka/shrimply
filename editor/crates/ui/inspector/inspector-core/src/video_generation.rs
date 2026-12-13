//! One model, input and generation owner used by every native inspector.
mod controls;
mod output;
use crate::{
    InspectorController, InspectorTarget,
    model_catalog::{GenerationJob, GenerationTask, ModelCatalog},
};
use output::Generated;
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
#[derive(Default)]
pub(crate) struct Runtime {
    catalog: ModelCatalog<VideoGenerationModel>,
    server: String,
    jobs: HashMap<InspectorTarget, GenerationJob<Generated, JobMeta>>,
}
struct JobMeta {
    settings: VideoGenerationSettings,
    inputs: Vec<shrimply_project_document::project::AssetSnapshot>,
}
fn signature(value: impl std::fmt::Debug) -> u64 {
    let mut hash = DefaultHasher::new();
    format!("{value:?}").hash(&mut hash);
    hash.finish()
}
fn models(server: &str) -> Result<Vec<VideoGenerationModel>, String> {
    let advertised = shrimply_compute_client::server_status(server)?
        .capabilities
        .into_iter()
        .filter_map(|capability| {
            capability
                .strip_prefix("video-generation:")
                .map(str::to_owned)
        })
        .collect::<Vec<_>>();
    if advertised.is_empty() {
        return Err("Server does not advertise video generation".into());
    }
    let models = shrimply_video_generation::models(server)?
        .into_iter()
        .filter(|model| advertised.contains(&model.id) && model.output.video)
        .collect::<Vec<_>>();
    if models.is_empty() {
        return Err("Server has no available video-generation models".into());
    }
    Ok(models)
}
impl InspectorController {
    fn video_generation_settings(
        &self,
        target: &InspectorTarget,
    ) -> Result<(VideoGenerationSettings, bool), String> {
        let InspectorTarget::Item(address) = target else {
            return Err("Video generation requires a video item".into());
        };
        let project = self.project.borrow();
        let item = project
            .video_item(address)
            .ok_or("Video-generation item is no longer available")?;
        Ok((
            item.video_generation
                .as_deref()
                .ok_or("Item no longer uses video generation")?
                .clone(),
            !item.file.as_os_str().is_empty(),
        ))
    }
    fn video_generation_model(
        &self,
        target: &InspectorTarget,
        expected: Option<u64>,
    ) -> Result<(VideoGenerationModel, VideoGenerationSettings), String> {
        let (mut settings, _) = self.video_generation_settings(target)?;
        let mut runtime = self.video_generation_runtime.borrow_mut();
        if runtime.jobs.get(target).is_some_and(GenerationJob::running) {
            return Err("Video generation is running".into());
        }
        let server = runtime.server.clone();
        let models = runtime
            .catalog
            .request(&server, None, models)
            .ok_or("Video-generation models are still loading")??;
        let model = settings
            .model
            .as_ref()
            .and_then(|id| models.iter().find(|model| &model.id == id))
            .or_else(|| models.first())
            .ok_or("Select a video-generation model")?
            .clone();
        if expected.is_some_and(|expected| expected != signature(&model)) {
            return Err("Video-generation model changed; refresh the inspector".into());
        }
        shrimply_video_generation::sync_settings(&mut settings, &model);
        Ok((model, settings))
    }
    fn set_video_generation_settings(
        &self,
        target: &InspectorTarget,
        settings: VideoGenerationSettings,
        live: bool,
    ) -> Result<(), String> {
        let address = crate::timeline::video_item_address(target)?;
        let commit = if live {
            crate::InspectorCommit::Coalesced("edit-video-generation")
        } else {
            crate::InspectorCommit::Immediate("edit-video-generation")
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
                let current = project
                    .video_item_mut(address)
                    .ok_or("Video-generation item is no longer available")?
                    .video_generation
                    .as_mut()
                    .ok_or("Item no longer uses video generation")?;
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
            let (model, mut settings) = self.video_generation_model(target, None)?;
            if path == MODEL_PATH {
                let mut runtime = self.video_generation_runtime.borrow_mut();
                let server = runtime.server.clone();
                let models = runtime
                    .catalog
                    .request(&server, None, models)
                    .ok_or("Video-generation models are still loading")??;
                let model = models
                    .iter()
                    .find(|model| model.id == value)
                    .ok_or("Video-generation model is unavailable")?;
                shrimply_video_generation::sync_settings(&mut settings, model);
                drop(runtime);
                return self.set_video_generation_settings(target, settings, false);
            }
            let (model_id, index) = path
                .strip_prefix(INPUT_PREFIX)
                .expect("generation input path")
                .split_once('/')
                .ok_or("Invalid generation input")?;
            if model_id.parse::<u64>().ok() != Some(signature(&model)) {
                return Err("Video-generation model changed; refresh the inspector".into());
            }
            let definition = model
                .inputs
                .get(
                    index
                        .parse::<usize>()
                        .map_err(|_| "Invalid generation input")?,
                )
                .ok_or("Video-generation input is unavailable")?;
            if !shrimply_video_generation::is_visible(definition, &settings.inputs) {
                return Err("Video-generation input is no longer visible".into());
            }
            let input = match definition {
                InputDefinition::Text { max_length, .. } => {
                    if value.chars().count() > *max_length {
                        return Err("Video-generation text exceeds the model limit".into());
                    }
                    VideoGenerationValue::Text {
                        value: value.into(),
                    }
                }
                InputDefinition::Select { options, .. } => {
                    if !options.iter().any(|option| option.value == value) {
                        return Err("Video-generation choice is unavailable".into());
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
                    let value: panko_core::Fraction = value
                        .parse()
                        .map_err(|_| "Invalid video-generation number")?;
                    if !panko_core::fraction_is_finite(value) {
                        return Err("Video-generation number must be finite".into());
                    }
                    VideoGenerationValue::Number {
                        value: panko_core::fraction_snapped(
                            panko_core::fraction_as_f64(value.clamp(*minimum, *maximum)),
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
            self.set_video_generation_settings(
                target,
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
                let mut runtime = self.video_generation_runtime.borrow_mut();
                let server = runtime.server.clone();
                runtime.catalog.retry_failed(&server);
            }
            A::CancelVideoGeneration => {
                self.video_generation_runtime
                    .borrow_mut()
                    .jobs
                    .get_mut(target)
                    .ok_or("Video generation is not running")?
                    .cancel("Video generation is not running")?;
            }
            A::GenerateVideo { model } => {
                let (model, settings) = self.video_generation_model(target, Some(model))?;
                self.finish_live_edit();
                self.set_video_generation_settings(target, settings.clone(), false)?;
                let mut runtime = self.video_generation_runtime.borrow_mut();
                let inputs = model
                    .inputs
                    .iter()
                    .filter(|input| shrimply_video_generation::is_visible(input, &settings.inputs))
                    .filter_map(|input| settings.inputs.get(input.key()))
                    .filter_map(|value| match value {
                        VideoGenerationValue::Media { items } => Some(items),
                        _ => None,
                    })
                    .flatten()
                    .map(|item| item.value.snapshot())
                    .collect::<Result<Vec<_>, _>>()?;
                let destination = shrimply_project_document::project::project_directory()
                    .join("media/video-generation")
                    .join(format!("{}.mp4", uuid::Uuid::new_v4()));
                let server = runtime.server.clone();
                let task_settings = settings.clone();
                let task = GenerationTask::spawn(
                    &runtime.server,
                    "video-generation",
                    move |token, progress| {
                        let req =
                            shrimply_video_generation::generation_request(&model, &task_settings)?;
                        let metadata = shrimply_video_generation::generate(
                            &server,
                            &token,
                            &req,
                            &destination,
                            |m| progress(m),
                        )?;
                        Ok(Generated::new(destination, metadata))
                    },
                )?;
                runtime.jobs.insert(
                    target.clone(),
                    GenerationJob::new(task, JobMeta { settings, inputs }),
                );
            }
            A::SelectVideoGenerationMedia { .. } => {
                return Err("Video-generation media requires a native file picker".into());
            }
            A::RemoveVideoGenerationMedia {
                model,
                input,
                index,
                items,
            } => self.edit_generation_media(target, model, input, Some(items), |values, _| {
                if index >= values.len() {
                    return Err("Video-generation media changed".into());
                }
                values.remove(index);
                Ok(())
            })?,
            A::MoveVideoGenerationMedia {
                model,
                input,
                index,
                offset,
                items,
            } => {
                self.edit_generation_media(target, model, input, Some(items), |values, ordered| {
                    if !ordered {
                        return Err("This media input is unordered".into());
                    }
                    let next = index
                        .checked_add_signed(offset)
                        .filter(|next| *next < values.len())
                        .ok_or("Video-generation media position is unavailable")?;
                    if index >= values.len() {
                        return Err("Video-generation media changed".into());
                    }
                    values.swap(index, next);
                    Ok(())
                })?
            }
            _ => return Err("Not a video-generation action".into()),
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
        let (model, mut settings) = self.video_generation_model(target, Some(expected))?;
        let definition = model
            .inputs
            .get(input)
            .filter(|input| shrimply_video_generation::is_visible(input, &settings.inputs))
            .ok_or("Video-generation media input is unavailable")?;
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
            return Err("Video-generation media settings are invalid".into());
        };
        if expected_items.is_some_and(|expected| expected != signature(&items)) {
            return Err("Video-generation media changed; refresh the inspector".into());
        }
        edit(items, *ordered)?;
        if items.len() > *maximum_items || items.iter().any(|item| !accepted.contains(&item.kind)) {
            return Err("Video-generation media is not accepted by this input".into());
        }
        self.set_video_generation_settings(target, settings, false)
    }
    pub fn add_video_generation_media(
        &self,
        target: &InspectorTarget,
        model: u64,
        input: usize,
        path: &Path,
    ) -> Result<(), String> {
        let kind = shrimply_video_generation::media_kind(path)
            .ok_or("Unsupported video-generation media file")?;
        self.edit_generation_media(target, model, input, None, |items, _| {
            items.push(shrimply_video_generation::MediaAsset {
                kind,
                value: path.into(),
            });
            Ok(())
        })
    }
    pub(crate) fn poll_video_generation(&self) -> bool {
        let mut runtime = self.video_generation_runtime.borrow_mut();
        let mut changed = runtime.catalog.poll();
        for (target, job) in &mut runtime.jobs {
            changed |= job.poll(|meta, generated| {
                for input in &meta.inputs {
                    input.verify_current()?;
                }
                self.apply_generated_video(target, &meta.settings, generated)
            });
        }
        changed
    }
}
