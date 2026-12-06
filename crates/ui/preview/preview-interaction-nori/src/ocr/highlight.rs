use panko::{Color, LayerBlendMode, Vec2};
use shrimply_project_document::project::{
    ItemAddress, Project, ProjectItem, ResolvedTransform, Time, Transform, VideoItem,
    VideoItemContent,
};
use shrimply_property_model::timeline_value::{
    Interpolation, TimelineBase, TimelineValue, TimelineVectorKeyframe,
};

use super::{Selection, math};

const MARKER_YELLOW: Color<u8> = Color::<u8>::from_rgb(255, 221, 65);

impl Selection {
    /// Insert each detected region above the source layers in the same edit.
    pub fn insert_highlights(
        &self,
        project: &mut Project,
        position: Time,
        duration: Time,
    ) -> Result<Vec<ItemAddress>, String> {
        let canvas = project.canvas_size;
        let step = project.frame_step();
        let project_end = project.duration();
        let start = position.snapped(step).min(project_end.saturating_sub(step));
        let end = start
            .saturating_add(duration)
            .snapped(step)
            .min(project_end);
        if end <= start {
            return Err("There is no timeline space for the selection".into());
        }
        let reveal = Time::from_fraction(1, 2)
            .snapped(step)
            .min(end.saturating_sub(start).saturating_sub(step));
        let rectangles: Vec<_> = self
            .quads(Vec2::new(canvas.width as f32, canvas.height as f32))
            .filter_map(math::text_rectangle)
            .collect();
        if rectangles.is_empty() {
            return Err("The selection has no usable text bounds".into());
        }
        let group = (rectangles.len() > 1).then(|| shrimply_timeline_edit::next_group_id(project));
        rectangles
            .into_iter()
            .map(|(origin, size, rotation_degrees)| {
                let mut item = VideoItem::shape_item(canvas, start, end);
                item.transform = Transform::from_resolved(ResolvedTransform {
                    position: origin,
                    rotation_degrees,
                    ..ResolvedTransform::IDENTITY
                });
                item.group_id = group;
                item.compositing.blend_mode = TimelineValue::new_const(LayerBlendMode::Darken);
                let VideoItemContent::Shape(shape) = &mut item.content else {
                    unreachable!("shape constructor must create a shape")
                };
                shape.fill = TimelineValue::new_const(MARKER_YELLOW);
                shape.size = if reveal == Time::ZERO {
                    TimelineValue::new_const(size)
                } else {
                    TimelineValue::new(TimelineBase::Keyframes(vec![
                        TimelineVectorKeyframe {
                            id: uuid::Uuid::new_v4(),
                            time: Time::ZERO,
                            value: Vec2::new(0.0, size.y),
                            interpolation_to_next: Interpolation::Spring,
                        },
                        TimelineVectorKeyframe {
                            id: uuid::Uuid::new_v4(),
                            time: reveal,
                            value: size,
                            interpolation_to_next: Interpolation::Linear,
                        },
                    ]))
                };
                project
                    .insert_item_on_new_track(&[], ProjectItem::Video(Box::new(item)))
                    .ok_or_else(|| "Could not add the selection to the timeline".into())
            })
            .collect()
    }
}
