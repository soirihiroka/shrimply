use panko::Vec2;
use shrimply_project_document::{CanvasSize, ResolvedTransform, Transform, VideoItem};
use shrimply_property_model::timeline_value::TimelineValue;

use crate::{Element, child};

pub fn audio_enabled(node: Element<'_>) -> bool {
    let mut channels = node
        .children()
        .filter(|node| {
            node.has_tag_name("audio-channel-source") || node.has_tag_name("audio-role-source")
        })
        .peekable();
    channels.peek().is_none()
        || channels.any(|channel| {
            channel.attribute("enabled") != Some("0") && channel.attribute("active") != Some("0")
        })
}

pub fn volume(node: Element<'_>) -> f32 {
    child(node, "adjust-volume")
        .filter(|adjust| adjust.attribute("enabled") != Some("0"))
        .and_then(|adjust| adjust.attribute("amount"))
        .and_then(|value| value.strip_suffix("dB"))
        .and_then(scalar)
        .unwrap_or_default()
}

pub fn visual(
    node: Element<'_>,
    canvas: CanvasSize,
    size: Option<CanvasSize>,
    item: &mut VideoItem,
) {
    let size = if item.source_width > 0 && item.source_height > 0 {
        CanvasSize {
            width: item.source_width,
            height: item.source_height,
        }
    } else {
        size.unwrap_or(canvas)
    };
    item.source_width = size.width;
    item.source_height = size.height;
    let conform = child(node, "adjust-conform").and_then(|adjust| adjust.attribute("type"));
    let mut transform = match conform {
        Some("fill") => ResolvedTransform::cover(canvas, size.width, size.height),
        Some("none") => ResolvedTransform::natural_size(canvas, size.width, size.height),
        _ => ResolvedTransform::contain(canvas, size.width, size.height),
    };
    item.default_transform = Some(Transform::from_resolved(transform));
    if let Some(adjust) =
        child(node, "adjust-transform").filter(|node| node.attribute("enabled") != Some("0"))
    {
        let conformed_height = size.height as f32 * transform.scale.y;
        if let Some(scale) = adjust.attribute("scale").and_then(vector) {
            transform.scale *= scale;
        }
        if let Some(position) = adjust.attribute("position").and_then(vector) {
            transform.position += Vec2::new(position.x, -position.y) * (conformed_height / 100.0);
        }
        if let Some(anchor) = adjust.attribute("anchor").and_then(vector) {
            transform.anchor += Vec2::new(anchor.x, -anchor.y) * (size.height as f32 / 100.0);
        }
        if let Some(rotation) = adjust.attribute("rotation").and_then(scalar) {
            transform.rotation_degrees = -rotation;
        }
    }
    item.transform = Transform::from_resolved(transform);
    if let Some(opacity) = child(node, "adjust-blend")
        .filter(|adjust| adjust.attribute("enabled") != Some("0"))
        .and_then(|adjust| adjust.attribute("amount"))
        .and_then(scalar)
    {
        item.compositing.opacity = TimelineValue::new_const(opacity.clamp(0.0, 1.0));
    }
}

fn scalar(value: &str) -> Option<f32> {
    value.parse::<f32>().ok().filter(|value| value.is_finite())
}

fn vector(value: &str) -> Option<Vec2> {
    let mut components = value.split_whitespace();
    let x = scalar(components.next()?)?;
    let y = scalar(components.next()?)?;
    Some(Vec2::new(x, y))
}
