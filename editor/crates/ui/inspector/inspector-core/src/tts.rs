mod form;
pub use form::{Binding, Change, Part};
pub(crate) mod editor;
mod generation;
pub use editor::{
    ConfigurationKind, EditorActions, EditorPresentation, GenerationPresentation, Runtime,
};
pub use generation::{GenerationEvent, GenerationTask};

use std::{
    collections::{BTreeMap, HashMap},
    path::PathBuf,
    sync::{Mutex, OnceLock},
};

use panko_core::{fraction_as_f64, fraction_denominator, fraction_numerator, fraction_snapped};
#[cfg(not(target_arch = "wasm32"))]
use shrimply_audio_engine::recording::GeneratedOpus;
use shrimply_editor_state::player_state;
use shrimply_project_document::project::{self, AudioSource, ItemAddress, Time, TrackRef};
use shrimply_tts::{
    Fraction, InputDefinition, TableColumn, TtsModel, TtsSettings, TtsValue, is_visible,
};

use crate::{InspectorController, InspectorTarget};

static MODEL_CATALOGS: OnceLock<Mutex<HashMap<String, Vec<TtsModel>>>> = OnceLock::new();

#[cfg(target_arch = "wasm32")]
struct GeneratedWav {
    file: project::Asset,
    duration: Time,
}

pub struct TtsGeneration {
    #[cfg(target_arch = "wasm32")]
    audio: GeneratedWav,
    #[cfg(not(target_arch = "wasm32"))]
    audio: GeneratedOpus,
    speed_factor: Fraction,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TtsChoice {
    pub value: String,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TtsEditorControl {
    Text {
        key: String,
        label: String,
        value: String,
        multiline: bool,
        max_length: usize,
    },
    Select {
        key: String,
        label: String,
        value: String,
        choices: Vec<TtsChoice>,
    },
    Audio {
        key: String,
        label: String,
        path: Option<PathBuf>,
    },
    Toggle {
        key: String,
        label: String,
        value: bool,
    },
    Number {
        key: String,
        label: String,
        value: Fraction,
        minimum: Fraction,
        maximum: Fraction,
        step: Fraction,
        digits: usize,
    },
    Table {
        key: String,
        label: String,
        columns: Vec<TableColumn>,
        rows: Vec<BTreeMap<String, String>>,
    },
}

pub enum TtsInputEdit {
    Text(String),
    Select(String),
    #[cfg(target_arch = "wasm32")]
    Audio(Option<shrimply_project_document::project::Asset>),
    #[cfg(not(target_arch = "wasm32"))]
    Audio(Option<PathBuf>),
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

#[cfg(not(target_arch = "wasm32"))]
pub fn available_models(server_url: &str) -> Result<Vec<TtsModel>, String> {
    let catalogs = MODEL_CATALOGS.get_or_init(Default::default);
    if let Some(models) = catalogs
        .lock()
        .expect("TTS model catalog cache lock is poisoned")
        .get(server_url)
        .cloned()
    {
        return Ok(models);
    }
    let status = shrimply_compute_client::server_status(server_url)?;
    let models = advertised_models(status, shrimply_tts::models(server_url)?)?;
    catalogs
        .lock()
        .expect("TTS model catalog cache lock is poisoned")
        .insert(server_url.to_string(), models.clone());
    Ok(models)
}

#[cfg(target_arch = "wasm32")]
pub async fn available_models(server_url: &str) -> Result<Vec<TtsModel>, String> {
    let status = shrimply_compute_client::server_status(server_url).await?;
    advertised_models(status, shrimply_tts::models(server_url).await?)
}

fn advertised_models(
    status: shrimply_compute_client::ServerStatus,
    mut models: Vec<TtsModel>,
) -> Result<Vec<TtsModel>, String> {
    let advertised = status
        .capabilities
        .into_iter()
        .filter_map(|capability| capability.strip_prefix("tts:").map(str::to_string))
        .collect::<Vec<_>>();
    if advertised.is_empty() {
        return Err("Server does not advertise text-to-speech support".to_string());
    }
    models.retain(|model| advertised.contains(&model.id));
    Ok(models)
}

pub fn selected_model<'a>(
    models: &'a [TtsModel],
    settings: &TtsSettings,
    remembered: &str,
) -> Option<&'a TtsModel> {
    settings
        .model
        .as_ref()
        .and_then(|id| models.iter().find(|model| model.id == *id))
        .or_else(|| models.iter().find(|model| model.id == remembered))
        .or_else(|| models.first())
}

pub fn synchronized_settings(settings: &TtsSettings, model: &TtsModel) -> TtsSettings {
    let mut settings = settings.clone();
    shrimply_tts::sync_settings(&mut settings, model);
    settings
}

pub fn editor_controls(settings: &TtsSettings, model: &TtsModel) -> Vec<TtsEditorControl> {
    model
        .inputs
        .iter()
        .filter(|definition| is_visible(definition, &settings.inputs))
        .map(|definition| match definition {
            InputDefinition::Text {
                key,
                label,
                default,
                multiline,
                max_length,
                ..
            } => TtsEditorControl::Text {
                key: key.clone(),
                label: label.clone(),
                value: match settings.inputs.get(key) {
                    Some(TtsValue::Text { value }) => value.clone(),
                    _ => default.clone(),
                },
                multiline: *multiline,
                max_length: *max_length,
            },
            InputDefinition::Select {
                key,
                label,
                options,
                default,
                ..
            } => TtsEditorControl::Select {
                key: key.clone(),
                label: label.clone(),
                value: match settings.inputs.get(key) {
                    Some(TtsValue::Select { value }) => value.clone(),
                    _ => default.clone(),
                },
                choices: options
                    .iter()
                    .map(|option| TtsChoice {
                        value: option.value.clone(),
                        label: option.label.clone(),
                    })
                    .collect(),
            },
            InputDefinition::Audio { key, label, .. } => TtsEditorControl::Audio {
                key: key.clone(),
                label: label.clone(),
                path: match settings.inputs.get(key) {
                    Some(TtsValue::Audio { value }) => Some(value.path().to_path_buf()),
                    _ => None,
                },
            },
            InputDefinition::Toggle {
                key,
                label,
                default,
                ..
            } => TtsEditorControl::Toggle {
                key: key.clone(),
                label: label.clone(),
                value: match settings.inputs.get(key) {
                    Some(TtsValue::Toggle { value }) => *value,
                    _ => *default,
                },
            },
            InputDefinition::Number {
                key,
                label,
                default,
                minimum,
                maximum,
                step,
                ..
            } => TtsEditorControl::Number {
                key: key.clone(),
                label: label.clone(),
                value: match settings.inputs.get(key) {
                    Some(TtsValue::Number { value }) => *value,
                    _ => *default,
                },
                minimum: *minimum,
                maximum: *maximum,
                step: *step,
                digits: decimal_places(*step),
            },
            InputDefinition::Table {
                key,
                label,
                columns,
                ..
            } => TtsEditorControl::Table {
                key: key.clone(),
                label: label.clone(),
                columns: columns.clone(),
                rows: match settings.inputs.get(key) {
                    Some(TtsValue::Table { rows }) => rows.clone(),
                    _ => Vec::new(),
                },
            },
        })
        .collect()
}

pub fn caption_editor_controls(settings: &TtsSettings, model: &TtsModel) -> Vec<TtsEditorControl> {
    let mut model = model.clone();
    model.inputs.retain(shrimply_tts::is_caption_input);
    editor_controls(settings, &model)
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
        .find(|definition| definition.key() == key)
        .ok_or_else(|| "TTS input is unavailable".to_string())?;
    if !is_visible(definition, &settings.inputs) {
        return Err("Text-to-speech input is no longer visible".into());
    }
    let (value, live) = match (definition, edit) {
        (InputDefinition::Text { max_length, .. }, TtsInputEdit::Text(value)) => {
            if value.chars().count() > *max_length {
                return Err("TTS text exceeds the model limit".to_string());
            }
            (Some(TtsValue::Text { value }), true)
        }
        (InputDefinition::Select { options, .. }, TtsInputEdit::Select(value)) => {
            if options.iter().all(|option| option.value != value) {
                return Err("Selected TTS option is unavailable".to_string());
            }
            (Some(TtsValue::Select { value }), false)
        }
        (InputDefinition::Audio { .. }, TtsInputEdit::Audio(value)) => (
            value.map(|value| TtsValue::Audio {
                value: value.into(),
            }),
            false,
        ),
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
            let value = value.clamp(*minimum, *maximum);
            let value = fraction_snapped(fraction_as_f64(value), *minimum, *step);
            (Some(TtsValue::Number { value }), true)
        }
        (
            InputDefinition::Table { columns, .. },
            TtsInputEdit::TableCell { row, column, value },
        ) => {
            let column = columns
                .get(column)
                .ok_or_else(|| "TTS table column is unavailable".to_string())?;
            if value.chars().count() > column.max_length {
                return Err("TTS table value exceeds the column limit".to_string());
            }
            let Some(TtsValue::Table { rows }) = settings.inputs.get_mut(key) else {
                return Err("TTS table settings are invalid".to_string());
            };
            rows.get_mut(row)
                .ok_or_else(|| "TTS table row is unavailable".to_string())?
                .insert(column.key.clone(), value);
            return Ok(true);
        }
        (InputDefinition::Table { .. }, TtsInputEdit::AddTableRow) => {
            let Some(TtsValue::Table { rows }) = settings.inputs.get_mut(key) else {
                return Err("TTS table settings are invalid".to_string());
            };
            rows.push(BTreeMap::new());
            return Ok(false);
        }
        (InputDefinition::Table { .. }, TtsInputEdit::RemoveTableRow(row)) => {
            let Some(TtsValue::Table { rows }) = settings.inputs.get_mut(key) else {
                return Err("TTS table settings are invalid".to_string());
            };
            if row >= rows.len() {
                return Err("TTS table row is unavailable".to_string());
            }
            rows.remove(row);
            return Ok(false);
        }
        _ => return Err("TTS input edit does not match its model definition".to_string()),
    };
    match value {
        Some(value) => {
            settings.inputs.insert(key.to_string(), value);
        }
        None => {
            settings.inputs.remove(key);
        }
    }
    Ok(live)
}

pub fn decimal_places(step: Fraction) -> usize {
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

#[cfg(not(target_arch = "wasm32"))]
fn generate_in(
    directory: &std::path::Path,
    server_url: &str,
    cancellation: &shrimply_compute_client::CancellationToken,
    model: &TtsModel,
    settings: &TtsSettings,
    progress: impl Fn(&str) -> bool,
) -> Result<TtsGeneration, String> {
    let request = shrimply_tts::speech_request(model, settings)?;
    let speech = shrimply_tts::synthesize(server_url, cancellation, &request, progress)?;
    Ok(TtsGeneration {
        audio: GeneratedOpus::save(directory, &request.filename, &speech.wav)?,
        speed_factor: speech.speed_factor,
    })
}

impl InspectorController {
    pub fn set_tts_settings(
        &self,
        target: &InspectorTarget,
        settings: TtsSettings,
        live: bool,
    ) -> Result<(), String> {
        let InspectorTarget::Item(address @ ItemAddress::Audio { .. }) = target else {
            return Err("TTS settings target is no longer an audio item".to_string());
        };
        let mut project = self.project.borrow_mut();
        let current = shrimply_editing_api::inspector::tts_settings_mut(&mut project, address)?;
        if *current == settings {
            return Ok(());
        }
        let previous = std::mem::replace(current, settings);
        let result = if live {
            project::commit_optimistic_coalesced_edit(&project, "edit-tts")
        } else {
            project::commit_edit_checked(&project, "edit-tts")
        };
        if result.is_err() {
            *shrimply_editing_api::inspector::tts_settings_mut(&mut project, address)
                .expect("TTS settings still belong to the edited item") = previous;
        }
        result
    }

    pub fn apply_tts_generation(
        &self,
        target: &InspectorTarget,
        audio_id: uuid::Uuid,
        model: &TtsModel,
        generation: TtsGeneration,
    ) -> Result<(), String> {
        let InspectorTarget::Item(address @ ItemAddress::Audio { .. }) = target else {
            return Err("TTS generation target is no longer an audio item".to_string());
        };
        let mut project = self.project.borrow_mut();
        let track_address = address.track();
        let item_id = address.item_id();
        let Some(TrackRef::Audio(track)) = project.track(&track_address) else {
            return Err("TTS generation track is no longer available".to_string());
        };
        let Some(start) = track
            .items
            .iter()
            .find(|item| item.id == item_id && item.id == audio_id)
            .map(|item| item.start)
        else {
            return Err("TTS generation item is no longer available".to_string());
        };
        let next_start = track
            .items
            .iter()
            .filter_map(|item| (item.id != item_id && item.start > start).then_some(item.start))
            .min();
        let generated_end = start
            .saturating_add(generation.audio.duration)
            .snapped(project.frame_step());
        if generated_end <= start {
            return Err("TTS generation produced no usable audio".to_string());
        }
        let Some(item) = project.audio_item_mut(address) else {
            return Err("TTS generation item is no longer available".to_string());
        };
        let previous = item.clone();
        let AudioSource::Tts(settings) = &mut item.source else {
            return Err("TTS generation item no longer uses text to speech".to_string());
        };
        if settings.model.as_deref() == Some(model.id.as_str()) {
            shrimply_tts::apply_speed_factor(settings, model, generation.speed_factor);
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            item.file = generation.audio.path().to_path_buf().into();
        }
        #[cfg(target_arch = "wasm32")]
        {
            item.file = generation.audio.file;
        }
        item.track_id = 0;
        item.time_offset = Time::ZERO;
        item.source_duration = generation.audio.duration;
        item.end = shrimply_project_document::project::clamp_item_end_to_next_start(
            generated_end,
            next_start,
        );
        let duration = project.duration();
        if let Err(error) = project::commit_edit_checked(&project, "generate-tts") {
            *project
                .audio_item_mut(address)
                .expect("generated speech still belongs to the edited item") = previous;
            return Err(error);
        }
        #[cfg(not(target_arch = "wasm32"))]
        generation.audio.keep();
        drop(project);
        player_state::refresh_project(
            &self.player_state,
            player_state::ProjectChange {
                duration: Some(duration),
                audio: true,
                audio_beats: true,
                audio_waveforms: true,
                inspector: true,
                ..Default::default()
            },
        );
        Ok(())
    }
}

pub const MODEL_LABEL: &str = "Model";
pub const RETRY_LABEL: &str = "Retry";
pub const STATUS_LABEL: &str = "Status";
pub const READY_STATUS: &str = "Ready";
pub const GENERATE_LABEL: &str = "Generate";
pub const REGENERATE_LABEL: &str = "Regenerate";
pub const CANCEL_LABEL: &str = "Cancel";
pub const CHOOSE_AUDIO_LABEL: &str = "Choose…";
pub const CLEAR_AUDIO_LABEL: &str = "Clear";
pub const REVEAL_AUDIO_LABEL: &str = "Show in Folder";
pub const AUDIO_ACTIONS_LABEL: &str = "Reference audio actions";
pub const AUDIO_EMPTY_LABEL: &str = "Choose an audio file";
pub const AUDIO_REVEAL_ERROR: &str = "Could not show reference audio";
pub const CLOSE_LABEL: &str = "Close";
pub const ADD_ROW_LABEL: &str = "Add row";
pub const REMOVE_ROW_LABEL: &str = "Remove row";

pub const POLL_INTERVAL: std::time::Duration = std::time::Duration::from_millis(100);

pub const AUDIO_PICKER_TITLE: &str = "Choose reference audio";
