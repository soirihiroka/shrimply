use panko::{Color, Vec2};
use shrimply_project_document::project::{
    ItemAddress, Project, ProjectItem, ResolvedTransform, Time, TrackAddress, Transform, VideoItem,
    VideoItemContent,
};
use shrimply_project_document::timeline_search::{collides, overlapping_disjoint};
use shrimply_property_model::timeline_value::{
    Interpolation, TimelineBase, TimelineBool, TimelineValue, TimelineVectorKeyframe,
};

use super::{HIGHLIGHT_ALPHA, Selection, math};

impl Selection {
    /// Insert each detected region above the source layers in the same edit.
    pub fn insert_highlights(
        &self,
        project: &mut Project,
        position: Time,
        duration: Time,
        color: Color<u8>,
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
        let first_overlay_track = project
            .video_tracks
            .iter()
            .rposition(|track| {
                track.enabled
                    && overlapping_disjoint(&track.items, start, end).any(|(_, item)| {
                        item.start < end
                            && item.end > start
                            && (!matches!(
                                item.visibility.base,
                                TimelineBase::Const(TimelineBool::False)
                            ) || item
                                .visibility
                                .expression
                                .as_ref()
                                .is_some_and(|expression| expression.enabled))
                    })
            })
            .map_or(0, |index| index + 1);
        let mut tracks = project.video_tracks[first_overlay_track..]
            .iter()
            .filter(|track| track.enabled && !collides(&track.items, start, end))
            .take(rectangles.len())
            .map(|track| TrackAddress::Video {
                sequence_path: Vec::new(),
                track_id: track.id,
            })
            .collect::<Vec<_>>()
            .into_iter();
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
                item.compositing.opacity = TimelineValue::new_const(HIGHLIGHT_ALPHA);
                let VideoItemContent::Shape(shape) = &mut item.content else {
                    unreachable!("shape constructor must create a shape")
                };
                shape.fill = TimelineValue::new_const(color);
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
                let item = ProjectItem::Video(Box::new(item));
                if let Some(track) = tracks.next() {
                    project.insert_item(&track, item)
                } else {
                    project.insert_item_on_new_track(&[], item)
                }
                .ok_or_else(|| "Could not add the selection to the timeline".into())
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use panko::LayerBlendMode;
    use shrimply_compute_client::ocr::{Line, Token};
    use shrimply_preview_provider_nori::{PreviewViewport, Rect};
    use shrimply_project_document::project::VisualTrack;

    #[test]
    fn ocr_highlights_reuse_tracks_and_match_the_live_overlay() {
        let viewport = PreviewViewport::new(
            Vec2::splat(100.0),
            Rect::from_min_size(Vec2::ZERO, Vec2::splat(100.0)),
        );
        let mut selection = Selection::new(
            [0.2, 0.4, 0.6]
                .into_iter()
                .enumerate()
                .map(|(row, y)| Line {
                    row: row as _,
                    quad: [[0.2, y], [0.7, y], [0.7, y + 0.1], [0.2, y + 0.1]],
                    tokens: vec![Token {
                        text: "text".into(),
                        start: 0.0,
                        end: 1.0,
                    }],
                })
                .collect(),
        );
        let start = Time::from_seconds(1);
        let end = Time::from_seconds(2);
        let color = Color::<u8>::from(0xf6d32d80_u32);
        let mut project = Project::default();
        let canvas = project.canvas_size;
        let source = VideoItem::shape_item(canvas, Time::ZERO, Time::from_seconds(3));
        let mut hidden = VideoItem::shape_item(canvas, start, end);
        hidden.visibility = TimelineValue::new_const(TimelineBool::False);
        project.video_tracks = vec![
            VisualTrack::default(),
            VisualTrack {
                items: vec![source],
                ..Default::default()
            },
            VisualTrack {
                enabled: false,
                ..Default::default()
            },
            VisualTrack {
                items: vec![VideoItem::shape_item(canvas, end, Time::from_seconds(3))],
                ..Default::default()
            },
            VisualTrack::default(),
            VisualTrack {
                items: vec![hidden],
                ..Default::default()
            },
        ];
        let existing = project.video_tracks.len();
        let lanes = [project.video_tracks[3].id, project.video_tracks[4].id];

        assert!(selection.begin(viewport, Vec2::new(45.0, 25.0), 3, false));
        assert!(selection.extend(viewport, Vec2::new(45.0, 45.0)));
        let added = selection
            .insert_highlights(&mut project.clone(), start, start, color)
            .unwrap();
        assert_eq!(
            added.iter().map(ItemAddress::track_id).collect::<Vec<_>>(),
            lanes
        );

        assert!(selection.extend(viewport, Vec2::new(45.0, 65.0)));
        let added = selection
            .insert_highlights(&mut project, start, start, color)
            .unwrap();
        assert_eq!(project.video_tracks.len(), existing + 1);
        assert_eq!(
            added.iter().map(ItemAddress::track_id).collect::<Vec<_>>(),
            [lanes[0], lanes[1], project.video_tracks[existing].id]
        );
        let group = project.video_tracks[3].items[0].group_id.unwrap();
        for index in [3, 4, existing] {
            let item = &project.video_tracks[index].items[0];
            assert_eq!(
                (item.start, item.end, item.group_id),
                (start, end, Some(group))
            );
            assert!(matches!(
                item.compositing.blend_mode.base,
                TimelineBase::Const(LayerBlendMode::Normal)
            ));
            assert!(matches!(
                item.compositing.opacity.base,
                TimelineBase::Const(opacity) if opacity == HIGHLIGHT_ALPHA
            ));
            let VideoItemContent::Shape(shape) = &item.content else {
                panic!("highlight should be a shape")
            };
            assert!(matches!(shape.fill.base, TimelineBase::Const(fill) if fill == color));
            assert!(matches!(
                &shape.size.base,
                TimelineBase::Keyframes(keys)
                    if keys[0].value.x == 0.0
                    && keys[1].value.x > 0.0
                    && matches!(keys[0].interpolation_to_next, Interpolation::Spring)
            ));
        }
    }
}
