/// An opaque native video already covers the canvas without compositing changes.
#[cfg(any(
    target_os = "linux",
    windows,
    target_os = "android",
    target_os = "macos"
))]
pub fn unmodified_video(
    plan: &crate::FramePlan,
) -> Option<&std::sync::Arc<shrimply_visual_frame::VideoFrame>> {
    let [layer] = plan.layers.as_slice() else {
        return None;
    };
    let crate::Source::Video(video) = &layer.source else {
        return None;
    };
    let parameters = layer.parameters;
    if !plan.external_layers.is_empty()
        || !layer.accepts_bounded_canvas()
        || layer.morph_scene.is_some()
        || layer.render_size != (plan.width, plan.height)
        || parameters.opacity != 1.0
        || (parameters.source_width, parameters.source_height) != (plan.width, plan.height)
        || (video.native().width(), video.native().height()) != (plan.width, plan.height)
    {
        None
    } else {
        Some(video)
    }
}
