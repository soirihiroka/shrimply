use serde_json::Value;
use shrimply_audio_modifiers::{AudioModifier, AudioModifierEffect};
use shrimply_editor_state::playback_state::ProjectChange;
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
                .is_some_and(|i| i.beat_detection && shrimply_audio_engine::beat::is_loading(i.id))
        })
    }

    pub(crate) fn ensure_modifier(
        &self,
        target: &InspectorTarget,
        path: &str,
        modifier_id: uuid::Uuid,
    ) -> Result<(), String> {
        let project = self.project.borrow();
        let idx = path
            .strip_prefix("/modifiers/")
            .and_then(|r| r.split_once('/'))
            .and_then(|(i, _)| i.parse::<usize>().ok());
        let ok = idx.is_some_and(|n| match target {
            InspectorTarget::Item(a @ ItemAddress::Video { .. }) => project
                .video_item(a)
                .and_then(|i| i.modifiers.get(n))
                .is_some_and(|m| m.id == modifier_id),
            InspectorTarget::Item(a @ ItemAddress::Audio { .. }) => project
                .audio_item(a)
                .and_then(|i| i.modifiers.get(n))
                .is_some_and(|m| m.id == modifier_id),
            _ => false,
        });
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
        if let InspectorTarget::Item(a @ ItemAddress::Video { .. }) = target
            && let Some(item) = project.video_item(a)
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
            .and_then(|t| t.get("id"))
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
                let i = item
                    .modifiers
                    .iter()
                    .position(|m| m.id == id)
                    .ok_or("audio modifier is no longer available")?;
                let dest = i
                    .checked_add_signed(offset)
                    .filter(|&d| d < item.modifiers.len())
                    .ok_or("audio modifier cannot be moved outside the chain")?;
                item.modifiers.swap(i, dest);
                true
            }
            ModifierOp::Remove(id) => {
                let i = item
                    .modifiers
                    .iter()
                    .position(|m| m.id == id)
                    .ok_or("audio modifier is no longer available")?;
                #[cfg(not(target_arch = "wasm32"))]
                if matches!(item.modifiers[i].effect, AudioModifierEffect::Cache(_)) {
                    shrimply_audio_engine::modifier_cache::invalidate(id)?;
                }
                item.modifiers.remove(i);
                true
            }
        };
        if changed {
            shrimply_project_document::project::commit_edit(&project, commit);
            drop(project);
            self.refresh(ProjectChange {
                audio: true,
                audio_waveforms: true,
                inspector: true,
                ..Default::default()
            });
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
            InspectorTarget::Item(a @ ItemAddress::Audio { .. }) => {
                let m = project
                    .audio_item(a)
                    .and_then(|i| i.modifiers.iter().find(|m| m.id == id))
                    .ok_or("audio modifier is no longer available")?;
                self.property_clipboard.borrow_mut().copy_audio_modifier(m);
                m.effect.display_name().to_string()
            }
            InspectorTarget::Item(a @ ItemAddress::Video { .. }) => {
                let m = project
                    .video_item(a)
                    .and_then(|i| i.modifiers.iter().find(|m| m.id == id))
                    .ok_or("visual modifier is no longer available")?;
                self.property_clipboard.borrow_mut().copy_visual_modifier(m);
                m.effect.display_name().to_string()
            }
            _ => return Err("modifier copy requires an audio or video item".into()),
        };
        drop(project);
        self.refresh_inspector();
        Ok(name)
    }

    pub(crate) fn can_paste_modifiers(&self, target: &InspectorTarget) -> bool {
        let InspectorTarget::Item(a @ (ItemAddress::Audio { .. } | ItemAddress::Video { .. })) =
            target
        else {
            return false;
        };
        self.property_clipboard
            .borrow()
            .can_append_modifiers(&self.project.borrow(), std::slice::from_ref(a))
    }

    pub(crate) fn paste_modifiers(&self, target: &InspectorTarget) -> Result<usize, String> {
        let InspectorTarget::Item(a @ (ItemAddress::Audio { .. } | ItemAddress::Video { .. })) =
            target
        else {
            return Err("modifier paste requires an audio or video item".into());
        };
        let mut project = self.project.borrow_mut();
        let result = self
            .property_clipboard
            .borrow()
            .append_modifiers(&mut project, std::slice::from_ref(a));
        if !result.changed {
            return Ok(0);
        }
        shrimply_project_document::project::commit_edit(&project, "paste-item-modifiers");
        drop(project);
        self.refresh(ProjectChange {
            audio: result.audio,
            audio_waveforms: result.audio_waveforms,
            video: result.video,
            inspector: true,
            ..Default::default()
        });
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

#[derive(Clone, Copy, Debug, Default)]
pub struct ParametricEqBandEdit {
    pub freq_hz: Option<f32>,
    pub gain_db: Option<f32>,
    pub q: Option<f32>,
}

impl crate::InspectorController {
    pub fn set_parametric_eq_band(
        &self,
        target: &InspectorTarget,
        modifier_id: uuid::Uuid,
        band: usize,
        values: ParametricEqBandEdit,
        commit: crate::InspectorCommit<'_>,
    ) -> Result<[f32; 14], String> {
        use shrimply_property_model::timeline_value::{
            CurveEditPolicy, CurveKeyframeInsert, edit_curve_value,
        };
        let InspectorTarget::Item(address) = target else {
            return Err("Select an audio clip to edit EQ".into());
        };
        let playhead = shrimply_editor_state::playback_state::current_time(&self.playback_state);
        let policy = CurveEditPolicy {
            unchanged_keyframe_is_noop: true,
            insert: CurveKeyframeInsert::Default,
        };
        let mut project = self.project.borrow_mut();
        let t = project
            .keyframe_time(address, playhead)
            .unwrap_or(shrimply_project_document::project::Time::ZERO);
        let item = project
            .audio_item_mut(address)
            .ok_or("Audio clip is no longer available")?;
        let modifier = item
            .modifiers
            .iter_mut()
            .find(|m| m.id == modifier_id)
            .ok_or("Parametric EQ modifier is no longer available")?;
        let AudioModifierEffect::ParametricEq(eq) = &mut modifier.effect else {
            return Err("Selected modifier is not Parametric EQ".into());
        };
        let edit = |tv: &mut shrimply_property_model::timeline_value::TimelineValue<f32>,
                    val: Option<f32>,
                    min: f32,
                    max: f32| {
            if let Some(v) = val {
                let clamped = v.clamp(min, max);
                edit_curve_value(tv, t, clamped, |a, b| (a - b).abs() < 1e-4, policy);
            }
        };
        match band {
            0 => {
                edit(&mut eq.hp_freq_hz, values.freq_hz, 20.0, 2_000.0);
                edit(&mut eq.hp_q, values.q, 0.5, 4.0);
            }
            1 => {
                edit(&mut eq.low_freq_hz, values.freq_hz, 30.0, 500.0);
                edit(&mut eq.low_gain_db, values.gain_db, -24.0, 24.0);
                edit(&mut eq.low_q, values.q, 0.3, 4.0);
            }
            2 => {
                edit(&mut eq.low_mid_freq_hz, values.freq_hz, 100.0, 3_000.0);
                edit(&mut eq.low_mid_gain_db, values.gain_db, -24.0, 24.0);
                edit(&mut eq.low_mid_q, values.q, 0.3, 10.0);
            }
            3 => {
                edit(&mut eq.high_mid_freq_hz, values.freq_hz, 500.0, 10_000.0);
                edit(&mut eq.high_mid_gain_db, values.gain_db, -24.0, 24.0);
                edit(&mut eq.high_mid_q, values.q, 0.3, 10.0);
            }
            4 => {
                edit(&mut eq.high_freq_hz, values.freq_hz, 2_000.0, 20_000.0);
                edit(&mut eq.high_gain_db, values.gain_db, -24.0, 24.0);
                edit(&mut eq.high_q, values.q, 0.3, 4.0);
            }
            _ => return Err("Invalid EQ band".into()),
        }
        let snapshot = [
            eq.hp_freq_hz.value_at(t),
            eq.hp_q.value_at(t),
            eq.low_freq_hz.value_at(t),
            eq.low_gain_db.value_at(t),
            eq.low_q.value_at(t),
            eq.low_mid_freq_hz.value_at(t),
            eq.low_mid_gain_db.value_at(t),
            eq.low_mid_q.value_at(t),
            eq.high_mid_freq_hz.value_at(t),
            eq.high_mid_gain_db.value_at(t),
            eq.high_mid_q.value_at(t),
            eq.high_freq_hz.value_at(t),
            eq.high_gain_db.value_at(t),
            eq.high_q.value_at(t),
        ];
        let deferred = matches!(commit, crate::InspectorCommit::Deferred);
        crate::model::commit_project(&project, commit);
        drop(project);
        self.refresh(ProjectChange {
            audio: true,
            audio_waveforms: !deferred,
            inspector: !deferred,
            ..Default::default()
        });
        Ok(snapshot)
    }

    pub fn reset_parametric_eq_band(
        &self,
        target: &InspectorTarget,
        modifier_id: uuid::Uuid,
        band: usize,
    ) -> Result<(), String> {
        let (f, g, q) = match band {
            0 => (Some(20.0), None, Some(0.707)),
            1 => (Some(100.0), Some(0.0), Some(0.707)),
            2 => (Some(500.0), Some(0.0), Some(1.0)),
            3 => (Some(2_500.0), Some(0.0), Some(1.0)),
            4 => (Some(10_000.0), Some(0.0), Some(0.707)),
            _ => return Err("Invalid EQ band".into()),
        };
        self.set_parametric_eq_band(
            target,
            modifier_id,
            band,
            ParametricEqBandEdit {
                freq_hz: f,
                gain_db: g,
                q,
            },
            crate::InspectorCommit::Immediate("reset-parametric-eq-band"),
        )?;
        Ok(())
    }

    pub fn prepare_loudness_snapshot(
        &self,
        target: &InspectorTarget,
        modifier_id: uuid::Uuid,
    ) -> Result<(shrimply_project_document::project::Project, usize), String> {
        use shrimply_project_document::project::{AudioTrack, Time};
        let InspectorTarget::Item(address) = target else {
            return Err("Select an audio clip to measure loudness".into());
        };
        let project = self.project.borrow();
        let item = project
            .audio_item(address)
            .ok_or("Audio clip is no longer available")?;
        let index = item
            .modifiers
            .iter()
            .position(|m| m.id == modifier_id)
            .ok_or("Loudness modifier is no longer available")?;
        let duration = item.end.saturating_sub(item.start);
        if duration == Time::ZERO {
            return Err("Cannot measure loudness of an empty clip".into());
        }
        let mut isolated = project.clone();
        let mut clip = item.clone();
        clip.enabled = true;
        clip.start = Time::ZERO;
        clip.end = duration;
        clip.modifiers.truncate(index);
        clip.transitions = Default::default();
        isolated.caption_tracks.clear();
        isolated.video_tracks.clear();
        isolated.audio_tracks = vec![AudioTrack {
            items: vec![clip].into(),
            ..Default::default()
        }];
        Ok((isolated, index))
    }

    pub fn apply_measured_loudness(
        &self,
        target: &InspectorTarget,
        modifier_id: uuid::Uuid,
        index: usize,
        lufs: f32,
    ) -> Result<(), String> {
        use shrimply_property_model::timeline_value::TimelineBase;
        let InspectorTarget::Item(address) = target else {
            return Err("Select an audio clip to measure loudness".into());
        };
        let clamped = ((lufs * 10.0).round() / 10.0).clamp(-70.0, 0.0);
        let mut project = self.project.borrow_mut();
        let item = project
            .audio_item_mut(address)
            .ok_or("Audio clip is no longer available")?;
        let modifier = item
            .modifiers
            .get_mut(index)
            .filter(|m| m.id == modifier_id)
            .ok_or("Loudness modifier is no longer available")?;
        let AudioModifierEffect::LoudnessNormalize(norm) = &mut modifier.effect else {
            return Err("Selected modifier is not Loudness Normalize".into());
        };
        norm.measured_lufs.base = TimelineBase::Const(clamped);
        norm.measured_lufs.expression = None;
        shrimply_project_document::project::commit_edit(&project, "measure-audio-loudness");
        drop(project);
        self.refresh(ProjectChange {
            audio: true,
            audio_waveforms: true,
            inspector: true,
            ..Default::default()
        });
        Ok(())
    }

    pub(crate) fn measure_audio_loudness(
        &self,
        target: &InspectorTarget,
        modifier_id: uuid::Uuid,
    ) -> Result<(), String> {
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (target, modifier_id);
            Err("Use the browser loudness measurement task on web".into())
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let (snapshot, index) = self.prepare_loudness_snapshot(target, modifier_id)?;
            const SAMPLE_RATE: u32 = 48_000;
            let samples = shrimply_audio_engine::streaming::mix_project_offline(
                &snapshot,
                SAMPLE_RATE,
                |_, _| true,
            )?;
            let lufs = panko_media::audio::integrated_loudness_lufs(&samples, SAMPLE_RATE)
                .ok_or("Clip is silent (below -70 LUFS)")?;
            self.apply_measured_loudness(target, modifier_id, index, lufs)
        }
    }
}
