use serde_json::Value;
use shrimply_audio_modifiers::{AudioModifier, AudioModifierEffect};
use shrimply_editor_state::player_state;
use shrimply_project_document::project::{ItemAddress, Time};
use shrimply_property_model::modifier_model::ModifierModel;
use shrimply_property_model::timeline_value::TimelineBase;

use super::{
    AudioCacheStatus, AudioModifierKeyframeMove, EditKind, INSPECTOR_EDIT_COMMIT, InspectorCommit,
    InspectorController, InspectorExpressionOutput, commit_project, target_value,
};
#[cfg(not(target_arch = "wasm32"))]
use crate::audio_cache::audio_cache_status;
use crate::audio_modifiers::{
    audio_item_address, audio_modifier_evaluation_time, audio_modifier_key,
    audio_modifier_keyframe_time, audio_modifier_number, audio_modifier_number_mut,
    audio_modifier_time,
};
use crate::target::InspectorTarget;

impl InspectorController {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn audio_beat_detection_loading(&self, target: &InspectorTarget) -> bool {
        let Ok(address) = audio_item_address(target) else {
            return false;
        };
        self.project
            .borrow()
            .audio_item(address)
            .is_some_and(|item| {
                item.beat_detection && shrimply_audio_engine::beat::is_loading(item.id)
            })
    }

    pub fn set_audio_modifier_enabled(
        &self,
        target: &InspectorTarget,
        id: uuid::Uuid,
        enabled: bool,
    ) -> Result<(), String> {
        self.edit_audio_item(target, "toggle-audio-modifier", |item| {
            let m = item
                .modifiers
                .iter_mut()
                .find(|m| m.id == id)
                .ok_or("audio modifier is no longer available")?;
            if m.enabled == enabled {
                return Ok(false);
            }
            m.enabled = enabled;
            Ok(true)
        })
    }

    pub fn set_audio_modifier_field(
        &self,
        target: &InspectorTarget,
        id: uuid::Uuid,
        path: &str,
        text: &str,
    ) -> Result<(), String> {
        let path = self.audio_modifier_path(target, id, path)?;
        self.set_field_with_kind(target, &path, text, EditKind::AudioModifierStructural)
    }

    pub fn set_audio_modifier_live_field(
        &self,
        target: &InspectorTarget,
        id: uuid::Uuid,
        path: &str,
        text: &str,
    ) -> Result<(), String> {
        let path = self.audio_modifier_path(target, id, path)?;
        self.set_field_with_kind(target, &path, text, EditKind::AudioModifierLive)
    }

    fn edit_audio_modifier_number<R>(
        &self,
        target: &InspectorTarget,
        modifier_id: uuid::Uuid,
        value_id: uuid::Uuid,
        commit: InspectorCommit<'_>,
        edit: impl FnOnce(
            &mut shrimply_property_model::timeline_value::TimelineValue<f32>,
        ) -> Result<Option<(R, bool, bool, bool)>, String>,
        unchanged: R,
    ) -> Result<R, String> {
        let mut project = self.project.borrow_mut();
        let value = audio_modifier_number_mut(&mut project, target, modifier_id, value_id)?;
        let Some((result, inspector, waveforms, live)) = edit(value)? else {
            return Ok(unchanged);
        };
        commit_project(&project, commit);
        drop(project);
        self.refresh_audio_modifier(inspector, waveforms, live);
        Ok(result)
    }

    pub(crate) fn set_audio_modifier_timeline_base_with_commit(
        &self,
        target: &InspectorTarget,
        modifier_id: uuid::Uuid,
        value_id: uuid::Uuid,
        next: f32,
        commit: InspectorCommit<'_>,
    ) -> Result<(), String> {
        let time = audio_modifier_time(&self.project.borrow(), &self.player_state, target)?;
        self.edit_audio_modifier_number(
            target,
            modifier_id,
            value_id,
            commit,
            |v| Ok(crate::keyframe_model::set_scalar_value(v, time, next).then_some(((), false, false, true))),
            (),
        )
    }

    pub fn ensure_visual_modifier(
        &self,
        target: &InspectorTarget,
        path: &str,
        modifier_id: uuid::Uuid,
    ) -> Result<(), String> {
        let project = self.project.borrow();
        let item = project
            .video_item(crate::timeline::video_item_address(target)?)
            .ok_or_else(|| "video item is no longer available".to_string())?;
        crate::visual_modifiers::visual_modifier_matches(item, path, modifier_id)
            .then_some(())
            .ok_or_else(|| "visual modifier is no longer available".to_string())
    }

    pub fn ensure_timeline(
        &self,
        target: &InspectorTarget,
        path: &str,
        timeline_id: uuid::Uuid,
    ) -> Result<(), String> {
        let project = self.project.borrow();
        if let Some(field) = crate::transform::TransformField::from_path(path)
            && let InspectorTarget::Item(address @ ItemAddress::Video { .. }) = target
        {
            return project
                .video_item(address)
                .filter(|item| field.timeline_id(&item.transform) == timeline_id)
                .map(|_| ())
                .ok_or_else(|| format!("inspector timeline is no longer available: {path}"));
        }
        let value = target_value(&project, target)
            .ok_or_else(|| "inspector target is no longer available".to_string())?
            .1;
        let current = value
            .pointer(path)
            .and_then(|timeline| timeline.get("id"))
            .and_then(Value::as_str)
            .and_then(|id| uuid::Uuid::parse_str(id).ok());
        (current == Some(timeline_id))
            .then_some(())
            .ok_or_else(|| format!("inspector timeline is no longer available: {path}"))
    }

    pub fn audio_modifier_expression_output(
        &self,
        target: &InspectorTarget,
        modifier_id: uuid::Uuid,
        value_id: uuid::Uuid,
    ) -> Result<InspectorExpressionOutput, String> {
        let project = self.project.borrow();
        let local_time = audio_modifier_evaluation_time(&project, &self.player_state, target)?;
        let item = project
            .audio_item(audio_item_address(target)?)
            .ok_or_else(|| "audio modifier item is no longer available".to_string())?;
        let value = item
            .modifiers
            .iter()
            .find(|m| m.id == modifier_id)
            .and_then(|m| m.effect.number(value_id))
            .ok_or_else(|| "audio modifier number is no longer available".to_string())?;
        let evaluation = shrimply_project_evaluation::VisualEvaluation::for_audio_item_local_time(
            &project, item, local_time,
        );
        let outcome = shrimply_project_evaluation::resolve_with_error(
            value,
            &evaluation,
            &mut self.expression_cache.borrow_mut(),
        );
        Ok(InspectorExpressionOutput {
            value: outcome.value,
            error: outcome.error,
        })
    }

    pub fn set_audio_modifier_keyframes_enabled(
        &self,
        target: &InspectorTarget,
        modifier_id: uuid::Uuid,
        value_id: uuid::Uuid,
        enabled: bool,
    ) -> Result<(), String> {
        let (eval, time) = {
            let project = self.project.borrow();
            (
                audio_modifier_evaluation_time(&project, &self.player_state, target)?,
                audio_modifier_time(&project, &self.player_state, target)?,
            )
        };
        self.edit_audio_modifier_number(
            target,
            modifier_id,
            value_id,
            InspectorCommit::Immediate("audio-modifier-value"),
            |value| {
                let current = value.value_at(eval);
                Ok(
                    crate::keyframe_model::set_keyframes_enabled(value, time, current, enabled)
                        .then_some(((), true, true, false)),
                )
            },
            (),
        )
    }

    pub fn set_audio_modifier_expression_enabled(
        &self,
        target: &InspectorTarget,
        modifier_id: uuid::Uuid,
        path: &str,
        enabled: bool,
        default_expression: &str,
    ) -> Result<(), String> {
        self.set_expression_enabled(
            target,
            &self.audio_modifier_path(target, modifier_id, path)?,
            enabled,
            default_expression,
            EditKind::AudioModifierStructural,
            InspectorCommit::Immediate(INSPECTOR_EDIT_COMMIT),
        )
    }

    pub fn set_audio_modifier_expression_source(
        &self,
        target: &InspectorTarget,
        id: uuid::Uuid,
        path: &str,
        source: &str,
    ) -> Result<(), String> {
        self.set_expression_source(
            target,
            &self.audio_modifier_path(target, id, path)?,
            source,
            EditKind::AudioModifierLive,
            InspectorCommit::Coalesced(INSPECTOR_EDIT_COMMIT),
        )
    }

    pub fn move_audio_modifier_keyframes(
        &self,
        target: &InspectorTarget,
        modifier_id: uuid::Uuid,
        value_id: uuid::Uuid,
        changes: &[AudioModifierKeyframeMove],
    ) -> Result<Vec<Time>, String> {
        if changes.is_empty() {
            return Ok(Vec::new());
        }
        let changes = {
            let project = self.project.borrow();
            changes
                .iter()
                .map(|c| {
                    Ok((
                        c.old_time,
                        audio_modifier_keyframe_time(&project, target, c.time)?,
                        (c.displayed_value * c.store_multiplier) as f32,
                    ))
                })
                .collect::<Result<Vec<_>, String>>()?
        };
        self.edit_audio_modifier_number(
            target,
            modifier_id,
            value_id,
            InspectorCommit::Coalesced("audio-modifier-keyframe"),
            |value| {
                if !crate::timeline_value::move_stored_scalar_keyframes(
                    value,
                    &changes,
                    crate::NumberConstraint::default(),
                ) {
                    return Err(
                        "audio keyframe move contains invalid values or stale source keys".into(),
                    );
                }
                Ok(Some((
                    changes.iter().map(|c| c.1).collect(),
                    false,
                    true,
                    true,
                )))
            },
            Vec::new(),
        )
    }

    pub fn delete_audio_modifier_keyframes(
        &self,
        target: &InspectorTarget,
        modifier_id: uuid::Uuid,
        value_id: uuid::Uuid,
        times: &[Time],
    ) -> Result<(), String> {
        self.edit_audio_modifier_number(
            target,
            modifier_id,
            value_id,
            InspectorCommit::Immediate("audio-modifier-keyframe"),
            |value| {
                if !crate::keyframe_model::edit_keyframe_selection(value, times, |value, time| {
                    Ok(crate::keyframe_model::delete_scalar_keyframe(value, time))
                })? {
                    return Ok(None);
                }
                let disabled = !matches!(value.base, TimelineBase::Keyframes(_));
                Ok(Some(((), disabled, true, true)))
            },
            (),
        )
    }

    pub fn add_audio_modifier_keyframe(
        &self,
        target: &InspectorTarget,
        modifier_id: uuid::Uuid,
        value_id: uuid::Uuid,
        time: Time,
    ) -> Result<(), String> {
        let time = audio_modifier_keyframe_time(&self.project.borrow(), target, time)?;
        self.edit_audio_modifier_number(
            target,
            modifier_id,
            value_id,
            InspectorCommit::Immediate("audio-modifier-keyframe"),
            |value| {
                Ok(
                    shrimply_property_model::timeline_value::add_curve_keyframe(
                        value,
                        time,
                        std::convert::identity,
                    )
                    .then_some(((), false, true, true)),
                )
            },
            (),
        )
    }

    pub fn set_audio_modifier_keyframe_interpolation(
        &self,
        target: &InspectorTarget,
        modifier_id: uuid::Uuid,
        value_id: uuid::Uuid,
        owner_id: uuid::Uuid,
        interpolation_index: usize,
    ) -> Result<(), String> {
        let interpolation = crate::keyframe_model::interpolation(interpolation_index)?;
        self.edit_audio_modifier_number(
            target,
            modifier_id,
            value_id,
            InspectorCommit::Immediate("audio-modifier-keyframe"),
            |value| {
                Ok(
                    crate::keyframe_model::set_interpolation(value, owner_id, interpolation)
                        .then_some(((), false, true, true)),
                )
            },
            (),
        )
    }

    pub fn copy_audio_modifier_keyframes(
        &self,
        target: &InspectorTarget,
        modifier_id: uuid::Uuid,
        value_id: uuid::Uuid,
        selected: &[Time],
    ) -> Result<usize, String> {
        let clipboard = {
            let project = self.project.borrow();
            let value = audio_modifier_number(&project, target, modifier_id, value_id)?;
            crate::keyframe_model::copy_keyframes(value, selected)
        };
        Ok(self.store_keyframe_clipboard(audio_item_address(target)?, clipboard))
    }

    pub fn paste_audio_modifier_keyframes(
        &self,
        target: &InspectorTarget,
        modifier_id: uuid::Uuid,
        value_id: uuid::Uuid,
        time: Time,
    ) -> Result<usize, String> {
        let Some((clipboard, times)) = self.prepare_keyframe_paste(
            audio_item_address(target)?,
            time,
            "audio modifier keyframes cannot be pasted at this time",
        )?
        else {
            return Ok(0);
        };
        self.edit_audio_modifier_number(
            target,
            modifier_id,
            value_id,
            InspectorCommit::Immediate("audio-modifier-keyframe"),
            |value| {
                Ok(
                    crate::keyframe_model::paste_keyframes(value, &clipboard, &times)
                        .map(|pasted| (pasted.len(), true, true, true)),
                )
            },
            0,
        )
    }

    fn audio_modifier_path(
        &self,
        target: &InspectorTarget,
        id: uuid::Uuid,
        relative_path: &str,
    ) -> Result<String, String> {
        if !relative_path.starts_with('/') {
            return Err("audio modifier path must be relative to the modifier".to_string());
        }
        let project = self.project.borrow();
        let index = project
            .audio_item(audio_item_address(target)?)
            .and_then(|item| item.modifiers.iter().position(|m| m.id == id))
            .ok_or_else(|| "audio modifier is no longer available".to_string())?;
        Ok(format!("/modifiers/{index}{relative_path}"))
    }

    pub fn reset_audio_modifier_effect(
        &self,
        target: &InspectorTarget,
        id: uuid::Uuid,
        effect: AudioModifierEffect,
    ) -> Result<(), String> {
        self.edit_audio_item(target, "reset-audio-modifier", |item| {
            let m = item
                .modifiers
                .iter_mut()
                .find(|m| m.id == id)
                .ok_or("audio modifier is no longer available")?;
            if crate::audio_modifiers::same_audio_modifier_effect(&m.effect, &effect) {
                return Ok(false);
            }
            m.effect = effect;
            Ok(true)
        })
    }

    pub fn copy_audio_modifier(
        &self,
        target: &InspectorTarget,
        id: uuid::Uuid,
        clipboard: &shrimply_property_transfer::SharedClipboard,
    ) -> Result<String, String> {
        let project = self.project.borrow();
        let modifier = project
            .audio_item(audio_item_address(target)?)
            .and_then(|item| item.modifiers.iter().find(|m| m.id == id))
            .ok_or_else(|| "audio modifier is no longer available".to_string())?;
        let name = modifier.effect.display_name().to_string();
        clipboard.borrow_mut().copy_audio_modifier(modifier);
        drop(project);
        player_state::refresh_project(
            &self.player_state,
            player_state::ProjectChange {
                inspector: true,
                ..Default::default()
            },
        );
        Ok(name)
    }

    pub fn move_audio_modifier(
        &self,
        target: &InspectorTarget,
        id: uuid::Uuid,
        offset: isize,
    ) -> Result<(), String> {
        self.edit_audio_item(target, "edit-audio-modifier-chain", |item| {
            let index = item
                .modifiers
                .iter()
                .position(|m| m.id == id)
                .ok_or("audio modifier is no longer available")?;
            let destination = index
                .checked_add_signed(offset)
                .filter(|d| *d < item.modifiers.len())
                .ok_or("audio modifier cannot be moved outside the chain")?;
            item.modifiers.swap(index, destination);
            Ok(true)
        })
    }

    pub fn remove_audio_modifier(
        &self,
        target: &InspectorTarget,
        id: uuid::Uuid,
    ) -> Result<(), String> {
        self.edit_audio_item(target, "edit-audio-modifier-chain", |item| {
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
            Ok(true)
        })
    }

    pub fn add_audio_modifier(&self, target: &InspectorTarget, kind: &str) -> Result<(), String> {
        let effect = AudioModifierEffect::CATALOG
            .iter()
            .map(|new| new())
            .find(|effect| audio_modifier_key(effect) == kind)
            .ok_or_else(|| format!("unknown audio modifier: {kind}"))?;
        self.edit_audio_item(target, "add-audio-modifier", |item| {
            item.modifiers.push(AudioModifier::new(effect));
            Ok(true)
        })
    }

    pub fn can_paste_audio_modifiers(
        &self,
        target: &InspectorTarget,
        clipboard: &shrimply_property_transfer::SharedClipboard,
    ) -> bool {
        let Ok(address) = audio_item_address(target) else {
            return false;
        };
        clipboard
            .borrow()
            .can_append_modifiers(&self.project.borrow(), std::slice::from_ref(address))
    }

    pub fn paste_audio_modifiers(
        &self,
        target: &InspectorTarget,
        clipboard: &shrimply_property_transfer::SharedClipboard,
    ) -> Result<usize, String> {
        let address = audio_item_address(target)?.clone();
        let mut project = self.project.borrow_mut();
        let result = clipboard
            .borrow()
            .append_modifiers(&mut project, std::slice::from_ref(&address));
        if !result.changed {
            return Ok(0);
        }
        shrimply_project_document::project::commit_edit(&project, "paste-item-modifiers");
        drop(project);
        player_state::refresh_project(
            &self.player_state,
            player_state::ProjectChange {
                audio: result.audio,
                audio_waveforms: result.audio_waveforms,
                inspector: true,
                ..Default::default()
            },
        );
        Ok(result.modifiers_added)
    }

    pub fn set_audio_cache_preset(
        &self,
        target: &InspectorTarget,
        id: uuid::Uuid,
        preset: &str,
    ) -> Result<(), String> {
        let mut project = self.project.borrow_mut();
        let cache = project
            .audio_item_mut(audio_item_address(target)?)
            .and_then(|item| item.modifiers.iter_mut().find(|m| m.id == id))
            .and_then(|m| match &mut m.effect {
                AudioModifierEffect::Cache(cache) => Some(cache),
                _ => None,
            })
            .ok_or_else(|| "audio cache modifier is no longer available".to_string())?;
        let preset = crate::AudioCachePreset::from_key(preset)
            .ok_or_else(|| format!("unknown audio cache preset: {preset}"))?;
        if !preset.apply(cache) {
            return Ok(());
        }
        shrimply_project_document::project::commit_edit(&project, "audio-cache-format");
        drop(project);
        player_state::refresh_project(
            &self.player_state,
            player_state::ProjectChange {
                inspector: true,
                ..Default::default()
            },
        );
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn toggle_audio_cache(
        &self,
        target: &InspectorTarget,
        id: uuid::Uuid,
    ) -> Result<(), String> {
        if matches!(audio_cache_status(id), AudioCacheStatus::Baking { .. }) {
            shrimply_audio_engine::modifier_cache::invalidate(id)?;
        } else {
            shrimply_audio_engine::modifier_cache::bake(
                self.project.borrow().clone(),
                audio_item_address(target)?.clone(),
                id,
            )?;
        }
        self.audio_cache_transitions.borrow_mut().observe(
            target.clone(),
            id,
            audio_cache_status(id),
        );
        self.refresh_audio_cache();
        Ok(())
    }

    pub fn refresh_audio_cache(&self) {
        self.refresh_audio_modifier(true, true, false);
    }

    fn edit_audio_item(
        &self,
        target: &InspectorTarget,
        commit: &str,
        edit: impl FnOnce(&mut shrimply_project_document::project::AudioItem) -> Result<bool, String>,
    ) -> Result<(), String> {
        let mut project = self.project.borrow_mut();
        let item = project
            .audio_item_mut(audio_item_address(target)?)
            .ok_or_else(|| "audio item is no longer available".to_string())?;
        if !edit(item)? {
            return Ok(());
        }
        shrimply_project_document::project::commit_edit(&project, commit);
        drop(project);
        self.refresh_audio_cache();
        Ok(())
    }

    fn refresh_audio_modifier(&self, inspector: bool, audio_waveforms: bool, live_preview: bool) {
        player_state::refresh_project(
            &self.player_state,
            player_state::ProjectChange {
                audio: true,
                audio_waveforms,
                inspector,
                live_preview,
                ..Default::default()
            },
        );
    }
}
