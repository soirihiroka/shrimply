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
