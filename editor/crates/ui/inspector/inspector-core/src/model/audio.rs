use serde_json::Value;
use shrimply_audio_modifiers::{AudioModifier, AudioModifierEffect};
use shrimply_editor_state::player_state::{self, ProjectChange};
use shrimply_project_document::project::ItemAddress;
use shrimply_property_model::modifier_model::ModifierModel;

use super::{InspectorController, target_value};
use crate::audio_modifiers::{audio_item_address, audio_modifier_key};
use crate::target::InspectorTarget;

impl InspectorController {
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn audio_beat_detection_loading(&self, target: &InspectorTarget) -> bool {
        audio_item_address(target).ok().is_some_and(|address| {
            self.project
                .borrow()
                .audio_item(address)
                .is_some_and(|item| {
                    item.beat_detection && shrimply_audio_engine::beat::is_loading(item.id)
                })
        })
    }

    pub(crate) fn ensure_modifier(
        &self,
        target: &InspectorTarget,
        path: &str,
        modifier_id: uuid::Uuid,
    ) -> Result<(), String> {
        let project = self.project.borrow();
        let idx = || {
            path.strip_prefix("/modifiers/")
                .and_then(|rest| rest.split_once('/'))
                .and_then(|(i, _)| i.parse::<usize>().ok())
        };
        let ok = match target {
            InspectorTarget::Item(address @ ItemAddress::Video { .. }) => {
                project.video_item(address).is_some_and(|i| {
                    idx()
                        .and_then(|n| i.modifiers.get(n))
                        .is_some_and(|m| m.id == modifier_id)
                })
            }
            InspectorTarget::Item(address @ ItemAddress::Audio { .. }) => {
                project.audio_item(address).is_some_and(|i| {
                    idx()
                        .and_then(|n| i.modifiers.get(n))
                        .is_some_and(|m| m.id == modifier_id)
                })
            }
            _ => false,
        };
        ok.then_some(())
            .ok_or_else(|| "modifier is no longer available".into())
    }

    pub(crate) fn ensure_timeline(
        &self,
        target: &InspectorTarget,
        path: &str,
        timeline_id: uuid::Uuid,
    ) -> Result<(), String> {
        let project = self.project.borrow();
        if let InspectorTarget::Item(address @ ItemAddress::Video { .. }) = target
            && let Some(item) = project.video_item(address)
            && let Some(id) = crate::transform::timeline_id(&item.transform, path)
        {
            return (id == timeline_id)
                .then_some(())
                .ok_or_else(|| format!("inspector timeline is no longer available: {path}"));
        }
        let value =
            target_value(&project, target).ok_or("inspector target is no longer available")?;
        let current = value
            .pointer(path)
            .and_then(|timeline| timeline.get("id"))
            .and_then(Value::as_str)
            .and_then(|id| uuid::Uuid::parse_str(id).ok());
        (current == Some(timeline_id))
            .then_some(())
            .ok_or_else(|| format!("inspector timeline is no longer available: {path}"))
    }

    pub(crate) fn edit_modifier(
        &self,
        target: &InspectorTarget,
        op: ModifierOp,
    ) -> Result<(), String> {
        let InspectorTarget::Item(address) = target else {
            return Err("modifier requires an audio or video item".into());
        };
        match address {
            ItemAddress::Audio { .. } => self.edit_audio_modifier(address, op),
            ItemAddress::Video { .. } => self.edit_visual_modifier_op(address, op),
            _ => Err("modifier requires an audio or video item".into()),
        }
    }

    fn edit_audio_modifier(&self, address: &ItemAddress, op: ModifierOp) -> Result<(), String> {
        let commit = match op {
            ModifierOp::Add(_) => "add-audio-modifier",
            ModifierOp::SetEnabled { .. } => "toggle-audio-modifier",
            ModifierOp::Reset(_) => "reset-audio-modifier",
            ModifierOp::Move { .. } | ModifierOp::Remove(_) => "edit-audio-modifier-chain",
        };
        let mut project = self.project.borrow_mut();
        let item = project
            .audio_item_mut(address)
            .ok_or("audio item is no longer available")?;
        let changed = match op {
            ModifierOp::Add(kind) => {
                let effect = AudioModifierEffect::CATALOG
                    .iter()
                    .map(|new| new())
                    .find(|e| audio_modifier_key(e) == kind)
                    .ok_or_else(|| format!("unknown audio modifier: {kind}"))?;
                item.modifiers.push(AudioModifier::new(effect));
                true
            }
            ModifierOp::SetEnabled { id, enabled } => {
                let m = item
                    .modifiers
                    .iter_mut()
                    .find(|m| m.id == id)
                    .ok_or("audio modifier is no longer available")?;
                let changed = m.enabled != enabled;
                m.enabled = enabled;
                changed
            }
            ModifierOp::Reset(id) => {
                let m = item
                    .modifiers
                    .iter_mut()
                    .find(|m| m.id == id)
                    .ok_or("audio modifier is no longer available")?;
                let next = m.effect.default_same_kind();
                let changed = !crate::audio_modifiers::same_audio_modifier_effect(&m.effect, &next);
                if changed {
                    m.effect = next;
                }
                changed
            }
            ModifierOp::Move { id, offset } => {
                let index = item
                    .modifiers
                    .iter()
                    .position(|m| m.id == id)
                    .ok_or("audio modifier is no longer available")?;
                let dest = index
                    .checked_add_signed(offset)
                    .filter(|&d| d < item.modifiers.len())
                    .ok_or("audio modifier cannot be moved outside the chain")?;
                item.modifiers.swap(index, dest);
                true
            }
            ModifierOp::Remove(id) => {
                let index = item
                    .modifiers
                    .iter()
                    .position(|m| m.id == id)
                    .ok_or("audio modifier is no longer available")?;
                #[cfg(not(target_arch = "wasm32"))]
                if matches!(item.modifiers[index].effect, AudioModifierEffect::Cache(_)) {
                    shrimply_audio_engine::modifier_cache::invalidate(id)?;
                }
                item.modifiers.remove(index);
                true
            }
        };
        if changed {
            shrimply_project_document::project::commit_edit(&project, commit);
            drop(project);
            player_state::refresh_project(
                &self.player_state,
                ProjectChange {
                    audio: true,
                    audio_waveforms: true,
                    inspector: true,
                    ..Default::default()
                },
            );
        }
        Ok(())
    }

    pub(crate) fn copy_modifier(
        &self,
        target: &InspectorTarget,
        id: uuid::Uuid,
    ) -> Result<String, String> {
        let project = self.project.borrow();
        let name = match target {
            InspectorTarget::Item(address @ ItemAddress::Audio { .. }) => {
                let m = project
                    .audio_item(address)
                    .and_then(|item| item.modifiers.iter().find(|m| m.id == id))
                    .ok_or("audio modifier is no longer available")?;
                self.property_clipboard.borrow_mut().copy_audio_modifier(m);
                m.effect.display_name().to_string()
            }
            InspectorTarget::Item(address @ ItemAddress::Video { .. }) => {
                let m = project
                    .video_item(address)
                    .and_then(|item| item.modifiers.iter().find(|m| m.id == id))
                    .ok_or("visual modifier is no longer available")?;
                self.property_clipboard.borrow_mut().copy_visual_modifier(m);
                m.effect.display_name().to_string()
            }
            _ => return Err("modifier copy requires an audio or video item".into()),
        };
        drop(project);
        player_state::refresh_project(
            &self.player_state,
            ProjectChange {
                inspector: true,
                ..Default::default()
            },
        );
        Ok(name)
    }

    pub(crate) fn can_paste_modifiers(&self, target: &InspectorTarget) -> bool {
        let InspectorTarget::Item(
            address @ (ItemAddress::Audio { .. } | ItemAddress::Video { .. }),
        ) = target
        else {
            return false;
        };
        self.property_clipboard
            .borrow()
            .can_append_modifiers(&self.project.borrow(), std::slice::from_ref(address))
    }

    pub(crate) fn paste_modifiers(&self, target: &InspectorTarget) -> Result<usize, String> {
        let InspectorTarget::Item(
            address @ (ItemAddress::Audio { .. } | ItemAddress::Video { .. }),
        ) = target
        else {
            return Err("modifier paste requires an audio or video item".into());
        };
        let mut project = self.project.borrow_mut();
        let result = self
            .property_clipboard
            .borrow()
            .append_modifiers(&mut project, std::slice::from_ref(address));
        if !result.changed {
            return Ok(0);
        }
        shrimply_project_document::project::commit_edit(&project, "paste-item-modifiers");
        drop(project);
        player_state::refresh_project(
            &self.player_state,
            ProjectChange {
                audio: result.audio,
                audio_waveforms: result.audio_waveforms,
                video: result.video,
                inspector: true,
                ..Default::default()
            },
        );
        Ok(result.modifiers_added)
    }
}

pub(crate) enum ModifierOp<'a> {
    Add(&'a str),
    SetEnabled { id: uuid::Uuid, enabled: bool },
    Reset(uuid::Uuid),
    Move { id: uuid::Uuid, offset: isize },
    Remove(uuid::Uuid),
}
