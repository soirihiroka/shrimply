pub mod shape;
pub mod text;

use shrimply_project_document::project::{CanvasSize, VideoItem, VideoItemContent};
use shrimply_property_model::{Color, FontFamily, timeline_value::TimelineValue};

use crate::{ControlKind, InspectorControl, InspectorRuntime, VideoCard};

pub fn cards(
    item: &VideoItem,
    canvas_size: CanvasSize,
    runtime: InspectorRuntime,
    default_text_font: Option<&FontFamily>,
) -> Option<[VideoCard; 2]> {
    match &item.content {
        VideoItemContent::Shape(shape) => Some(shape::cards(shape, canvas_size, runtime)),
        VideoItemContent::Text(text) => {
            Some(text::cards(text, canvas_size, runtime, default_text_font))
        }
        _ => None,
    }
}

pub fn set_field(item: &mut VideoItem, path: &str, value: &str) -> Option<Result<bool, String>> {
    matches!(&item.content, VideoItemContent::Text(_))
        .then(|| text::set_field(item, path, value))
        .flatten()
}

pub fn is_timeline_control(control: &InspectorControl) -> bool {
    let path = control
        .timeline_path
        .as_deref()
        .unwrap_or(control.path.as_str());
    matches!(
        control.kind,
        ControlKind::LayeredNumber
            | ControlKind::LayeredSelector
            | ControlKind::LayeredVector2
            | ControlKind::LayeredVector3
            | ControlKind::LayeredColor
            | ControlKind::LayeredText
    ) && (shape::is_timeline_path(path) || text::is_timeline_path(path))
}

pub(crate) fn integer_value<'a>(
    item: &'a VideoItem,
    path: &str,
    id: uuid::Uuid,
) -> Option<&'a TimelineValue<u32>> {
    shape::integer_value(item, path, id)
}

pub(crate) fn color_value<'a>(
    item: &'a VideoItem,
    path: &str,
    id: uuid::Uuid,
) -> Option<&'a TimelineValue<Color<u8>>> {
    shape::color_value(item, path, id).or_else(|| text::color_value(item, path, id))
}

pub(crate) fn text_value<'a>(
    item: &'a VideoItem,
    path: &str,
    id: uuid::Uuid,
) -> Option<&'a TimelineValue<String>> {
    text::text_value(item, path, id)
}

#[derive(Clone, Copy)]
pub(crate) enum StepTimeline {
    Shape,
    Rounding,
    HorizontalAlign,
    VerticalAlign,
    Direction,
    FontStyle,
}

pub(crate) fn step_timeline(path: &str) -> Option<StepTimeline> {
    match path {
        shape::SHAPE_PATH => Some(StepTimeline::Shape),
        shape::ROUNDING_PATH => Some(StepTimeline::Rounding),
        text::HORIZONTAL_ALIGN_PATH => Some(StepTimeline::HorizontalAlign),
        text::VERTICAL_ALIGN_PATH => Some(StepTimeline::VerticalAlign),
        text::DIRECTION_PATH => Some(StepTimeline::Direction),
        text::FONT_STYLE_PATH => Some(StepTimeline::FontStyle),
        _ => None,
    }
}
