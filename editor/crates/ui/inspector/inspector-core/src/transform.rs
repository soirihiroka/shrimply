use panko::{Vec2, Vec3};
use shrimply_project_document::project::{
    ItemAddress, Project, ResolvedTransform, Time, Transform, VideoItem, VideoItemContent,
};
use shrimply_property_model::timeline_value::{TimelineBase, TimelineValue, TimelineVector};

use crate::{
    ControlKind, InspectorCommit, InspectorControl, InspectorController, InspectorRuntime,
    InspectorSection, InspectorTarget, KeyframeCommits, LayeredState, NumberSpec, ScalarGraph,
    VideoCard,
};

pub const TRANSFORM_CARD_KEY: &str = "transform";
pub const TRANSFORM_CARD_TITLE: &str = "Transform";
pub const TRANSFORM_LIVE_COMMIT: &str = "video-transform";
pub const RESET_TRANSFORM_COMMIT: &str = "reset-transform";
pub const TRANSFORM_KEYFRAME_COMMITS: KeyframeCommits = KeyframeCommits {
    toggle: "video-transform-keyframes",
    edit: "video-transform-keyframe",
    add: "add-transform-keyframe",
    delete: "delete-transform-keyframe",
    move_keyframe: "video-transform-keyframe-point",
    paste: "paste-transform-keyframes",
    interpolation: "video-transform-keyframe-interpolation",
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Vec2Field {
    Position,
    Anchor,
    Scale,
    Shear,
}

impl Vec2Field {
    pub const ALL: [Self; 4] = [Self::Position, Self::Anchor, Self::Scale, Self::Shear];

    pub const fn path(self) -> &'static str {
        match self {
            Self::Position => "/transform/position",
            Self::Anchor => "/transform/anchor",
            Self::Scale => "/transform/scale",
            Self::Shear => "/transform/shear",
        }
    }

    pub fn from_path(path: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|field| field.path() == path)
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Position => "Position",
            Self::Anchor => "Anchor",
            Self::Scale => "Scale",
            Self::Shear => "Shear",
        }
    }

    pub fn number(self) -> NumberSpec {
        match self {
            Self::Position | Self::Anchor => crate::present::PX_INT,
            Self::Scale => NumberSpec {
                minimum: 0.0,
                drag_step: 0.01,
                digits: 2,
                unit: "x",
                ..NumberSpec::default()
            },
            Self::Shear => NumberSpec {
                drag_step: 0.01,
                digits: 2,
                ..NumberSpec::default()
            },
        }
    }

    pub const fn lock(self) -> bool {
        matches!(self, Self::Scale)
    }

    pub fn value(self, transform: ResolvedTransform) -> Vec2 {
        match self {
            Self::Position => transform.position,
            Self::Anchor => transform.anchor,
            Self::Scale => transform.scale,
            Self::Shear => transform.shear,
        }
    }

    pub fn timeline(self, transform: &Transform) -> &TimelineValue<Vec2> {
        match self {
            Self::Position => &transform.position,
            Self::Anchor => &transform.anchor,
            Self::Scale => &transform.scale,
            Self::Shear => &transform.shear,
        }
    }

    pub fn timeline_mut(self, transform: &mut Transform) -> &mut TimelineValue<Vec2> {
        match self {
            Self::Position => &mut transform.position,
            Self::Anchor => &mut transform.anchor,
            Self::Scale => &mut transform.scale,
            Self::Shear => &mut transform.shear,
        }
    }

    pub fn normalize(self, value: Vec2) -> Vec2 {
        if self.lock() {
            value.max(Vec2::ZERO)
        } else {
            value
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScalarField {
    RotationDegrees,
}

impl ScalarField {
    pub const fn path(self) -> &'static str {
        match self {
            Self::RotationDegrees => "/transform/rotation_degrees",
        }
    }

    pub fn from_path(path: &str) -> Option<Self> {
        (path == Self::RotationDegrees.path()).then_some(Self::RotationDegrees)
    }

    pub fn timeline(self, transform: &Transform) -> &TimelineValue<f32> {
        match self {
            Self::RotationDegrees => &transform.rotation_degrees,
        }
    }

    pub fn timeline_mut(self, transform: &mut Transform) -> &mut TimelineValue<f32> {
        match self {
            Self::RotationDegrees => &mut transform.rotation_degrees,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TransformField {
    Vec2(Vec2Field),
    Scalar(ScalarField),
}

impl TransformField {
    pub fn from_path(path: &str) -> Option<Self> {
        Vec2Field::from_path(path)
            .map(Self::Vec2)
            .or_else(|| ScalarField::from_path(path).map(Self::Scalar))
    }

    pub fn timeline_id(self, transform: &Transform) -> uuid::Uuid {
        match self {
            Self::Vec2(field) => field.timeline(transform).id,
            Self::Scalar(field) => field.timeline(transform).id,
        }
    }
}

pub(crate) fn card(
    project: &Project,
    address: &ItemAddress,
    item: &VideoItem,
    runtime: InspectorRuntime,
) -> Option<VideoCard> {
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
    Some(
        VideoCard::new(
            TRANSFORM_CARD_KEY,
            TRANSFORM_CARD_TITLE,
            section(&item.transform, display, runtime),
        )
        .common()
        .reset(
            "/transform",
            crate::present::json(&item.natural_transform(project.canvas_size)),
            RESET_TRANSFORM_COMMIT,
        ),
    )
}

pub fn section(
    transform: &Transform,
    display: ResolvedTransform,
    runtime: InspectorRuntime,
) -> InspectorSection {
    let mut section = InspectorSection::default();
    for field in Vec2Field::ALL {
        let timeline = field.timeline(transform);
        let v = field.value(display);
        let path = field.path();
        let control = InspectorControl::new(ControlKind::LayeredVector2, path, field.label())
            .components(vec![v.x.to_string(), v.y.to_string()])
            .number(field.number())
            .width_characters(7)
            .prefixes(["X", "Y"])
            .layered(path, LayeredState::from(timeline))
            .timeline(timeline.id, vector_speed_graph(timeline, runtime))
            .live_commit(TRANSFORM_LIVE_COMMIT)
            .keyframe_commits(TRANSFORM_KEYFRAME_COMMITS);
        section.add(if field.lock() { control.lock() } else { control });
    }
    let rot_tl = &transform.rotation_degrees;
    let rot_path = ScalarField::RotationDegrees.path();
    section.add(
        InspectorControl::new(ControlKind::LayeredNumber, rot_path, "Rotation")
            .value(f64::from(display.rotation_degrees).to_string())
            .number(NumberSpec {
                drag_step: 0.1,
                digits: 1,
                unit: "°",
                ..NumberSpec::default()
            })
            .width_characters(9)
            .rotating_icon("go-up-symbolic", 0.0)
            .layered(rot_path, LayeredState::from(rot_tl))
            .timeline(rot_tl.id, scalar_graph(rot_tl, display.rotation_degrees, runtime))
            .live_commit(TRANSFORM_LIVE_COMMIT)
            .keyframe_commits(TRANSFORM_KEYFRAME_COMMITS),
    );
    section
}

pub(crate) fn vector_speed_graph(
    timeline: &TimelineValue<Vec2>,
    runtime: InspectorRuntime,
) -> Option<ScalarGraph> {
    crate::keyframe_graph::speed_graph(timeline, runtime, <Vec2 as TimelineVector>::distance)
}

pub(crate) fn scalar_graph(
    timeline: &TimelineValue<f32>,
    _display: f32,
    runtime: InspectorRuntime,
) -> Option<ScalarGraph> {
    crate::keyframe_graph::scalar_graph(timeline, runtime, f64::from)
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

    pub(crate) fn set_vector2_value(
        &self,
        target: &InspectorTarget,
        path: &str,
        first: f64,
        second: f64,
        commit: InspectorCommit<'_>,
    ) -> Result<(), String> {
        if !first.is_finite() || !second.is_finite() {
            return Err("transform vector must be finite".to_string());
        }
        let next = Vec2::new(first as f32, second as f32);
        if let Some(field) = Vec2Field::from_path(path) {
            return self.edit_transform(target, commit, |transform, runtime| {
                set_vector(field.timeline_mut(transform), runtime, field.normalize(next))
            });
        }
        let (mut timeline, runtime) = self.snapshot_json_timeline::<Vec2>(target, path, "vector")?;
        if !set_vector(&mut timeline, runtime, next)? {
            return Ok(());
        }
        self.set_live_keyframe_graph_value_with_commit(
            target,
            path,
            crate::timeline::serialize_value(&timeline),
            commit,
        )
    }

    pub(crate) fn set_transform_scalar_value(
        &self,
        target: &InspectorTarget,
        field: ScalarField,
        timeline_id: uuid::Uuid,
        value: f64,
        commit: InspectorCommit<'_>,
    ) -> Result<(), String> {
        if !value.is_finite() || !(value as f32).is_finite() {
            return Err("transform scalar is outside the supported range".into());
        }
        self.edit_transform(target, commit, |transform, runtime| {
            let timeline = field.timeline_mut(transform);
            if timeline.id != timeline_id {
                return Err("transform scalar is no longer available".into());
            }
            let time = edit_time(matches!(timeline.base, TimelineBase::Keyframes(_)), runtime)?;
            Ok(crate::keyframe_model::set_scalar_value(timeline, time, value as f32))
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
            return Err("modifier vector must be finite".to_string());
        }
        let (mut timeline, runtime) = self.snapshot_json_timeline::<Vec3>(target, path, "vector")?;
        let time = edit_time(matches!(timeline.base, TimelineBase::Keyframes(_)), runtime)?;
        if !crate::timeline_value::set_vec3_value(
            &mut timeline,
            time,
            Vec3::new(first as f32, second as f32, third as f32),
        ) {
            return Ok(());
        }
        self.set_live_keyframe_graph_value_with_commit(
            target,
            path,
            crate::timeline::serialize_value(&timeline),
            commit,
        )
    }
}

fn edit_time(keyframed: bool, runtime: InspectorRuntime) -> Result<Time, String> {
    if keyframed {
        runtime
            .keyframe_playhead
            .ok_or_else(|| "keyframe time is no longer available".to_string())
    } else {
        Ok(Time::ZERO)
    }
}

fn set_vector(
    timeline: &mut TimelineValue<Vec2>,
    runtime: InspectorRuntime,
    next: Vec2,
) -> Result<bool, String> {
    let time = edit_time(matches!(timeline.base, TimelineBase::Keyframes(_)), runtime)?;
    Ok(crate::timeline_value::set_vec2_value(timeline, time, next))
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
        let control = InspectorControl::new(ControlKind::LayeredVector2, field.path(), field.label())
            .timeline(timeline_id, None)
            .live_commit(TRANSFORM_LIVE_COMMIT);
        inspector.set_control_expression(&target, &control, true).unwrap();
        inspector
            .set_control_expression_source(&target, &control, "[x + 1, y]")
            .unwrap();
        inspector.set_control_expression(&target, &control, false).unwrap();
        let changes = changes.borrow();
        assert_eq!(
            changes.iter().map(|c| c.inspector).collect::<Vec<_>>(),
            [true, false, true]
        );
        assert!(changes.iter().all(|c| c.video && c.live_preview));
    }
}
