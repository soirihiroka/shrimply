use crate::keyframe_graph::{FrameGraphAction, FrameGraphKeyMove, KeyframeGraph, SpeedSegment};
use crate::{
    ControlKind, InspectorCommit, InspectorControl, InspectorController, InspectorGraphKind,
    InspectorTarget, ScalarGraph, model::AudioModifierKeyframeMove, section::ScalarStorage,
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
    Ok(
        match InspectorGraphKind::for_control(control.kind).ok_or("control is not a timeline")? {
            InspectorGraphKind::Raw => KeyframeGraph::RawValue {
                points: graph.points.clone(),
                segments: graph.segments.clone(),
                static_value: control.value.parse().unwrap_or_default(),
            },
            InspectorGraphKind::Step => KeyframeGraph::Step {
                points: graph.points.clone(),
            },
            InspectorGraphKind::Speed => KeyframeGraph::Speed {
                keys: graph.points.iter().map(|p| p.time).collect(),
                segments: graph
                    .segments
                    .iter()
                    .map(|s| SpeedSegment {
                        owner_id: s.owner_id,
                        start: s.start,
                        end: s.end,
                        value: s.start_value,
                        interpolation: s.interpolation,
                    })
                    .collect(),
                static_value: 0.0,
            },
        },
    )
}

fn kf_commit<'a>(
    control: &'a InspectorControl,
    pick: fn(crate::KeyframeCommits) -> &'static str,
    drawing: &'static str,
    default: &'static str,
    coalesced: bool,
) -> Result<InspectorCommit<'a>, String> {
    let name: &str = match control.kind {
        ControlKind::LayeredDrawing => drawing,
        ControlKind::LayeredBoolean => crate::model::INSPECTOR_EDIT_COMMIT,
        ControlKind::LayeredText => pick(
            control
                .keyframe_commits
                .ok_or("text keyframe commits are unavailable")?,
        ),
        _ => control.keyframe_commits.map_or_else(
            || {
                if control.keyframe_commit_name.is_empty() {
                    default
                } else {
                    &control.keyframe_commit_name
                }
            },
            pick,
        ),
    };
    Ok(
        if coalesced && control.kind != ControlKind::LayeredDrawing {
            InspectorCommit::Coalesced(name)
        } else {
            InspectorCommit::Immediate(name)
        },
    )
}

fn control_path(control: &InspectorControl) -> &str {
    control.timeline_path.as_deref().unwrap_or(&control.path)
}

impl InspectorController {
    pub fn control_text_interpolation_menu(
        &self,
        target: &InspectorTarget,
        control: &InspectorControl,
        owner_id: uuid::Uuid,
    ) -> Result<InspectorControl, String> {
        self.ensure_control_timeline(target, control)?;
        let selected =
            self.text_keyframe_text_interpolation(target, control_path(control), owner_id)?;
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
        self.set_text_keyframe_text_interpolation(
            target,
            control_path(control),
            owner_id,
            selected,
            InspectorCommit::Immediate(
                control
                    .keyframe_commits
                    .ok_or("text keyframe commits are unavailable")?
                    .text_interpolation,
            ),
        )
    }

    pub fn move_control_graph_keys(
        &self,
        target: &InspectorTarget,
        control: &InspectorControl,
        moves: &[FrameGraphKeyMove],
    ) -> Result<Vec<Time>, String> {
        let path = control_path(control);
        self.ensure_control_timeline(target, control)?;
        let commit = kf_commit(
            control,
            |c| c.move_keyframe,
            "move-paint-drawing-keyframe",
            "inspector-keyframe-move",
            true,
        )?;
        if control.kind == ControlKind::LayeredNumber {
            let changes: Vec<_> = moves
                .iter()
                .map(|m| AudioModifierKeyframeMove {
                    old_time: m.old_time,
                    time: m.time,
                    displayed_value: if control.scalar_storage == ScalarStorage::UnsignedInteger {
                        control.store_number(if control.integer {
                            m.value.round()
                        } else {
                            m.value
                        })
                    } else {
                        control.map_number_for_storage(m.value)
                    },
                    store_multiplier: 1.0,
                })
                .collect();
            return if control.scalar_storage == ScalarStorage::UnsignedInteger {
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
        let times: Vec<_> = moves.iter().map(|m| (m.old_time, m.time)).collect();
        crate::timeline::dispatch_layered!(
            self,
            target,
            path,
            control,
            T,
            self.move_json_keyframes::<T>(target, path, &times, commit),
            "control has no movable keyframes"
        )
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
                let address = if InspectorGraphKind::uses_discrete_seek(control.kind) {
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
        let path = control_path(control);
        let commit = kf_commit(
            control,
            |c| c.add,
            "add-paint-drawing-keyframe",
            "inspector-keyframe-add",
            false,
        )?;
        if control.scalar_storage == ScalarStorage::UnsignedInteger {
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
            ControlKind::LayeredVector3 => self.add_curve_json_keyframe::<Vec3>(
                target,
                path,
                time,
                commit,
                std::convert::identity,
                |_| {},
            ),
            ControlKind::LayeredColor => self.add_curve_json_keyframe::<Color<u8>>(
                target,
                path,
                time,
                commit,
                std::convert::identity,
                |_| {},
            ),
            ControlKind::LayeredText => self.add_text_keyframe(target, path, time, commit),
            ControlKind::LayeredDrawing => self.add_paint_drawing_keyframe(target, path, time),
            ControlKind::LayeredBoolean => {
                self.add_discrete_json_keyframe::<TimelineBool>(target, path, time, commit)
            }
            ControlKind::LayeredSelector => crate::timeline::dispatch_step!(
                self,
                target,
                path,
                T,
                self.add_discrete_json_keyframe::<T>(target, path, time, commit)
            ),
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
        let path = control_path(control);
        let commit = kf_commit(
            control,
            |c| c.delete,
            "delete-paint-drawing-keyframe",
            "inspector-keyframe-delete",
            false,
        )?;
        if control.scalar_storage == ScalarStorage::UnsignedInteger {
            return self
                .delete_discrete_json_keyframes::<u32>(target, path, times, false, None, commit);
        }
        match control.kind {
            ControlKind::LayeredNumber => self.delete_discrete_json_keyframes::<f32>(
                target,
                path,
                times,
                false,
                Some(0.0),
                commit,
            ),
            ControlKind::LayeredVector2 => {
                self.delete_eval_json_keyframes::<Vec2>(target, path, times, commit)
            }
            ControlKind::LayeredVector3 => {
                self.delete_eval_json_keyframes::<Vec3>(target, path, times, commit)
            }
            _ => {
                let use_step = control.kind != ControlKind::LayeredColor;
                crate::timeline::dispatch_layered!(
                    self,
                    target,
                    path,
                    control,
                    T,
                    self.delete_discrete_json_keyframes::<T>(
                        target, path, times, use_step, None, commit
                    ),
                    "control does not support this keyframe operation"
                )
            }
        }
    }

    pub fn copy_control_keyframes(
        &self,
        target: &InspectorTarget,
        control: &InspectorControl,
        times: &[Time],
    ) -> Result<usize, String> {
        self.ensure_control_timeline(target, control)?;
        let path = control_path(control);
        crate::timeline::dispatch_layered!(
            self,
            target,
            path,
            control,
            T,
            self.copy_json_keyframes::<T>(target, path, times),
            "control does not support this keyframe operation"
        )
    }

    pub fn paste_control_keyframes(
        &self,
        target: &InspectorTarget,
        control: &InspectorControl,
        time: Time,
    ) -> Result<usize, String> {
        self.ensure_control_timeline(target, control)?;
        let path = control_path(control);
        let commit = kf_commit(
            control,
            |c| c.paste,
            "paste-paint-drawing-keyframes",
            "inspector-keyframe-paste",
            false,
        )?;
        match control.kind {
            ControlKind::LayeredNumber
                if control.scalar_storage != ScalarStorage::UnsignedInteger =>
            {
                self.paste_json_keyframes::<f32>(target, path, time, commit, |v, pasted| {
                    if let TimelineBase::Keyframes(ks) = &mut v.base {
                        for k in ks.iter_mut().filter(|k| pasted.contains(&k.time)) {
                            k.value = control.number_constraint.clamp_f32(k.value);
                        }
                    }
                })
            }
            ControlKind::LayeredDrawing => self.paste_json_keyframes::<PaintDrawing>(
                target,
                path,
                time,
                commit,
                |v, pasted| {
                    if let TimelineBase::Keyframes(keys) = &mut v.base {
                        for k in keys.iter_mut().filter(|k| pasted.contains(&k.time)) {
                            crate::paint::regenerate_drawing_edit_ids(&mut k.value);
                        }
                    }
                },
            ),
            _ => crate::timeline::dispatch_layered!(
                self,
                target,
                path,
                control,
                T,
                self.paste_json_keyframes::<T>(target, path, time, commit, |_, _| {}),
                "control does not support this keyframe operation"
            ),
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
        let path = control_path(control);
        let commit = kf_commit(
            control,
            |c| c.interpolation,
            "paint-drawing-easing",
            "inspector-keyframe-interpolation",
            false,
        )?;
        crate::timeline::dispatch_layered!(
            curve: self,
            control,
            T,
            self.set_curve_json_interpolation::<T>(target, path, owner_id, index, commit),
            "control does not support this keyframe operation"
        )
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
