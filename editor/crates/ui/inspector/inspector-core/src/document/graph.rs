use super::layered::{owner, timeline};
use crate::keyframe_graph::{
    FrameGraphAction, FrameGraphKeyMove, KeyframeGraph, KeyframePoint, RawSegment, SpeedSegment,
};
use crate::{
    AudioModifierKeyframeMove, ControlKind, InspectorCommit, InspectorControl, InspectorController,
    InspectorGraphKind, InspectorTarget, ScalarGraph,
};
use panko::{Vec2, Vec3};
use shrimply_project_document::project::{PaintDrawing, Time};
use shrimply_property_model::{
    Color,
    timeline_value::{TimelineBase, TimelineBool},
};

pub fn graph_model(
    control: &InspectorControl,
    graph: &ScalarGraph,
) -> Result<KeyframeGraph, String> {
    let points = graph
        .points
        .iter()
        .map(|p| KeyframePoint {
            time: p.time,
            value: p.value,
        })
        .collect();
    Ok(
        match InspectorGraphKind::for_control(control.kind).ok_or("control is not a timeline")? {
            InspectorGraphKind::Raw => KeyframeGraph::RawValue {
                points,
                segments: graph
                    .segments
                    .iter()
                    .map(|s| {
                        Ok(RawSegment {
                            owner_id: s.owner_id,
                            start: s.start,
                            end: s.end,
                            start_value: s.start_value,
                            end_value: s.end_value,
                            interpolation: crate::keyframe_model::interpolation(s.interpolation)?,
                        })
                    })
                    .collect::<Result<_, String>>()?,
                static_value: control.value.parse().unwrap_or_default(),
            },
            InspectorGraphKind::Step => KeyframeGraph::Step { points },
            InspectorGraphKind::Speed => KeyframeGraph::Speed {
                keys: graph.points.iter().map(|p| p.time).collect(),
                segments: graph
                    .segments
                    .iter()
                    .map(|s| {
                        Ok(SpeedSegment {
                            owner_id: s.owner_id,
                            start: s.start,
                            end: s.end,
                            value: s.start_value,
                            interpolation: crate::keyframe_model::interpolation(s.interpolation)?,
                        })
                    })
                    .collect::<Result<_, String>>()?,
                static_value: 0.0,
            },
        },
    )
}

fn kf_commit_name<'a>(
    control: &'a InspectorControl,
    pick: fn(crate::KeyframeCommits) -> &'static str,
    default: &'static str,
) -> &'a str {
    control.keyframe_commits.map_or_else(
        || {
            if control.keyframe_commit_name.is_empty() {
                default
            } else {
                &control.keyframe_commit_name
            }
        },
        pick,
    )
}

fn text_commits(control: &InspectorControl) -> Result<crate::TextKeyframeCommits, String> {
    control
        .text_keyframe_commits
        .ok_or_else(|| "text keyframe commits are unavailable".into())
}

impl InspectorController {
    pub fn control_text_interpolation_menu(
        &self,
        target: &InspectorTarget,
        control: &InspectorControl,
        owner_id: uuid::Uuid,
    ) -> Result<InspectorControl, String> {
        self.ensure_control_timeline(target, control)?;
        let path = control.timeline_path.as_deref().unwrap_or(&control.path);
        let selected = self.text_keyframe_text_interpolation(target, path, owner_id)?;
        Ok(crate::selector::selector(
            "",
            "Text interpolation",
            selected.to_string(),
            shrimply_property_model::timeline_value::TextInterpolation::ALL
                .into_iter()
                .enumerate()
                .map(|(index, mode)| (index.to_string(), mode.label().to_string())),
        ))
    }

    pub fn set_control_text_interpolation(
        &self,
        target: &InspectorTarget,
        control: &InspectorControl,
        owner_id: uuid::Uuid,
        selected: usize,
    ) -> Result<(), String> {
        self.ensure_control_timeline(target, control)?;
        let path = control.timeline_path.as_deref().unwrap_or(&control.path);
        self.set_text_keyframe_text_interpolation(
            target,
            path,
            owner_id,
            selected,
            InspectorCommit::Immediate(text_commits(control)?.text_interpolation),
        )
    }

    pub fn move_control_graph_keys(
        &self,
        target: &InspectorTarget,
        control: &InspectorControl,
        moves: &[FrameGraphKeyMove],
    ) -> Result<Vec<Time>, String> {
        let path = control.timeline_path.as_deref().unwrap_or(&control.path);
        self.ensure_control_timeline(target, control)?;
        let times: Vec<_> = moves.iter().map(|m| (m.old_time, m.time)).collect();
        let commit = InspectorCommit::Coalesced(kf_commit_name(
            control,
            |c| c.move_keyframe,
            "inspector-keyframe-move",
        ));
        if control.kind == ControlKind::LayeredNumber {
            let changes: Vec<_> = moves
                .iter()
                .map(|m| AudioModifierKeyframeMove {
                    old_time: m.old_time,
                    time: m.time,
                    displayed_value: if control.audio_modifier || control.background_integer() {
                        control.store_number(if control.integer { m.value.round() } else { m.value })
                    } else {
                        control.map_number_for_storage(m.value)
                    },
                    store_multiplier: 1.0,
                })
                .collect();
            return if control.audio_modifier {
                self.move_audio_modifier_keyframes(target, owner(control)?, timeline(control)?, &changes)
            } else if control.scalar_storage == crate::section::ScalarStorage::UnsignedInteger {
                self.move_u32_keyframes(target, path, &changes, commit)
            } else {
                self.move_scalar_keyframes(
                    target,
                    path,
                    &changes,
                    crate::NumberConstraint {
                        integer: control.integer || control.number_constraint.integer,
                        ..control.number_constraint
                    },
                    commit,
                )
            };
        }
        match control.kind {
            ControlKind::LayeredVector2 => self.move_json_keyframes::<Vec2>(target, path, &times, commit),
            ControlKind::LayeredVector3 => self.move_json_keyframes::<Vec3>(target, path, &times, commit),
            ControlKind::LayeredColor => self.move_json_keyframes::<Color<u8>>(target, path, &times, commit),
            ControlKind::LayeredText => self.move_json_keyframes::<String>(
                target,
                path,
                &times,
                InspectorCommit::Coalesced(text_commits(control)?.move_keyframe),
            ),
            ControlKind::LayeredDrawing => self.move_json_keyframes::<PaintDrawing>(
                target,
                path,
                &times,
                InspectorCommit::Immediate("move-paint-drawing-keyframe"),
            ),
            ControlKind::LayeredBoolean => self.move_json_keyframes::<TimelineBool>(
                target,
                path,
                &times,
                InspectorCommit::Coalesced(crate::model::INSPECTOR_EDIT_COMMIT),
            ),
            ControlKind::LayeredSelector => self.move_step_keyframes(target, path, &times, commit),
            _ => Err("control has no movable keyframes".into()),
        }
    }

    pub fn apply_control_graph_input(
        &self,
        target: &InspectorTarget,
        control: &InspectorControl,
        action: FrameGraphAction,
        settle_keys: impl FnOnce(&[FrameGraphKeyMove], Option<&[Time]>),
    ) -> Result<(), String> {
        if !matches!(action, FrameGraphAction::KeysMoved(_)) {
            self.ensure_control_timeline(target, control)?;
        }
        match action {
            FrameGraphAction::PlayheadChanged(time) => {
                let address = if control.audio_modifier {
                    crate::audio_modifiers::audio_item_address(target)?
                } else if InspectorGraphKind::uses_discrete_seek(control.kind) {
                    crate::timeline::video_item_address(target)?
                } else {
                    crate::timeline::scalar_item_address(target)?
                };
                self.seek_item_keyframe(address, time)
            }
            FrameGraphAction::TogglePlayback => {
                shrimply_editor_state::player_state::toggle_playing(&self.player_state);
                Ok(())
            }
            FrameGraphAction::EditFinished => self.finish_live_inspector_edit(target),
            FrameGraphAction::EditStarted
            | FrameGraphAction::EditCancelled
            | FrameGraphAction::HistoryRequested { .. } => {
                Err("Graph lifecycle actions require an InspectorGraphEdit session".into())
            }
            FrameGraphAction::KeysMoved(moves) => {
                let result = self.move_control_graph_keys(target, control, &moves);
                settle_keys(&moves, result.as_deref().ok());
                result.map(|_| ())
            }
            FrameGraphAction::KeyAdded(point) => {
                self.add_control_keyframe(target, control, point.time)
            }
            FrameGraphAction::KeysDeleted(times) => {
                self.delete_control_keyframes(target, control, &times)
            }
            FrameGraphAction::CopyRequested(times) => self
                .copy_control_keyframes(target, control, &times)
                .map(|_| ()),
            FrameGraphAction::PasteRequested(time) => self
                .paste_control_keyframes(target, control, time)
                .map(|_| ()),
            FrameGraphAction::InterpolationRequested {
                owner_id,
                interpolation,
                ..
            } => {
                let index = shrimply_property_model::timeline_value::Interpolation::KEYFRAME
                    .iter()
                    .position(|i| *i == interpolation)
                    .ok_or("unsupported interpolation")?;
                self.set_control_interpolation(target, control, owner_id, index)
            }
            FrameGraphAction::ContextMenuRequested { .. } => {
                Err("frame graph context menus are presented by the native host".into())
            }
            FrameGraphAction::TextInterpolationRequested { .. } => {
                Err("text interpolation requires selecting an interpolation".into())
            }
            FrameGraphAction::KeysChanged(_) | FrameGraphAction::KeysPasted(_) => {
                Err("inspector graphs use semantic keyframe actions".into())
            }
        }
    }

    pub fn add_control_keyframe(
        &self,
        target: &InspectorTarget,
        control: &InspectorControl,
        time: Time,
    ) -> Result<(), String> {
        self.ensure_control_timeline(target, control)?;
        let path = control.timeline_path.as_deref().unwrap_or(&control.path);
        let commit = InspectorCommit::Immediate(kf_commit_name(control, |c| c.add, "inspector-keyframe-add"));
        if control.audio_modifier {
            return self.add_audio_modifier_keyframe(target, owner(control)?, timeline(control)?, time);
        }
        if control.scalar_storage == crate::section::ScalarStorage::UnsignedInteger {
            return self.add_u32_keyframe(target, path, time, commit);
        }
        match control.kind {
            ControlKind::LayeredNumber => self.add_curve_json_keyframe::<f32>(
                target,
                path,
                time,
                commit,
                |v| control.number_constraint.clamp_f32(v),
                |_| {},
            ),
            ControlKind::LayeredVector2 => self.add_curve_json_keyframe::<Vec2>(
                target,
                path,
                time,
                commit,
                std::convert::identity,
                |tl| {
                    if let Some(field) = crate::transform::Vec2Field::from_path(path) {
                        crate::transform::normalize_vector_timeline(tl, field);
                    }
                },
            ),
            ControlKind::LayeredVector3 => {
                self.add_curve_json_keyframe::<Vec3>(target, path, time, commit, std::convert::identity, |_| {})
            }
            ControlKind::LayeredColor => self.add_curve_json_keyframe::<Color<u8>>(
                target,
                path,
                time,
                commit,
                std::convert::identity,
                |_| {},
            ),
            ControlKind::LayeredText => self.add_text_keyframe(
                target,
                path,
                time,
                InspectorCommit::Immediate(text_commits(control)?.add),
            ),
            ControlKind::LayeredDrawing => self.add_paint_drawing_keyframe(target, path, time),
            ControlKind::LayeredBoolean => self.add_discrete_json_keyframe::<TimelineBool>(
                target,
                path,
                time,
                InspectorCommit::Immediate(crate::model::INSPECTOR_EDIT_COMMIT),
            ),
            ControlKind::LayeredSelector => self.add_step_keyframe(target, path, time, commit),
            _ => Err("control does not support this keyframe operation".into()),
        }
    }

    pub fn delete_control_keyframes(
        &self,
        target: &InspectorTarget,
        control: &InspectorControl,
        times: &[Time],
    ) -> Result<(), String> {
        self.ensure_control_timeline(target, control)?;
        let path = control.timeline_path.as_deref().unwrap_or(&control.path);
        let commit = InspectorCommit::Immediate(kf_commit_name(control, |c| c.delete, "inspector-keyframe-delete"));
        if control.audio_modifier {
            return self.delete_audio_modifier_keyframes(target, owner(control)?, timeline(control)?, times);
        }
        if control.scalar_storage == crate::section::ScalarStorage::UnsignedInteger {
            return self.delete_discrete_json_keyframes::<u32>(target, path, times, false, commit);
        }
        match control.kind {
            ControlKind::LayeredNumber => self.delete_scalar_keyframes(target, path, times, commit),
            ControlKind::LayeredVector2 => self.delete_eval_json_keyframes::<Vec2>(target, path, times, commit),
            ControlKind::LayeredVector3 => self.delete_eval_json_keyframes::<Vec3>(target, path, times, commit),
            ControlKind::LayeredColor => self.delete_discrete_json_keyframes::<Color<u8>>(target, path, times, false, commit),
            ControlKind::LayeredText => self.delete_discrete_json_keyframes::<String>(
                target,
                path,
                times,
                true,
                InspectorCommit::Immediate(text_commits(control)?.delete),
            ),
            ControlKind::LayeredDrawing => self.delete_discrete_json_keyframes::<PaintDrawing>(
                target,
                path,
                times,
                true,
                InspectorCommit::Immediate("delete-paint-drawing-keyframe"),
            ),
            ControlKind::LayeredBoolean => self.delete_discrete_json_keyframes::<TimelineBool>(
                target,
                path,
                times,
                true,
                InspectorCommit::Immediate(crate::model::INSPECTOR_EDIT_COMMIT),
            ),
            ControlKind::LayeredSelector => self.delete_step_keyframes(target, path, times, commit),
            _ => Err("control does not support this keyframe operation".into()),
        }
    }

    pub fn copy_control_keyframes(
        &self,
        target: &InspectorTarget,
        control: &InspectorControl,
        times: &[Time],
    ) -> Result<usize, String> {
        self.ensure_control_timeline(target, control)?;
        let path = control.timeline_path.as_deref().unwrap_or(&control.path);
        if control.audio_modifier {
            return self.copy_audio_modifier_keyframes(target, owner(control)?, timeline(control)?, times);
        }
        if control.scalar_storage == crate::section::ScalarStorage::UnsignedInteger {
            return self.copy_json_keyframes::<u32>(target, path, times);
        }
        match control.kind {
            ControlKind::LayeredNumber => self.copy_json_keyframes::<f32>(target, path, times),
            ControlKind::LayeredVector2 => self.copy_json_keyframes::<Vec2>(target, path, times),
            ControlKind::LayeredVector3 => self.copy_json_keyframes::<Vec3>(target, path, times),
            ControlKind::LayeredColor => self.copy_json_keyframes::<Color<u8>>(target, path, times),
            ControlKind::LayeredText => self.copy_json_keyframes::<String>(target, path, times),
            ControlKind::LayeredDrawing => self.copy_json_keyframes::<PaintDrawing>(target, path, times),
            ControlKind::LayeredBoolean => self.copy_json_keyframes::<TimelineBool>(target, path, times),
            ControlKind::LayeredSelector => self.copy_step_keyframes(target, path, times),
            _ => Err("control does not support this keyframe operation".into()),
        }
    }

    pub fn paste_control_keyframes(
        &self,
        target: &InspectorTarget,
        control: &InspectorControl,
        time: Time,
    ) -> Result<usize, String> {
        self.ensure_control_timeline(target, control)?;
        let path = control.timeline_path.as_deref().unwrap_or(&control.path);
        let commit = InspectorCommit::Immediate(kf_commit_name(control, |c| c.paste, "inspector-keyframe-paste"));
        if control.audio_modifier {
            return self.paste_audio_modifier_keyframes(target, owner(control)?, timeline(control)?, time);
        }
        if control.scalar_storage == crate::section::ScalarStorage::UnsignedInteger {
            return self.paste_json_keyframes::<u32>(target, path, time, commit, |_, _| {});
        }
        match control.kind {
            ControlKind::LayeredNumber => self.paste_json_keyframes::<f32>(
                target,
                path,
                time,
                commit,
                |v, pasted| crate::timeline_value::constrain_scalar_keyframes(v, pasted, control.number_constraint),
            ),
            ControlKind::LayeredVector2 => self.paste_json_keyframes::<Vec2>(target, path, time, commit, |_, _| {}),
            ControlKind::LayeredVector3 => self.paste_json_keyframes::<Vec3>(target, path, time, commit, |_, _| {}),
            ControlKind::LayeredColor => self.paste_json_keyframes::<Color<u8>>(target, path, time, commit, |_, _| {}),
            ControlKind::LayeredText => self.paste_json_keyframes::<String>(
                target,
                path,
                time,
                InspectorCommit::Immediate(text_commits(control)?.paste),
                |_, _| {},
            ),
            ControlKind::LayeredDrawing => self.paste_json_keyframes::<PaintDrawing>(
                target,
                path,
                time,
                InspectorCommit::Immediate("paste-paint-drawing-keyframes"),
                |v, pasted| {
                    if let TimelineBase::Keyframes(keys) = &mut v.base {
                        for k in keys.iter_mut().filter(|k| pasted.contains(&k.time)) {
                            crate::paint::regenerate_drawing_edit_ids(&mut k.value);
                        }
                    }
                },
            ),
            ControlKind::LayeredBoolean => self.paste_json_keyframes::<TimelineBool>(
                target,
                path,
                time,
                InspectorCommit::Immediate(crate::model::INSPECTOR_EDIT_COMMIT),
                |_, _| {},
            ),
            ControlKind::LayeredSelector => self.paste_step_keyframes(target, path, time, commit),
            _ => Err("control does not support this keyframe operation".into()),
        }
    }

    pub fn set_control_interpolation(
        &self,
        target: &InspectorTarget,
        control: &InspectorControl,
        owner_id: uuid::Uuid,
        index: usize,
    ) -> Result<(), String> {
        self.ensure_control_timeline(target, control)?;
        let path = control.timeline_path.as_deref().unwrap_or(&control.path);
        let commit = InspectorCommit::Immediate(kf_commit_name(
            control,
            |c| c.interpolation,
            "inspector-keyframe-interpolation",
        ));
        if control.audio_modifier {
            return self.set_audio_modifier_keyframe_interpolation(
                target,
                owner(control)?,
                timeline(control)?,
                owner_id,
                index,
            );
        }
        if control.scalar_storage == crate::section::ScalarStorage::UnsignedInteger {
            return self.set_curve_json_interpolation::<u32>(target, path, owner_id, index, commit);
        }
        match control.kind {
            ControlKind::LayeredNumber => self.set_curve_json_interpolation::<f32>(target, path, owner_id, index, commit),
            ControlKind::LayeredVector2 => self.set_curve_json_interpolation::<Vec2>(target, path, owner_id, index, commit),
            ControlKind::LayeredVector3 => self.set_curve_json_interpolation::<Vec3>(target, path, owner_id, index, commit),
            ControlKind::LayeredColor => self.set_curve_json_interpolation::<Color<u8>>(target, path, owner_id, index, commit),
            ControlKind::LayeredText => self.set_text_keyframe_interpolation(
                target,
                path,
                owner_id,
                index,
                InspectorCommit::Immediate(text_commits(control)?.interpolation),
            ),
            ControlKind::LayeredDrawing => self.set_curve_json_interpolation::<PaintDrawing>(
                target,
                path,
                owner_id,
                index,
                InspectorCommit::Immediate("paint-drawing-easing"),
            ),
            _ => Err("control does not support this keyframe operation".into()),
        }
    }
}

/// Localized feedback for native keyframe clipboard operations.
pub fn confirmation(count: usize, pasted: bool) -> Option<String> {
    (count > 0).then(|| match (count, pasted) {
        (1, false) => shrimply_i18n::text("1 keyframe copied").into_owned(),
        (1, true) => shrimply_i18n::text("1 keyframe pasted").into_owned(),
        (_, false) => {
            shrimply_i18n::text_args("%{count} keyframes copied", &[("count", count.to_string())])
        }
        (_, true) => {
            shrimply_i18n::text_args("%{count} keyframes pasted", &[("count", count.to_string())])
        }
    })
}
