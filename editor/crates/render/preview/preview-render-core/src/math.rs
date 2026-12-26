/// Incoming transition frames can precede the nominal edit point.
pub(super) fn clip_entry(
    items: &[shrimply_project_document::VideoItem],
    index: usize,
) -> panko_core::Time {
    let item = &items[index];
    if let Some(prev) = index.checked_sub(1).map(|i| &items[i])
        && let Some(transition) = &prev.transitions.to_next
        && transition.target_item_id == item.id
        && prev.end == item.start
    {
        panko_media::clip_transition_bounds(item.start, transition.duration).0
    } else {
        item.start
    }
}

/// The sole layer already contains the final canvas pixels.
pub fn can_use_layer_buffer(plan: &crate::FramePlan, background: u32) -> bool {
    let [layer] = plan.layers.as_slice() else {
        return false;
    };
    let parameters = layer.parameters;
    let size = (plan.width, plan.height);
    plan.external_layers.is_empty()
        && layer.accepts_bounded_canvas()
        && layer.morph_scene.is_none()
        && layer.render_size == size
        && parameters.opacity == 1.0
        && (parameters.source_width, parameters.source_height) == size
        && match &layer.source {
            crate::Source::Video(video) => {
                (video.native().width(), video.native().height()) == size
            }
            crate::Source::Image(image) | crate::Source::RasterFrame(image) => {
                image.size() == [size.0, size.1] && image.is_opaque()
            }
            // Ika's straight-alpha output already clears RGB in transparent pixels.
            crate::Source::Generated(frame) => {
                background == 0
                    && !frame.canvas_bounds_supported()
                    && (frame.render_size.width, frame.render_size.height) == size
            }
            _ => false,
        }
}

/// Fit simple interactive video layers to the preview's physical pixel extent.
pub fn playback_extent(plan: &crate::FramePlan, bounds: Option<[u32; 2]>) -> (u32, u32) {
    let size = (plan.width, plan.height);
    let Some([width, height]) = bounds.filter(|bounds| !bounds.contains(&0)) else {
        return size;
    };
    if (plan.width <= width && plan.height <= height)
        || !plan.accuracy.continuous_playback()
        || plan.accuracy.content_accurate()
        || can_use_layer_buffer(plan, 0)
        || !plan.external_layers.is_empty()
        || !plan.layers.iter().all(|layer| {
            !layer.has_effects()
                && layer.morph_scene.is_none()
                && match &layer.source {
                    crate::Source::Image(_)
                    | crate::Source::LayeredImage(_)
                    | crate::Source::Background(_)
                    | crate::Source::RasterFrame(_)
                    | crate::Source::Video(_) => true,
                    crate::Source::Generated(frame) => frame.canvas_bounds_supported(),
                    _ => false,
                }
                && layer.parameters.sample_method
                    != shrimply_render_core::VideoSampleMethod::Nearest
                && shrimply_render_core::normal_rgba_layer(&layer.parameters)
        })
    {
        return size;
    }
    let (w, h) = (u64::from(plan.width), u64::from(plan.height));
    if u64::from(width) * h <= u64::from(height) * w {
        (width, ((h * u64::from(width) / w) as u32).max(1))
    } else {
        (((w * u64::from(height) / h) as u32).max(1), height)
    }
}

/// Include both mip levels sampled by trilinear filtering at this scale.
pub fn preview_mip_levels(source: [u32; 2], target: panko::Vec2) -> u32 {
    let source = panko::Vec2::new(source[0] as f32, source[1] as f32);
    let ratio = (source / target.max(panko::Vec2::ONE)).max_element();
    1 + ratio.max(1.0).log2().ceil() as u32
}

/// Rasterize a native vector at preview resolution before computing its tight bounds.
pub fn resize_playback_canvas(
    layer: &mut crate::Layer,
    authored: (u32, u32),
    preview: (u32, u32),
) -> bool {
    if layer.scope_source.is_some()
        || !layer.accepts_bounded_canvas()
        || layer.render_size != authored
    {
        return false;
    }
    match &mut layer.source {
        crate::Source::Generated(frame)
            if frame.viewport_raster
                && (frame.render_size.width, frame.render_size.height) == authored =>
        {
            frame.render_size.width = preview.0;
            frame.render_size.height = preview.1;
        }
        // Scaled stacks contain only viewport-rasterized vectors.
        crate::Source::CanvasStack(_) => {}
        _ => return false,
    }
    layer.render_size = preview;
    layer.parameters.source_width = preview.0;
    layer.parameters.source_height = preview.1;
    layer.parameters.rgba_pitch = preview.0 * size_of::<u32>() as u32;
    true
}

/// Use the same slot-to-frame mapping before and after recording. Keep the
/// user's animated position, anchor, scale and rotation outside this mapping.
pub(crate) fn live_clip_frame_transform(
    item: &shrimply_project_document::VideoItem,
    size: [u32; 2],
    display: [u32; 2],
    rotation: i32,
) -> panko::Mat3 {
    use shrimply_video_recording::live_preview::oriented_size;
    let bounds =
        shrimply_preview_interaction_nori::provider::live_frame_bounds(item, display, rotation);
    panko_geometry::ResolvedTransform2D {
        position: bounds.center(),
        anchor: oriented_size(size, 0) * 0.5,
        scale: bounds.size() / oriented_size(size, rotation),
        rotation_degrees: rotation as f32,
        ..panko_geometry::ResolvedTransform2D::IDENTITY
    }
    .matrix()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CompositeAccuracy, Layer, Scene, Source};
    use panko_core::Time;
    use shrimply_project_document::project::{
        CanvasSize, Color, Project, VideoItem, VideoItemContent, VisualTrack,
    };
    use shrimply_property_model::timeline_value::TimelineValue;
    use shrimply_visual_core::generated::CanvasExtent;

    #[test]
    fn playback_keeps_portrait_camera_frames_inside_the_live_clip() {
        let item = VideoItem::live_video_item(
            CanvasSize {
                width: 1920,
                height: 1080,
            },
            Time::ZERO,
            Time::from_seconds(3),
            Default::default(),
        );
        let pixels = [1280, 720];
        for rotation in [90, 270] {
            let map = live_clip_frame_transform(&item, pixels, pixels, rotation);
            let center = map.transform_point2(panko::vec2(640., 360.));
            assert!(center.distance(panko::vec2(960., 540.)) < 0.001);
            let corner = map.transform_point2(panko::Vec2::ZERO);
            let expected = if rotation == 90 {
                panko::vec2(1263.75, 0.)
            } else {
                panko::vec2(656.25, 1080.)
            };
            assert!(corner.distance(expected) < 0.001);
        }
    }

    #[test]
    fn playback_retains_static_shapes_and_replaces_them_at_a_cut() {
        let mut project = Project {
            canvas_size: CanvasSize {
                width: 1920,
                height: 1080,
            },
            ..Project::default()
        };
        let cut = Time::from_seconds(2);
        let first = VideoItem::shape_item(project.canvas_size, Time::ZERO, cut);
        let mut second = VideoItem::shape_item(project.canvas_size, cut, Time::from_seconds(4));
        let VideoItemContent::Shape(shape) = &mut second.content else {
            panic!("expected a shape");
        };
        shape.fill = TimelineValue::<Color<u8>>::new_const(Color::<u8>::WHITE);
        project.video_tracks = vec![VisualTrack {
            items: vec![first, second].into(),
            ..VisualTrack::default()
        }];
        project.ensure_ids();

        let authored = (1920, 1080);
        let viewport = (960, 540);
        let key = |layer: &Layer| {
            let Source::Generated(frame) = &layer.source else {
                panic!("expected a native Ika canvas");
            };
            frame
                .canvas_key(CanvasExtent::Tiled)
                .expect("static shape cache key")
        };
        let mut scene = Scene::default();
        let mut render = |time, accuracy| {
            scene
                .prepare(&project, time, accuracy)
                .unwrap()
                .expect("prepared shape frame")
        };
        let quality = CompositeAccuracy::CONTINUOUS_TIME_ACCURATE;
        let mut beginning = render(Time::ZERO, quality);
        assert_eq!(playback_extent(&beginning, Some([960, 540])), viewport);
        let authored_key = key(&beginning.layers[0]);
        assert!(resize_playback_canvas(
            &mut beginning.layers[0],
            authored,
            viewport
        ));
        let viewport_key = key(&beginning.layers[0]);
        assert!(authored_key != viewport_key);

        let mut same_clip = render(Time::from_seconds(1), quality);
        assert!(resize_playback_canvas(
            &mut same_clip.layers[0],
            authored,
            viewport
        ));
        assert!(key(&same_clip.layers[0]) == viewport_key);
        let mut next_clip = render(cut, quality);
        assert!(resize_playback_canvas(
            &mut next_clip.layers[0],
            authored,
            viewport
        ));
        assert!(key(&next_clip.layers[0]) != viewport_key);

        let mut captured = render(Time::ZERO, CompositeAccuracy::FULLY_ACCURATE);
        assert_eq!(playback_extent(&captured, Some([960, 540])), authored);
        assert!(key(&captured.layers[0]) == authored_key);

        let focused = &mut captured.layers[0];
        focused.scope_source = Some(crate::ScopeSource::Current);
        let extent = focused.canvas_extent(true);
        let Source::Generated(frame) = &focused.source else {
            panic!("expected a native Ika canvas");
        };
        use shrimply_visual_core::generated::canvas_region;
        let canvas =
            ika::gpu::canvas::Canvas::new([frame.render_size.width, frame.render_size.height]);
        frame.draw_on(&canvas, 1.).unwrap();
        let waveform = canvas_region(&canvas, extent).unwrap();
        let padded = canvas_region(&canvas, CanvasExtent::Tiled).unwrap();
        assert!((0..2).all(|axis| waveform.size[axis] < padded.size[axis]));
    }
}
