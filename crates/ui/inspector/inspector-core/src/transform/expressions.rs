use shrimply_editor_state::player_state::ProjectChange;
use shrimply_project_document::project::{ItemAddress, Transform};
use shrimply_property_model::timeline_value::{TimelineExpressionValue, TimelineValue};

use super::{ScalarField, TransformField, Vec2Field};
use crate::{
    InspectorCommit, InspectorController, InspectorExpressionOutput, InspectorTarget,
    model::EditKind,
};

pub const TOGGLE_COMMIT: &str = "video-transform-expression";
pub const SOURCE_COMMIT: &str = "transform-expression";

pub fn source(transform: &Transform, field: TransformField) -> Option<&str> {
    match field {
        TransformField::Vec2(field) => field.timeline(transform).expression.as_ref(),
        TransformField::Scalar(field) => field.timeline(transform).expression.as_ref(),
    }
    .map(|expression| expression.source.as_str())
}

pub fn enabled(transform: &Transform, field: TransformField) -> bool {
    match field {
        TransformField::Vec2(field) => field.timeline(transform).expression.as_ref(),
        TransformField::Scalar(field) => field.timeline(transform).expression.as_ref(),
    }
    .is_some_and(|expression| expression.enabled)
}

pub fn format_vec2(field: Vec2Field, value: glam::Vec2) -> String {
    let number = field.number();
    let digits =
        usize::try_from(number.digits).expect("transform vector digits must be nonnegative");
    let x = format_number(f64::from(value.x), digits);
    let y = format_number(f64::from(value.y), digits);
    let unit = number.unit;
    format!("X {x}{unit}  Y {y}{unit}")
}

pub fn format_scalar(field: ScalarField, value: f32) -> String {
    let number = field.number();
    format!(
        "{}{}",
        format_number(
            f64::from(value),
            usize::try_from(number.digits).expect("transform scalar digits must be nonnegative"),
        ),
        number.unit,
    )
}

fn format_number(value: f64, digits: usize) -> String {
    let value = if value.abs() < 10.0_f64.powi(-(digits as i32)) / 2.0 {
        0.0
    } else {
        value
    };
    format!("{value:.digits$}")
}

impl InspectorController {
    pub fn set_transform_expression_enabled(
        &self,
        target: &InspectorTarget,
        field: TransformField,
        timeline_id: uuid::Uuid,
        enabled: bool,
        commit: InspectorCommit<'_>,
    ) -> Result<(), String> {
        self.ensure_timeline(target, field.path(), timeline_id)?;
        match field {
            TransformField::Vec2(field) => {
                let (mut timeline, _) = self.vector2_timeline(target, field.path())?;
                if !crate::timeline_value::vector::vec2::set_expression_enabled(
                    &mut timeline,
                    enabled,
                ) {
                    return Ok(());
                }
                self.replace_transform_expression(
                    target,
                    EditKind::Structural,
                    field.path(),
                    serde_json::to_value(timeline).expect("transform vector must serialize"),
                    commit,
                )
            }
            TransformField::Scalar(field) => {
                let mut timeline = self.scalar_timeline(target, field.path())?;
                if !crate::keyframe_model::set_expression_enabled(
                    &mut timeline,
                    enabled,
                    crate::timeline_value::SCALAR_EXPRESSION_DEFAULT,
                ) {
                    return Ok(());
                }
                self.replace_transform_expression(
                    target,
                    EditKind::Structural,
                    field.path(),
                    serde_json::to_value(timeline).expect("transform scalar must serialize"),
                    commit,
                )
            }
        }
    }

    pub fn set_transform_expression_source(
        &self,
        target: &InspectorTarget,
        field: TransformField,
        timeline_id: uuid::Uuid,
        source: String,
        commit: InspectorCommit<'_>,
    ) -> Result<(), String> {
        self.ensure_timeline(target, field.path(), timeline_id)?;
        match field {
            TransformField::Vec2(field) => {
                let (mut timeline, _) = self.vector2_timeline(target, field.path())?;
                if !crate::timeline_value::vector::vec2::set_expression_source(
                    &mut timeline,
                    source,
                ) {
                    return Ok(());
                }
                self.replace_transform_expression(
                    target,
                    EditKind::Live,
                    field.path(),
                    serde_json::to_value(timeline).expect("transform vector must serialize"),
                    commit,
                )
            }
            TransformField::Scalar(field) => {
                let mut timeline = self.scalar_timeline(target, field.path())?;
                if !crate::timeline_value::scalar::set_expression_source(&mut timeline, source) {
                    return Ok(());
                }
                self.replace_transform_expression(
                    target,
                    EditKind::Live,
                    field.path(),
                    serde_json::to_value(timeline).expect("transform scalar must serialize"),
                    commit,
                )
            }
        }
    }

    pub fn transform_vec2_expression_output(
        &self,
        target: &InspectorTarget,
        field: Vec2Field,
        timeline_id: uuid::Uuid,
    ) -> Result<Option<InspectorExpressionOutput<glam::Vec2>>, String> {
        transform_expression_output(self, target, timeline_id, |transform| {
            field.timeline(transform)
        })
    }

    pub fn transform_scalar_expression_output(
        &self,
        target: &InspectorTarget,
        field: ScalarField,
        timeline_id: uuid::Uuid,
    ) -> Result<Option<InspectorExpressionOutput>, String> {
        transform_expression_output(self, target, timeline_id, |transform| {
            field.timeline(transform)
        })
    }

    fn replace_transform_expression(
        &self,
        target: &InspectorTarget,
        kind: EditKind,
        path: &str,
        timeline: serde_json::Value,
        commit: InspectorCommit<'_>,
    ) -> Result<(), String> {
        self.replace_value_with_commit(
            target,
            kind,
            path,
            timeline,
            Some(ProjectChange {
                video: true,
                live_preview: true,
                inspector: kind == EditKind::Structural,
                ..ProjectChange::default()
            }),
            commit,
        )
    }
}

fn transform_expression_output<T: TimelineExpressionValue>(
    inspector: &InspectorController,
    target: &InspectorTarget,
    timeline_id: uuid::Uuid,
    timeline: impl for<'a> Fn(&'a Transform) -> &'a TimelineValue<T>,
) -> Result<Option<InspectorExpressionOutput<T>>, String> {
    if &inspector.target() != target {
        return Err("inspector target changed".to_string());
    }
    let InspectorTarget::Item(address @ ItemAddress::Video { .. }) = target else {
        return Err("transform expression target is not a video item".to_string());
    };
    let player = crate::model::player_snapshot(&inspector.player_state);
    let project = inspector.project.borrow();
    let item = project
        .video_item(address)
        .ok_or_else(|| "transform expression item is no longer available".to_string())?;
    let timeline = timeline(&item.transform);
    if timeline.id != timeline_id {
        return Err("transform expression timeline is no longer available".to_string());
    }
    if !active(timeline) {
        return Ok(None);
    }
    let audio =
        inspector
            .audio_sampler
            .borrow_mut()
            .sample(&project, player.position, player.revision);
    let outcome = crate::timeline_value::evaluate_visual_expression(
        &project,
        address,
        player.position,
        &audio,
        &mut inspector.expression_cache.borrow_mut(),
        timeline,
    )
    .ok_or_else(|| "transform expression time is no longer available".to_string())?;
    Ok(Some(InspectorExpressionOutput {
        value: outcome.value,
        error: outcome.error,
    }))
}

fn active<T: shrimply_property_model::timeline_value::TimelineValueType>(
    timeline: &TimelineValue<T>,
) -> bool {
    timeline
        .expression
        .as_ref()
        .is_some_and(|expression| expression.enabled && !expression.source.trim().is_empty())
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, rc::Rc};

    use shrimply_editor_state::player_state::{self, PlayerEvent};
    use shrimply_math_core::Time;
    use shrimply_project_document::project::{Project, VideoItem, VisualTrack};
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
        let field = TransformField::Vec2(field);
        inspector
            .set_transform_expression_enabled(
                &target,
                field,
                timeline_id,
                true,
                InspectorCommit::Deferred,
            )
            .unwrap();
        inspector
            .set_transform_expression_source(
                &target,
                field,
                timeline_id,
                "[x + 1, y]".into(),
                InspectorCommit::Deferred,
            )
            .unwrap();
        inspector
            .set_transform_expression_enabled(
                &target,
                field,
                timeline_id,
                false,
                InspectorCommit::Deferred,
            )
            .unwrap();
        let changes = changes.borrow();
        assert_eq!(
            changes
                .iter()
                .map(|change| change.inspector)
                .collect::<Vec<_>>(),
            [true, false, true]
        );
        assert!(
            changes
                .iter()
                .all(|change| change.video && change.live_preview)
        );
    }
}
