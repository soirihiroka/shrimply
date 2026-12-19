use panko::{Vec2, Vec3};
use serde::Serialize;
use serde::de::DeserializeOwned;
use shrimply_project_document::project::{PaintDrawing, Time};
use shrimply_property_model::Color;
use shrimply_property_model::timeline_value::{
    TimelineBase, TimelineBool, TimelineFraction, TimelineStep, TimelineValue, TimelineValueType,
};

use crate::{
    ControlKind, InspectorCommit, InspectorControl, InspectorController, InspectorExpressionOutput,
    InspectorTarget, model::EditKind,
};

impl InspectorController {
    fn set_kfs_enabled<T: TimelineValueType + DeserializeOwned + Serialize>(
        &self,
        target: &InspectorTarget,
        path: &str,
        enabled: bool,
        commit: InspectorCommit<'_>,
        normalize: impl FnOnce(&mut TimelineValue<T>),
    ) -> Result<(), String> {
        self.edit_json_timeline::<T>(target, path, EditKind::Structural, commit, |v, rt| {
            let time = rt
                .keyframe_playhead
                .ok_or("keyframe time is no longer available")?;
            let current = v.value_at(rt.local_time.unwrap_or(Time::ZERO));
            let changed = crate::keyframe_model::set_keyframes_enabled(v, time, current, enabled);
            if changed {
                normalize(v);
            }
            Ok(changed)
        })
    }

    pub fn control_expression_output(
        &self,
        target: &InspectorTarget,
        control: &InspectorControl,
    ) -> Result<InspectorExpressionOutput<String>, String> {
        if !control.supports_expression {
            return Err("control does not support expressions".into());
        }
        let path = control.timeline_path.as_deref().unwrap_or(&control.path);
        let digits = usize::try_from(control.number.digits).expect("nonnegative digits");
        macro_rules! eval_fmt {
            ($ty:ty, $fmt:expr) => {{
                let out = self.expression_output::<$ty>(target, path, control.timeline_id)?;
                ($fmt(out.value), out.error)
            }};
        }
        let (value, error) = match control.kind {
            ControlKind::LayeredDrawing => {
                eval_fmt!(PaintDrawing, |v| crate::paint::drawing_summary(&v))
            }
            ControlKind::LayeredBoolean => {
                eval_fmt!(TimelineBool, |v: TimelineBool| v.get().to_string())
            }
            ControlKind::LayeredSelector => {
                crate::timeline::dispatch_step!(self, target, path, T, {
                    let outcome = self.expression_output::<T>(target, path, control.timeline_id)?;
                    let value = T::variants()
                        .iter()
                        .find(|v| v.value == outcome.value)
                        .expect("evaluated timeline step must be one of its declared variants")
                        .key
                        .to_string();
                    Ok((value, outcome.error))
                })?
            }
            ControlKind::LayeredText => eval_fmt!(String, |v| v),
            ControlKind::LayeredColor => {
                eval_fmt!(Color<u8>, |v| shrimply_components_nori::color::color_hex(
                    v, true
                ))
            }
            ControlKind::LayeredVector2 => eval_fmt!(Vec2, |v: Vec2| format_vec(
                &[v.x, v.y],
                &control.prefixes,
                digits,
                control.number.unit
            )),
            ControlKind::LayeredVector3 => eval_fmt!(Vec3, |v: Vec3| format_vec(
                &[v.x, v.y, v.z],
                &control.prefixes,
                digits,
                control.number.unit
            )),
            ControlKind::LayeredNumber => {
                let (val, error) =
                    if control.scalar_storage == crate::ScalarStorage::UnsignedInteger {
                        eval_fmt!(u32, f64::from)
                    } else {
                        eval_fmt!(f32, f64::from)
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
                if control.scalar_storage == crate::section::ScalarStorage::Fraction =>
            {
                self.edit_json_timeline::<TimelineFraction>(
                    target,
                    path,
                    EditKind::Structural,
                    commit,
                    |v, rt| {
                        let time = rt
                            .keyframe_playhead
                            .ok_or("keyframe time is no longer available")?;
                        let current = v.value_at(time);
                        Ok(crate::keyframe_model::set_keyframes_enabled(
                            v, time, current, enabled,
                        ))
                    },
                )
            }
            ControlKind::LayeredNumber
                if control.scalar_storage == crate::section::ScalarStorage::Float =>
            {
                self.set_kfs_enabled::<f32>(target, path, enabled, commit, |tl| {
                    match &mut tl.base {
                        TimelineBase::Const(v) => *v = control.number_constraint.clamp_f32(*v),
                        TimelineBase::Keyframes(ks) => {
                            for k in ks {
                                k.value = control.number_constraint.clamp_f32(k.value);
                            }
                        }
                    }
                })
            }
            ControlKind::LayeredVector2 => {
                self.set_kfs_enabled::<Vec2>(target, path, enabled, commit, |tl| {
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
                self.set_kfs_enabled::<T>(target, path, enabled, commit, |_| {}),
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
        if !control.supports_expression {
            return Err("control does not support expressions".into());
        }
        if let Some(result) = self.edit_live_automation(
            target,
            control,
            crate::live::AutomationEdit::Expression(enabled),
        ) {
            return result;
        }
        self.ensure_control_timeline(target, control)?;
        let path = control.timeline_path.as_deref().unwrap_or(&control.path);
        let default_expr = if control.scalar_storage == crate::ScalarStorage::UnsignedInteger {
            "x"
        } else {
            control.kind.default_expression()
        };
        self.set_expression_enabled(
            target,
            path,
            enabled,
            default_expr,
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
        if !control.supports_expression {
            return Err("control does not support expressions".into());
        }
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
