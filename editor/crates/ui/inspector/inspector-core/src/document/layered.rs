use panko::{Vec2, Vec3};
use shrimply_project_document::project::PaintDrawing;
use shrimply_property_model::{Color, timeline_value::TimelineBool};

use crate::{
    ControlKind, InspectorCommit, InspectorControl, InspectorController, InspectorExpressionOutput,
    InspectorTarget, model::EditKind,
};

impl InspectorController {
    pub fn control_expression_output(
        &self,
        target: &InspectorTarget,
        control: &InspectorControl,
    ) -> Result<InspectorExpressionOutput<String>, String> {
        let path = control.timeline_path.as_deref().unwrap_or(&control.path);
        let digits = usize::try_from(control.number.digits).expect("nonnegative digits");
        let (value, error) = match control.kind {
            ControlKind::LayeredDrawing => {
                self.ensure_timeline(target, path, timeline(control)?)?;
                let out = self.video_expression_output::<PaintDrawing>(target, path)?;
                (crate::paint::drawing_summary(&out.value), out.error)
            }
            ControlKind::LayeredBoolean => {
                let out = self.video_expression_output::<TimelineBool>(target, path)?;
                (out.value.get().to_string(), out.error)
            }
            ControlKind::LayeredSelector => {
                let out = self.step_expression_output(target, path, control.timeline_id)?;
                (out.value, out.error)
            }
            ControlKind::LayeredText => {
                let out = self.text_expression_output(target, path, timeline(control)?)?;
                (out.value, out.error)
            }
            ControlKind::LayeredColor => {
                let out = self.color_expression_output(target, path, timeline(control)?)?;
                (
                    shrimply_components_core::color::color_hex(out.value, true),
                    out.error,
                )
            }
            ControlKind::LayeredVector2 => {
                let out = self.vector2_expression_output(target, path, control.timeline_id)?;
                let [x, y] = control.prefixes.as_slice() else {
                    panic!("vector expression needs two prefixes")
                };
                (
                    crate::timeline_value::format_vec2(
                        out.value,
                        [x, y],
                        digits,
                        control.number.unit,
                    ),
                    out.error,
                )
            }
            ControlKind::LayeredVector3 => {
                let out = self.vector3_expression_output(target, path, timeline(control)?)?;
                let [x, y, z] = control.prefixes.as_slice() else {
                    panic!("vector expression needs three prefixes")
                };
                (
                    crate::timeline_value::format_vec3(
                        out.value,
                        [x, y, z],
                        digits,
                        control.number.unit,
                    ),
                    out.error,
                )
            }
            ControlKind::LayeredNumber => {
                let (val, error) = if control.scalar_storage
                    == crate::ScalarStorage::UnsignedInteger
                {
                    let out = self.u32_expression_output(target, path, timeline(control)?)?;
                    (f64::from(out.value), out.error)
                } else if control.audio_modifier {
                    let out = self.audio_modifier_expression_output(
                        target,
                        owner(control)?,
                        timeline(control)?,
                    )?;
                    (f64::from(out.value), out.error)
                } else {
                    let out = self.scalar_expression_output(target, path, control.timeline_id)?;
                    (f64::from(out.value), out.error)
                };
                (
                    format!(
                        "{:.*}{}",
                        digits,
                        control.display_number(val),
                        control.number.unit
                    ),
                    error,
                )
            }
            _ => return Err("control does not support expressions".into()),
        };
        Ok(InspectorExpressionOutput { value, error })
    }

    pub fn set_control_keyframes(
        &self,
        target: &InspectorTarget,
        control: &InspectorControl,
        enabled: bool,
    ) -> Result<(), String> {
        if let Some(result) = self.edit_live_automation(
            target,
            control,
            crate::live::AutomationEdit::Keyframes(enabled),
        ) {
            return result;
        }
        self.ensure_control_timeline(target, control)?;
        let path = control.timeline_path.as_deref().unwrap_or(&control.path);
        let name = control
            .keyframe_commits
            .map_or(control.keyframe_commit_name.as_str(), |c| c.toggle);
        let commit = InspectorCommit::Immediate(if name.is_empty() {
            "inspector-keyframes"
        } else {
            name
        });
        if control.audio_modifier {
            return self.set_audio_modifier_keyframes_enabled(
                target,
                owner(control)?,
                timeline(control)?,
                enabled,
            );
        }
        if control.scalar_storage == crate::section::ScalarStorage::UnsignedInteger {
            return self.set_json_keyframes_enabled::<u32>(target, path, enabled, commit, |_| {});
        }
        match control.kind {
            ControlKind::LayeredDrawing => self.set_json_keyframes_enabled::<PaintDrawing>(
                target,
                path,
                enabled,
                InspectorCommit::Immediate(crate::paint::DRAWING_KEYFRAME_COMMIT),
                |_| {},
            ),
            ControlKind::LayeredNumber => {
                self.set_json_keyframes_enabled::<f32>(target, path, enabled, commit, |tl| {
                    match &mut tl.base {
                        shrimply_property_model::timeline_value::TimelineBase::Const(v) => {
                            *v = control.number_constraint.clamp_f32(*v);
                        }
                        shrimply_property_model::timeline_value::TimelineBase::Keyframes(ks) => {
                            for k in ks {
                                k.value = control.number_constraint.clamp_f32(k.value);
                            }
                        }
                    }
                })
            }
            ControlKind::LayeredVector2 => {
                self.set_json_keyframes_enabled::<Vec2>(target, path, enabled, commit, |tl| {
                    if let Some(field) = crate::transform::Vec2Field::from_path(path) {
                        crate::transform::normalize_vector_timeline(tl, field);
                    }
                })
            }
            ControlKind::LayeredVector3 => {
                self.set_json_keyframes_enabled::<Vec3>(target, path, enabled, commit, |_| {})
            }
            ControlKind::LayeredColor => {
                self.set_json_keyframes_enabled::<Color<u8>>(target, path, enabled, commit, |_| {})
            }
            ControlKind::LayeredText => {
                self.set_json_keyframes_enabled::<String>(target, path, enabled, commit, |_| {})
            }
            ControlKind::LayeredBoolean => self.set_json_keyframes_enabled::<TimelineBool>(
                target,
                path,
                enabled,
                commit,
                |_| {},
            ),
            ControlKind::LayeredSelector => {
                self.set_step_keyframes_enabled(target, path, enabled, commit)
            }
            _ => Err("control does not support keyframes".into()),
        }
    }

    pub fn set_control_expression(
        &self,
        target: &InspectorTarget,
        control: &InspectorControl,
        enabled: bool,
    ) -> Result<(), String> {
        if let Some(result) = self.edit_live_automation(
            target,
            control,
            crate::live::AutomationEdit::Expression(enabled),
        ) {
            return result;
        }
        self.ensure_control_timeline(target, control)?;
        let path = control.timeline_path.as_deref().unwrap_or(&control.path);
        let default_expression = if control.background_integer() {
            "x"
        } else {
            control.kind.default_expression()
        };
        if control.audio_modifier {
            return self.set_audio_modifier_expression_enabled(
                target,
                owner(control)?,
                path,
                enabled,
                default_expression,
            );
        }
        self.set_expression_enabled(
            target,
            path,
            enabled,
            default_expression,
            EditKind::Structural,
            InspectorCommit::Immediate(expression_commit(control)),
        )
    }

    pub fn set_control_expression_source(
        &self,
        target: &InspectorTarget,
        control: &InspectorControl,
        source: &str,
    ) -> Result<(), String> {
        self.ensure_control_timeline(target, control)?;
        let path = control.timeline_path.as_deref().unwrap_or(&control.path);
        if control.audio_modifier {
            return self.set_audio_modifier_expression_source(
                target,
                owner(control)?,
                path,
                source,
            );
        }
        self.set_expression_source(
            target,
            path,
            source,
            EditKind::Live,
            InspectorCommit::Coalesced(expression_commit(control)),
        )
    }
}

fn expression_commit(control: &InspectorControl) -> &str {
    if control.expression_commit_name.is_empty() {
        "inspector-expression"
    } else {
        &control.expression_commit_name
    }
}

pub(super) fn timeline(control: &InspectorControl) -> Result<uuid::Uuid, String> {
    control
        .timeline_id
        .ok_or_else(|| "inspector timeline is unavailable".into())
}

pub(super) fn owner(control: &InspectorControl) -> Result<uuid::Uuid, String> {
    control
        .target_id
        .ok_or_else(|| "inspector control owner is unavailable".into())
}
