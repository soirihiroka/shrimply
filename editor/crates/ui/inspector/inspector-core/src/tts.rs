mod form;
pub use form::{Binding, Change, Part};
pub(crate) mod editor;
pub use editor::{ConfigurationKind, EditorPresentation, Runtime};

use std::collections::BTreeMap;
#[cfg(not(target_arch = "wasm32"))]
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Mutex, OnceLock},
};

use panko_core::{fraction_as_f64, fraction_denominator, fraction_numerator, fraction_snapped};
use shrimply_audio_engine::GeneratedAudio;
use shrimply_editor_state::player_state::ProjectChange;
use shrimply_project_document::project::{self, AudioSource, ItemAddress, Time, TrackRef};
use shrimply_tts::{Fraction, InputDefinition, TtsModel, TtsSettings, TtsValue, is_visible};

use crate::{InspectorController, InspectorTarget};

#[derive(Clone, Debug)]
pub(crate) struct TtsCatalogEntry {
    pub model: TtsModel,
    pub installed: bool,
}

#[cfg(not(target_arch = "wasm32"))]
static MODEL_CATALOGS: OnceLock<Mutex<HashMap<String, Vec<TtsCatalogEntry>>>> = OnceLock::new();

pub(crate) struct TtsGeneration {
    pub(crate) audio: GeneratedAudio,
    pub(crate) speed_factor: Fraction,
}

#[cfg(target_arch = "wasm32")]
pub type ReferenceAudio = project::Asset;
#[cfg(not(target_arch = "wasm32"))]
pub type ReferenceAudio = PathBuf;

pub enum TtsInputEdit {
    Text(String),
    Select(String),
    Audio(Option<ReferenceAudio>),
    Toggle(bool),
    Number(Fraction),
    TableCell {
        row: usize,
        column: usize,
        value: String,
    },
    AddTableRow,
    RemoveTableRow(usize),
}

pub(crate) async fn available_models(server_url: String) -> Result<Vec<TtsCatalogEntry>, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let catalogs = MODEL_CATALOGS.get_or_init(Default::default);
        if let Some(models) = catalogs
            .lock()
            .expect("TTS model catalog lock poisoned")
            .get(&server_url)
            .cloned()
        {
            return Ok(models);
        }
    }
    let models = advertised_models(
        shrimply_compute_client::server_status(&server_url).await?,
        shrimply_tts::models(&server_url).await?,
    )?;
    #[cfg(not(target_arch = "wasm32"))]
    MODEL_CATALOGS
        .get_or_init(Default::default)
        .lock()
        .expect("TTS model catalog lock poisoned")
        .insert(server_url, models.clone());
    Ok(models)
}

fn advertised_models(
    status: shrimply_compute_client::ServerStatus,
    models: Vec<TtsModel>,
) -> Result<Vec<TtsCatalogEntry>, String> {
    let installed_caps = status.installed_capabilities.clone();
    let advertised = crate::model_catalog::advertised_capabilities(
        status,
        "tts:",
        "Server does not advertise text-to-speech support",
    )?;
    Ok(models
        .into_iter()
        .filter(|m| advertised.contains(&m.id))
        .map(|model| {
            let installed = installed_caps.as_ref().is_none_or(|caps| {
                let cap = format!("tts:{}", model.id);
                caps.iter().any(|c| c == &cap)
            });
            TtsCatalogEntry { model, installed }
        })
        .collect())
}

fn matches_tts_id(candidate: &str, query: &str) -> bool {
    candidate == query || shrimply_compute_client::raw_model_id(candidate) == query
}

pub(crate) fn selected_model<'a>(
    models: &'a [TtsModel],
    settings: &TtsSettings,
    remembered: &str,
) -> Option<&'a TtsModel> {
    settings
        .model
        .as_ref()
        .and_then(|id| models.iter().find(|m| matches_tts_id(&m.id, id)))
        .or_else(|| models.iter().find(|m| matches_tts_id(&m.id, remembered)))
        .or_else(|| models.first())
}

pub(crate) fn synchronized_settings(settings: &TtsSettings, model: &TtsModel) -> TtsSettings {
    let mut settings = settings.clone();
    shrimply_tts::sync_settings(&mut settings, model);
    settings
}

pub fn edit_input(
    settings: &mut TtsSettings,
    model: &TtsModel,
    key: &str,
    edit: TtsInputEdit,
) -> Result<bool, String> {
    if settings.model.as_deref().is_some_and(|id| id != model.id) {
        return Err("Text-to-speech model changed; edit the current inspector".into());
    }
    let definition = model
        .inputs
        .iter()
        .find(|d| d.key() == key)
        .ok_or("TTS input is unavailable")?;
    if !is_visible(definition, &settings.inputs) {
        return Err("Text-to-speech input is no longer visible".into());
    }
    let (value, live) = match (definition, edit) {
        (InputDefinition::Text { max_length, .. }, TtsInputEdit::Text(value)) => {
            if value.chars().count() > *max_length {
                return Err("TTS text exceeds the model limit".into());
            }
            (Some(TtsValue::Text { value }), true)
        }
        (InputDefinition::Select { options, .. }, TtsInputEdit::Select(value)) => {
            if options.iter().all(|o| o.value != value) {
                return Err("Selected TTS option is unavailable".into());
            }
            (Some(TtsValue::Select { value }), false)
        }
        (InputDefinition::Audio { .. }, TtsInputEdit::Audio(value)) => {
            (value.map(|v| TtsValue::Audio { value: v.into() }), false)
        }
        (InputDefinition::Toggle { .. }, TtsInputEdit::Toggle(value)) => {
            (Some(TtsValue::Toggle { value }), false)
        }
        (
            InputDefinition::Number {
                minimum,
                maximum,
                step,
                ..
            },
            TtsInputEdit::Number(value),
        ) => {
            let value = fraction_snapped(
                fraction_as_f64(value.clamp(*minimum, *maximum)),
                *minimum,
                *step,
            );
            (Some(TtsValue::Number { value }), true)
        }
        (
            InputDefinition::Table { columns, .. },
            edit @ (TtsInputEdit::TableCell { .. }
            | TtsInputEdit::AddTableRow
            | TtsInputEdit::RemoveTableRow(_)),
        ) => {
            let Some(TtsValue::Table { rows }) = settings.inputs.get_mut(key) else {
                return Err("TTS table settings are invalid".into());
            };
            return match edit {
                TtsInputEdit::TableCell { row, column, value } => {
                    let col = columns
                        .get(column)
                        .ok_or("TTS table column is unavailable")?;
                    if value.chars().count() > col.max_length {
                        return Err("TTS table value exceeds the column limit".into());
                    }
                    rows.get_mut(row)
                        .ok_or("TTS table row is unavailable")?
                        .insert(col.key.clone(), value);
                    Ok(true)
                }
                TtsInputEdit::AddTableRow => {
                    rows.push(BTreeMap::new());
                    Ok(false)
                }
                TtsInputEdit::RemoveTableRow(row) => {
                    if row >= rows.len() {
                        return Err("TTS table row is unavailable".into());
                    }
                    rows.remove(row);
                    Ok(false)
                }
                _ => unreachable!(),
            };
        }
        _ => return Err("TTS input edit does not match its model definition".into()),
    };
    match value {
        Some(v) => {
            settings.inputs.insert(key.into(), v);
        }
        None => {
            settings.inputs.remove(key);
        }
    }
    Ok(live)
}

pub(crate) fn decimal_places(step: Fraction) -> usize {
    let mut scaled = fraction_numerator(step).unsigned_abs();
    let denominator = fraction_denominator(step).unsigned_abs();
    for digits in 0..=6 {
        if scaled.is_multiple_of(denominator) {
            return digits;
        }
        scaled = scaled.saturating_mul(10);
    }
    6
}

fn commit_speech(project: &mut project::Project, message: &str, live: bool) -> Result<(), String> {
    let commit = if live {
        project::commit_optimistic_coalesced_edit
    } else {
        project::commit_edit_checked
    };
    #[cfg(target_arch = "wasm32")]
    if !live {
        let mut indexed = project.clone();
        indexed.index_assets()?;
        commit(&indexed, message)?;
        *project = indexed;
        return Ok(());
    }
    commit(project, message)
}

impl InspectorController {
    pub(crate) fn set_tts_settings(
        &self,
        target: &InspectorTarget,
        settings: TtsSettings,
        live: bool,
    ) -> Result<(), String> {
        let InspectorTarget::Item(address @ ItemAddress::Audio { .. }) = target else {
            return Err("TTS settings target is no longer an audio item".into());
        };
        let mut project = self.project.borrow_mut();
        let current = shrimply_editing_api::inspector::tts_settings_mut(&mut project, address)?;
        if *current == settings {
            return Ok(());
        }
        let previous = std::mem::replace(current, settings);
        let result = commit_speech(&mut project, "edit-tts", live);
        if result.is_err() {
            *shrimply_editing_api::inspector::tts_settings_mut(&mut project, address)
                .expect("TTS settings still belong to the edited item") = previous;
        }
        result
    }

    pub(crate) fn apply_tts_generation(
        &self,
        target: &InspectorTarget,
        audio_id: uuid::Uuid,
        model: &TtsModel,
        generation: TtsGeneration,
    ) -> Result<(), String> {
        let InspectorTarget::Item(address @ ItemAddress::Audio { .. }) = target else {
            return Err("TTS generation target is no longer an audio item".into());
        };
        let mut project = self.project.borrow_mut();
        let item_id = address.item_id();
        let Some(TrackRef::Audio(track)) = project.track(&address.track()) else {
            return Err("TTS generation track is no longer available".into());
        };
        let start = track
            .items
            .iter()
            .find(|i| i.id == item_id && i.id == audio_id)
            .map(|i| i.start)
            .ok_or("TTS generation item is no longer available")?;
        let next_start = track
            .items
            .iter()
            .filter_map(|i| (i.id != item_id && i.start > start).then_some(i.start))
            .min();
        let generated_end = start
            .saturating_add(generation.audio.duration)
            .snapped(project.frame_step());
        if generated_end <= start {
            return Err("TTS generation produced no usable audio".into());
        }
        let item = project
            .audio_item_mut(address)
            .ok_or("TTS generation item is no longer available")?;
        let previous = item.clone();
        let AudioSource::Tts(settings) = &mut item.source else {
            return Err("TTS generation item no longer uses text to speech".into());
        };
        if settings.model.as_deref() == Some(model.id.as_str()) {
            shrimply_tts::apply_speed_factor(settings, model, generation.speed_factor);
        }
        item.file = generation.audio.asset();
        item.track_id = 0;
        item.time_offset = Time::ZERO;
        item.source_duration = generation.audio.duration;
        item.end = project::clamp_item_end_to_next_start(generated_end, next_start);
        if let Err(error) = commit_speech(&mut project, "generate-tts", false) {
            *project
                .audio_item_mut(address)
                .expect("generated speech still belongs to edited item") = previous;
            return Err(error);
        }
        #[cfg(not(target_arch = "wasm32"))]
        generation.audio.keep();
        let duration = project.duration();
        drop(project);
        self.refresh(ProjectChange {
            duration: Some(duration),
            audio: true,
            audio_beats: true,
            audio_waveforms: true,
            inspector: true,
            ..Default::default()
        });
        Ok(())
    }
}

pub const MODEL_LABEL: &str = "Model";
pub const RETRY_LABEL: &str = "Retry";
pub const READY_STATUS: &str = "Ready";
pub const GENERATE_LABEL: &str = "Generate";
pub const REGENERATE_LABEL: &str = "Regenerate";
pub const CANCEL_LABEL: &str = "Cancel";
pub const CHOOSE_AUDIO_LABEL: &str = "Choose…";
pub const CLEAR_AUDIO_LABEL: &str = "Clear";
pub const REVEAL_AUDIO_LABEL: &str = "Show in Folder";
pub const AUDIO_ACTIONS_LABEL: &str = "Reference audio actions";
pub const AUDIO_EMPTY_LABEL: &str = "Choose an audio file";
pub const ADD_ROW_LABEL: &str = "Add row";
pub const REMOVE_ROW_LABEL: &str = "Remove row";
pub const AUDIO_PICKER_TITLE: &str = "Choose reference audio";
