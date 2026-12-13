mod controls;

pub mod graph;
mod layered;

use serde_json::Value;
use shrimply_editor_state::player_state::{self, PlayerEvent, PositionChange};
use shrimply_project_document::project::ItemAddress;
use shrimply_timeline_edit::selection_state;
use std::rc::Rc;

use crate::{ControlKind, InspectorCommit, InspectorControl, InspectorTarget};

#[derive(Clone, Debug, PartialEq)]
pub enum BasicInspectorAction {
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
            let mut changed = fonts_ready | pdf;
            changed |= self.poll_ebi_parameters();
            changed |= crate::video::blender::poll_metadata();
            changed |= crate::manim_parameters::poll_scenes();
            changed |= self.poll_metadata();
            changed |= self.visual_sources.borrow_mut().poll();
            changed |= self.voice_models.borrow_mut().poll();
            changed |= self.camera_models.borrow_mut().poll();
            let rev = shrimply_resource_pipeline::process::revision();
            if self.last_process_revision.replace(rev) != rev {
                changed |= self.poll_camera_analysis();
                changed |= self.poll_sam2_analysis();
                changed |= self.poll_transparent_fill_analysis();
                changed |= self.poll_caches();
            }
            changed |= self.poll_tts();
            changed |= self.poll_video_generation();
            let loading = self.audio_beat_detection_loading(&self.target());
            self.beat_detection_loading.replace(loading) != loading || changed
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.poll_tts()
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
        server_url: &str,
        control: &mut crate::InspectorControl,
    ) {
        self.voice_models.borrow_mut().populate(server_url, control);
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
        self.edit_modifier(target, crate::model::ModifierOp::Add(value))
    }

    pub fn apply_basic_action(
        &self,
        target: &InspectorTarget,
        action: &BasicInspectorAction,
    ) -> Result<Option<String>, String> {
        use crate::model::ModifierOp;
        match action {
            BasicInspectorAction::CopyModifier { id } => {
                let name = self.copy_modifier(target, *id)?;
                return Ok(Some(shrimply_i18n::text_args(
                    "%{name} copied",
                    &[("name", name)],
                )));
            }
            BasicInspectorAction::SetModifierEnabled { id, enabled } => self.edit_modifier(
                target,
                ModifierOp::SetEnabled {
                    id: *id,
                    enabled: *enabled,
                },
            ),
            BasicInspectorAction::ResetModifier { id } => {
                self.edit_modifier(target, ModifierOp::Reset(*id))
            }
            BasicInspectorAction::MoveModifier { id, offset } => self.edit_modifier(
                target,
                ModifierOp::Move {
                    id: *id,
                    offset: *offset,
                },
            ),
            BasicInspectorAction::RemoveModifier { id } => {
                self.edit_modifier(target, ModifierOp::Remove(*id))
            }
            BasicInspectorAction::SetAlphaMask {
                target: mask,
                enabled,
            } => self.set_alpha_mask_enabled(target, *mask, *enabled),
            #[cfg(target_arch = "wasm32")]
            BasicInspectorAction::ReloadAsset { .. } => {
                Err("Reload requires access to the original source".into())
            }
            #[cfg(not(target_arch = "wasm32"))]
            BasicInspectorAction::ReloadAsset { asset, kind } => {
                crate::video::reload_asset(asset, *kind)
            }
            BasicInspectorAction::Live(action) => self
                .activate_live_action(target, *action)
                .expect("live card actions must be handled"),
            BasicInspectorAction::ResetFields { values } => self.set_values(target, values),
            BasicInspectorAction::ResetVideo(reset) => self.reset_video(target, reset),
            BasicInspectorAction::ResetManim(reset) => self.reset_manim(target, reset),
            BasicInspectorAction::ResetManimParameters(reset) => {
                self.reset_manim_parameters(target, reset)
            }
            BasicInspectorAction::SetBoolean { path, value } => {
                self.set_value(target, path, Value::Bool(*value))
            }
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
            use crate::live::AutomationEdit;
            let edit = if control.kind == ControlKind::LayeredBoolean {
                AutomationEdit::Boolean(value.parse().map_err(|_| "Invalid device value")?)
            } else {
                let value = value.parse::<f32>().map_err(|_| "Invalid device value")?;
                if !value.is_finite() {
                    return Err("Device value must be finite".into());
                }
                AutomationEdit::Number(value)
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
                let model = serde_json::from_value(Value::String(value.to_string()))
                    .map_err(|error| format!("invalid SAM2 model: {error}"))?;
                return self.set_sam2_model(target, modifier_id, model);
            }
            Some(crate::InspectorControlAction::SetSam2PointLabel {
                modifier_id,
                point_id,
            }) => {
                let label = serde_json::from_value(Value::String(value.to_string()))
                    .map_err(|error| format!("invalid SAM2 point type: {error}"))?;
                return self.set_sam2_point_label(target, modifier_id, point_id, label);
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
            ControlKind::LayeredNumber => value
                .parse::<f64>()
                .map_err(|_| format!("invalid numeric inspector value: {value}"))
                .and_then(|value| {
                    let value = control.store_number(value);
                    if control.scalar_storage == crate::section::ScalarStorage::UnsignedInteger {
                        if !value.is_finite()
                            || value.fract() != 0.0
                            || !(0.0..=f64::from(u32::MAX)).contains(&value)
                        {
                            return Err("invalid unsigned integer timeline value".to_string());
                        }
                        Ok(Value::from(value as u32))
                    } else {
                        finite_number(value)
                    }
                })
                .and_then(|value| {
                    self.set_timeline_base_with_commit(
                        target,
                        &control.path,
                        value,
                        control_commit(control),
                    )
                }),
            ControlKind::LayeredText => self.set_text_value(
                target,
                &control.path,
                value.to_string(),
                control_commit(control),
            ),
            ControlKind::LayeredBoolean => value
                .parse::<bool>()
                .map_err(|_| format!("invalid boolean inspector value: {value}"))
                .and_then(|value| self.set_bool_value(target, &control.path, value)),
            ControlKind::LayeredSelector => self.set_timeline_base_with_commit(
                target,
                &control.path,
                Value::String(value.to_string()),
                control_commit(control),
            ),
            ControlKind::Number => value
                .parse::<f64>()
                .map(|value| {
                    let stored = control.store_number(value);
                    if control.integer {
                        (stored.round() as i64).to_string()
                    } else {
                        stored.to_string()
                    }
                })
                .map_err(|_| format!("invalid numeric inspector value: {value}"))
                .and_then(|value| self.set_basic_regular_value(target, control, &value)),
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
        if values.len() != expected || values.iter().any(|value| !value.is_finite()) {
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
                return self.set_color_value(target, &control.path, color, control_commit(control));
            }
            if matches!(target, InspectorTarget::Item(ItemAddress::Video { .. }))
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
        if let Some(crate::InspectorControlAction::SetSam2PointPosition {
            modifier_id,
            point_id,
        }) = control.action
        {
            return self.set_sam2_point_position(
                target,
                modifier_id,
                point_id,
                values[0] * control.store_multiplier,
                values[1] * control.store_multiplier,
            );
        }
        if control.kind == ControlKind::LayeredVector2 {
            return self.set_vector2_value(
                target,
                &control.path,
                values[0] * control.store_multiplier,
                values[1] * control.store_multiplier,
                control_commit(control),
            );
        }
        if control.kind == ControlKind::LayeredVector3 {
            return self.set_vector3_value(
                target,
                &control.path,
                values[0] * control.store_multiplier,
                values[1] * control.store_multiplier,
                values[2] * control.store_multiplier,
                control_commit(control),
            );
        }
        let values: Vec<_> = values
            .iter()
            .enumerate()
            .map(|(i, &v)| {
                let text = if control.kind == ControlKind::Color {
                    (v as u8).to_string()
                } else {
                    (v * control.store_multiplier).to_string()
                };
                (i, text)
            })
            .collect();
        let is_transition = matches!(target, InspectorTarget::Transition { .. });
        let (kind, commit) = if !control.commit_name.is_empty() {
            if control.commit_immediately {
                (
                    crate::model::EditKind::Structural,
                    InspectorCommit::Immediate(&control.commit_name),
                )
            } else if is_transition {
                (crate::model::EditKind::Live, InspectorCommit::Deferred)
            } else {
                (
                    crate::model::EditKind::Live,
                    InspectorCommit::Coalesced(&control.commit_name),
                )
            }
        } else {
            (
                crate::model::EditKind::Live,
                InspectorCommit::Coalesced(crate::model::INSPECTOR_EDIT_COMMIT),
            )
        };
        self.set_components_with_commit(target, &control.path, &values, kind, commit)
    }

    pub fn set_basic_control_fraction(
        &self,
        target: &InspectorTarget,
        control: &InspectorControl,
        value: panko_core::Fraction,
    ) -> Result<(), String> {
        self.ensure_control_timeline(target, control)?;
        if matches!(target, InspectorTarget::Item(ItemAddress::Video { .. }))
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
            if matches!(control.kind, ControlKind::Text | ControlKind::MultilineText) {
                return self.finish_live_inspector_edit(target);
            }
            self.finish_live_edit();
            return Ok(());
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
        if matches!(target, InspectorTarget::Transition { .. }) && !control.commit_name.is_empty() {
            self.set_transition_field(
                target,
                &control.path,
                value,
                &control.commit_name,
                control.commit_immediately,
            )
        } else if matches!(target, InspectorTarget::Item(ItemAddress::Video { .. }))
            && !control.commit_name.is_empty()
        {
            self.set_video_field(
                target,
                &control.path,
                value,
                &control.commit_name,
                control.commit_immediately,
            )
        } else if matches!(target, InspectorTarget::Item(ItemAddress::Caption { .. }))
            && !control.commit_name.is_empty()
        {
            let commit = if control.kind == ControlKind::MultilineText {
                InspectorCommit::Deferred
            } else {
                InspectorCommit::Coalesced(&control.commit_name)
            };
            self.set_field_with_commit(
                target,
                &control.path,
                value,
                crate::model::EditKind::Live,
                commit,
            )
        } else if matches!(target, InspectorTarget::Item(ItemAddress::Audio { .. }))
            && control.path.starts_with("/modifiers/")
        {
            let kind = if control.kind == ControlKind::Number {
                crate::model::EditKind::Live
            } else {
                crate::model::EditKind::Structural
            };
            self.set_field_with_kind(target, &control.path, value, kind)
        } else {
            self.set_field(target, &control.path, value)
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

fn finite_number(value: f64) -> Result<Value, String> {
    serde_json::Number::from_f64(value)
        .map(Value::Number)
        .ok_or_else(|| "timeline value must be finite".to_string())
}
