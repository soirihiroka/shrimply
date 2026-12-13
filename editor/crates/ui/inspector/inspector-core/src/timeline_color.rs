use shrimply_project_document::project::Time;
use shrimply_property_model::Color;
use shrimply_property_model::timeline_value::{
    CurveEditPolicy, CurveKeyframeInsert, TimelineValue, edit_curve_value,
};
use uuid::Uuid;

use crate::{InspectorRuntime, ScalarGraph};

pub type ColorTimeline = TimelineValue<Color<u8>>;

pub fn video_value(
    item: &shrimply_project_document::project::VideoItem,
    timeline_id: Uuid,
) -> Option<&ColorTimeline> {
    use shrimply_project_document::project::VideoItemContent;

    let content = match &item.content {
        VideoItemContent::Background(background) => background.generator.color(timeline_id),
        VideoItemContent::Paint(paint) => paint
            .palette
            .iter()
            .map(|entry| &entry.color)
            .find(|value| value.id == timeline_id),
        VideoItemContent::Obj(scene) => crate::scene_3d::color(scene, timeline_id),
        VideoItemContent::Shape(shape) => [&shape.fill, &shape.outline_color, &shape.shadow_color]
            .into_iter()
            .find(|value| value.id == timeline_id),
        VideoItemContent::Text(text) => [
            &text.color,
            &text.background_color,
            &text.outline_color,
            &text.shadow_color,
        ]
        .into_iter()
        .find(|value| value.id == timeline_id),
        _ => None,
    };
    content.or_else(|| crate::visual_modifiers::visual_modifier_color_by_id(item, timeline_id))
}

pub fn set_value(
    value: &mut ColorTimeline,
    evaluation_time: Time,
    keyframe_time: Time,
    next: Color<u8>,
) -> bool {
    let current = value.value_at(evaluation_time);
    edit_curve_value(
        value,
        keyframe_time,
        next,
        PartialEq::eq,
        CurveEditPolicy {
            unchanged_keyframe_is_noop: true,
            insert: if current == next {
                CurveKeyframeInsert::Skip
            } else {
                CurveKeyframeInsert::Default
            },
        },
    )
}

pub fn speed_graph(value: &ColorTimeline, runtime: InspectorRuntime) -> Option<ScalarGraph> {
    crate::keyframe_graph::speed_graph(value, runtime, |a, b| f64::from(a.oklaba_distance(*b)))
}
