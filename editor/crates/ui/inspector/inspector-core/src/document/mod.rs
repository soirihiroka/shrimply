mod controls;

pub mod graph;
mod layered;

use serde_json::Value;
use shrimply_editor_state::player_state::{self, PlayerEvent, PositionChange};
use shrimply_project_document::project::{ItemAddress, Time};
use shrimply_property_model::timeline_value::{
    CurveEditPolicy, CurveKeyframeInsert, TimelineBool, edit_curve_value,
};
use shrimply_timeline_edit::selection_state;
use std::rc::Rc;

use crate::model::{EditKind, INSPECTOR_EDIT_COMMIT, ModifierOp, default_commit};
use crate::{ControlKind, InspectorCommit, InspectorControl, InspectorTarget};

#[derive(Clone, Debug, PartialEq)]
pub enum BasicInspectorAction {
    ResetExpressionInputs(Vec<uuid::Uuid>),
    ResetFields {
        values: Vec<(String, Value)>,
    },
    ResetVideo(crate::VideoReset),
    ResetManim(crate::manim_parameters::ManimReset),
    ResetManimParameters(crate::manim_parameters::ManimParametersReset),
    SetBoolean {
        path: String,
        value: bool,
    },
    SetModifierEnabled {
        id: uuid::Uuid,
        enabled: bool,
    },
    ResetModifier {
        id: uuid::Uuid,
    },
    MoveModifier {
        id: uuid::Uuid,
        offset: isize,
    },
    RemoveModifier {
        id: uuid::Uuid,
    },
    SetAlphaMask {
        target: shrimply_project_document::project::VisualAlphaMaskTarget,
        enabled: bool,
    },
    ReloadAsset {
        asset: String,
        kind: crate::video::ReloadKind,
    },
    Live(crate::InspectorControlAction),
    CopyModifier {
        id: uuid::Uuid,
    },
    ClearKeyframes {
        modifier_id: Option<uuid::Uuid>,
    },
    ResetTransformAtPlayhead,
    SaveModifierPreset {
        id: uuid::Uuid,
    },
    SaveTransformPreset,
}

#[derive(Clone, Debug, PartialEq)]
pub enum InspectorToggleAction {
    AlphaMask(shrimply_project_document::project::VisualAlphaMaskTarget),
}

impl InspectorToggleAction {
    pub fn action(&self, enabled: bool) -> BasicInspectorAction {
        match self {
            Self::AlphaMask(target) => BasicInspectorAction::SetAlphaMask {
                target: *target,
                enabled,
            },
        }
    }
}

impl crate::InspectorController {
    pub fn connect_document_refresh(
        &self,
        label: &'static str,
        refresh_on_seek: bool,
        host_alive: impl Fn() -> bool + Clone + 'static,
        refresh: impl Fn() + Clone + 'static,
    ) {
        let scope = Rc::downgrade(&self.media_metadata);
        let alive = move || scope.strong_count() != 0 && host_alive();
        selection_state::connect_while_alive_named(
            &self.selection_state,
            label,
            alive.clone(),
            refresh.clone(),
        );
        player_state::connect_while_alive_named(&self.player_state, label, alive, move |event| {
            if matches!(event, PlayerEvent::Project(change) if change.inspector)
                || (refresh_on_seek
                    && matches!(event, PlayerEvent::State(change)
                        if matches!(change.position, Some(PositionChange::Seek | PositionChange::Step))))
            {
                refresh();
            }
        });
    }

    pub fn poll_document_dependencies(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let fonts_ready = self
                .project_fonts
                .borrow()
                .as_ref()
                .is_some_and(crate::font_cache::ProjectFontActivation::finished);
            if fonts_ready {
                self.project_fonts.take();
                self.refresh_video();
            }
            let pdf = crate::video::pdf::poll_pages();
            if pdf {
                self.normalize_pdf_page(&self.target())
                    .expect("PDF page normalization must succeed");
            }
            let mut changed = fonts_ready
                | pdf
                | self.poll_ebi_parameters()
                | crate::video::blender::poll_metadata()
                | crate::manim_parameters::poll_scenes()
                | self.poll_metadata()
                | self.visual_sources.borrow_mut().poll()
                | self.voice_models.borrow_mut().poll()
                | self.camera_models.borrow_mut().poll();
            let rev = shrimply_resource_pipeline::process::revision();
            if self.last_process_revision.replace(rev) != rev {
                changed |= self.poll_camera_analysis()
                    | self.poll_sam2_analysis()
                    | self.poll_transparent_fill_analysis()
                    | self.poll_caches();
            }
            changed |= self.poll_tts() | self.poll_video_generation();
            let loading = self.audio_beat_detection_loading(&self.target());
            self.beat_detection_loading.replace(loading) != loading || changed
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.poll_tts() | self.poll_ebi_parameters()
        }
    }

    pub fn poll_metadata(&self) -> bool {
        self.media_metadata.borrow_mut().poll()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn document_metadata(
        &self,
        media: Option<&crate::InspectorMedia>,
        format_date: fn(i64) -> Option<String>,
    ) -> Option<crate::info::metadata::MetadataState> {
        self.media_metadata.borrow_mut().request(media, format_date)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn populate_voice_model_control(
        &self,
        servers: &[String],
        recent_items: &[String],
        recent_servers: &[String],
        control: &mut InspectorControl,
    ) {
        self.voice_models
            .borrow_mut()
            .populate(servers, recent_items, recent_servers, control);
    }

    pub(crate) fn record_compute_usage(&self, qualified_id: &str) {
        if let Some(store) = &self.preferences {
            shrimply_editor_state::preferences::record_compute_usage(store, qualified_id);
        }
    }

    pub fn property_clipboard(&self) -> shrimply_property_transfer::SharedClipboard {
        self.property_clipboard.clone()
    }

    pub fn add_control_modifier(
        &self,
        target: &InspectorTarget,
        kind: ControlKind,
        value: &str,
    ) -> Result<(), String> {
        if kind != ControlKind::ModifierMenu {
            return Err("control is not a modifier menu".into());
        }
        if value == "__paste__" {
            return self.paste_modifiers(target).map(|_| ());
        }
        if let Some(id_str) = value.strip_prefix("__preset__:") {
            let id = uuid::Uuid::parse_str(id_str).map_err(|_| "Invalid preset identifier")?;
            return self.apply_effect_preset(target, id);
        }
        self.edit_modifier(target, ModifierOp::Add(value))
    }

    pub fn apply_basic_action(
        &self,
        target: &InspectorTarget,
        action: &BasicInspectorAction,
    ) -> Result<Option<String>, String> {
        use BasicInspectorAction::*;
        match action {
            CopyModifier { id } => {
                let name = self.copy_modifier(target, *id)?;
                return Ok(Some(shrimply_i18n::text_args(
                    "%{name} copied",
                    &[("name", name)],
                )));
            }
            ClearKeyframes { modifier_id } => {
                return Ok(self
                    .clear_card_keyframes(target, *modifier_id)?
                    .then(|| shrimply_i18n::text("Keyframes cleared").into_owned()));
            }
            ResetTransformAtPlayhead => {
                self.reset_transform_at_playhead(target)?;
                return Ok(None);
            }
            SaveModifierPreset { id } => {
                let name = self.save_modifier_preset(target, *id)?;
                return Ok(Some(shrimply_i18n::text_args(
                    "Saved preset: %{name}",
                    &[("name", name)],
                )));
            }
            SaveTransformPreset => {
                let name = self.save_transform_preset(target)?;
                return Ok(Some(shrimply_i18n::text_args(
                    "Saved preset: %{name}",
                    &[("name", name)],
                )));
            }
            SetModifierEnabled { id, enabled } => self.edit_modifier(
                target,
                ModifierOp::SetEnabled {
                    id: *id,
                    enabled: *enabled,
                },
            ),
            ResetModifier { id } => self.edit_modifier(target, ModifierOp::Reset(*id)),
            MoveModifier { id, offset } => self.edit_modifier(
                target,
                ModifierOp::Move {
                    id: *id,
                    offset: *offset,
                },
            ),
            RemoveModifier { id } => self.edit_modifier(target, ModifierOp::Remove(*id)),
            SetAlphaMask {
                target: mask,
                enabled,
            } => self.set_alpha_mask_enabled(target, *mask, *enabled),
            #[cfg(target_arch = "wasm32")]
            ReloadAsset { .. } => Err("Reload requires access to the original source".into()),
            #[cfg(not(target_arch = "wasm32"))]
            ReloadAsset { asset, kind } => crate::video::reload_asset(asset, *kind),
            Live(action) => self
                .activate_live_action(target, *action)
                .expect("live card actions must be handled"),
            ResetFields { values } => self.set_values(target, values),
            ResetVideo(reset) => self.reset_video(target, reset),
            ResetManim(reset) => self.reset_manim(target, reset),
            ResetExpressionInputs(ids) => self.reset_expression_inputs(target, ids),
            ResetManimParameters(reset) => self.reset_manim_parameters(target, reset),
            SetBoolean { path, value } => self.set_value(target, path, Value::Bool(*value)),
        }
        .map(|()| None)
    }

    pub fn set_basic_control_value(
        &self,
        target: &InspectorTarget,
        control: &InspectorControl,
        value: &str,
    ) -> Result<(), String> {
        if control.speech.is_some() {
            return self.apply_speech_control(target, control, crate::tts::Change::Value(value));
        }
        if crate::live::automation_id(&control.path).is_some() {
            let edit = if control.kind == ControlKind::LayeredBoolean {
                crate::live::AutomationEdit::Boolean(
                    value.parse().map_err(|_| "Invalid device value")?,
                )
            } else {
                let n = value.parse::<f32>().map_err(|_| "Invalid device value")?;
                if !n.is_finite() {
                    return Err("Device value must be finite".into());
                }
                crate::live::AutomationEdit::Number(n)
            };
            return self
                .edit_live_automation(target, control, edit)
                .expect("Live device value has an automation path");
        }
        self.ensure_control_timeline(target, control)?;
        if control.kind == ControlKind::LayeredNumber
            && control.path == crate::transform::ROTATION_PATH
            && let Some(id) = control.timeline_id
        {
            let number = value
                .parse::<f64>()
                .map_err(|_| format!("invalid numeric inspector value: {value}"))?;
            return self.set_transform_rotation_value(
                target,
                id,
                control.store_number(number),
                control_commit(control),
            );
        }
        match control.action {
            Some(crate::InspectorControlAction::SetSam2Model { modifier_id }) => {
                return self.set_sam2_model(
                    target,
                    modifier_id,
                    crate::present::parse_enum(value, "SAM2 model")?,
                );
            }
            Some(crate::InspectorControlAction::SetSam2Server { modifier_id }) => {
                return self.set_sam2_server(
                    target,
                    modifier_id,
                    (!value.trim().is_empty()).then(|| value.to_owned()),
                );
            }
            Some(crate::InspectorControlAction::SetSam2PointLabel {
                modifier_id,
                point_id,
            }) => {
                return self.set_sam2_point_label(
                    target,
                    modifier_id,
                    point_id,
                    crate::present::parse_enum(value, "SAM2 point type")?,
                );
            }
            _ => {}
        }
        if control.kind == ControlKind::CacheFormat
            && let Some(id) = control.target_id
        {
            return self.set_cache_format(target, id, value);
        }
        match control.kind {
            ControlKind::OptionalSelector => {
                self.set_optional_field(target, &control.path, (!value.is_empty()).then_some(value))
            }
            ControlKind::OptionalNumberSelector => self.set_optional_number_field(
                target,
                &control.path,
                (!value.is_empty()).then_some(value),
            ),
            ControlKind::LayeredNumber => {
                let stored = control.store_number(
                    value
                        .parse::<f64>()
                        .map_err(|_| format!("invalid numeric inspector value: {value}"))?,
                );
                let json =
                    if control.scalar_storage == crate::section::ScalarStorage::UnsignedInteger {
                        if !stored.is_finite()
                            || stored.fract() != 0.0
                            || !(0.0..=f64::from(u32::MAX)).contains(&stored)
                        {
                            return Err("invalid unsigned integer timeline value".into());
                        }
                        Value::from(stored as u32)
                    } else {
                        serde_json::Number::from_f64(stored)
                            .map(Value::Number)
                            .ok_or("timeline value must be finite")?
                    };
                self.set_timeline_base_with_commit(
                    target,
                    &control.path,
                    json,
                    control_commit(control),
                )
            }
            ControlKind::LayeredText => self.edit_json_timeline::<String>(
                target,
                &control.path,
                EditKind::Live,
                control_commit(control),
                |v, rt| {
                    let time = rt
                        .keyframe_playhead
                        .ok_or("text keyframe time is no longer available")?;
                    Ok(crate::timeline::edit_text_value(
                        v,
                        time,
                        value.into(),
                        rt.frame_step,
                    ))
                },
            ),
            ControlKind::LayeredBoolean => {
                let next: bool = value
                    .parse()
                    .map_err(|_| format!("invalid boolean inspector value: {value}"))?;
                self.edit_json_timeline::<TimelineBool>(
                    target,
                    &control.path,
                    EditKind::Live,
                    InspectorCommit::Coalesced(INSPECTOR_EDIT_COMMIT),
                    |v, rt| {
                        let time = rt
                            .keyframe_playhead
                            .ok_or("boolean keyframe time is no longer available")?;
                        Ok(crate::keyframe_model::set_discrete_value(
                            v,
                            time,
                            next.into(),
                            rt.frame_step,
                        ))
                    },
                )
            }
            ControlKind::LayeredSelector => self.set_timeline_base_with_commit(
                target,
                &control.path,
                Value::String(value.into()),
                control_commit(control),
            ),
            ControlKind::Number => {
                let stored = control.store_number(
                    value
                        .parse::<f64>()
                        .map_err(|_| format!("invalid numeric inspector value: {value}"))?,
                );
                let text = if control.integer {
                    (stored.round() as i64).to_string()
                } else {
                    stored.to_string()
                };
                self.set_basic_regular_value(target, control, &text)
            }
            _ => self.set_basic_regular_value(target, control, value),
        }
    }

    pub fn set_basic_control_components(
        &self,
        target: &InspectorTarget,
        control: &InspectorControl,
        values: &[f64],
    ) -> Result<(), String> {
        self.ensure_control_timeline(target, control)?;
        let expected = match control.kind {
            ControlKind::Vector2 | ControlKind::LayeredVector2 => 2,
            ControlKind::Vector3 | ControlKind::LayeredVector3 => 3,
            ControlKind::Color | ControlKind::LayeredColor => 4,
            _ => return Err("inspector control does not have numeric components".into()),
        };
        if values.len() != expected || values.iter().any(|v| !v.is_finite()) {
            return Err(format!(
                "inspector control requires {expected} finite components"
            ));
        }
        if matches!(control.kind, ControlKind::Color | ControlKind::LayeredColor) {
            if values.iter().any(|v| !(0.0..=255.0).contains(v)) {
                return Err("color channels must be between 0 and 255".into());
            }
            let color = shrimply_property_model::Color::new(
                values[0] as u8,
                values[1] as u8,
                values[2] as u8,
                values[3] as u8,
            );
            if control.kind == ControlKind::LayeredColor {
                return self.edit_json_timeline::<shrimply_property_model::Color<u8>>(
                    target,
                    &control.path,
                    EditKind::Live,
                    control_commit(control),
                    |v, rt| {
                        let time = rt
                            .keyframe_playhead
                            .ok_or("color keyframe time is no longer available")?;
                        Ok(edit_curve_value(
                            v,
                            time,
                            color,
                            PartialEq::eq,
                            CurveEditPolicy {
                                unchanged_keyframe_is_noop: true,
                                insert: if v.value_at(rt.local_time.unwrap_or(Time::ZERO)) == color
                                {
                                    CurveKeyframeInsert::Skip
                                } else {
                                    CurveKeyframeInsert::Default
                                },
                            },
                        ))
                    },
                );
            }
            if (matches!(target, InspectorTarget::Item(ItemAddress::Video { .. }))
                || control.path.starts_with(crate::signals::INPUT))
                && !control.commit_name.is_empty()
            {
                if let Some(result) =
                    self.set_ebi_color(target, &control.path, color, &control.commit_name)
                {
                    return result;
                }
                #[cfg(not(target_arch = "wasm32"))]
                if let Some(result) =
                    self.set_svg_color(target, &control.path, color)
                        .or_else(|| {
                            self.set_manim_color(target, &control.path, color, &control.commit_name)
                        })
                {
                    return result;
                }
            }
        }
        let m = control.store_multiplier;
        if let Some(crate::InspectorControlAction::SetSam2PointPosition {
            modifier_id,
            point_id,
        }) = control.action
        {
            return self.set_sam2_point_position(
                target,
                modifier_id,
                point_id,
                values[0] * m,
                values[1] * m,
            );
        }
        match control.kind {
            ControlKind::LayeredVector2 => {
                return self.set_vector2_value(
                    target,
                    &control.path,
                    values[0] * m,
                    values[1] * m,
                    control_commit(control),
                );
            }
            ControlKind::LayeredVector3 => {
                return self.set_vector3_value(
                    target,
                    &control.path,
                    values[0] * m,
                    values[1] * m,
                    values[2] * m,
                    control_commit(control),
                );
            }
            _ => {}
        }
        let encoded: Vec<_> = values
            .iter()
            .enumerate()
            .map(|(i, &v)| {
                (
                    i,
                    if control.kind == ControlKind::Color {
                        (v as u8).to_string()
                    } else {
                        (v * m).to_string()
                    },
                )
            })
            .collect();
        let (kind, commit) = if control.commit_name.is_empty() {
            (
                EditKind::Live,
                InspectorCommit::Coalesced(INSPECTOR_EDIT_COMMIT),
            )
        } else if control.commit_immediately {
            (
                EditKind::Structural,
                InspectorCommit::Immediate(&control.commit_name),
            )
        } else if matches!(target, InspectorTarget::Transition { .. }) {
            (EditKind::Live, InspectorCommit::Deferred)
        } else {
            (
                EditKind::Live,
                InspectorCommit::Coalesced(&control.commit_name),
            )
        };
        self.set_components_with_commit(target, &control.path, &encoded, kind, commit)
    }

    pub fn set_basic_control_fraction(
        &self,
        target: &InspectorTarget,
        control: &InspectorControl,
        value: panko_core::Fraction,
    ) -> Result<(), String> {
        self.ensure_control_timeline(target, control)?;
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(r) = self.set_video_generation_field(target, &control.path, &value.to_string())
        {
            return r;
        }
        if (matches!(target, InspectorTarget::Item(ItemAddress::Video { .. }))
            || control.path.starts_with(crate::signals::INPUT))
            && !control.commit_name.is_empty()
        {
            self.set_video_fraction(target, &control.path, value, &control.commit_name)
        } else {
            self.set_fraction(target, &control.path, value)
        }
    }

    pub fn commit_basic_control(
        &self,
        target: &InspectorTarget,
        control: &InspectorControl,
    ) -> Result<(), String> {
        if control.speech.is_some() {
            return if matches!(control.kind, ControlKind::Text | ControlKind::MultilineText) {
                self.finish_live_inspector_edit(target)
            } else {
                self.finish_live_edit();
                Ok(())
            };
        }
        let deferred_caption_text =
            matches!(target, InspectorTarget::Item(ItemAddress::Caption { .. }))
                && control.kind == ControlKind::MultilineText
                && !control.commit_name.is_empty();
        if control_commit(control) == InspectorCommit::Deferred
            || deferred_caption_text
            || (matches!(
                target,
                InspectorTarget::Transition { .. }
                    | InspectorTarget::Item(ItemAddress::Video { .. })
            ) && !control.commit_name.is_empty()
                && !control.commit_immediately
                && !matches!(
                    control.kind,
                    ControlKind::LayeredBoolean
                        | ControlKind::LayeredSelector
                        | ControlKind::LayeredText
                        | ControlKind::LayeredDrawing
                        | ControlKind::LayeredColor
                ))
        {
            return self.commit_target_edit(target, &control.commit_name);
        }
        if matches!(
            control.kind,
            ControlKind::LayeredNumber
                | ControlKind::LayeredBoolean
                | ControlKind::LayeredSelector
                | ControlKind::LayeredVector2
                | ControlKind::LayeredVector3
                | ControlKind::LayeredText
                | ControlKind::LayeredDrawing
        ) {
            self.finish_live_inspector_edit(target)
        } else {
            self.finish_live_edit();
            Ok(())
        }
    }

    fn set_basic_regular_value(
        &self,
        target: &InspectorTarget,
        control: &InspectorControl,
        value: &str,
    ) -> Result<(), String> {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(r) = self.set_video_generation_field(target, &control.path, value) {
            return r;
        }
        if let Some(path) = control.path.strip_prefix(crate::signals::LINK) {
            if !control.values.iter().any(|choice| choice == value) {
                return Err("Invalid signal source".into());
            }
            return self.connect_signal(target, path, value);
        }
        if control.path.starts_with(crate::signals::INPUT)
            && let Some(result) =
                self.set_ebi_text(target, &control.path, value, &control.commit_name)
        {
            return result;
        }
        let named = !control.commit_name.is_empty();
        match target {
            InspectorTarget::Transition { .. } if named => self.set_transition_field(
                target,
                &control.path,
                value,
                &control.commit_name,
                control.commit_immediately,
            ),
            InspectorTarget::Item(ItemAddress::Video { .. }) if named => self.set_video_field(
                target,
                &control.path,
                value,
                &control.commit_name,
                control.commit_immediately,
            ),
            InspectorTarget::Item(ItemAddress::Caption { .. }) if named => {
                let commit = if control.kind == ControlKind::MultilineText {
                    InspectorCommit::Deferred
                } else {
                    InspectorCommit::Coalesced(&control.commit_name)
                };
                self.set_field_with_commit(target, &control.path, value, EditKind::Live, commit)
            }
            InspectorTarget::Item(ItemAddress::Audio { .. })
                if control.path.starts_with("/modifiers/") =>
            {
                if control.kind == ControlKind::VoiceModel
                    && value != shrimply_audio_modifiers::PNEUMA_NO_MODEL
                {
                    self.record_compute_usage(value);
                }
                let kind = if control.kind == ControlKind::Number {
                    EditKind::Live
                } else {
                    EditKind::Structural
                };
                self.set_field_with_commit(target, &control.path, value, kind, default_commit(kind))
            }
            _ => self.set_field(target, &control.path, value),
        }
    }
}

fn control_commit(control: &InspectorControl) -> InspectorCommit<'_> {
    if control.commit_immediately {
        InspectorCommit::Immediate(&control.commit_name)
    } else if matches!(
        control.kind,
        ControlKind::LayeredNumber | ControlKind::LayeredVector2 | ControlKind::LayeredVector3
    ) {
        // Match GTK: changes only update the live preview; the picker commits once.
        InspectorCommit::Deferred
    } else {
        InspectorCommit::Coalesced(&control.commit_name)
    }
}

impl crate::InspectorController {
    fn clear_card_keyframes(
        &self,
        target: &InspectorTarget,
        modifier_id: Option<uuid::Uuid>,
    ) -> Result<bool, String> {
        use shrimply_property_model::timeline_value::VisitTimelines;
        let InspectorTarget::Item(address) = target else {
            return Err("No clip is selected".into());
        };
        let playhead = player_state::current_time(&self.player_state);
        let mut project = self.project.borrow_mut();
        let local_time = project
            .keyframe_time(address, playhead)
            .unwrap_or(Time::ZERO);
        let (changed, is_audio) = match address.kind() {
            shrimply_project_document::project::ItemKind::Video => {
                let item = project
                    .video_item_mut(address)
                    .ok_or("Video clip is no longer available")?;
                let changed = match modifier_id {
                    Some(id) => item
                        .modifiers
                        .iter_mut()
                        .find(|m| m.id == id)
                        .ok_or("Modifier is no longer available")?
                        .clear_keyframes_at(local_time),
                    None => item.transform.clear_keyframes_at(local_time),
                };
                (changed, false)
            }
            shrimply_project_document::project::ItemKind::Audio => {
                let id = modifier_id.ok_or("Modifier is required for audio clips")?;
                let item = project
                    .audio_item_mut(address)
                    .ok_or("Audio clip is no longer available")?;
                let changed = item
                    .modifiers
                    .iter_mut()
                    .find(|m| m.id == id)
                    .ok_or("Modifier is no longer available")?
                    .clear_keyframes_at(local_time);
                (changed, true)
            }
            _ => return Err("Keyframes are unavailable for this item".into()),
        };
        if !changed {
            return Ok(false);
        }
        shrimply_project_document::project::commit_edit(&project, "clear-card-keyframes");
        drop(project);
        player_state::refresh_project(
            &self.player_state,
            player_state::ProjectChange {
                video: !is_audio,
                audio: is_audio,
                audio_waveforms: is_audio,
                inspector: true,
                ..Default::default()
            },
        );
        Ok(true)
    }

    fn unique_preset_name(
        existing: &[shrimply_property_transfer::EffectPreset],
        base: &str,
    ) -> String {
        if !existing.iter().any(|p| p.name == base) {
            return base.to_owned();
        }
        for n in 2.. {
            let candidate = format!("{base} {n}");
            if !existing.iter().any(|p| p.name == candidate) {
                return candidate;
            }
        }
        unreachable!()
    }

    fn save_preset_entry(
        &self,
        preset: shrimply_property_transfer::EffectPreset,
    ) -> Result<String, String> {
        let store = self
            .preferences
            .as_ref()
            .ok_or("Preset storage is unavailable")?;
        let raw = shrimply_editor_state::preferences::snapshot(store).effect_presets_json;
        let mut presets = shrimply_property_transfer::load_presets(&raw);
        let name = Self::unique_preset_name(&presets, &preset.name);
        let mut preset = preset;
        preset.name = name.clone();
        presets.push(preset);
        let encoded = shrimply_property_transfer::encode_presets(&presets);
        shrimply_editor_state::preferences::set_effect_presets_json(store, &encoded);
        player_state::refresh_project(
            &self.player_state,
            player_state::ProjectChange {
                inspector: true,
                ..Default::default()
            },
        );
        Ok(name)
    }

    fn save_modifier_preset(
        &self,
        target: &InspectorTarget,
        id: uuid::Uuid,
    ) -> Result<String, String> {
        use shrimply_property_model::modifier_model::ModifierModel;
        let InspectorTarget::Item(address) = target else {
            return Err("No clip is selected".into());
        };
        let project = self.project.borrow();
        let preset = match address.kind() {
            shrimply_project_document::project::ItemKind::Video => {
                let item = project
                    .video_item(address)
                    .ok_or("Video clip is no longer available")?;
                let modifier = item
                    .modifiers
                    .iter()
                    .find(|m| m.id == id)
                    .ok_or("Modifier is no longer available")?;
                shrimply_property_transfer::EffectPreset::from_visual_modifiers(
                    modifier.effect.display_name().to_owned(),
                    vec![modifier.clone()],
                )
            }
            shrimply_project_document::project::ItemKind::Audio => {
                let item = project
                    .audio_item(address)
                    .ok_or("Audio clip is no longer available")?;
                let modifier = item
                    .modifiers
                    .iter()
                    .find(|m| m.id == id)
                    .ok_or("Modifier is no longer available")?;
                shrimply_property_transfer::EffectPreset::from_audio_modifiers(
                    modifier.effect.display_name().to_owned(),
                    vec![modifier.clone()],
                )
            }
            _ => return Err("Modifiers are unavailable for this item".into()),
        };
        drop(project);
        self.save_preset_entry(preset)
    }

    fn save_transform_preset(&self, target: &InspectorTarget) -> Result<String, String> {
        let InspectorTarget::Item(address) = target else {
            return Err("No video clip is selected".into());
        };
        let project = self.project.borrow();
        let item = project
            .video_item(address)
            .ok_or("Video clip is no longer available")?;
        let preset = shrimply_property_transfer::EffectPreset::from_transform(
            "Transform".to_owned(),
            item.transform.clone(),
            Some(item.compositing.clone()),
        );
        drop(project);
        self.save_preset_entry(preset)
    }

    fn apply_effect_preset(
        &self,
        target: &InspectorTarget,
        preset_id: uuid::Uuid,
    ) -> Result<(), String> {
        let InspectorTarget::Item(address) = target else {
            return Err("No clip is selected".into());
        };
        let store = self
            .preferences
            .as_ref()
            .ok_or("Preset storage is unavailable")?;
        let raw = shrimply_editor_state::preferences::snapshot(store).effect_presets_json;
        let preset = shrimply_property_transfer::load_presets(&raw)
            .into_iter()
            .find(|p| p.id == preset_id)
            .ok_or("Preset is no longer available")?;
        let playhead = player_state::current_time(&self.player_state);
        let mut project = self.project.borrow_mut();
        let anchor = project.keyframe_time(address, playhead);
        let res = shrimply_property_transfer::apply_preset(
            &mut project,
            std::slice::from_ref(address),
            &preset,
            anchor,
        );
        if !res.changed {
            return Err("Preset does not apply to this clip".into());
        }
        shrimply_project_document::project::commit_edit(&project, "apply-effect-preset");
        drop(project);
        player_state::refresh_project(
            &self.player_state,
            player_state::ProjectChange {
                video: res.video,
                audio: res.audio,
                audio_waveforms: res.audio_waveforms,
                audio_beats: res.audio_beats,
                inspector: true,
                ..Default::default()
            },
        );
        Ok(())
    }
}
