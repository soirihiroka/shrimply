use super::*;
impl Source {
    pub(super) fn record_frame(
        &mut self,
        prepared: &Prepared,
        time: ebi_core::Fraction,
        canvas: CanvasSize,
        mode: VideoMode,
    ) -> Result<Arc<Recording>, String> {
        let key = format!(
            "{}:{}:{}",
            prepared.fingerprint, canvas.width, canvas.height
        );
        if self
            .scene
            .as_ref()
            .is_none_or(|(previous, _)| previous != &key)
        {
            self.scene = Some((
                key,
                self.renderer.prepare(
                    prepared
                        .animation_for_viewport(canvas.width, canvas.height)
                        .map_err(|e| e.to_string())?,
                )?,
            ));
        }
        let scene = &self.scene.as_ref().expect("prepared Ebi scene").1;
        let mut options = Options::for_animation(scene.animation());
        options.encode_png = false;
        self.renderer.record_gpu_video(scene, time, &options, mode)
    }
}
/// Preview and inspection must use exactly the same source clock.
pub(super) fn sample_time(
    item: &VideoItem,
    position: Time,
    prepared: &ebi_runtime::ebi_lang::Prepared,
) -> Option<ebi_core::Fraction> {
    let extent = prepared.source_extent().map(|seconds| Time { seconds });
    generated_source_time_with_extent(item, position, extent).map(|time| time.seconds)
}

pub(super) fn publish(
    clip: &shrimply_project_document::source_events::ClipContext,
    prepared: &Prepared,
) {
    use shrimply_project_document::source_events::{Events, publish_clip};
    publish_clip(
        clip,
        Events {
            duration: Time {
                seconds: prepared.animation.duration,
            },
            natural_duration: prepared.natural_duration().map(|seconds| Time { seconds }),
            index: prepared.time_map.event_index(),
        },
    );
}
