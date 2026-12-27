use crate::keyframe_graph::{FrameGraphAction, FrameGraphKeyMove, KeyframeGraph, SpeedSegment};
use crate::model::{AudioModifierKeyframeMove, EditKind};
use crate::timeline::{canonical_time, edit_text_value, scalar_item_address, video_item_address};
use crate::{
    ControlKind, InspectorCommit, InspectorControl, InspectorController, InspectorGraphKind,
    InspectorTarget, ScalarGraph, section::ScalarStorage,
};
use panko::{Vec2, Vec3};
use serde::Serialize;
use serde::de::DeserializeOwned;
use shrimply_project_document::project::{PaintDrawing, Time};
use shrimply_property_model::{
    Color,
    timeline_value::{
        CurveEditPolicy, CurveKeyframeInsert, TextInterpolation, TimelineBase, TimelineBool,
        TimelineCurveKeyframe, TimelineFraction, TimelineScalar, TimelineValue, TimelineValueType,
        add_curve_keyframe, edit_curve_value,
    },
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
    fn add_curve_kf<T>(
        &self,
        target: &InspectorTarget,
        path: &str,
        time: Time,
        commit: InspectorCommit<'_>,
        clamp: impl FnMut(T) -> T,
        normalize: impl FnOnce(&mut TimelineValue<T>),
    ) -> Result<(), String>
    where
        T: TimelineValueType<Keyframe = TimelineCurveKeyframe<T>> + DeserializeOwned + Serialize,
    {
        let time = self.canonical_keyframe_time(scalar_item_address(target)?, time)?;
        self.edit_json_timeline::<T>(target, path, EditKind::Structural, commit, |v, _| {
            let changed = add_curve_keyframe(v, time, clamp);
            if changed {
                normalize(v);
            }
            Ok(changed)
        })
    }

    fn add_discrete_kf<T: TimelineValueType + DeserializeOwned + Serialize>(
        &self,
        target: &InspectorTarget,
        path: &str,
        time: Time,
        commit: InspectorCommit<'_>,
    ) -> Result<(), String> {
        let time = self.canonical_keyframe_time(video_item_address(target)?, time)?;
        self.edit_json_timeline::<T>(target, path, EditKind::Structural, commit, |v, rt| {
            Ok(crate::keyframe_model::add_discrete_keyframe(
                v,
                time,
                rt.frame_step,
            ))
        })
    }

    fn delete_discrete_kfs<T: TimelineValueType + DeserializeOwned + Serialize>(
        &self,
        target: &InspectorTarget,
        path: &str,
        times: &[Time],
        use_frame_step: bool,
        fallback: Option<T>,
        commit: InspectorCommit<'_>,
    ) -> Result<(), String> {
        self.edit_json_timeline::<T>(target, path, EditKind::Structural, commit, |v, rt| {
            let step = if use_frame_step {
                rt.frame_step
            } else {
                Time::ZERO
            };
            Ok(crate::keyframe_model::delete_discrete_keyframes(
                v, times, step, fallback,
            ))
        })
    }

    fn delete_eval_kfs<T: TimelineValueType + DeserializeOwned + Serialize>(
        &self,
        target: &InspectorTarget,
        path: &str,
        times: &[Time],
        commit: InspectorCommit<'_>,
    ) -> Result<(), String> {
        self.edit_json_timeline::<T>(target, path, EditKind::Structural, commit, |v, rt| {
            let eval = rt
                .local_time
                .ok_or("evaluation time is no longer available")?;
            Ok(crate::keyframe_model::delete_keyframes(
                v,
                times,
                eval,
                Time::ZERO,
            ))
        })
    }

    fn paste_kfs<T: TimelineValueType + DeserializeOwned + Serialize>(
        &self,
        target: &InspectorTarget,
        path: &str,
        time: Time,
        commit: InspectorCommit<'_>,
        post: impl FnOnce(&mut TimelineValue<T>, &[Time]),
    ) -> Result<usize, String> {
        let Some(clipboard) = self.keyframe_clipboard.borrow().clone() else {
            return Ok(0);
        };
        let times = crate::keyframe_model::clipboard_paste_times(
            &self.project.borrow(),
            scalar_item_address(target)?,
            &clipboard,
            time,
        )
        .ok_or("keyframes cannot be pasted at this time")?;
        let (mut value, _) = self.snapshot_json_timeline::<T>(target, path, "timeline")?;
        let Some(pasted) = crate::keyframe_model::paste_keyframes(&mut value, &clipboard, &times)
        else {
            return Ok(0);
        };
        post(&mut value, &pasted);
        self.commit_timeline_json(
            target,
            EditKind::Structural,
            path,
            crate::present::json(&value),
            commit,
        )?;
        Ok(pasted.len())
    }

    pub fn control_text_interpolation_menu(
        &self,
        target: &InspectorTarget,
        control: &InspectorControl,
        owner_id: uuid::Uuid,
    ) -> Result<InspectorControl, String> {
        self.ensure_control_timeline(target, control)?;
        let (value, _) =
            self.snapshot_json_timeline::<String>(target, control_path(control), "text timeline")?;
        let TimelineBase::Keyframes(keyframes) = &value.base else {
            return Err("text keyframe is no longer available".into());
        };
        let interp = keyframes
            .iter()
            .find(|k| k.id == owner_id)
            .map(|k| k.text_interpolation_to_next)
            .ok_or("text keyframe is no longer available")?;
        let selected = TextInterpolation::ALL
            .iter()
            .position(|c| *c == interp)
            .ok_or("text interpolation is unavailable")?;
        Ok(crate::selector::selector(
            "",
            "Text interpolation",
            selected.to_string(),
            TextInterpolation::ALL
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
        let interp = TextInterpolation::ALL
            .get(selected)
            .copied()
            .ok_or("text interpolation is invalid")?;
        let commit = InspectorCommit::Immediate(
            control
                .keyframe_commits
                .ok_or("text keyframe commits are unavailable")?
                .text_interpolation,
        );
        self.edit_json_timeline::<String>(
            target,
            control_path(control),
            EditKind::Structural,
            commit,
            |v, _| {
                let TimelineBase::Keyframes(keyframes) = &mut v.base else {
                    return Err("text keyframes are no longer enabled".into());
                };
                let keyframe = keyframes
                    .iter_mut()
                    .find(|k| k.id == owner_id)
                    .ok_or("text keyframe is no longer available")?;
                if keyframe.text_interpolation_to_next == interp {
                    return Ok(false);
                }
                keyframe.text_interpolation_to_next = interp;
                Ok(true)
            },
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
                    displayed_value: match control.scalar_storage {
                        ScalarStorage::UnsignedInteger => {
                            control.store_number(if control.integer {
                                m.value.round()
                            } else {
                                m.value
                            })
                        }
                        ScalarStorage::Float | ScalarStorage::Fraction => {
                            control.map_number_for_storage(m.value)
                        }
                    },
                    store_multiplier: 1.0,
                })
                .collect();
            return match control.scalar_storage {
                ScalarStorage::UnsignedInteger => self.move_typed_keyframes(
                    target,
                    path,
                    &changes,
                    "integer timeline",
                    commit,
                    |val| {
                        if !val.is_finite()
                            || val.fract() != 0.0
                            || !(0.0..=f64::from(u32::MAX)).contains(&val)
                        {
                            return Err(format!("invalid background integer: {val}"));
                        }
                        Ok(val as u32)
                    },
                ),
                ScalarStorage::Fraction => self.move_typed_keyframes(
                    target,
                    path,
                    &changes,
                    "fraction timeline",
                    commit,
                    |val| {
                        val.is_finite()
                            .then(|| TimelineFraction::from_f64(val))
                            .ok_or_else(|| "invalid fraction keyframe value".into())
                    },
                ),
                ScalarStorage::Float => {
                    let constraint = crate::NumberConstraint {
                        integer: control.integer || control.number_constraint.integer,
                        ..control.number_constraint
                    };
                    self.move_typed_keyframes(
                        target,
                        path,
                        &changes,
                        "scalar timeline",
                        commit,
                        |val| {
                            let stored = constraint.clamp_f32(val as f32);
                            stored
                                .is_finite()
                                .then_some(stored)
                                .ok_or_else(|| "invalid scalar keyframe value".into())
                        },
                    )
                }
            };
        }
        let address = video_item_address(target)?;
        let times = {
            let project = self.project.borrow();
            moves
                .iter()
                .map(|m| Ok((m.old_time, canonical_time(&project, address, m.time)?)))
                .collect::<Result<Vec<_>, String>>()?
        };
        crate::timeline::dispatch_layered!(
            self,
            target,
            path,
            control,
            T,
            {
                let (mut value, _) = self.snapshot_json_timeline::<T>(target, path, "timeline")?;
                if !crate::keyframe_model::move_discrete_keyframes(&mut value, &times) {
                    return Err("keyframe move targets are no longer available".into());
                }
                self.set_live_keyframe_graph_value_with_commit(
                    target,
                    path,
                    crate::present::json(&value),
                    commit,
                )?;
                Ok(times.into_iter().map(|(_, t)| t).collect())
            },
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
                    video_item_address(target)?
                } else {
                    scalar_item_address(target)?
                };
                let position = self
                    .project
                    .borrow()
                    .keyframe_timeline_time(address, time)
                    .ok_or("keyframe time is no longer available")?;
                shrimply_editor_state::playback_state::seek_time(&self.playback_state, position);
                Ok(())
            }
            FrameGraphAction::TogglePlayback => {
                shrimply_editor_state::playback_state::toggle_playing(&self.playback_state, None);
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
            } => self.set_control_interpolations(target, control, &[owner_id], interpolation),
            FrameGraphAction::InterpolationChanged {
                owners,
                interpolation,
            } => self.set_control_interpolations(target, control, &owners, interpolation),
            FrameGraphAction::ContextMenuRequested { .. } => {
                Err("frame graph context menus are presented by the native host".into())
            }
            FrameGraphAction::TextInterpolationRequested { .. } => {
                Err("text interpolation requires selecting an interpolation".into())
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
        if control.scalar_storage == ScalarStorage::Fraction {
            return self.add_curve_kf::<TimelineFraction>(
                target,
                path,
                time,
                commit,
                std::convert::identity,
                |_| {},
            );
        }
        if control.scalar_storage == ScalarStorage::UnsignedInteger {
            let time = self.canonical_keyframe_time(scalar_item_address(target)?, time)?;
            return self.edit_json_timeline::<u32>(
                target,
                path,
                EditKind::Structural,
                commit,
                |v, _| {
                    if !matches!(v.base, TimelineBase::Keyframes(_)) {
                        return Ok(false);
                    }
                    let current = v.value_at(time);
                    edit_curve_value(
                        v,
                        time,
                        current,
                        |_, _| false,
                        CurveEditPolicy {
                            unchanged_keyframe_is_noop: false,
                            insert: CurveKeyframeInsert::InheritPreviousInterpolation,
                        },
                    );
                    Ok(true)
                },
            );
        }
        match control.kind {
            ControlKind::LayeredNumber => self.add_curve_kf::<f32>(
                target,
                path,
                time,
                commit,
                |v| control.number_constraint.clamp_f32(v),
                |_| {},
            ),
            ControlKind::LayeredVector2 => self.add_curve_kf::<Vec2>(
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
            ControlKind::LayeredVector3 => self.add_curve_kf::<Vec3>(
                target,
                path,
                time,
                commit,
                std::convert::identity,
                |_| {},
            ),
            ControlKind::LayeredColor => self.add_curve_kf::<Color<u8>>(
                target,
                path,
                time,
                commit,
                std::convert::identity,
                |_| {},
            ),
            ControlKind::LayeredText => {
                let time = self.canonical_keyframe_time(video_item_address(target)?, time)?;
                self.edit_json_timeline::<String>(
                    target,
                    path,
                    EditKind::Structural,
                    commit,
                    |v, rt| {
                        let current = v.value_at(time);
                        Ok(matches!(&v.base, TimelineBase::Keyframes(_))
                            && edit_text_value(v, time, current, rt.frame_step))
                    },
                )
            }
            ControlKind::LayeredDrawing => {
                let time = self.canonical_keyframe_time(video_item_address(target)?, time)?;
                self.edit_json_timeline::<PaintDrawing>(
                    target,
                    path,
                    EditKind::Structural,
                    InspectorCommit::Immediate("add-paint-drawing-keyframe"),
                    |v, rt| {
                        let TimelineBase::Keyframes(keyframes) = &mut v.base else {
                            return Ok(false);
                        };
                        if let Some(k) = keyframes.iter_mut().find(|k| {
                            crate::keyframe_model::same_frame(k.time, time, rt.frame_step)
                        }) {
                            if k.time == time {
                                return Ok(false);
                            }
                            k.time = time;
                        } else {
                            keyframes.push(PaintDrawing::keyframe(time, PaintDrawing::default()));
                        }
                        keyframes.sort_by_key(|k| k.time);
                        Ok(true)
                    },
                )
            }
            ControlKind::LayeredBoolean => {
                self.add_discrete_kf::<TimelineBool>(target, path, time, commit)
            }
            ControlKind::LayeredSelector => {
                crate::timeline::dispatch_step!(
                    self,
                    target,
                    path,
                    T,
                    self.add_discrete_kf::<T>(target, path, time, commit)
                )
            }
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
        if control.scalar_storage == ScalarStorage::Fraction {
            return self
                .delete_discrete_kfs::<TimelineFraction>(target, path, times, false, None, commit);
        }
        if control.scalar_storage == ScalarStorage::UnsignedInteger {
            return self.delete_discrete_kfs::<u32>(target, path, times, false, None, commit);
        }
        match control.kind {
            ControlKind::LayeredNumber => {
                self.delete_discrete_kfs::<f32>(target, path, times, false, Some(0.0), commit)
            }
            ControlKind::LayeredVector2 => {
                self.delete_eval_kfs::<Vec2>(target, path, times, commit)
            }
            ControlKind::LayeredVector3 => {
                self.delete_eval_kfs::<Vec3>(target, path, times, commit)
            }
            _ => {
                let use_step = control.kind != ControlKind::LayeredColor;
                crate::timeline::dispatch_layered!(
                    self,
                    target,
                    path,
                    control,
                    T,
                    self.delete_discrete_kfs::<T>(target, path, times, use_step, None, commit),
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
        let address = scalar_item_address(target)?;
        crate::timeline::dispatch_layered!(
            self,
            target,
            path,
            control,
            T,
            {
                let (value, _) = self.snapshot_json_timeline::<T>(target, path, "timeline")?;
                let Some(mut clipboard) = crate::keyframe_model::copy_keyframes(&value, times)
                else {
                    self.keyframe_clipboard.replace(None);
                    return Ok(0);
                };
                if !crate::keyframe_model::normalize_clipboard_times(
                    &self.project.borrow(),
                    address,
                    &mut clipboard,
                ) {
                    self.keyframe_clipboard.replace(None);
                    return Ok(0);
                }
                let count = clipboard.len();
                self.keyframe_clipboard.replace(Some(clipboard));
                Ok(count)
            },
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
            ControlKind::LayeredNumber if control.scalar_storage == ScalarStorage::Float => self
                .paste_kfs::<f32>(target, path, time, commit, |v, pasted| {
                    if let TimelineBase::Keyframes(ks) = &mut v.base {
                        for k in ks.iter_mut().filter(|k| pasted.contains(&k.time)) {
                            k.value = control.number_constraint.clamp_f32(k.value);
                        }
                    }
                }),
            ControlKind::LayeredDrawing => {
                self.paste_kfs::<PaintDrawing>(target, path, time, commit, |v, pasted| {
                    if let TimelineBase::Keyframes(keys) = &mut v.base {
                        for k in keys.iter_mut().filter(|k| pasted.contains(&k.time)) {
                            crate::paint::regenerate_drawing_edit_ids(&mut k.value);
                        }
                    }
                })
            }
            _ => crate::timeline::dispatch_layered!(
                self,
                target,
                path,
                control,
                T,
                self.paste_kfs::<T>(target, path, time, commit, |_, _| {}),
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
        let interp = crate::keyframe_model::interpolation(index)?;
        self.set_control_interpolations(target, control, &[owner_id], interp)
    }

    fn set_control_interpolations(
        &self,
        target: &InspectorTarget,
        control: &InspectorControl,
        owners: &[uuid::Uuid],
        interp: shrimply_property_model::timeline_value::Interpolation,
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
            self.edit_json_timeline::<T>(target, path, EditKind::Structural, commit, |v, _| {
                Ok(owners.iter().fold(false, |changed, &owner_id| {
                    crate::keyframe_model::set_interpolation(v, owner_id, interp) || changed
                }))
            }),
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
