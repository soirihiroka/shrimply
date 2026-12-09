/// The sole layer already contains the final canvas pixels.
#[cfg(any(
    target_os = "linux",
    windows,
    target_os = "android",
    target_os = "macos"
))]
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
            crate::Source::Image(image) => image.size() == [size.0, size.1] && image.is_opaque(),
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
#[cfg(any(
    target_os = "linux",
    windows,
    target_os = "android",
    target_os = "macos"
))]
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
                    crate::Source::Image(_) | crate::Source::Video(_) => true,
                    crate::Source::Generated(frame) => frame.canvas_bounds_supported(),
                    _ => false,
                }
                && shrimply_render_core::normal_rgba_layer(&layer.parameters)
        })
    {
        return size;
    }
    let w = u64::from(plan.width);
    let h = u64::from(plan.height);
    if u64::from(width) * h <= u64::from(height) * w {
        (width, ((h * u64::from(width) / w) as u32).max(1))
    } else {
        (((w * u64::from(height) / h) as u32).max(1), height)
    }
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
    let crate::Source::Generated(frame) = &mut layer.source else {
        return false;
    };
    if !frame.viewport_raster || (frame.render_size.width, frame.render_size.height) != authored {
        return false;
    }
    frame.render_size.width = preview.0;
    frame.render_size.height = preview.1;
    layer.render_size = preview;
    layer.parameters.source_width = preview.0;
    layer.parameters.source_height = preview.1;
    layer.parameters.rgba_pitch = preview.0 as usize * size_of::<u32>();
    true
}

/// Map a preview pixel back into a retained local raster for rotation with uniform scale.
pub fn rotated_preview_sampling(
    transform: panko::Mat3,
    authored: [u32; 2],
    preview: [u32; 2],
) -> Option<(panko::Mat3, panko::Mat3)> {
    use panko::{Mat3, Vec2};
    let x = transform.x_axis.truncate();
    let y = transform.y_axis.truncate();
    let scale = x.length();
    const TRANSFORM_TOLERANCE: f32 = 0.001;
    const LOCAL_RASTER_INSET: f32 = 4.;
    // Avoid changing the allocation for floating-point variation in an animated
    // rotation's column length. The compositor still applies the exact matrix.
    const RASTER_SCALE_STEPS: f32 = 32.;
    let raster_scale = (scale * RASTER_SCALE_STEPS).round() / RASTER_SCALE_STEPS;
    if !transform.is_finite()
        || !raster_scale.is_finite()
        || raster_scale <= 0.
        || authored.contains(&0)
        || preview.contains(&0)
        || transform.z_axis.z != 1.
        || transform.x_axis.z != 0.
        || transform.y_axis.z != 0.
        || x.y.abs() < scale * TRANSFORM_TOLERANCE
        || (y.length() - scale).abs() > scale * TRANSFORM_TOLERANCE
        || x.dot(y).abs() > scale * scale * TRANSFORM_TOLERANCE
        || x.perp_dot(y) <= 0.
    {
        return None;
    }
    let viewport_scale = Vec2::from_array(preview.map(|side| side as f32))
        / Vec2::from_array(authored.map(|side| side as f32));
    let local = Mat3::from_translation(Vec2::splat(LOCAL_RASTER_INSET) / viewport_scale)
        * Mat3::from_scale(Vec2::splat(raster_scale));
    let viewport = Mat3::from_scale(viewport_scale);
    let inverse = viewport * local * transform.inverse() * viewport.inverse();
    inverse.is_finite().then_some((local, inverse))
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
    fn playback_rotated_vectors_sample_the_retained_raster_in_viewport_coordinates() {
        use panko::{Mat3, Vec2};
        let transform = Mat3::from_translation(Vec2::new(530., 220.)) * Mat3::from_angle(0.16);
        let preview_scale = Mat3::from_scale(Vec2::new(0.5, 0.25));
        let (base, inverse) =
            rotated_preview_sampling(transform, [1920, 1080], [960, 270]).unwrap();
        let point = Vec2::new(27., 45.);
        let expected = (preview_scale * base).transform_point2(point);
        let destination = (preview_scale * transform).transform_point2(point);
        assert!(
            inverse
                .transform_point2(destination)
                .abs_diff_eq(expected, 0.0001)
        );
        let half = Mat3::from_scale(Vec2::splat(0.5));
        let [authored, preview] = [[1920, 1080], [960, 270]];
        let a = rotated_preview_sampling(transform * half, authored, preview)
            .unwrap()
            .0;
        let b = rotated_preview_sampling(Mat3::from_angle(0.32) * half, authored, preview)
            .unwrap()
            .0;
        assert_eq!(a, b);
        let scaled = transform * Mat3::from_scale(Vec2::new(1.5, 1.));
        assert!(rotated_preview_sampling(scaled, [1920, 1080], [960, 270]).is_none());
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
            items: vec![first, second],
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
        let (_, waveform) = frame.record_canvas(extent).unwrap().unwrap();
        let (_, padded) = frame.record_canvas(CanvasExtent::Tiled).unwrap().unwrap();
        assert!((0..2).all(|axis| waveform.size[axis] < padded.size[axis]));
    }
}
