use shrimply_vision::{FeatureOptions, FlowOptions, GrayImage, good_features};

pub(super) fn tracked_features(
    tracker: &mut Option<shrimply_affine_l1_stabilization::sparse::Tracker>,
    previous_gray: &GrayImage,
    current_gray: &GrayImage,
) -> Result<Vec<[f32; 6]>, String> {
    let points = good_features(
        previous_gray,
        FeatureOptions {
            maximum: 1_000,
            quality: 0.01,
            minimum_distance: 12.0,
            block_size: 3,
        },
    )?;
    if points.len() < 4 {
        return Ok(Vec::new());
    }
    Ok(tracker
        .get_or_insert_with(shrimply_affine_l1_stabilization::sparse::Tracker::default)
        .track(
            previous_gray,
            current_gray,
            &points,
            FlowOptions {
                window: 20,
                maximum_level: 3,
                iterations: 20,
                epsilon: 0.01,
                minimum_eigenvalue: 0.0001,
            },
        )?
        .into_iter()
        .filter_map(|track| {
            (track.valid && track.error.is_finite()).then_some([
                track.previous[0],
                track.previous[1],
                track.current[0],
                track.current[1],
                1.0 / (1.0 + track.error.max(0.0)),
                1.0,
            ])
        })
        .collect())
}
