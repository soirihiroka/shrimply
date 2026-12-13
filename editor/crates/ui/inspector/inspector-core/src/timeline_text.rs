use shrimply_project_document::project::{Time, VideoItem};
use shrimply_property_model::timeline_value::{
    DiscreteEditPolicy, Interpolation, TextInterpolation, TimelineBase, TimelineValue,
    edit_discrete_value, text_edit_count,
};
use uuid::Uuid;

use crate::{GraphPoint, GraphSegment, InspectorRuntime, ScalarGraph};

pub type TextTimeline = TimelineValue<String>;

pub fn video_value<'a>(
    item: &'a VideoItem,
    path: &str,
    timeline_id: Uuid,
) -> Option<&'a TextTimeline> {
    crate::generated::text_value(item, path, timeline_id)
        .or_else(|| crate::visual_modifiers::visual_modifier_text(item, path, timeline_id))
}

pub fn set_value(value: &mut TextTimeline, time: Time, next: String, frame_step: Time) -> bool {
    edit_discrete_value(
        value,
        time,
        next,
        |left, right| crate::keyframe_model::same_frame(left, right, frame_step),
        DiscreteEditPolicy {
            unchanged_is_noop: true,
            sort_updated_keyframe: true,
        },
    )
}

pub fn add_keyframe(value: &mut TextTimeline, time: Time, frame_step: Time) -> bool {
    let current = value.value_at(time);
    matches!(&value.base, TimelineBase::Keyframes(_)) && set_value(value, time, current, frame_step)
}

pub fn set_interpolation(
    value: &mut TextTimeline,
    owner_id: Uuid,
    interpolation: Interpolation,
) -> Result<bool, String> {
    let TimelineBase::Keyframes(keyframes) = &mut value.base else {
        return Err("text keyframes are no longer enabled".to_string());
    };
    let keyframe = keyframes
        .iter_mut()
        .find(|keyframe| keyframe.id == owner_id)
        .ok_or_else(|| "text keyframe is no longer available".to_string())?;
    if keyframe.interpolation_to_next == interpolation {
        return Ok(false);
    }
    keyframe.interpolation_to_next = interpolation;
    Ok(true)
}

pub fn text_interpolation(value: &TextTimeline, owner_id: Uuid) -> Option<TextInterpolation> {
    let TimelineBase::Keyframes(keyframes) = &value.base else {
        return None;
    };
    keyframes
        .iter()
        .find(|keyframe| keyframe.id == owner_id)
        .map(|keyframe| keyframe.text_interpolation_to_next)
}

pub fn set_text_interpolation(
    value: &mut TextTimeline,
    owner_id: Uuid,
    interpolation: TextInterpolation,
) -> Result<bool, String> {
    let TimelineBase::Keyframes(keyframes) = &mut value.base else {
        return Err("text keyframes are no longer enabled".to_string());
    };
    let keyframe = keyframes
        .iter_mut()
        .find(|keyframe| keyframe.id == owner_id)
        .ok_or_else(|| "text keyframe is no longer available".to_string())?;
    if keyframe.text_interpolation_to_next == interpolation {
        return Ok(false);
    }
    keyframe.text_interpolation_to_next = interpolation;
    Ok(true)
}

pub fn speed_graph(value: &TextTimeline, runtime: InspectorRuntime) -> Option<ScalarGraph> {
    let TimelineBase::Keyframes(keyframes) = &value.base else {
        return None;
    };
    Some(crate::keyframe_graph::graph_shell(
        runtime,
        keyframes
            .iter()
            .map(|k| GraphPoint {
                time: k.time,
                value: 0.0,
            })
            .collect(),
        keyframes
            .windows(2)
            .filter_map(|p| {
                let seconds = p[1].time.signed_sub(p[0].time).as_secs_f64();
                (seconds > f64::EPSILON).then(|| {
                    let speed = text_edit_count(
                        &p[0].value,
                        &p[1].value,
                        p[0].text_interpolation_to_next,
                    ) as f64
                        / seconds;
                    GraphSegment {
                        owner_id: p[0].id,
                        start: p[0].time,
                        end: p[1].time,
                        start_value: speed,
                        end_value: speed,
                        interpolation: crate::keyframe_graph::interpolation_index(
                            p[0].interpolation_to_next,
                        ),
                    }
                })
            })
            .collect(),
    ))
}
