use std::collections::HashMap;

use shrimply_project_document::project::{self, AudioSource, ItemAddress};
use shrimply_tts::{TtsModel, TtsSettings};

use super::{TtsGeneration, TtsInputEdit};
use crate::{
    InspectorController, InspectorTarget,
    model_catalog::{GenerationJob, GenerationTask, ModelCatalog},
};

#[derive(Clone, Debug, PartialEq)]
pub struct EditorPresentation {
    pub(super) server_url: String,
    pub(super) running: bool,
    pub(super) cancelling: bool,
    pub(super) status: String,
    pub(super) models: Vec<(String, String)>,
    pub model: Option<TtsModel>,
    pub(super) settings: TtsSettings,
    pub(super) kind: ConfigurationKind,
    pub(super) generated: bool,
    pub(super) loading: bool,
    pub(super) catalog_status: String,
    pub(super) can_retry: bool,
}

#[derive(Default)]
pub struct Runtime {
    catalog: ModelCatalog<TtsModel>,
    jobs: HashMap<InspectorTarget, GenerationJob<TtsGeneration, TtsModel>>,
}

fn start_tts_task(
    server_url: &str,
    model: TtsModel,
    settings: TtsSettings,
) -> Result<GenerationTask<TtsGeneration>, String> {
    let url = server_url.to_string();
    #[cfg(not(target_arch = "wasm32"))]
    {
        let dir = project::project_directory();
        GenerationTask::spawn(server_url, "tts-generation", move |token, progress| {
            let request = shrimply_tts::speech_request(&model, &settings)?;
            let speech = shrimply_tts::synthesize(&url, &token, &request, |m| progress(m))?;
            Ok(TtsGeneration {
                audio: shrimply_audio_engine::GeneratedAudio::save(
                    &dir,
                    &request.filename,
                    &speech.wav,
                )?,
                speed_factor: speech.speed_factor,
            })
        })
    }
    #[cfg(target_arch = "wasm32")]
    {
        GenerationTask::spawn_local(server_url, move |token, progress| async move {
            let request = shrimply_tts::speech_request(&model, &settings)?;
            let speech =
                shrimply_tts::synthesize_async(&url, &token, &request, |m| progress(m)).await?;
            Ok(TtsGeneration {
                audio: shrimply_audio_engine::GeneratedAudio::from_wav(
                    &request.filename,
                    speech.wav,
                )?,
                speed_factor: speech.speed_factor,
            })
        })
    }
}

impl InspectorController {
    pub(crate) fn tts_editor(
        &self,
        target: &InspectorTarget,
        server_url: &str,
        remembered: &str,
    ) -> Result<EditorPresentation, String> {
        let (settings, generated) = self.tts_settings(target)?;
        let mut runtime = self.tts_runtime.borrow_mut();
        runtime
            .jobs
            .retain(|owner, job| owner == target || job.running());
        let mut configured = settings.clone();
        let mut presentation = runtime.configuration(
            &mut configured,
            server_url,
            remembered,
            ConfigurationKind::Regular,
        );
        presentation.generated = generated;
        if let Some(job) = runtime.jobs.get(target) {
            presentation.running = job.running();
            presentation.cancelling = job.cancelling;
            presentation.status.clone_from(&job.status);
            if job.running() {
                presentation.models = vec![(job.meta.id.clone(), job.meta.label.clone())];
                presentation.settings = super::synchronized_settings(&settings, &job.meta);
                presentation.model = Some(job.meta.clone());
                presentation.loading = false;
                presentation.catalog_status.clear();
                presentation.can_retry = false;
            }
        }
        Ok(presentation)
    }

    pub(crate) fn select_tts_model(
        &self,
        target: &InspectorTarget,
        server_url: &str,
        id: &str,
    ) -> Result<(), String> {
        self.ensure_tts_editable(target)?;
        let (mut settings, _) = self.tts_settings(target)?;
        self.tts_runtime.borrow_mut().select_configuration_model(
            &mut settings,
            server_url,
            id,
            ConfigurationKind::Regular,
        )?;
        self.set_tts_settings(target, settings, false)
    }

    pub(crate) fn edit_tts_input(
        &self,
        target: &InspectorTarget,
        model: &TtsModel,
        key: &str,
        edit: TtsInputEdit,
    ) -> Result<bool, String> {
        self.ensure_tts_editable(target)?;
        let mut settings = self.tts_model_settings(target, model)?;
        let live = super::edit_input(&mut settings, model, key, edit)?;
        self.set_tts_settings(target, settings, live)?;
        Ok(live)
    }

    pub(crate) fn retry_tts_models(&self, server_url: &str) {
        self.tts_runtime
            .borrow_mut()
            .catalog
            .retry_failed(server_url);
    }

    pub(crate) fn tts_running(&self, target: &InspectorTarget) -> bool {
        self.tts_runtime
            .borrow()
            .jobs
            .get(target)
            .is_some_and(GenerationJob::running)
    }

    pub(crate) fn cancel_tts_generation(&self, target: &InspectorTarget) -> Result<(), String> {
        self.tts_runtime
            .borrow_mut()
            .jobs
            .get_mut(target)
            .ok_or("Text-to-speech generation is not running")?
            .cancel("Text-to-speech generation is not running")
    }

    pub(crate) fn toggle_tts_generation(
        &self,
        target: &InspectorTarget,
        server_url: &str,
        model: &TtsModel,
    ) -> Result<(), String> {
        if self.tts_running(target) {
            return self.cancel_tts_generation(target);
        }
        let settings = self.tts_model_settings(target, model)?;
        #[cfg(not(target_arch = "wasm32"))]
        {
            if project::has_unpublished_edits() {
                project::flush_history()?;
            }
            if let Some(conflict) = project::attached_publication_conflict() {
                return Err(conflict);
            }
        }
        self.set_tts_settings(target, settings.clone(), false)?;
        let task = start_tts_task(server_url, model.clone(), settings)?;
        self.tts_runtime
            .borrow_mut()
            .jobs
            .insert(target.clone(), GenerationJob::new(task, model.clone()));
        Ok(())
    }

    pub(crate) fn poll_tts(&self) -> bool {
        let mut runtime = self.tts_runtime.borrow_mut();
        let mut changed = runtime.catalog.poll();
        for (target, job) in &mut runtime.jobs {
            changed |= job.poll(|model, generation| {
                let InspectorTarget::Item(address) = target else {
                    unreachable!("TTS generation target must be an item")
                };
                self.apply_tts_generation(target, address.item_id(), model, generation)
            });
        }
        changed
    }

    fn ensure_tts_editable(&self, target: &InspectorTarget) -> Result<(), String> {
        (!self.tts_running(target))
            .then_some(())
            .ok_or_else(|| "Text-to-speech generation is running".into())
    }

    fn tts_settings(&self, target: &InspectorTarget) -> Result<(TtsSettings, bool), String> {
        let InspectorTarget::Item(address @ ItemAddress::Audio { .. }) = target else {
            return Err("Text-to-speech target is not an audio item".to_string());
        };
        let project = self.project.borrow();
        let item = project
            .audio_item(address)
            .ok_or("Text-to-speech item is no longer available")?;
        let AudioSource::Tts(settings) = &item.source else {
            return Err("Audio item no longer uses text to speech".to_string());
        };
        Ok(((**settings).clone(), !item.file.as_os_str().is_empty()))
    }

    fn tts_model_settings(
        &self,
        target: &InspectorTarget,
        model: &TtsModel,
    ) -> Result<TtsSettings, String> {
        let (settings, _) = self.tts_settings(target)?;
        if settings.model.as_deref().is_some_and(|id| id != model.id) {
            return Err("Text-to-speech model changed; edit the current inspector".to_string());
        }
        Ok(super::synchronized_settings(&settings, model))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfigurationKind {
    Regular,
    Caption,
}

impl Runtime {
    pub fn poll_catalog(&mut self) -> bool {
        self.catalog.poll()
    }
    pub fn retry_models(&mut self, server_url: &str) {
        self.catalog.retry_failed(server_url);
    }

    pub fn configuration(
        &mut self,
        settings: &mut TtsSettings,
        server_url: &str,
        remembered: &str,
        kind: ConfigurationKind,
    ) -> EditorPresentation {
        let state = self
            .catalog
            .request(server_url, None, super::available_models);
        let can_retry = matches!(&state, Some(Err(_)));
        let loading = state.is_none();
        let (mut models, mut catalog_status) = match state {
            None => (Vec::new(), "Loading text-to-speech models…".to_string()),
            Some(Err(error)) => (Vec::new(), error),
            Some(Ok(models)) => (models, String::new()),
        };
        if kind == ConfigurationKind::Caption {
            models.retain(shrimply_tts::is_caption_model);
        }
        if !loading && !can_retry && models.is_empty() {
            catalog_status = match kind {
                ConfigurationKind::Regular => "No text-to-speech models available",
                ConfigurationKind::Caption => {
                    "The server does not provide a text-to-speech model with caption timing"
                }
            }
            .to_string();
        }
        let model = match (&settings.model, kind) {
            (Some(id), ConfigurationKind::Regular) => models.iter().find(|m| m.id == *id),
            _ => super::selected_model(&models, settings, remembered),
        }
        .cloned();
        if let Some(model) = &model {
            *settings = super::synchronized_settings(settings, model);
        } else if !models.is_empty() {
            catalog_status =
                "Saved model is unavailable. Choose a text-to-speech model.".to_string();
        }
        EditorPresentation {
            server_url: server_url.to_owned(),
            running: false,
            cancelling: false,
            status: String::new(),
            models: models
                .iter()
                .map(|m| (m.id.clone(), m.label.clone()))
                .collect(),
            model,
            settings: settings.clone(),
            kind,
            generated: false,
            loading,
            catalog_status,
            can_retry,
        }
    }

    pub fn select_configuration_model(
        &mut self,
        settings: &mut TtsSettings,
        server_url: &str,
        id: &str,
        kind: ConfigurationKind,
    ) -> Result<(), String> {
        let models = self
            .catalog
            .request(server_url, None, super::available_models)
            .ok_or("Text-to-speech models are still loading")??;
        let model = models
            .iter()
            .find(|m| {
                m.id == id
                    && (kind == ConfigurationKind::Regular || shrimply_tts::is_caption_model(m))
            })
            .ok_or("Selected text-to-speech model is unavailable")?;
        *settings = super::synchronized_settings(settings, model);
        Ok(())
    }
}
