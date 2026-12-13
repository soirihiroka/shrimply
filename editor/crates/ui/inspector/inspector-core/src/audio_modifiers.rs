use shrimply_audio_modifiers::{AudioModifier, AudioModifierEffect};
use shrimply_editor_state::player_state::SharedPlayerState;
use shrimply_project_document::project::{AudioSource, ItemAddress, Project, Time};
use shrimply_property_model::{modifier_model::ModifierModel, timeline_value::TimelineValue};
use std::sync::{Mutex, OnceLock};

use crate::{AudioModifierChoice, InspectorRuntime, InspectorSection, InspectorTarget};

type VoiceModelCatalog = Vec<(String, Vec<String>)>;
static VOICE_MODELS: OnceLock<Mutex<VoiceModelCatalog>> = OnceLock::new();

pub fn audio_modifier_section(
    modifier: &AudioModifier,
    runtime: InspectorRuntime,
) -> InspectorSection {
    let mut section = match &modifier.effect {
        #[cfg(not(target_arch = "wasm32"))]
        AudioModifierEffect::Cache(cache) => crate::audio_cache_presentation(cache, modifier.id),
        #[cfg(target_arch = "wasm32")]
        AudioModifierEffect::Cache(_) => InspectorSection::default(),
        effect => {
            let mut b = crate::present::SectionBuilder::new("/effect/config", runtime)
                .commits("", "", "")
                .scalar_width(0);
            b.params(&effect.params());
            b.finish(None)
        }
    };
    for control in &mut section.controls {
        control.target_id = Some(modifier.id);
        control.audio_modifier = true;
    }
    section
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
        .and_then(|item| {
            item.modifiers
                .iter()
                .find(|modifier| modifier.id == modifier_id)
        })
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
