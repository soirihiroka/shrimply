use panko::Vec2;

mod lyon;
pub use lyon::morph_path;

const MANIM_SHAPE_TOLERANCE: f32 = 0.01;
pub const FLOW_GRID_SPACING: u32 = 4;

#[derive(Clone, Debug)]
pub struct MorphContour {
    pub curves: Vec<[Vec2; 4]>,
    pub closed: bool,
}

#[derive(Clone, Debug, Default)]
pub struct MorphPath {
    pub contours: Vec<MorphContour>,
    pub fill_type: MorphFillType,
}

#[derive(Clone, Copy, Debug, Default)]
pub enum MorphFillType {
    #[default]
    Winding,
    EvenOdd,
    InverseWinding,
    InverseEvenOdd,
}

#[derive(Clone, Debug)]
pub struct MorphPathPair {
    pub source: usize,
    pub target: usize,
    pub source_path: MorphPath,
    pub target_path: MorphPath,
}

#[derive(Clone, Debug, Default)]
pub struct MorphMatching {
    pub pairs: Vec<MorphPathPair>,
    pub unmatched_source: Vec<usize>,
    pub unmatched_target: Vec<usize>,
}

pub fn match_morph_paths(source: &[MorphPath], target: &[MorphPath]) -> MorphMatching {
    let mut used_source = vec![false; source.len()];
    let mut used_target = vec![false; target.len()];
    let mut pairs = Vec::new();
    for (source_index, source_path) in source.iter().enumerate() {
        for (target_index, target_path) in target.iter().enumerate() {
            if used_source[source_index]
                || used_target[target_index]
                || !same_morph_shape(source_path, target_path)
            {
                continue;
            }
            let (source_path, target_path) = align_morph_paths(source_path, target_path);
            pairs.push(MorphPathPair {
                source: source_index,
                target: target_index,
                source_path,
                target_path,
            });
            used_source[source_index] = true;
            used_target[target_index] = true;
        }
    }
    let unmatched = |used: &[bool]| {
        used.iter()
            .enumerate()
            .filter_map(|(index, &used)| (!used).then_some(index))
            .collect()
    };
    MorphMatching {
        pairs,
        unmatched_source: unmatched(&used_source),
        unmatched_target: unmatched(&used_target),
    }
}

pub fn interpolate_morph_path(source: &MorphPath, target: &MorphPath, progress: f32) -> MorphPath {
    let progress = progress.clamp(0.0, 1.0);
    MorphPath {
        contours: source
            .contours
            .iter()
            .zip(&target.contours)
            .map(|(source, target)| MorphContour {
                curves: source
                    .curves
                    .iter()
                    .zip(&target.curves)
                    .map(|(source, target)| {
                        std::array::from_fn(|index| source[index].lerp(target[index], progress))
                    })
                    .collect(),
                closed: if progress < 0.5 {
                    source.closed
                } else {
                    target.closed
                },
            })
            .collect(),
        fill_type: if progress < 0.5 {
            source.fill_type
        } else {
            target.fill_type
        },
    }
}

pub fn collapse_morph_path(path: &MorphPath, point: Vec2, progress: f32) -> MorphPath {
    let progress = progress.clamp(0.0, 1.0);
    MorphPath {
        contours: path
            .contours
            .iter()
            .map(|contour| MorphContour {
                curves: contour
                    .curves
                    .iter()
                    .map(|curve| curve.map(|value| value.lerp(point, progress)))
                    .collect(),
                closed: contour.closed,
            })
            .collect(),
        fill_type: path.fill_type,
    }
}

fn points_bounds(points: &[Vec2]) -> Option<(Vec2, Vec2)> {
    let (&first, rest) = points.split_first()?;
    Some(
        rest.iter()
            .fold((first, first), |(min, max), &p| (min.min(p), max.max(p))),
    )
}

fn morph_path_center(path: &MorphPath) -> Vec2 {
    points_bounds(&morph_points(path)).map_or(Vec2::ZERO, |(min, max)| (min + max) * 0.5)
}

fn same_morph_shape(source: &MorphPath, target: &MorphPath) -> bool {
    let (source, target) = (morph_points(source), morph_points(target));
    if source.len() != target.len() || source.is_empty() {
        return false;
    }
    let normalize = |points: &[Vec2]| {
        let (min, max) = points_bounds(points).expect("nonempty morph points");
        let center = (min + max) * 0.5;
        let scale = (max.y - min.y).abs().max(f32::EPSILON);
        (
            points
                .iter()
                .map(|&p| (p - center) / scale)
                .collect::<Vec<_>>(),
            (max.x - min.x).abs() / scale,
        )
    };
    let (source, source_width) = normalize(&source);
    let (target, _) = normalize(&target);
    let tolerance = source_width * MANIM_SHAPE_TOLERANCE;
    source
        .iter()
        .zip(target)
        .all(|(source, target)| source.abs_diff_eq(target, tolerance))
}

fn align_morph_paths(source: &MorphPath, target: &MorphPath) -> (MorphPath, MorphPath) {
    let mut source_contours = source.contours.clone();
    let mut target_contours = target.contours.clone();
    for contours in [&mut source_contours, &mut target_contours] {
        contours.sort_by(|l, r| contour_length(r).total_cmp(&contour_length(l)));
    }
    let contour_count = source_contours.len().max(target_contours.len());
    extend_contours(
        &mut source_contours,
        contour_count,
        morph_path_center(source),
    );
    extend_contours(
        &mut target_contours,
        contour_count,
        morph_path_center(target),
    );
    for (source, target) in source_contours.iter_mut().zip(&mut target_contours) {
        let count = source.curves.len().max(target.curves.len());
        split_to_count(source, count);
        split_to_count(target, count);
    }
    (
        MorphPath {
            contours: source_contours,
            fill_type: source.fill_type,
        },
        MorphPath {
            contours: target_contours,
            fill_type: target.fill_type,
        },
    )
}

fn extend_contours(contours: &mut Vec<MorphContour>, count: usize, fallback: Vec2) {
    if contours.is_empty() {
        contours.push(MorphContour {
            curves: vec![[fallback; 4]],
            closed: true,
        });
    }
    while contours.len() < count {
        let first = contours[0].clone();
        let mut curves = first.curves.clone();
        curves.extend(first.curves.iter().rev().map(|c| [c[3], c[2], c[1], c[0]]));
        contours.push(MorphContour {
            curves,
            closed: first.closed,
        });
    }
}

fn split_to_count(contour: &mut MorphContour, count: usize) {
    while contour.curves.len() < count {
        let index = contour
            .curves
            .iter()
            .enumerate()
            .max_by(|(_, l), (_, r)| curve_length(l).total_cmp(&curve_length(r)))
            .map_or(0, |(index, _)| index);
        let c = contour.curves.remove(index);
        let (a, m, b) = (
            c[0].lerp(c[1], 0.5),
            c[1].lerp(c[2], 0.5),
            c[2].lerp(c[3], 0.5),
        );
        let (am, mb) = (a.lerp(m, 0.5), m.lerp(b, 0.5));
        let mid = am.lerp(mb, 0.5);
        contour
            .curves
            .splice(index..index, [[c[0], a, am, mid], [mid, mb, b, c[3]]]);
    }
}

fn morph_points(path: &MorphPath) -> Vec<Vec2> {
    path.contours
        .iter()
        .flat_map(|contour| contour.curves.iter().flatten().copied())
        .collect()
}

fn contour_length(contour: &MorphContour) -> f32 {
    contour.curves.iter().map(curve_length).sum()
}

fn curve_length(curve: &[Vec2; 4]) -> f32 {
    curve[0].distance(curve[1]) + curve[1].distance(curve[2]) + curve[2].distance(curve[3])
}

pub fn optical_flow_grid_size(width: u32, height: u32) -> Result<panko::UVec2, String> {
    if width < 2 || height < 2 {
        return Err("Morph endpoints must be at least two pixels wide and high".into());
    }
    Ok(panko::UVec2::new(
        (width - 1).div_ceil(FLOW_GRID_SPACING) + 1,
        (height - 1).div_ceil(FLOW_GRID_SPACING) + 1,
    ))
}
