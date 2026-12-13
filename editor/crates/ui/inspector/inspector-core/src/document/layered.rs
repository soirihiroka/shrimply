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
        if let Some(id) = control.timeline_id {
            self.ensure_timeline(target, path, id)?;
        }
        let (value, error) = match control.kind {
            ControlKind::LayeredDrawing => {
                let out = self.video_expression_output::<PaintDrawing>(target, path)?;
                (crate::paint::drawing_summary(&out.value), out.error)
            }
            ControlKind::LayeredBoolean => {
                let out = self.video_expression_output::<TimelineBool>(target, path)?;
                (out.value.get().to_string(), out.error)
            }
            ControlKind::LayeredSelector => {
                let out = self.step_expression_output(target, path)?;
                (out.value, out.error)
            }
            ControlKind::LayeredText => {
                let out = self.video_expression_output::<String>(target, path)?;
                (out.value, out.error)
            }
            ControlKind::LayeredColor => {
                let out = self.video_expression_output::<Color<u8>>(target, path)?;
                (
                    shrimply_components_core::color::color_hex(out.value, true),
                    out.error,
                )
            }
            ControlKind::LayeredVector2 => {
                let out = self.video_expression_output::<Vec2>(target, path)?;
                (
                    format_vec(
                        &[out.value.x, out.value.y],
                        &control.prefixes,
                        digits,
                        control.number.unit,
                    ),
                    out.error,
                )
            }
            ControlKind::LayeredVector3 => {
                let out = self.video_expression_output::<Vec3>(target, path)?;
                (
                    format_vec(
                        &[out.value.x, out.value.y, out.value.z],
                        &control.prefixes,
                        digits,
                        control.number.unit,
                    ),
                    out.error,
                )
            }
            ControlKind::LayeredNumber => {
                let (val, error) =
                    if control.scalar_storage == crate::ScalarStorage::UnsignedInteger {
                        let out = self.video_expression_output::<u32>(target, path)?;
                        (f64::from(out.value), out.error)
                    } else {
                        let out = self.scalar_expression_output(target, path)?;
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
        let commit = InspectorCommit::Immediate(if control.kind == ControlKind::LayeredDrawing {
            crate::paint::DRAWING_KEYFRAME_COMMIT
        } else if name.is_empty() {
            "inspector-keyframes"
        } else {
            name
        });
        match control.kind {
            ControlKind::LayeredNumber
                if control.scalar_storage != crate::section::ScalarStorage::UnsignedInteger =>
            {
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
            _ => crate::timeline::dispatch_layered!(
                self,
                target,
                path,
                control,
                T,
                self.set_json_keyframes_enabled::<T>(target, path, enabled, commit, |_| {}),
                "control does not support keyframes"
            ),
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
        let default_expression = if control.scalar_storage == crate::ScalarStorage::UnsignedInteger
        {
            "x"
        } else {
            control.kind.default_expression()
        };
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
        self.set_expression_source(
            target,
            path,
            source,
            EditKind::Live,
            InspectorCommit::Coalesced(expression_commit(control)),
        )
    }
}

fn format_vec(values: &[f32], prefixes: &[String], digits: usize, unit: &str) -> String {
    assert_eq!(
        values.len(),
        prefixes.len(),
        "vector expression prefixes must match dimension"
    );
    values
        .iter()
        .zip(prefixes)
        .map(|(v, p)| format!("{p} {v:.digits$}{unit}"))
        .collect::<Vec<_>>()
        .join("  ")
}

fn expression_commit(control: &InspectorControl) -> &str {
    if control.expression_commit_name.is_empty() {
        "inspector-expression"
    } else {
        &control.expression_commit_name
    }
}
