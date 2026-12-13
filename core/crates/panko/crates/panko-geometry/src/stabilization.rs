use panko::{Mat3, Vec2, Vec3};
use rayon::prelude::*;

/// Confidence-filtered coarse-to-fine motion transfer. A robust similarity model captures
/// translation, rotation, and zoom; only its local residual is transferred to the mesh.
pub fn stabilization_mesh_motion(
    tracks: &[[f32; 6]],
    grid_width: usize,
    grid_height: usize,
    width: u32,
    height: u32,
) -> (Mat3, Vec<Vec2>, bool) {
    const MINIMUM_TRACKS: usize = 12;
    const RANSAC_ITERATIONS: usize = 96;
    const RANSAC_THRESHOLD_RATIO: f32 = 0.01;
    const MINIMUM_RANSAC_THRESHOLD: f32 = 2.0;
    const MESH_RESIDUAL_THRESHOLD_MULTIPLIER: f32 = 4.0;
    const VERTEX_SUPPORT_CELLS: f32 = 1.5;

    let valid: Vec<_> = tracks
        .iter()
        .enumerate()
        .filter_map(|(index, track)| {
            (track[5] != 0.0 && track.iter().all(|value| value.is_finite())).then_some(index)
        })
        .collect();
    let grid_size = grid_width.saturating_mul(grid_height);
    if valid.len() < MINIMUM_TRACKS || grid_size == 0 {
        return (Mat3::IDENTITY, vec![Vec2::ZERO; grid_size], true);
    }

    let threshold =
        (width.min(height).max(1) as f32 * RANSAC_THRESHOLD_RATIO).max(MINIMUM_RANSAC_THRESHOLD);
    let best = (0..RANSAC_ITERATIONS)
        .into_par_iter()
        .filter_map(|iteration| {
            let count = valid.len();
            let sample = [
                valid[iteration % count],
                valid[(iteration * 7 + count / 5 + 1) % count],
            ];
            if sample[0] == sample[1] {
                return None;
            }
            let model = fit_track_similarity(tracks, &sample)?;
            let mut inliers = Vec::new();
            let (mut confidence, mut error) = (0.0, 0.0);
            for &index in &valid {
                let residual = track_similarity_error(tracks[index], model);
                if residual <= threshold {
                    inliers.push(index);
                    let weight = tracks[index][4].max(f32::EPSILON);
                    confidence += weight;
                    error += residual * weight;
                }
            }
            Some((iteration, inliers, confidence, error))
        })
        .max_by(|left, right| {
            left.2
                .total_cmp(&right.2)
                .then_with(|| right.3.total_cmp(&left.3))
                .then_with(|| right.0.cmp(&left.0))
        })
        .map(|(_, inliers, _, _)| inliers)
        .unwrap_or_default();
    if best.len() < MINIMUM_TRACKS {
        return (Mat3::IDENTITY, vec![Vec2::ZERO; grid_size], true);
    }
    let Some(similarity) = fit_track_similarity(tracks, &best) else {
        return (Mat3::IDENTITY, vec![Vec2::ZERO; grid_size], true);
    };
    let mesh_threshold = threshold * MESH_RESIDUAL_THRESHOLD_MULTIPLIER;
    let mesh_tracks: Vec<_> = valid
        .into_iter()
        .filter(|&index| track_similarity_error(tracks[index], similarity) <= mesh_threshold)
        .collect();
    let cell = Vec2::new(
        width.max(1) as f32 / grid_width.saturating_sub(1).max(1) as f32,
        height.max(1) as f32 / grid_height.saturating_sub(1).max(1) as f32,
    );
    let support = cell * VERTEX_SUPPORT_CELLS;
    let transferred_residual: Vec<_> = (0..grid_size)
        .into_par_iter()
        .map(|index| {
            let vertex = Vec2::new((index % grid_width) as f32, (index / grid_width) as f32) * cell;
            let (mut xs, mut ys) = (Vec::new(), Vec::new());
            for &track_index in &mesh_tracks {
                let track = tracks[track_index];
                let source = Vec2::new(track[0], track[1]);
                if (source - vertex).abs().cmple(support).all() {
                    let residual = Vec2::new(track[2], track[3])
                        - source
                        - similarity_motion(similarity, source);
                    xs.push(residual.x);
                    ys.push(residual.y);
                }
            }
            median_vec2(&mut xs, &mut ys)
        })
        .collect();

    let mut mesh = Vec::with_capacity(grid_size);
    for row in 0..grid_height {
        for column in 0..grid_width {
            let (mut xs, mut ys) = (Vec::new(), Vec::new());
            for ny in row.saturating_sub(1)..=(row + 1).min(grid_height - 1) {
                for nx in column.saturating_sub(1)..=(column + 1).min(grid_width - 1) {
                    let motion = transferred_residual[ny * grid_width + nx];
                    xs.push(motion.x);
                    ys.push(motion.y);
                }
            }
            mesh.push(median_vec2(&mut xs, &mut ys));
        }
    }
    let center = Vec2::new(
        grid_width.saturating_sub(1) as f32,
        grid_height.saturating_sub(1) as f32,
    ) * cell
        * 0.5;
    let translation = mesh.iter().copied().sum::<Vec2>() / grid_size as f32;
    let (mut denominator, mut scale, mut rotation) = (0.0, 0.0, 0.0);
    for (index, &motion) in mesh.iter().enumerate() {
        let p = Vec2::new((index % grid_width) as f32, (index / grid_width) as f32) * cell - center;
        let delta = motion - translation;
        denominator += p.length_squared();
        scale += p.dot(delta);
        rotation += p.perp_dot(delta);
    }
    let linear = Vec2::new(scale, rotation) / denominator.max(f32::EPSILON);
    for (index, motion) in mesh.iter_mut().enumerate() {
        let p = Vec2::new((index % grid_width) as f32, (index / grid_width) as f32) * cell - center;
        *motion -= translation + p.rotate(linear);
    }
    (
        Mat3::from_cols(
            Vec3::new(similarity[0], similarity[1], 0.0),
            Vec3::new(-similarity[1], similarity[0], 0.0),
            Vec3::new(similarity[2], similarity[3], 1.0),
        ),
        mesh,
        false,
    )
}

pub fn stabilization_smooth_mesh_paths(
    observed: &[Vec<Vec2>],
    adaptive_weights: &[f32],
    radius: usize,
    iterations: usize,
    mut interrupted: impl FnMut() -> bool,
) -> Option<Vec<Vec<Vec2>>> {
    if observed.is_empty()
        || observed.len() != adaptive_weights.len()
        || observed
            .iter()
            .any(|frame| frame.len() != observed[0].len())
    {
        return None;
    }
    let radius = radius.max(1);
    let mut current = observed.to_vec();
    let mut next = observed.to_vec();
    let temporal_weights: Vec<f32> = (0..=radius)
        .map(|distance| (-((3.0 * distance as f32 / radius as f32).powi(2))).exp())
        .collect();
    for _ in 0..iterations.max(1) {
        if interrupted() {
            return None;
        }
        for frame in 0..observed.len() {
            let start = frame.saturating_sub(radius);
            let end = (frame + radius + 1).min(observed.len());
            let lambda = adaptive_weights[frame].max(0.0);
            let weight_sum: f32 = (start..end)
                .filter(|&neighbor| neighbor != frame)
                .map(|neighbor| temporal_weights[neighbor.abs_diff(frame)])
                .sum();
            let denominator = 1.0 + 2.0 * lambda * weight_sum;
            for vertex in 0..observed[0].len() {
                let mut value = observed[frame][vertex];
                for (neighbor, path) in current.iter().enumerate().take(end).skip(start) {
                    if neighbor != frame {
                        value += 2.0
                            * lambda
                            * temporal_weights[neighbor.abs_diff(frame)]
                            * path[vertex];
                    }
                }
                next[frame][vertex] = value / denominator;
            }
        }
        std::mem::swap(&mut current, &mut next);
    }
    Some(current)
}

pub fn stabilization_forward_warp_offsets(
    transform: Mat3,
    grid_width: usize,
    grid_height: usize,
    width: u32,
    height: u32,
) -> Vec<Vec2> {
    let scale = Vec2::new(
        width.saturating_sub(1) as f32 / grid_width.saturating_sub(1).max(1) as f32,
        height.saturating_sub(1) as f32 / grid_height.saturating_sub(1).max(1) as f32,
    );
    (0..grid_height)
        .flat_map(|row| {
            (0..grid_width).map(move |column| {
                let point = Vec2::new(column as f32, row as f32) * scale;
                let projected = transform * point.extend(1.0);
                if projected.z.abs() <= f32::EPSILON {
                    return Vec2::ZERO;
                }
                let mapped = projected.truncate() / projected.z;
                if mapped.is_finite() {
                    mapped - point
                } else {
                    Vec2::ZERO
                }
            })
        })
        .collect()
}

fn fit_track_similarity(tracks: &[[f32; 6]], indices: &[usize]) -> Option<[f32; 4]> {
    if indices.len() < 2 {
        return None;
    }
    let (mut weight_sum, mut src_mean, mut dst_mean) = (0.0, Vec2::ZERO, Vec2::ZERO);
    for &index in indices {
        let track = tracks[index];
        let weight = track[4].max(f32::EPSILON);
        weight_sum += weight;
        src_mean += Vec2::new(track[0], track[1]) * weight;
        dst_mean += Vec2::new(track[2], track[3]) * weight;
    }
    src_mean /= weight_sum;
    dst_mean /= weight_sum;
    let (mut denominator, mut linear) = (0.0, Vec2::ZERO);
    for &index in indices {
        let track = tracks[index];
        let weight = track[4].max(f32::EPSILON);
        let src = Vec2::new(track[0], track[1]) - src_mean;
        let dst = Vec2::new(track[2], track[3]) - dst_mean;
        denominator += weight * src.length_squared();
        linear += Vec2::new(src.dot(dst), src.perp_dot(dst)) * weight;
    }
    if denominator <= f32::EPSILON {
        return None;
    }
    let linear = linear / denominator;
    let translation = dst_mean - src_mean.rotate(linear);
    let model = [linear.x, linear.y, translation.x, translation.y];
    model.iter().all(|value| value.is_finite()).then_some(model)
}

fn similarity_motion([a, b, tx, ty]: [f32; 4], point: Vec2) -> Vec2 {
    point.rotate(Vec2::new(a, b)) + Vec2::new(tx, ty) - point
}

fn track_similarity_error(track: [f32; 6], similarity: [f32; 4]) -> f32 {
    let source = Vec2::new(track[0], track[1]);
    (source + similarity_motion(similarity, source)).distance(Vec2::new(track[2], track[3]))
}

fn median_vec2(xs: &mut [f32], ys: &mut [f32]) -> Vec2 {
    if xs.is_empty() {
        return Vec2::ZERO;
    }
    xs.sort_unstable_by(f32::total_cmp);
    ys.sort_unstable_by(f32::total_cmp);
    Vec2::new(xs[xs.len() / 2], ys[ys.len() / 2])
}
