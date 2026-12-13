use shrimply_audio_modifiers::{AudioModifierEffect, CacheModifier};
use shrimply_editor_state::player_state::SharedPlayerState;
use shrimply_project_document::project::{AudioSource, ItemAddress, Project, Time};
use shrimply_property_model::{Param, modifier_model::ModifierModel, timeline_value::TimelineValue};
use std::sync::{Mutex, OnceLock};

use crate::{AudioModifierChoice, InspectorTarget};

type VoiceModelCatalog = Vec<(String, Vec<String>)>;
static VOICE_MODELS: OnceLock<Mutex<VoiceModelCatalog>> = OnceLock::new();

#[derive(Clone)]
pub struct AudioModifierOption {
    pub value: &'static str,
    pub label: &'static str,
}

#[derive(Clone, Copy)]
pub struct AudioModifierScalarPresentation {
    pub minimum: f64,
    pub maximum: f64,
    pub drag_step: f64,
    pub digits: usize,
    pub unit: Option<&'static str>,
    pub store_multiplier: f64,
    pub display: fn(f32) -> f64,
    pub store: fn(f64) -> f32,
}

#[derive(Clone)]
pub enum AudioModifierControl {
    Cache(CacheModifier),
    Scalar {
        path: String,
        label: &'static str,
        value: TimelineValue<f32>,
        presentation: AudioModifierScalarPresentation,
    },
    Boolean {
        path: String,
        label: &'static str,
        value: bool,
    },
    Selector {
        path: String,
        label: &'static str,
        value: String,
        options: Vec<AudioModifierOption>,
    },
    Number {
        path: String,
        label: &'static str,
        value: f64,
        minimum: f64,
        maximum: f64,
        step: f64,
        digits: i32,
    },
    VoiceModel {
        path: String,
        label: &'static str,
        value: String,
    },
}

pub fn audio_modifier_controls(effect: &AudioModifierEffect) -> Vec<AudioModifierControl> {
    if let AudioModifierEffect::Cache(cache) = effect {
        return vec![AudioModifierControl::Cache(cache.clone())];
    }
    effect
        .params()
        .into_iter()
        .filter_map(|param| match param {
            Param::Scalar {
                field,
                label,
                value,
                range,
                ..
            } => {
                let unit = (!range.unit.is_empty()).then_some(range.unit);
                let percentage = unit == Some("%") && range.min >= 0.0 && range.max <= 1.0;
                let display_multiplier = if percentage { 100.0 } else { 1.0 };
                Some(AudioModifierControl::Scalar {
                    path: format!("/effect/config/{field}"),
                    label,
                    value: value.clone(),
                    presentation: AudioModifierScalarPresentation {
                        minimum: range.min * display_multiplier,
                        maximum: range.max * display_multiplier,
                        drag_step: if percentage { 1.0 } else { 0.01 },
                        digits: if percentage { 0 } else { 2 },
                        unit,
                        store_multiplier: if percentage { 0.01 } else { 1.0 },
                        display: if percentage {
                            |value| f64::from(value) * 100.0
                        } else {
                            f64::from
                        },
                        store: if percentage {
                            |value| (value / 100.0) as f32
                        } else {
                            |value| value as f32
                        },
                    },
                })
            }
            Param::Boolean {
                field,
                label,
                value,
                ..
            } => Some(AudioModifierControl::Boolean {
                path: format!("/effect/config/{field}"),
                label,
                value,
            }),
            Param::Selector {
                field,
                label,
                value,
                options,
                ..
            } => Some(AudioModifierControl::Selector {
                path: format!("/effect/config/{field}"),
                label,
                value: value.to_string(),
                options: options
                    .iter()
                    .map(|&(value, label)| AudioModifierOption { value, label })
                    .collect(),
            }),
            Param::Number {
                field,
                label,
                value,
                range,
            } => Some(AudioModifierControl::Number {
                path: format!("/effect/config/{field}"),
                label,
                value,
                minimum: range.min,
                maximum: range.max,
                step: range.step,
                digits: range.digits,
            }),
            Param::Resource {
                field,
                label,
                value,
                ..
            } => Some(AudioModifierControl::VoiceModel {
                path: format!("/effect/config/{field}"),
                label,
                value: value.to_string(),
            }),
            _ => None,
        })
        .collect()
}

pub fn default_audio_modifier_effect(effect: &AudioModifierEffect) -> AudioModifierEffect {
    effect.default_same_kind()
}

pub fn same_audio_modifier_effect(left: &AudioModifierEffect, right: &AudioModifierEffect) -> bool {
    fn remove_ids(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::Array(values) => values.iter_mut().for_each(remove_ids),
            serde_json::Value::Object(values) => {
                values.remove("id");
                values.values_mut().for_each(remove_ids);
            }
            _ => {}
        }
    }
    let mut left = serde_json::to_value(left).expect("audio modifier must serialize");
    let mut right = serde_json::to_value(right).expect("audio modifier must serialize");
    remove_ids(&mut left);
    remove_ids(&mut right);
    left == right
}

pub fn audio_title(item: &shrimply_project_document::project::AudioItem) -> &'static str {
    match &item.source {
        AudioSource::Media => "Audio",
        AudioSource::FoldedSequence(_) => "Folded Sequence",
        AudioSource::Tts(_) => "Text to Speech",
        AudioSource::Generator(_) => "Audio Generator",
        AudioSource::Live(_) => "Live Audio",
    }
}

pub fn audio_modifier_catalog() -> Vec<AudioModifierChoice> {
    AudioModifierEffect::CATALOG
        .iter()
        .map(|new| new())
        .map(|effect| AudioModifierChoice {
            key: audio_modifier_key(&effect),
            label: effect.display_name(),
            search_text: effect.keywords().join(" "),
        })
        .collect()
}

#[cfg(not(target_arch = "wasm32"))]
pub fn voice_change_model_catalog(server_url: &str) -> Result<Vec<String>, String> {
    shrimply_audio_engine::pneuma::set_server_url(server_url);
    let mut cache = VOICE_MODELS
        .get_or_init(Mutex::default)
        .lock()
        .expect("voice model cache must not be poisoned");
    if let Some((_, models)) = cache.iter().find(|(url, _)| url == server_url) {
        return Ok(models.clone());
    }
    let models = shrimply_compute_client::pneuma::models(server_url)?
        .into_iter()
        .map(|model| model.name)
        .collect::<Vec<_>>();
    cache.push((server_url.to_string(), models.clone()));
    Ok(models)
}

pub(crate) fn cached_voice_change_model_catalog(server_url: &str) -> Option<Vec<String>> {
    let cache = VOICE_MODELS.get_or_init(Mutex::default).try_lock().ok()?;
    let (_, models) = cache.iter().find(|(url, _)| url == server_url)?;
    Some(models.clone())
}

pub fn cached_voice_change_models(server_url: &str, current: &str) -> Option<Vec<String>> {
    cached_voice_change_model_catalog(server_url)
        .map(|models| voice_models_with_current(models, current))
}

fn voice_models_with_current(mut models: Vec<String>, current: &str) -> Vec<String> {
    if !models.iter().any(|model| model == current) {
        models.insert(0, current.to_string());
    }
    models
}

pub(crate) fn audio_modifier_key(effect: &AudioModifierEffect) -> String {
    serde_json::to_value(effect)
        .expect("audio modifier effect must serialize")
        .get("kind")
        .and_then(serde_json::Value::as_str)
        .expect("audio modifier effect kind must be text")
        .to_string()
}

pub(crate) fn audio_item_address(target: &InspectorTarget) -> Result<&ItemAddress, String> {
    match target {
        InspectorTarget::Item(address @ ItemAddress::Audio { .. }) => Ok(address),
        _ => Err("inspector target is not an audio item".to_string()),
    }
}

pub(crate) fn audio_modifier_number<'a>(
    project: &'a Project,
    target: &InspectorTarget,
    modifier_id: uuid::Uuid,
    value_id: uuid::Uuid,
) -> Result<&'a TimelineValue<f32>, String> {
    project
        .audio_item(audio_item_address(target)?)
        .and_then(|item| item.modifiers.iter().find(|modifier| modifier.id == modifier_id))
        .and_then(|modifier| modifier.effect.number(value_id))
        .ok_or_else(|| "audio modifier number is no longer available".to_string())
}

pub(crate) fn audio_modifier_number_mut<'a>(
    project: &'a mut Project,
    target: &InspectorTarget,
    modifier_id: uuid::Uuid,
    value_id: uuid::Uuid,
) -> Result<&'a mut TimelineValue<f32>, String> {
    project
        .audio_item_mut(audio_item_address(target)?)
        .and_then(|item| {
            item.modifiers
                .iter_mut()
                .find(|modifier| modifier.id == modifier_id)
        })
        .and_then(|modifier| modifier.effect.number_mut(value_id))
        .ok_or_else(|| "audio modifier number is no longer available".to_string())
}

pub(crate) fn audio_modifier_time(
    project: &Project,
    player_state: &SharedPlayerState,
    target: &InspectorTarget,
) -> Result<Time, String> {
    let position = crate::model::player_snapshot(player_state).position;
    project
        .keyframe_time(audio_item_address(target)?, position)
        .ok_or_else(|| "the current audio modifier time is no longer available".to_string())
}

pub(crate) fn audio_modifier_evaluation_time(
    project: &Project,
    player_state: &SharedPlayerState,
    target: &InspectorTarget,
) -> Result<Time, String> {
    let address = audio_item_address(target)?;
    let position = crate::model::player_snapshot(player_state).position;
    let sequence_time = project
        .timeline_time_to_sequence(&address.track(), position)
        .ok_or_else(|| "the current audio sequence time is no longer available".to_string())?;
    let item = project
        .audio_item(address)
        .ok_or_else(|| "the current audio item is no longer available".to_string())?;
    Ok(sequence_time.saturating_sub(item.start))
}

pub(crate) fn audio_modifier_keyframe_time(
    project: &Project,
    target: &InspectorTarget,
    time: Time,
) -> Result<Time, String> {
    let address = audio_item_address(target)?;
    project
        .keyframe_timeline_time(address, time)
        .and_then(|timeline_time| project.keyframe_time(address, timeline_time))
        .ok_or_else(|| "the audio modifier keyframe time is no longer available".to_string())
}
