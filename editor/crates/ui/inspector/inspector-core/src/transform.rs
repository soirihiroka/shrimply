use panko::{Vec2, Vec3};
use shrimply_project_document::project::{
    ItemAddress, Project, ResolvedTransform, Time, Transform, VideoItem, VideoItemContent,
};
use shrimply_property_model::timeline_value::{TimelineBase, TimelineValue};

use crate::{
    InspectorCommit, InspectorController, InspectorItem, InspectorRuntime, InspectorSection,
    InspectorTarget, KeyframeCommits, NumberSpec,
};

pub const TRANSFORM_LIVE_COMMIT: &str = "video-transform";
pub const ROTATION_PATH: &str = "/transform/rotation_degrees";
const TRANSFORM_KEYFRAME_COMMITS: KeyframeCommits = KeyframeCommits {
    toggle: "video-transform-keyframes",
    add: "add-transform-keyframe",
    delete: "delete-transform-keyframe",
    move_keyframe: "video-transform-keyframe-point",
    paste: "paste-transform-keyframes",
    interpolation: "video-transform-keyframe-interpolation",
    text_interpolation: "",
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Vec2Field {
    Position,
    Anchor,
    Scale,
    Shear,
}

impl Vec2Field {
    const ALL: [Self; 4] = [Self::Position, Self::Anchor, Self::Scale, Self::Shear];

    const fn meta(self) -> (&'static str, &'static str) {
        match self {
            Self::Position => ("/transform/position", "Position"),
            Self::Anchor => ("/transform/anchor", "Anchor"),
            Self::Scale => ("/transform/scale", "Scale"),
            Self::Shear => ("/transform/shear", "Shear"),
        }
    }

    pub const fn path(self) -> &'static str {
        self.meta().0
    }

    pub fn from_path(path: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.path() == path)
    }

    pub const fn label(self) -> &'static str {
        self.meta().1
    }

    fn number(self) -> NumberSpec {
        match self {
            Self::Position | Self::Anchor => crate::present::PX_INT,
            Self::Scale => NumberSpec {
                minimum: 0.0,
                drag_step: 0.01,
                digits: 2,
                unit: "x",
                ..Default::default()
            },
            Self::Shear => NumberSpec {
                drag_step: 0.01,
                digits: 2,
                ..Default::default()
            },
        }
    }

    pub fn timeline(self, t: &Transform) -> &TimelineValue<Vec2> {
        match self {
            Self::Position => &t.position,
            Self::Anchor => &t.anchor,
            Self::Scale => &t.scale,
            Self::Shear => &t.shear,
        }
    }

    fn timeline_mut(self, t: &mut Transform) -> &mut TimelineValue<Vec2> {
        match self {
            Self::Position => &mut t.position,
            Self::Anchor => &mut t.anchor,
            Self::Scale => &mut t.scale,
            Self::Shear => &mut t.shear,
        }
    }

    fn normalize(self, value: Vec2) -> Vec2 {
        if self == Self::Scale {
            value.max(Vec2::ZERO)
        } else {
            value
        }
    }
}

pub(crate) fn timeline_id(transform: &Transform, path: &str) -> Option<uuid::Uuid> {
    if path == ROTATION_PATH {
        Some(transform.rotation_degrees.id)
    } else {
        Vec2Field::from_path(path).map(|f| f.timeline(transform).id)
    }
}

pub(crate) fn card(
    project: &Project,
    address: &ItemAddress,
    item: &VideoItem,
    runtime: InspectorRuntime,
) -> Option<InspectorItem> {
    if matches!(
        item.content,
        VideoItemContent::Obj(_)
            | VideoItemContent::Gaussian(_)
            | VideoItemContent::Manim(_)
            | VideoItemContent::Background(_)
    ) {
        return None;
    }
    let display = project
        .timeline_time_to_sequence(&address.track(), runtime.position)
        .map(|position| {
            shrimply_project_evaluation::resolve_item_base_transform(project, item, position)
        })
        .unwrap_or_else(|| item.transform.fallback());
    let mut card = InspectorItem::new(
        "transform",
        "Transform",
        section(&item.transform, display, runtime),
    )
    .reset_video_field(
        "/transform",
        crate::present::json(&item.natural_transform(project.canvas_size)),
        "reset-transform",
    );
    let keyframed =
        shrimply_property_model::timeline_value::VisitTimelines::has_keyframes(&item.transform);
    if keyframed {
        card.actions.push(crate::item::HeaderAction {
            icon: "view-refresh-symbolic",
            tooltip: "Reset value at playhead",
            sensitive: true,
            activate: crate::BasicInspectorAction::ResetTransformAtPlayhead,
        });
        card.actions.push(crate::item::HeaderAction {
            icon: "edit-clear-symbolic",
            tooltip: "Clear keyframes (keep value)",
            sensitive: true,
            activate: crate::BasicInspectorAction::ClearKeyframes { modifier_id: None },
        });
    }
    card.actions.push(crate::item::HeaderAction {
        icon: "document-save-symbolic",
        tooltip: "Save as preset",
        sensitive: true,
        activate: crate::BasicInspectorAction::SaveTransformPreset,
    });
    Some(card)
}

pub fn section(
    transform: &Transform,
    display: ResolvedTransform,
    runtime: InspectorRuntime,
) -> InspectorSection {
    let mut section = InspectorSection::default();
    for (field, v) in [
        (Vec2Field::Position, display.position),
        (Vec2Field::Anchor, display.anchor),
        (Vec2Field::Scale, display.scale),
        (Vec2Field::Shear, display.shear),
    ] {
        section.add(
            crate::present::layered_vec2(
                field.path(),
                field.label(),
                field.timeline(transform),
                runtime,
                field.number(),
                (["X", "Y"], field == Vec2Field::Scale),
                TRANSFORM_LIVE_COMMIT,
            )
            .components(vec![v.x.to_string(), v.y.to_string()])
            .keyframe_commits(TRANSFORM_KEYFRAME_COMMITS),
        );
    }
    section.add(
        crate::present::layered_scalar(
            ROTATION_PATH,
            "Rotation",
            &transform.rotation_degrees,
            runtime,
            NumberSpec {
                drag_step: 0.1,
                digits: 1,
                unit: "°",
                ..Default::default()
            },
            9,
            TRANSFORM_LIVE_COMMIT,
        )
        .value(f64::from(display.rotation_degrees).to_string())
        .keyframe_commits(TRANSFORM_KEYFRAME_COMMITS),
    );
    section
}

pub(crate) fn normalize_vector_timeline(timeline: &mut TimelineValue<Vec2>, field: Vec2Field) {
    match &mut timeline.base {
        TimelineBase::Const(value) => *value = field.normalize(*value),
        TimelineBase::Keyframes(keyframes) => {
            for keyframe in keyframes {
                keyframe.value = field.normalize(keyframe.value);
            }
        }
    }
}

impl InspectorController {
    fn edit_transform(
        &self,
        target: &InspectorTarget,
        commit: InspectorCommit<'_>,
        edit: impl FnOnce(&mut Transform, InspectorRuntime) -> Result<bool, String>,
    ) -> Result<(), String> {
        if self.target() != *target {
            return Err("inspector target changed".into());
        }
        let address = crate::timeline::video_item_address(target)?;
        self.edit_project_if_changed(
            target,
            crate::model::EditKind::Live,
            false,
            crate::refresh::audio_scalar_graph_change(target),
            commit,
            |project| {
                let runtime = crate::model::target_runtime(project, &self.player_state, target);
                let item = project
                    .video_item_mut(address)
                    .ok_or_else(|| "transform item is no longer available".to_string())?;
                let revision = if let VideoItemContent::Paint(paint) = &mut item.content {
                    let next = paint
                        .revision
                        .checked_add(1)
                        .ok_or_else(|| "paint revision overflow".to_string())?;
                    Some((&mut paint.revision, next))
                } else {
                    None
                };
                let changed = edit(&mut item.transform, runtime)?;
                if changed && let Some((revision, next)) = revision {
                    *revision = next;
                }
                Ok(changed)
            },
        )
    }

    pub(crate) fn reset_transform_at_playhead(
        &self,
        target: &InspectorTarget,
    ) -> Result<(), String> {
        let address = crate::timeline::video_item_address(target)?;
        let natural = {
            let project = self.project.borrow();
            let item = project
                .video_item(address)
                .ok_or("Video clip is no longer available")?;
            item.natural_transform(project.canvas_size).fallback()
        };
        let policy = shrimply_property_model::timeline_value::CurveEditPolicy {
            unchanged_keyframe_is_noop: true,
            insert: shrimply_property_model::timeline_value::CurveKeyframeInsert::Default,
        };
        self.edit_transform(
            target,
            crate::InspectorCommit::Immediate("reset-transform-at-playhead"),
            |transform, runtime| {
                let t = crate::present::eval_time(runtime);
                let mut changed = false;
                changed |= shrimply_property_model::timeline_value::edit_curve_value(
                    &mut transform.position,
                    t,
                    natural.position,
                    |a, b| a == b,
                    policy,
                );
                changed |= shrimply_property_model::timeline_value::edit_curve_value(
                    &mut transform.anchor,
                    t,
                    natural.anchor,
                    |a, b| a == b,
                    policy,
                );
                changed |= shrimply_property_model::timeline_value::edit_curve_value(
                    &mut transform.scale,
                    t,
                    natural.scale,
                    |a, b| a == b,
                    policy,
                );
                changed |= shrimply_property_model::timeline_value::edit_curve_value(
                    &mut transform.rotation_degrees,
                    t,
                    natural.rotation_degrees,
                    |a, b| a == b,
                    policy,
                );
                changed |= shrimply_property_model::timeline_value::edit_curve_value(
                    &mut transform.shear,
                    t,
                    natural.shear,
                    |a, b| a == b,
                    policy,
                );
                Ok(changed)
            },
        )
    }

    pub(crate) fn set_vector2_value(
        &self,
        target: &InspectorTarget,
        path: &str,
        first: f64,
        second: f64,
        commit: InspectorCommit<'_>,
    ) -> Result<(), String> {
        if !first.is_finite() || !second.is_finite() {
            return Err("transform vector must be finite".into());
        }
        let next = Vec2::new(first as f32, second as f32);
        if let Some(field) = Vec2Field::from_path(path) {
            return self.edit_transform(target, commit, |transform, runtime| {
                edit_vec_curve(
                    field.timeline_mut(transform),
                    runtime,
                    field.normalize(next),
                    |a, b| (*a - *b).length_squared() <= 0.000_001,
                )
            });
        }
        self.edit_json_vec(target, path, next, commit, |a, b| {
            (*a - *b).length_squared() <= 0.000_001
        })
    }

    pub(crate) fn set_transform_rotation_value(
        &self,
        target: &InspectorTarget,
        timeline_id: uuid::Uuid,
        value: f64,
        commit: InspectorCommit<'_>,
    ) -> Result<(), String> {
        if !value.is_finite() || !(value as f32).is_finite() {
            return Err("transform scalar is outside the supported range".into());
        }
        self.edit_transform(target, commit, |transform, runtime| {
            let timeline = &mut transform.rotation_degrees;
            if timeline.id != timeline_id {
                return Err("transform scalar is no longer available".into());
            }
            let time = edit_time(matches!(timeline.base, TimelineBase::Keyframes(_)), runtime)?;
            Ok(crate::keyframe_model::set_scalar_value(
                timeline,
                time,
                value as f32,
            ))
        })
    }

    pub(crate) fn set_vector3_value(
        &self,
        target: &InspectorTarget,
        path: &str,
        first: f64,
        second: f64,
        third: f64,
        commit: InspectorCommit<'_>,
    ) -> Result<(), String> {
        if !first.is_finite() || !second.is_finite() || !third.is_finite() {
            return Err("modifier vector must be finite".into());
        }
        let next = Vec3::new(first as f32, second as f32, third as f32);
        self.edit_json_vec(target, path, next, commit, |a, b| {
            a.abs_diff_eq(*b, 0.000_001)
        })
    }

    fn edit_json_vec<T>(
        &self,
        target: &InspectorTarget,
        path: &str,
        next: T,
        commit: InspectorCommit<'_>,
        approx: impl Fn(&T, &T) -> bool,
    ) -> Result<(), String>
    where
        T: shrimply_property_model::timeline_value::TimelineValueType<
                Keyframe = shrimply_property_model::timeline_value::TimelineCurveKeyframe<T>,
            > + serde::de::DeserializeOwned
            + serde::Serialize,
    {
        let (mut timeline, runtime) = self.snapshot_json_timeline::<T>(target, path, "vector")?;
        if !edit_vec_curve(&mut timeline, runtime, next, approx)? {
            return Ok(());
        }
        self.set_live_keyframe_graph_value_with_commit(
            target,
            path,
            crate::present::json(&timeline),
            commit,
        )
    }
}

fn edit_time(keyframed: bool, runtime: InspectorRuntime) -> Result<Time, String> {
    if keyframed {
        runtime
            .keyframe_playhead
            .ok_or_else(|| "keyframe time is no longer available".into())
    } else {
        Ok(Time::ZERO)
    }
}

fn edit_vec_curve<T>(
    timeline: &mut TimelineValue<T>,
    runtime: InspectorRuntime,
    next: T,
    approx: impl Fn(&T, &T) -> bool,
) -> Result<bool, String>
where
    T: shrimply_property_model::timeline_value::TimelineValueType<
            Keyframe = shrimply_property_model::timeline_value::TimelineCurveKeyframe<T>,
        >,
{
    let time = edit_time(matches!(timeline.base, TimelineBase::Keyframes(_)), runtime)?;
    Ok(shrimply_property_model::timeline_value::edit_curve_value(
        timeline,
        time,
        next,
        approx,
        shrimply_property_model::timeline_value::CurveEditPolicy {
            unchanged_keyframe_is_noop: false,
            insert: shrimply_property_model::timeline_value::CurveKeyframeInsert::InheritPreviousInterpolation,
        },
    ))
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, rc::Rc};

    use panko_core::Time;
    use shrimply_editor_state::player_state::{self, PlayerEvent};
    use shrimply_project_document::project::{ItemAddress, Project, VideoItem, VisualTrack};
    use shrimply_timeline_edit::selection_state;

    use super::*;

    #[test]
    fn transform_toggle_rebuilds_the_inspector_and_typing_keeps_it_open() {
        let mut project = Project::default();
        let mut track = VisualTrack::default();
        let item = VideoItem::shape_item(project.canvas_size, Time::ZERO, Time::from_seconds(1));
        let address = ItemAddress::Video {
            sequence_path: Vec::new(),
            track_id: track.id,
            item_id: item.id,
        };
        track.items.push(item);
        project.video_tracks.push(track);
        project.ensure_ids();

        let field = Vec2Field::Position;
        let timeline_id = field
            .timeline(&project.video_item(&address).unwrap().transform)
            .id;
        let player = player_state::new(project.duration(), project.fps);
        let selection = selection_state::new();
        selection_state::set_selected_item_addresses(
            &selection,
            &project,
            vec![address.clone()],
            Some(address.clone()),
        );
        let changes = Rc::new(RefCell::new(Vec::new()));
        player_state::connect_named(&player, "transform expression edits", {
            let changes = changes.clone();
            move |event| {
                if let PlayerEvent::Project(change) = event {
                    changes.borrow_mut().push(change);
                }
            }
        });

        let inspector = InspectorController::new(Rc::new(RefCell::new(project)), player, selection);
        let target = InspectorTarget::Item(address);
        let control = crate::InspectorControl::new(
            crate::ControlKind::LayeredVector2,
            field.path(),
            field.label(),
        )
        .timeline(timeline_id, None)
        .live_commit(TRANSFORM_LIVE_COMMIT);
        inspector
            .set_control_expression(&target, &control, true)
            .unwrap();
        inspector
            .set_control_expression_source(&target, &control, "[x + 1, y]")
            .unwrap();
        inspector
            .set_control_expression(&target, &control, false)
            .unwrap();
        let changes = changes.borrow();
        assert_eq!(
            changes.iter().map(|c| c.inspector).collect::<Vec<_>>(),
            [true, false, true]
        );
        assert!(changes.iter().all(|c| c.video && c.live_preview));
    }
}
