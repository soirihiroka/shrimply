/// An opaque native video already covers the canvas without compositing changes.
#[cfg(any(
    target_os = "linux",
    windows,
    target_os = "android",
    target_os = "macos"
))]
pub fn is_unmodified_video(plan: &crate::FramePlan) -> bool {
    let [layer] = plan.layers.as_slice() else {
        return false;
    };
    let crate::Source::Video(video) = &layer.source else {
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
        && (video.native().width(), video.native().height()) == size
}
