mod math;

use std::hash::{DefaultHasher, Hash, Hasher};

pub use math::{
    EraserInterval, ResolvedPathOffset, eraser_sweep_intervals, partial_stroke_points,
    point_hits_eraser_sweep, point_in_even_odd_loops, polyline_intersects_even_odd_loops,
    pressure_diameter_scale,
};
pub use shrimply_paint_topology::{Face, Topology};

use panko::{Mat3, Vec2};
use panko_geometry::ResolvedTransform2D;
use rayon::prelude::*;
use shrimply_paint_model::{
    PaintDrawing, PaintFill, PaintStroke, PaintTaper, ResolvedPaintFillOptions,
    ResolvedPaintStrokeEndOptions, ResolvedPaintStrokeOptions,
};
use shrimply_perfect_freehand::{
    StrokeEndOptions, StrokeOptions, StrokePoint, Taper, get_stroke_outline_points,
    get_stroke_points,
};
use uuid::Uuid;

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct CenterlineKey {
    pub revision: u64,
    content_hash: u64,
    preprocessing: [u32; 4],
    transform: [u32; 9],
    canvas_size: [u32; 2],
    path_offsets: Vec<[u32; 4]>,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct GeometryKey {
    pub centerlines: CenterlineKey,
    pub closure_tolerance: u32,
    pub stroke_topology: bool,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct StrokeShapeKey {
    shape: [u32; 3],
    ends: [(bool, u8, u32); 2],
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct OutlineKey {
    pub centerlines: CenterlineKey,
    pub shape: StrokeShapeKey,
}

#[derive(Clone, Debug)]
pub struct PreparedCenterline {
    pub stroke_id: Uuid,
    pub width: f32,
    pub color_index: usize,
    pub stroke_points: Vec<StrokePoint>,
    pub simulate_pressure: bool,
    pub completed: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PreparedFill {
    pub fill_id: Uuid,
    pub color_index: usize,
    pub seed: Vec2,
    pub loops: Vec<Vec<Vec2>>,
}

#[derive(Clone, Debug)]
pub struct PreparedGeometry {
    pub key: GeometryKey,
    pub centerlines: Vec<PreparedCenterline>,
    pub topology: Topology,
    pub fills: Vec<PreparedFill>,
}

#[derive(Clone, Debug, Default)]
pub struct ObjectSweepHits {
    pub stroke_ids: Vec<Uuid>,
    pub fill_ids: Vec<Uuid>,
}

#[derive(Clone, Debug)]
pub struct PressureOutline {
    pub stroke_id: Uuid,
    pub color_index: usize,
    pub points: Vec<Vec2>,
}

#[derive(Clone, Debug)]
pub struct PreparedOutlines {
    pub key: OutlineKey,
    pub outlines: Vec<PressureOutline>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SampleHit {
    pub stroke_index: usize,
    pub stroke_id: Uuid,
    pub sample_index: usize,
    pub position: Vec2,
    pub distance: f32,
}

impl From<&ResolvedPaintStrokeOptions> for StrokeShapeKey {
    fn from(options: &ResolvedPaintStrokeOptions) -> Self {
        let end = |e: ResolvedPaintStrokeEndOptions| match e.taper {
            PaintTaper::None => (e.cap, 0, 0),
            PaintTaper::Full => (e.cap, 1, 0),
            PaintTaper::Distance => (e.cap, 2, e.taper_distance.to_bits()),
        };
        Self {
            shape: [
                options.width.to_bits(),
                options.thinning.to_bits(),
                options.smoothing.to_bits(),
            ],
            ends: [end(options.start), end(options.end)],
        }
    }
}

pub fn render_geometry_key_with_path_offsets(
    drawing: &PaintDrawing,
    revision: u64,
    stroke: &ResolvedPaintStrokeOptions,
    fill: ResolvedPaintFillOptions,
    transform: ResolvedTransform2D,
    canvas_size: Vec2,
    path_offsets: &[ResolvedPathOffset],
) -> GeometryKey {
    geometry_key_with_topology(
        drawing,
        revision,
        stroke,
        fill,
        transform,
        canvas_size,
        drawing.fills.iter().any(|fill| fill.loops.is_empty()),
        path_offsets,
    )
}

#[allow(clippy::too_many_arguments)]
fn geometry_key_with_topology(
    drawing: &PaintDrawing,
    revision: u64,
    stroke: &ResolvedPaintStrokeOptions,
    fill: ResolvedPaintFillOptions,
    transform: ResolvedTransform2D,
    canvas_size: Vec2,
    stroke_topology: bool,
    path_offsets: &[ResolvedPathOffset],
) -> GeometryKey {
    GeometryKey {
        centerlines: CenterlineKey {
            revision,
            content_hash: paint_content_hash(drawing, revision),
            preprocessing: [
                stroke.simplification_tolerance.to_bits(),
                stroke.maximum_subdivision_spacing.to_bits(),
                stroke.streamline.to_bits(),
                stroke.width.to_bits(),
            ],
            transform: [
                transform.position.x.to_bits(),
                transform.position.y.to_bits(),
                transform.anchor.x.to_bits(),
                transform.anchor.y.to_bits(),
                transform.scale.x.to_bits(),
                transform.scale.y.to_bits(),
                transform.shear.x.to_bits(),
                transform.shear.y.to_bits(),
                transform.rotation_degrees.to_bits(),
            ],
            canvas_size: canvas_size.to_array().map(f32::to_bits),
            path_offsets: path_offsets
                .iter()
                .map(|o| {
                    [
                        o.amplitude.to_bits(),
                        o.spacing.to_bits(),
                        o.seed.to_bits(),
                        o.evolution.to_bits(),
                    ]
                })
                .collect(),
        },
        closure_tolerance: if stroke_topology {
            fill.closure_tolerance.to_bits()
        } else {
            0
        },
        stroke_topology,
    }
}

fn paint_content_hash(drawing: &PaintDrawing, revision: u64) -> u64 {
    let mut hash = DefaultHasher::new();
    revision.hash(&mut hash);
    drawing.strokes.len().hash(&mut hash);
    for stroke in &drawing.strokes {
        stroke.id.hash(&mut hash);
        stroke.width_scale.to_bits().hash(&mut hash);
        stroke.color_index.hash(&mut hash);
        stroke.points.len().hash(&mut hash);
        for point in &stroke.points {
            point.position.x.to_bits().hash(&mut hash);
            point.position.y.to_bits().hash(&mut hash);
            point.pressure.map(f32::to_bits).hash(&mut hash);
        }
    }
    drawing.fills.len().hash(&mut hash);
    for fill in &drawing.fills {
        fill.id.hash(&mut hash);
        fill.seed.x.to_bits().hash(&mut hash);
        fill.seed.y.to_bits().hash(&mut hash);
        fill.color_index.hash(&mut hash);
        fill.loops.len().hash(&mut hash);
        for boundary in &fill.loops {
            boundary.len().hash(&mut hash);
            for point in boundary {
                point.x.to_bits().hash(&mut hash);
                point.y.to_bits().hash(&mut hash);
            }
        }
    }
    hash.finish()
}

/// Prepares transformed centerlines, fill topology, and transformed fill seeds.
pub fn prepare_geometry(
    drawing: &PaintDrawing,
    revision: u64,
    stroke_options: &ResolvedPaintStrokeOptions,
    fill_options: ResolvedPaintFillOptions,
    transform: ResolvedTransform2D,
    canvas_size: Vec2,
) -> PreparedGeometry {
    let key = geometry_key_with_topology(
        drawing,
        revision,
        stroke_options,
        fill_options,
        transform,
        canvas_size,
        true,
        &[],
    );
    prepare_render_geometry_with_key(
        key,
        drawing,
        stroke_options,
        fill_options,
        transform,
        canvas_size,
        &[],
    )
}

/// Prepares geometry using a precomputed [`GeometryKey`] (avoiding duplicate content hashing).
pub fn prepare_render_geometry_with_key(
    key: GeometryKey,
    drawing: &PaintDrawing,
    stroke_options: &ResolvedPaintStrokeOptions,
    fill_options: ResolvedPaintFillOptions,
    transform: ResolvedTransform2D,
    canvas_size: Vec2,
    path_offsets: &[ResolvedPathOffset],
) -> PreparedGeometry {
    let matrix = transform.matrix();
    let centerlines: Vec<_> = drawing
        .strokes
        .par_iter()
        .filter_map(|stroke| prepare_centerline(stroke, stroke_options, matrix, true, path_offsets))
        .collect();
    let topology = if key.stroke_topology {
        let topology_lines: Vec<_> = drawing
            .strokes
            .par_iter()
            .filter(|stroke| stroke.points.len() > 1)
            .map(|stroke| {
                let mut points: Vec<_> = stroke
                    .points
                    .iter()
                    .map(|point| matrix.transform_point2(point.position))
                    .collect();
                math::apply_path_offsets(&mut points, path_offsets);
                points
            })
            .collect();
        shrimply_paint_topology::build(&topology_lines, canvas_size, fill_options.closure_tolerance)
    } else {
        Topology::empty(canvas_size)
    };
    let fills = drawing
        .fills
        .par_iter()
        .map(|fill| prepare_fill(fill, matrix, &topology))
        .collect();

    PreparedGeometry {
        key,
        centerlines,
        topology,
        fills,
    }
}

fn prepare_centerline(
    stroke: &PaintStroke,
    options: &ResolvedPaintStrokeOptions,
    transform: Mat3,
    completed: bool,
    path_offsets: &[ResolvedPathOffset],
) -> Option<PreparedCenterline> {
    let finite: Vec<_> = stroke
        .points
        .iter()
        .copied()
        .filter(|point| point.position.is_finite())
        .map(|mut point| {
            point.pressure = point
                .pressure
                .filter(|pressure| pressure.is_finite() && *pressure >= 0.0)
                .map(|pressure| pressure.clamp(0.0, 1.0));
            point
        })
        .collect();
    if finite.is_empty() {
        return None;
    }

    let mut simplified = math::simplify_points(&finite, options.simplification_tolerance);
    let simulate_pressure = simplified.iter().all(|point| point.pressure.is_none());
    if !simulate_pressure {
        math::interpolate_missing_pressures(&mut simplified);
    }
    let input = math::subdivide_input_points(&simplified, options.maximum_subdivision_spacing);
    let effective_options = ResolvedPaintStrokeOptions {
        width: stroke.width_scale * options.width,
        ..*options
    };
    let freehand_options = freehand_options(&effective_options, simulate_pressure, completed);
    let mut stroke_points = get_stroke_points(&input, &freehand_options);
    if path_offsets.is_empty() {
        for point in &mut stroke_points {
            point.point = transform.transform_point2(point.point);
        }
    } else {
        let mut positions: Vec<_> = stroke_points
            .iter()
            .map(|p| transform.transform_point2(p.point))
            .collect();
        math::apply_path_offsets(&mut positions, path_offsets);
        for (point, position) in stroke_points.iter_mut().zip(positions) {
            point.point = position;
        }
    }
    recompute_stroke_metrics(&mut stroke_points);

    Some(PreparedCenterline {
        stroke_id: stroke.id,
        width: effective_options.width,
        color_index: stroke.color_index,
        stroke_points,
        simulate_pressure,
        completed,
    })
}

pub fn prepare_outlines(
    centerlines: &[PreparedCenterline],
    key: CenterlineKey,
    options: &ResolvedPaintStrokeOptions,
) -> PreparedOutlines {
    let outlines = centerlines
        .par_iter()
        .map(|centerline| prepare_outline(centerline, options))
        .collect();
    PreparedOutlines {
        key: OutlineKey {
            centerlines: key,
            shape: StrokeShapeKey::from(options),
        },
        outlines,
    }
}

pub fn prepare_outline(
    centerline: &PreparedCenterline,
    options: &ResolvedPaintStrokeOptions,
) -> PressureOutline {
    let options = freehand_options(
        &ResolvedPaintStrokeOptions {
            width: centerline.width,
            ..*options
        },
        centerline.simulate_pressure,
        centerline.completed,
    );
    PressureOutline {
        stroke_id: centerline.stroke_id,
        color_index: centerline.color_index,
        points: get_stroke_outline_points(&centerline.stroke_points, &options),
    }
}

pub fn hit_test_objects_sweep(
    geometry: &PreparedGeometry,
    path: &[Vec2],
    stroke_radii: &[f32],
) -> ObjectSweepHits {
    if path.is_empty()
        || path.len() != stroke_radii.len()
        || path.iter().any(|point| !point.is_finite())
        || stroke_radii
            .iter()
            .any(|radius| !radius.is_finite() || *radius < 0.0)
    {
        return ObjectSweepHits::default();
    }
    let stroke_ids = geometry
        .centerlines
        .iter()
        .filter_map(|centerline| {
            let pts = &centerline.stroke_points;
            let hit = if pts.is_empty() {
                false
            } else if path.len() == 1 {
                let r_sq = stroke_radii[0] * stroke_radii[0];
                if pts.len() == 1 {
                    pts[0].point.is_finite() && path[0].distance_squared(pts[0].point) <= r_sq
                } else {
                    pts.windows(2).any(|w| {
                        w[0].point.is_finite()
                            && w[1].point.is_finite()
                            && math::point_to_segment_distance_squared(
                                path[0], w[0].point, w[1].point,
                            ) <= r_sq
                    })
                }
            } else if pts.len() == 1 {
                path.windows(2).enumerate().any(|(index, sweep)| {
                    point_hits_eraser_sweep(
                        pts[0].point,
                        sweep[0],
                        sweep[1],
                        stroke_radii[index].max(stroke_radii[index + 1]),
                    )
                })
            } else {
                path.windows(2).enumerate().any(|(index, sweep)| {
                    let radius = stroke_radii[index].max(stroke_radii[index + 1]);
                    pts.windows(2).any(|w| {
                        math::segment_hits_capsule(
                            w[0].point, w[1].point, sweep[0], sweep[1], radius,
                        )
                    })
                })
            };
            hit.then_some(centerline.stroke_id)
        })
        .collect();
    let fill_ids = geometry
        .fills
        .iter()
        .filter(|fill| polyline_intersects_even_odd_loops(path, &fill.loops))
        .map(|fill| fill.fill_id)
        .collect();
    ObjectSweepHits {
        stroke_ids,
        fill_ids,
    }
}

pub fn hit_test_samples(
    drawing: &PaintDrawing,
    transform: Mat3,
    point: Vec2,
    maximum_distance: f32,
) -> Option<SampleHit> {
    if !point.is_finite() || !maximum_distance.is_finite() || maximum_distance < 0.0 {
        return None;
    }
    drawing
        .strokes
        .iter()
        .enumerate()
        .flat_map(|(stroke_index, stroke)| {
            stroke
                .points
                .iter()
                .enumerate()
                .filter_map(move |(sample_index, sample)| {
                    let position = transform.transform_point2(sample.position);
                    let distance = point.distance(position);
                    position.is_finite().then_some(SampleHit {
                        stroke_index,
                        stroke_id: stroke.id,
                        sample_index,
                        position,
                        distance,
                    })
                })
        })
        .filter(|hit| hit.distance <= maximum_distance)
        .min_by(|left, right| left.distance.total_cmp(&right.distance))
}

fn prepare_fill(fill: &PaintFill, transform: Mat3, topology: &Topology) -> PreparedFill {
    let seed = transform.transform_point2(fill.seed);
    let loops = if fill.loops.is_empty() {
        topology
            .face_at(seed)
            .map(|face| face.loops().to_vec())
            .unwrap_or_default()
    } else {
        fill.loops
            .iter()
            .map(|boundary| {
                boundary
                    .iter()
                    .map(|point| transform.transform_point2(*point))
                    .collect()
            })
            .collect()
    };
    PreparedFill {
        fill_id: fill.id,
        color_index: fill.color_index,
        seed,
        loops,
    }
}

fn freehand_options(
    options: &ResolvedPaintStrokeOptions,
    simulate_pressure: bool,
    completed: bool,
) -> StrokeOptions {
    let streamline = options.streamline.clamp(0.0, 1.0);
    StrokeOptions {
        size: options.width,
        thinning: options.thinning,
        smoothing: options.smoothing,
        streamline: streamline * streamline * streamline,
        simulate_pressure,
        start: freehand_end_options(options.start, true),
        end: freehand_end_options(options.end, false),
        last: completed,
        ..StrokeOptions::default()
    }
}

fn freehand_end_options(options: ResolvedPaintStrokeEndOptions, start: bool) -> StrokeEndOptions {
    let mut result = if start {
        StrokeEndOptions::start()
    } else {
        StrokeEndOptions::end()
    };
    result.cap = options.cap;
    result.taper = match options.taper {
        PaintTaper::None => Taper::None,
        PaintTaper::Full => Taper::Full,
        PaintTaper::Distance => Taper::Distance(options.taper_distance),
    };
    result
}

fn recompute_stroke_metrics(points: &mut [StrokePoint]) {
    let mut running_length = 0.0;
    for index in 1..points.len() {
        let current = points[index].point;
        let previous = points[index - 1].point;
        let distance = current.distance(previous);
        running_length += distance;
        points[index].distance = distance;
        points[index].running_length = running_length;
        points[index].vector = (previous - current).normalize_or_zero();
    }
    if points.len() > 1 {
        points[0].vector = points[1].vector;
    } else if let Some(point) = points.first_mut() {
        point.vector = Vec2::ZERO;
    }
}
