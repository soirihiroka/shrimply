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
                && matches!(
                    layer.source,
                    crate::Source::Image(_) | crate::Source::Video(_) | crate::Source::Generated(_)
                )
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

#[cfg(any(
    target_os = "linux",
    windows,
    target_os = "android",
    target_os = "macos"
))]
pub fn scale_playback_layers<T>(
    plan: &crate::FramePlan,
    layers: &mut [(shrimply_render_core::Nv12LayerParams, T)],
    output: (u32, u32),
) {
    use shrimply_render_core::math::{Mat3, Vec2};

    let scale = Mat3::from_scale(Vec2::new(
        plan.width as f32 / output.0 as f32,
        plan.height as f32 / output.1 as f32,
    ));
    for (layer, (parameters, _)) in plan.layers.iter().zip(layers) {
        parameters.inverse *= scale;
        // Bounded generated rasters use nearest sampling at authored size.
        if matches!(layer.source, crate::Source::Generated(_)) {
            parameters.sample_method = layer.parameters.sample_method;
        }
    }
}
