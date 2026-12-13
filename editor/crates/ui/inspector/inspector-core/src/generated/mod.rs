pub mod shape;
pub mod text;

use shrimply_project_document::project::{CanvasSize, VideoItem, VideoItemContent};
use shrimply_property_model::FontFamily;

use crate::{InspectorItem, InspectorRuntime};

pub fn cards(
    item: &VideoItem,
    canvas_size: CanvasSize,
    runtime: InspectorRuntime,
    default_text_font: Option<&FontFamily>,
) -> Option<[InspectorItem; 2]> {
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
