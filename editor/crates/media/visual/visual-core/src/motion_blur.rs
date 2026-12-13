use panko_geometry::ComposedTransform2D;
use shrimply_project_document::project::{
    MAX_MOTION_BLUR_SAMPLES, MAX_MOTION_BLUR_SHUTTER_ANGLE_DEGREES,
    MAX_MOTION_BLUR_SHUTTER_PHASE_DEGREES, MIN_MOTION_BLUR_SAMPLES,
    MIN_MOTION_BLUR_SHUTTER_ANGLE_DEGREES, MIN_MOTION_BLUR_SHUTTER_PHASE_DEGREES, Project, Time,
    VideoItem,
};
use shrimply_project_evaluation::{
    FrameAudioAnalysis, TransformExpressionCache, resolve_item_transform_with_audio,
};

const BEST_EFFORT_MOTION_BLUR_SAMPLE_CAP: u32 = 8;

pub struct Request<'a> {
    pub project: &'a Project,
    pub item: &'a VideoItem,
    pub position: Time,
    pub current: ComposedTransform2D,
    pub content_accurate: bool,
}

/// Sample the item's transform at the existing rational shutter positions.
/// Content/media and modifier animation remain at the current frame time.
pub fn sample_transforms(
    request: Request<'_>,
    expressions: &mut TransformExpressionCache,
    mut audio: impl FnMut(Time) -> FrameAudioAnalysis,
) -> Option<Vec<ComposedTransform2D>> {
    let Request {
        project,
        item,
        position,
        current,
        content_accurate,
    } = request;
    let mb = &item.motion_blur;
    if !mb.enabled {
        return None;
    }
    let mut samples = mb
        .samples
        .clamp(MIN_MOTION_BLUR_SAMPLES, MAX_MOTION_BLUR_SAMPLES);
    if !content_accurate {
        samples = samples.min(BEST_EFFORT_MOTION_BLUR_SAMPLE_CAP);
    }
    let transforms: Vec<_> = panko_media::motion_blur_sample_positions(
        position,
        item.start,
        item.end,
        project.fps,
        mb.shutter_angle_degrees.clamp(
            MIN_MOTION_BLUR_SHUTTER_ANGLE_DEGREES,
            MAX_MOTION_BLUR_SHUTTER_ANGLE_DEGREES,
        ),
        mb.shutter_phase_degrees.clamp(
            MIN_MOTION_BLUR_SHUTTER_PHASE_DEGREES,
            MAX_MOTION_BLUR_SHUTTER_PHASE_DEGREES,
        ),
        samples,
    )
    .into_iter()
    .map(|sample_pos| {
        if sample_pos == position {
            current
        } else {
            resolve_item_transform_with_audio(
                project,
                item,
                sample_pos,
                &audio(sample_pos),
                expressions,
            )
            .composed()
        }
    })
    .collect();
    (!transforms.iter().all(|sample| *sample == current)).then_some(transforms)
}
