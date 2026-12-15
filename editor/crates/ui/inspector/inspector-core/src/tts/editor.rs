use std::collections::HashMap;

use shrimply_compute_client::{
    matches_model_id, parse_compute_model, qualified_compute_model, qualified_label,
    server_display_name, sort_model_options,
};
#[cfg(not(target_arch = "wasm32"))]
use shrimply_project_document::project;
use shrimply_project_document::project::{AudioSource, ItemAddress};
use shrimply_tts::{TtsModel, TtsSettings};

use super::{TtsGeneration, TtsInputEdit};
use crate::{
    InspectorController, InspectorTarget,
    model_catalog::{GenerationJob, GenerationTask, ModelCatalog},
};

#[derive(Clone, Debug, PartialEq)]
pub struct EditorPresentation {
    pub(super) servers: Vec<String>,
    pub(super) running: bool,
    pub(super) cancelling: bool,
    pub(super) status: String,
    pub(super) models: Vec<(String, String, bool)>,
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
    pub(super) catalog: ModelCatalog<super::TtsCatalogEntry>,
    jobs: HashMap<InspectorTarget, GenerationJob<TtsGeneration, TtsModel>>,
}

fn start_tts_task(
    server_url: &str,
    model: TtsModel,
    settings: TtsSettings,
    #[cfg(not(target_arch = "wasm32"))] flush: Option<project::PendingSave>,
) -> Result<GenerationTask<TtsGeneration>, String> {
    let url = server_url.to_string();
    #[cfg(not(target_arch = "wasm32"))]
    let dir = project::project_directory();
    GenerationTask::spawn(server_url, move |token, progress| async move {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(flush) = flush {
            progress("Saving pending edits…");
            tokio::task::spawn_blocking(move || flush.wait())
                .await
                .map_err(|e| e.to_string())??;
        }
        let req = shrimply_tts::speech_request(&model, &settings)?;
        let speech = shrimply_tts::synthesize(&url, &token, &req, |m| progress(m)).await?;
        #[cfg(not(target_arch = "wasm32"))]
        let audio = tokio::task::spawn_blocking(move || {
            shrimply_audio_engine::GeneratedAudio::save(&dir, &req.filename, &speech.wav)
        })
        .await
        .map_err(|e| e.to_string())??;
        #[cfg(target_arch = "wasm32")]
        let audio = shrimply_audio_engine::GeneratedAudio::from_wav(&req.filename, speech.wav)?;
        Ok(TtsGeneration {
            audio,
            speed_factor: speech.speed_factor,
        })
    })
}

impl InspectorController {
    pub(crate) fn tts_editor(
        &self,
        target: &InspectorTarget,
        servers: &[String],
        remembered: &str,
        recent_items: &[String],
        recent_servers: &[String],
    ) -> Result<EditorPresentation, String> {
        let (settings, generated) = self.tts_settings(target)?;
        let mut runtime = self.tts_runtime.borrow_mut();
        runtime
            .jobs
            .retain(|owner, job| owner == target || job.running());
        let mut configured = settings.clone();
        let mut presentation = runtime.configuration(
            &mut configured,
            servers,
            remembered,
            recent_items,
            recent_servers,
            ConfigurationKind::Regular,
        );
        presentation.generated = generated;
        if let Some(job) = runtime.jobs.get(target) {
            presentation.running = job.running();
            presentation.cancelling = job.cancelling();
            presentation.status = job.status().to_owned();
            if job.running() {
                presentation.models = vec![(job.meta.id.clone(), job.meta.label.clone(), true)];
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
        servers: &[String],
        id: &str,
    ) -> Result<(), String> {
        if self.tts_running(target) {
            return Err("Text-to-speech generation is running".into());
        }
        let (mut settings, _) = self.tts_settings(target)?;
        self.tts_runtime.borrow_mut().select_configuration_model(
            &mut settings,
            servers,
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
        if self.tts_running(target) {
            return Err("Text-to-speech generation is running".into());
        }
        let mut settings = self.tts_model_settings(target, model)?;
        let live = super::edit_input(&mut settings, model, key, edit)?;
        self.set_tts_settings(target, settings, live)?;
        Ok(live)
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
        if let Some(conflict) = project::attached_publication_conflict() {
            return Err(conflict);
        }
        self.set_tts_settings(target, settings.clone(), false)?;
        #[cfg(not(target_arch = "wasm32"))]
        let flush = project::has_unpublished_edits()
            .then(project::request_flush)
            .transpose()?;
        let task = start_tts_task(
            server_url,
            model.clone(),
            settings,
            #[cfg(not(target_arch = "wasm32"))]
            flush,
        )?;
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

    fn tts_settings(&self, target: &InspectorTarget) -> Result<(TtsSettings, bool), String> {
        let InspectorTarget::Item(address @ ItemAddress::Audio { .. }) = target else {
            return Err("Text-to-speech target is not an audio item".into());
        };
        let project = self.project.borrow();
        let item = project
            .audio_item(address)
            .ok_or("Text-to-speech item is no longer available")?;
        let AudioSource::Tts(settings) = &item.source else {
            return Err("Audio item no longer uses text to speech".into());
        };
        Ok(((**settings).clone(), !item.file.as_os_str().is_empty()))
    }

    fn tts_model_settings(
        &self,
        target: &InspectorTarget,
        model: &TtsModel,
    ) -> Result<TtsSettings, String> {
        let (settings, _) = self.tts_settings(target)?;
        if settings
            .model
            .as_deref()
            .is_some_and(|id| !matches_model_id(&model.id, id))
        {
            return Err("Text-to-speech model changed; edit the current inspector".into());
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

    pub fn retry_models(&mut self, servers: &[String]) {
        for server in servers {
            self.catalog.retry_failed(server);
        }
    }

    fn collect_models(
        &mut self,
        servers: &[String],
        recent_items: &[String],
        recent_servers: &[String],
        kind: ConfigurationKind,
    ) -> (Vec<super::TtsCatalogEntry>, bool, Vec<(String, String)>) {
        let mut entries = Vec::new();
        let mut loading = false;
        let mut errors = Vec::new();
        for server in servers {
            match self.catalog.request(server, None, super::available_models) {
                None => loading = true,
                Some(Err(error)) => errors.push((server_display_name(server).to_owned(), error)),
                Some(Ok(list)) => {
                    let host = server_display_name(server);
                    for mut entry in list {
                        if kind == ConfigurationKind::Caption
                            && !shrimply_tts::is_caption_model(&entry.model)
                        {
                            continue;
                        }
                        entry.model.id = qualified_compute_model(server, &entry.model.id);
                        entry.model.label = qualified_label(&entry.model.label, host);
                        entries.push(entry);
                    }
                }
            }
        }
        sort_model_options(&mut entries, recent_items, recent_servers, |e| {
            (&e.model.id, e.installed)
        });
        (entries, loading, errors)
    }

    pub fn configuration(
        &mut self,
        settings: &mut TtsSettings,
        servers: &[String],
        remembered: &str,
        recent_items: &[String],
        recent_servers: &[String],
        kind: ConfigurationKind,
    ) -> EditorPresentation {
        let (entries, loading, errors) =
            self.collect_models(servers, recent_items, recent_servers, kind);
        let models: Vec<TtsModel> = entries.iter().map(|e| e.model.clone()).collect();
        let can_retry = !errors.is_empty();
        let mut catalog_status = if servers.is_empty() {
            "Configure an Inference Server in Preferences".into()
        } else if models.is_empty() && loading {
            "Loading text-to-speech models…".into()
        } else if models.is_empty() && !errors.is_empty() {
            errors
                .iter()
                .map(|(host, error)| format!("{host}: {error}"))
                .collect::<Vec<_>>()
                .join("\n")
        } else if models.is_empty() {
            match kind {
                ConfigurationKind::Regular => "No text-to-speech models available",
                ConfigurationKind::Caption => {
                    "No configured server provides a text-to-speech model with caption timing"
                }
            }
            .into()
        } else {
            String::new()
        };
        let model = match (&settings.model, kind) {
            (Some(id), ConfigurationKind::Regular) => {
                models.iter().find(|m| matches_model_id(&m.id, id))
            }
            _ => super::selected_model(&models, settings, remembered),
        }
        .cloned();
        if let Some(model) = &model {
            *settings = super::synchronized_settings(settings, model);
        } else if !models.is_empty() {
            catalog_status = "Saved model is unavailable. Choose a text-to-speech model.".into();
        }
        EditorPresentation {
            servers: servers.to_vec(),
            running: false,
            cancelling: false,
            status: String::new(),
            models: entries
                .iter()
                .map(|e| (e.model.id.clone(), e.model.label.clone(), e.installed))
                .collect(),
            model,
            settings: settings.clone(),
            kind,
            generated: false,
            loading: models.is_empty() && loading,
            catalog_status,
            can_retry,
        }
    }

    pub fn select_configuration_model(
        &mut self,
        settings: &mut TtsSettings,
        servers: &[String],
        id: &str,
        kind: ConfigurationKind,
    ) -> Result<(), String> {
        let (entries, loading, _) = self.collect_models(servers, &[], &[], kind);
        if entries.is_empty() && loading {
            return Err("Text-to-speech models are still loading".into());
        }
        let model = entries
            .iter()
            .map(|e| &e.model)
            .find(|m| matches_model_id(&m.id, id))
            .ok_or("Selected text-to-speech model is unavailable")?;
        *settings = super::synchronized_settings(settings, model);
        Ok(())
    }

    pub fn model_server(model: &TtsModel) -> Option<String> {
        parse_compute_model(&model.id).map(|(server, _)| server.to_owned())
    }
}
