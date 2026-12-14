mod flow;
pub mod sparse;
pub mod video;

use good_lp::{
    Expression, IntoAffineExpression, ProblemVariables, Solution, SolutionStatus, SolverModel,
    Variable, highs, variable,
};
use panko::{Mat3, UVec2, Vec2, Vec3};
use std::path::Path;

use shrimply_vision::math::{AffineOptions, estimate_affine as fit_affine};

const MINIMUM_TRACKED_FEATURES: usize = 4;
const RANSAC_REPROJECTION_THRESHOLD: f64 = 3.0;
const RANSAC_MAXIMUM_ITERATIONS: usize = 2_000;
const RANSAC_CONFIDENCE: f64 = 0.99;
const RANSAC_REFINEMENT_ITERATIONS: usize = 10;
const PARAMETER_WEIGHTS: [f64; 6] = [1.0, 1.0, 100.0, 100.0, 100.0, 100.0];
const MINIMUM_CROP_RATIO: f64 = 0.1;
const MAXIMUM_CROP_RATIO: f64 = 1.0;
const MINIMUM_DETERMINANT: f32 = 1e-12;
const MAXIMUM_SHEAR: f64 = 0.1;
const MAXIMUM_ASPECT_CHANGE: f64 = 0.05;

const DX: usize = 0;
const DY: usize = 1;
const A: usize = 2;
const B: usize = 3;
const C: usize = 4;
const D: usize = 5;

#[derive(Clone, Copy, Debug)]
pub struct StabilizationOptions {
    pub crop_ratio: f64,
    pub derivative_weights: [f64; 3],
}

#[derive(Clone, Debug)]
pub struct StabilizationChunk {
    pub first_frame: u64,
    pub frame_rate_numerator: u32,
    pub frame_rate_denominator: u32,
    pub source_transforms: Vec<Mat3>,
}

pub fn analyze_chunk(
    input: &Path,
    track_id: u32,
    chunk_index: u64,
    chunk_seconds: u32,
    overlap_seconds: u32,
    options: StabilizationOptions,
    cancelled: impl Fn() -> bool,
) -> Result<Option<StabilizationChunk>, String> {
    if cancelled() {
        return Ok(None);
    }
    let mut video =
        video::VideoChunk::open(input, track_id, chunk_index, chunk_seconds, overlap_seconds)?;
    let width = video.width as i32;
    let height = video.height as i32;
    let previous = video
        .read()?
        .ok_or("video stabilization could not read the first frame")?;
    let mut estimator = flow::Estimator::new(&previous)?;
    let mut motions = vec![Mat3::IDENTITY];
    loop {
        if cancelled() {
            return Ok(None);
        }
        let Some(current) = video.read()? else {
            break;
        };
        let motion = estimator.estimate(&current)?;
        motions.push(motion);
    }
    if cancelled() {
        return Ok(None);
    }
    let corrections = solve_path(&motions, UVec2::new(width as u32, height as u32), options)?;
    if cancelled() {
        return Ok(None);
    }
    let central = video.central_range(corrections.len())?;
    let scale = 1.0
        / options
            .crop_ratio
            .clamp(MINIMUM_CROP_RATIO, MAXIMUM_CROP_RATIO);
    let center = Vec2::new(width as f32, height as f32) * 0.5;
    let crop_zoom = Mat3::from_translation(center)
        * Mat3::from_scale(Vec2::splat(scale as f32))
        * Mat3::from_translation(-center);
    let source_transforms = corrections[central]
        .iter()
        .copied()
        .map(|correction| invert_affine(crop_zoom * correction, f32::EPSILON, "source transform"))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Some(StabilizationChunk {
        first_frame: video.first_frame,
        frame_rate_numerator: video.frame_rate_numerator,
        frame_rate_denominator: video.frame_rate_denominator,
        source_transforms,
    }))
}

fn estimate_affine_from_points(
    current: &[[f32; 2]],
    previous: &[[f32; 2]],
) -> Result<Mat3, String> {
    let affine = fit_affine(
        current,
        previous,
        AffineOptions {
            reprojection_threshold: RANSAC_REPROJECTION_THRESHOLD,
            maximum_iterations: RANSAC_MAXIMUM_ITERATIONS,
            confidence: RANSAC_CONFIDENCE,
            refinement_iterations: RANSAC_REFINEMENT_ITERATIONS,
        },
    )?;
    let motion = Mat3::from_cols(
        Vec3::new(affine[0][0] as f32, affine[1][0] as f32, 0.0),
        Vec3::new(affine[0][1] as f32, affine[1][1] as f32, 0.0),
        Vec3::new(affine[0][2] as f32, affine[1][2] as f32, 1.0),
    );
    if !motion.is_finite() {
        return Err("affine stabilization estimated non-finite frame motion".to_string());
    }
    Ok(motion)
}

fn solve_path(
    motions: &[Mat3],
    size: UVec2,
    options: StabilizationOptions,
) -> Result<Vec<Mat3>, String> {
    let UVec2 {
        x: width,
        y: height,
    } = size;
    if motions.is_empty() {
        return Err("affine stabilization path has no frames".to_string());
    }
    if width == 0 || height == 0 || !motions.iter().all(|motion| motion.is_finite()) {
        return Err("affine stabilization path input is invalid".to_string());
    }
    if motions.len() == 1 {
        return Ok(vec![Mat3::IDENTITY]);
    }
    let crop_ratio = options
        .crop_ratio
        .clamp(MINIMUM_CROP_RATIO, MAXIMUM_CROP_RATIO);
    if !options
        .derivative_weights
        .iter()
        .all(|weight| weight.is_finite() && *weight >= 0.0)
    {
        return Err("affine stabilization derivative weights are invalid".to_string());
    }
    let mut variables = ProblemVariables::new();
    let parameters = (0..motions.len())
        .map(|_| {
            std::array::from_fn(|component| {
                variables.add(match component {
                    A | D => variable().min(0.9).max(1.1),
                    B | C => variable().min(-0.1).max(0.1),
                    _ => variable(),
                })
            })
        })
        .collect::<Vec<[Variable; 6]>>();
    let mut objective = Expression::from(0.0);
    let first_slack = add_slack(
        &mut variables,
        &mut objective,
        motions.len() - 1,
        options.derivative_weights[0],
    );
    let second_slack = add_slack(
        &mut variables,
        &mut objective,
        motions.len().saturating_sub(2),
        options.derivative_weights[1],
    );
    let third_slack = add_slack(
        &mut variables,
        &mut objective,
        motions.len().saturating_sub(3),
        options.derivative_weights[2],
    );
    let mut model = variables.minimise(objective).using(highs);

    let residuals = (0..motions.len() - 1)
        .map(|frame| {
            let product = parameterized_product(motions[frame + 1], parameters[frame + 1]);
            std::array::from_fn(|component| {
                product[component].clone() - parameters[frame][component]
            })
        })
        .collect::<Vec<[Expression; 6]>>();
    let mut add_abs_bound = |expr: Expression, slack: Variable| {
        model.add_constraint(expr.clone().leq(slack));
        model.add_constraint((-expr).leq(slack));
    };
    for (frame, slack) in first_slack.iter().enumerate() {
        for component in 0..6 {
            add_abs_bound(residuals[frame][component].clone(), slack[component]);
        }
    }
    for (frame, slack) in second_slack.iter().enumerate() {
        for component in 0..6 {
            add_abs_bound(
                residuals[frame + 1][component].clone() - residuals[frame][component].clone(),
                slack[component],
            );
        }
    }
    for (frame, slack) in third_slack.iter().enumerate() {
        for component in 0..6 {
            add_abs_bound(
                residuals[frame + 2][component].clone()
                    - residuals[frame + 1][component].clone() * 2.0
                    + residuals[frame][component].clone(),
                slack[component],
            );
        }
    }

    let crop_width = (f64::from(width) * crop_ratio).round();
    let crop_height = (f64::from(height) * crop_ratio).round();
    let origin_x = ((f64::from(width) - crop_width) * 0.5).round();
    let origin_y = ((f64::from(height) - crop_height) * 0.5).round();
    let crop_corners = [
        [origin_x, origin_y],
        [origin_x + crop_width, origin_y],
        [origin_x, origin_y + crop_height],
        [origin_x + crop_width, origin_y + crop_height],
    ];
    let mut add_range = |expr: Expression, lo: f64, hi: f64| {
        model.add_constraint(expr.clone().geq(lo));
        model.add_constraint(expr.leq(hi));
    };
    for p in &parameters {
        add_range(p[B] + p[C], -MAXIMUM_SHEAR, MAXIMUM_SHEAR);
        add_range(p[A] - p[D], -MAXIMUM_ASPECT_CHANGE, MAXIMUM_ASPECT_CHANGE);
        for [x, y] in crop_corners {
            add_range(p[DX] + p[A] * x + p[B] * y, 0.0, f64::from(width));
            add_range(p[DY] + p[C] * x + p[D] * y, 0.0, f64::from(height));
        }
    }

    let solution = model
        .solve()
        .map_err(|error| format!("solve affine stabilization path: {error}"))?;
    if !matches!(solution.status(), SolutionStatus::Optimal) {
        return Err(format!(
            "affine stabilization solver stopped with {:?}",
            solution.status()
        ));
    }
    parameters
        .iter()
        .map(|p| {
            let correction = Mat3::from_cols(
                Vec3::new(
                    solution.value(p[A]) as f32,
                    solution.value(p[C]) as f32,
                    0.0,
                ),
                Vec3::new(
                    solution.value(p[B]) as f32,
                    solution.value(p[D]) as f32,
                    0.0,
                ),
                Vec3::new(
                    solution.value(p[DX]) as f32,
                    solution.value(p[DY]) as f32,
                    1.0,
                ),
            );
            invert_affine(correction, MINIMUM_DETERMINANT, "correction")
        })
        .collect()
}

fn add_slack(
    variables: &mut ProblemVariables,
    objective: &mut Expression,
    frames: usize,
    derivative_weight: f64,
) -> Vec<[Variable; 6]> {
    (0..frames)
        .map(|_| {
            std::array::from_fn(|component| {
                let var = variables.add(variable().min(0.0));
                *objective += var * derivative_weight * PARAMETER_WEIGHTS[component];
                var
            })
        })
        .collect()
}

fn parameterized_product(motion: Mat3, p: [Variable; 6]) -> [Expression; 6] {
    let a = f64::from(motion.x_axis.x);
    let b = f64::from(motion.y_axis.x);
    let dx = f64::from(motion.z_axis.x);
    let c = f64::from(motion.x_axis.y);
    let d = f64::from(motion.y_axis.y);
    let dy = f64::from(motion.z_axis.y);
    [
        dx * p[A] + dy * p[B] + p[DX],
        dx * p[C] + dy * p[D] + p[DY],
        a * p[A] + c * p[B],
        b * p[A] + d * p[B],
        a * p[C] + c * p[D],
        b * p[C] + d * p[D],
    ]
    .map(IntoAffineExpression::into_expression)
}

fn invert_affine(matrix: Mat3, min_det: f32, label: &str) -> Result<Mat3, String> {
    let det = matrix.determinant();
    if !det.is_finite() || det.abs() <= min_det {
        return Err(format!("affine stabilization produced a singular {label}"));
    }
    let inverse = matrix.inverse();
    if !inverse.is_finite() {
        return Err(format!(
            "affine stabilization produced a non-finite {label}"
        ));
    }
    Ok(inverse)
}
