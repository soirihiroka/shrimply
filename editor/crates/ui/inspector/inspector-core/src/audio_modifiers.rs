use shrimply_audio_modifiers::{AudioModifier, AudioModifierEffect};
use shrimply_editor_state::player_state::SharedPlayerState;
use shrimply_project_document::project::{AudioSource, ItemAddress, Project, Time};
use shrimply_property_model::modifier_model::ModifierModel;
use std::sync::{Mutex, OnceLock};

use crate::{InspectorRuntime, InspectorSection, InspectorTarget, model::ModifierChoice};

type VoiceModelCatalog = Vec<(String, Vec<String>)>;
static VOICE_MODELS: OnceLock<Mutex<VoiceModelCatalog>> = OnceLock::new();

pub(crate) fn audio_modifier_section(
    modifier: &AudioModifier,
    index: usize,
    runtime: InspectorRuntime,
) -> InspectorSection {
    let mut section = match &modifier.effect {
        #[cfg(not(target_arch = "wasm32"))]
        AudioModifierEffect::Cache(cache) => {
            crate::audio_cache::audio_cache_presentation(cache, modifier.id)
        }
        #[cfg(target_arch = "wasm32")]
        AudioModifierEffect::Cache(_) => InspectorSection::default(),
        effect => {
            let mut b = crate::present::SectionBuilder::new(
                format!("/modifiers/{index}/effect/config"),
                runtime,
            )
            .commits("audio-modifier-value", "", "")
            .scalar_width(0);
            b.params(&effect.params());
            b.finish(None)
        }
    };
    section.set_target(modifier.id);
    section
}

pub(crate) fn same_audio_modifier_effect(
    left: &AudioModifierEffect,
    right: &AudioModifierEffect,
) -> bool {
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

pub(crate) fn audio_title(item: &shrimply_project_document::project::AudioItem) -> &'static str {
    if item.audio_generation.is_some() {
        return "Audio Generation";
    }
    match &item.source {
        AudioSource::Media => "Audio",
        AudioSource::FoldedSequence(_) => "Folded Sequence",
        AudioSource::Tts(_) => "Text to Speech",
        AudioSource::Generator(_) => "Audio Generator",
        AudioSource::Live(_) => "Live Audio",
    }
}

pub(crate) fn audio_modifier_catalog() -> Vec<ModifierChoice> {
    AudioModifierEffect::CATALOG
        .iter()
        .map(|new| new())
        .map(|effect| ModifierChoice {
            key: audio_modifier_key(&effect),
            label: effect.display_name(),
            search_text: effect.keywords().join(" "),
        })
        .collect()
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) async fn voice_change_model_catalog(server_url: String) -> Result<Vec<String>, String> {
    shrimply_audio_engine::pneuma::set_server_url(&server_url);
    if let Some(models) = cached_voice_change_model_catalog(&server_url) {
        return Ok(models);
    }
    let models = shrimply_compute_client::pneuma::models(&server_url)
        .await?
        .into_iter()
        .map(|model| model.name)
        .collect::<Vec<_>>();
    VOICE_MODELS
        .get_or_init(Mutex::default)
        .lock()
        .expect("voice model cache must not be poisoned")
        .push((server_url, models.clone()));
    Ok(models)
}

pub(crate) fn cached_voice_change_model_catalog(server_url: &str) -> Option<Vec<String>> {
    let cache = VOICE_MODELS.get_or_init(Mutex::default).try_lock().ok()?;
    cache
        .iter()
        .find(|(url, _)| url == server_url)
        .map(|(_, m)| m.clone())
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

pub(crate) fn audio_modifier_evaluation_time(
    project: &Project,
    player_state: &SharedPlayerState,
    target: &InspectorTarget,
) -> Result<Time, String> {
    let address = audio_item_address(target)?;
    let position = crate::model::player_snapshot(player_state).position;
    let sequence_time = project
        .timeline_time_to_sequence(&address.track(), position)
        .ok_or("the current audio sequence time is no longer available")?;
    let item = project
        .audio_item(address)
        .ok_or("the current audio item is no longer available")?;
    Ok(sequence_time.saturating_sub(item.start))
}
