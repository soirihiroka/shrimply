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
