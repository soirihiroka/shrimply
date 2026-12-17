use panko_core::Time;
use serde::{Deserialize, Serialize};
use shrimply_audio_modifiers::AudioModifier;
use shrimply_project_document::project::{
    ItemAddress, ItemKind, Project, Transform, VideoItem, VideoItemContent, VisualCompositing,
    VisualModifier,
};
use shrimply_visual_modifiers::{VisitTimelines, VisualKind};
use uuid::Uuid;

use crate::{PasteResult, adapt_visual_modifiers, freshen_ids};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EffectPreset {
    pub id: Uuid,
    pub name: String,
    pub payload: PresetPayload,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PresetPayload {
    VisualModifiers {
        modifiers: Vec<VisualModifier>,
    },
    AudioModifiers {
        modifiers: Vec<AudioModifier>,
    },
    Transform {
        transform: Box<Transform>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        compositing: Option<Box<VisualCompositing>>,
    },
}

pub fn video_supports_transform(item: &VideoItem) -> bool {
    !matches!(
        item.content,
        VideoItemContent::Obj(_)
            | VideoItemContent::Gaussian(_)
            | VideoItemContent::Manim(_)
            | VideoItemContent::Background(_)
    )
}

impl EffectPreset {
    pub fn from_visual_modifiers(name: String, mut modifiers: Vec<VisualModifier>) -> Self {
        normalize_span(&mut modifiers);
        Self {
            id: Uuid::new_v4(),
            name,
            payload: PresetPayload::VisualModifiers { modifiers },
        }
    }

    pub fn from_audio_modifiers(name: String, mut modifiers: Vec<AudioModifier>) -> Self {
        normalize_span(&mut modifiers);
        Self {
            id: Uuid::new_v4(),
            name,
            payload: PresetPayload::AudioModifiers { modifiers },
        }
    }

    pub fn from_transform(
        name: String,
        mut transform: Transform,
        mut compositing: Option<VisualCompositing>,
    ) -> Self {
        let earliest = [
            transform.earliest_keyframe(),
            compositing
                .as_ref()
                .and_then(VisitTimelines::earliest_keyframe),
        ]
        .into_iter()
        .flatten()
        .min();
        if let Some(origin) = earliest
            && origin > Time::ZERO
        {
            let shift = Time::ZERO.signed_sub(origin);
            transform.shift_keyframes(shift);
            if let Some(c) = compositing.as_mut() {
                c.shift_keyframes(shift);
            }
        }
        Self {
            id: Uuid::new_v4(),
            name,
            payload: PresetPayload::Transform {
                transform: Box::new(transform),
                compositing: compositing.map(Box::new),
            },
        }
    }

    pub fn applies_to_video(&self, item: &VideoItem) -> bool {
        match &self.payload {
            PresetPayload::VisualModifiers { .. } => true,
            PresetPayload::Transform { .. } => video_supports_transform(item),
            PresetPayload::AudioModifiers { .. } => false,
        }
    }

    pub fn applies_to_audio(&self) -> bool {
        matches!(self.payload, PresetPayload::AudioModifiers { .. })
    }
}

fn normalize_span<T: VisitTimelines>(items: &mut [T]) {
    let earliest = items
        .iter()
        .filter_map(VisitTimelines::earliest_keyframe)
        .min();
    if let Some(origin) = earliest
        && origin > Time::ZERO
    {
        let shift = Time::ZERO.signed_sub(origin);
        for item in items {
            item.shift_keyframes(shift);
        }
    }
}

pub fn load_presets(raw: &str) -> Vec<EffectPreset> {
    serde_json::from_str(raw).unwrap_or_default()
}

pub fn encode_presets(presets: &[EffectPreset]) -> String {
    serde_json::to_string(presets).unwrap_or_else(|_| "[]".into())
}

pub fn apply_preset(
    project: &mut Project,
    targets: &[ItemAddress],
    preset: &EffectPreset,
    anchor_time: Option<Time>,
) -> PasteResult {
    let mut result = PasteResult::default();
    let shift = anchor_time.unwrap_or(Time::ZERO).max(Time::ZERO);
    match &preset.payload {
        PresetPayload::VisualModifiers { modifiers } => {
            for address in targets {
                if address.kind() != ItemKind::Video {
                    continue;
                }
                let Some(item) = project.video_item_mut(address) else {
                    continue;
                };
                let Ok(state) = item.modifier_output_state() else {
                    continue;
                };
                let mut cloned = adapt_visual_modifiers(state, modifiers);
                if cloned.is_empty() {
                    continue;
                }
                for m in &mut cloned {
                    m.shift_keyframes(shift);
                    m.id = Uuid::new_v4();
                    freshen_ids(m, |m, seen| m.ensure_ids(seen));
                }
                result.modifiers_added += cloned.len();
                item.modifiers.extend(cloned);
                result.changed = true;
                result.changed_items += 1;
                result.video = true;
            }
        }
        PresetPayload::AudioModifiers { modifiers } => {
            for address in targets {
                if address.kind() != ItemKind::Audio {
                    continue;
                }
                let Some(item) = project.audio_item_mut(address) else {
                    continue;
                };
                let mut cloned = modifiers.clone();
                if cloned.is_empty() {
                    continue;
                }
                for m in &mut cloned {
                    m.shift_keyframes(shift);
                    m.id = Uuid::new_v4();
                    freshen_ids(m, |m, seen| m.ensure_ids(seen));
                }
                result.modifiers_added += cloned.len();
                item.modifiers.extend(cloned);
                result.changed = true;
                result.changed_items += 1;
                result.audio = true;
                result.audio_waveforms = true;
            }
        }
        PresetPayload::Transform {
            transform,
            compositing,
        } => {
            for address in targets {
                if address.kind() != ItemKind::Video {
                    continue;
                }
                let Some(item) = project.video_item_mut(address) else {
                    continue;
                };
                if !video_supports_transform(item) {
                    continue;
                }
                let is_raster = item
                    .modifier_output_state()
                    .is_ok_and(|s| s.kind == VisualKind::Raster);
                let mut tr = (**transform).clone();
                tr.shift_keyframes(shift);
                freshen_ids(&mut tr, |v, seen| v.ensure_ids(seen));
                item.transform = tr;
                if let Some(comp) = compositing {
                    let mut c = (**comp).clone();
                    if !is_raster {
                        c.alpha_mask = None;
                    }
                    c.shift_keyframes(shift);
                    freshen_ids(&mut c, |v, seen| v.ensure_ids(seen));
                    item.compositing = c;
                }
                result.changed = true;
                result.changed_items += 1;
                result.video = true;
            }
        }
    }
    result
}
