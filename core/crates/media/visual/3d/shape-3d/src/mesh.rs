use lyon_tessellation::{
    FillOptions, FillRule, FillTessellator, VertexBuffers,
    geometry_builder::{BuffersBuilder, Positions},
    math::{Point, point},
    path::Path,
};
use panko::{Vec2, Vec3};
use shrimply_scene_3d::{
    ObjMesh,
    extrude::{MeshBuilder, empty_mesh, safe_roundness},
};

use crate::Shape3dError;

const BASE_RADIAL_SEGMENTS: u32 = 8;
const RADIAL_SEGMENTS_PER_SMOOTHNESS: u32 = 6;
const BASE_VERTICAL_SEGMENTS: u32 = 4;
const VERTICAL_SEGMENTS_PER_SMOOTHNESS: u32 = 3;

pub(crate) fn extrude(
    contours: Vec<Vec<Vec2>>,
    depth: f32,
    requested_roundness: f32,
    smoothness: u32,
) -> Result<ObjMesh, Shape3dError> {
    if contours.is_empty() {
        return Ok(empty_mesh());
    }
    let mut path = Path::builder();
    for contour in &contours {
        let Some(first) = contour.first() else {
            continue;
        };
        path.begin(point(first.x, first.y));
        for vertex in &contour[1..] {
            path.line_to(point(vertex.x, vertex.y));
        }
        path.end(true);
    }
    let path = path.build();
    let mut fill = VertexBuffers::<Point, u32>::new();
    FillTessellator::new()
        .tessellate_path(
            &path,
            &FillOptions::default().with_fill_rule(FillRule::NonZero),
            &mut BuffersBuilder::new(&mut fill, Positions),
        )
        .map_err(|error| Shape3dError(format!("tessellate 3D shape: {error:?}")))?;
    let half_depth = depth * 0.5;
    let roundness = safe_roundness(&contours, requested_roundness.clamp(0.0, half_depth), true);
    let mut mesh = MeshBuilder::default();
    for triangle in fill.indices.as_chunks::<3>().0 {
        let points = triangle.map(|idx| {
            let p = fill.vertices[idx as usize];
            Vec2::new(p.x, p.y)
        });
        mesh.cap(points, half_depth, true);
        mesh.cap(points, -half_depth, false);
    }
    for contour in contours {
        mesh.extrude_contour(&contour, half_depth, roundness, smoothness, true);
    }
    Ok(mesh.finish())
}

pub(crate) fn sphere(size: Vec3, smoothness: u32) -> Result<ObjMesh, Shape3dError> {
    let slices = BASE_RADIAL_SEGMENTS + smoothness * RADIAL_SEGMENTS_PER_SMOOTHNESS;
    let stacks = BASE_VERTICAL_SEGMENTS + smoothness * VERTICAL_SEGMENTS_PER_SMOOTHNESS;
    let radii = size * 0.5;
    parametric(slices, stacks, |u, v| {
        let longitude = std::f32::consts::TAU * u;
        let latitude = std::f32::consts::PI * (v - 0.5);
        let unit = Vec3::new(
            latitude.cos() * longitude.cos(),
            latitude.cos() * longitude.sin(),
            latitude.sin(),
        );
        let position = unit * radii;
        let normal = (unit / radii).normalize_or_zero();
        (position, normal)
    })
}

pub(crate) fn torus(
    size: Vec3,
    inner_percent: f32,
    smoothness: u32,
) -> Result<ObjMesh, Shape3dError> {
    let segments = BASE_RADIAL_SEGMENTS + smoothness * RADIAL_SEGMENTS_PER_SMOOTHNESS;
    let rings = BASE_RADIAL_SEGMENTS + smoothness * RADIAL_SEGMENTS_PER_SMOOTHNESS;
    let outer = size.truncate() * 0.5;
    let inner = outer * inner_percent;
    let major = (outer + inner) * 0.5;
    let tube = Vec3::new(
        (outer.x - inner.x) * 0.5,
        (outer.y - inner.y) * 0.5,
        size.z * 0.5,
    );
    parametric(segments, rings, |u, v| {
        let around = std::f32::consts::TAU * u;
        let cross = std::f32::consts::TAU * v;
        let around_direction = Vec2::new(around.cos(), around.sin());
        let cross_cos = cross.cos();
        let position = Vec3::new(
            around_direction.x * (major.x + tube.x * cross_cos),
            around_direction.y * (major.y + tube.y * cross_cos),
            tube.z * cross.sin(),
        );
        let normal = Vec3::new(
            around_direction.x * cross_cos / tube.x.max(f32::EPSILON),
            around_direction.y * cross_cos / tube.y.max(f32::EPSILON),
            cross.sin() / tube.z.max(f32::EPSILON),
        )
        .normalize_or_zero();
        (position, normal)
    })
}

pub(crate) fn capsule(size: Vec3, smoothness: u32) -> Result<ObjMesh, Shape3dError> {
    let slices = BASE_RADIAL_SEGMENTS + smoothness * RADIAL_SEGMENTS_PER_SMOOTHNESS;
    let hemisphere_segments =
        BASE_VERTICAL_SEGMENTS + smoothness * VERTICAL_SEGMENTS_PER_SMOOTHNESS;
    let radius_z = (size.x.min(size.y) * 0.5).min(size.z * 0.5);
    let cylinder_half = size.z * 0.5 - radius_z;
    let radii = Vec3::new(size.x * 0.5, size.y * 0.5, radius_z);
    let mut rings = Vec::new();
    for side in [-1.0_f32, 1.0] {
        for row in 0..=hemisphere_segments {
            let amount = row as f32 / hemisphere_segments as f32;
            let latitude = if side < 0.0 {
                -std::f32::consts::FRAC_PI_2 * (1.0 - amount)
            } else {
                std::f32::consts::FRAC_PI_2 * amount
            };
            rings.push(
                (0..slices)
                    .map(|slice| {
                        let longitude = std::f32::consts::TAU * slice as f32 / slices as f32;
                        let unit = Vec3::new(
                            latitude.cos() * longitude.cos(),
                            latitude.cos() * longitude.sin(),
                            latitude.sin(),
                        );
                        let mut position = unit * radii;
                        position.z += side * cylinder_half;
                        (position, (unit / radii).normalize_or_zero())
                    })
                    .collect::<Vec<_>>(),
            );
        }
    }
    let mut mesh = MeshBuilder::default();
    for rows in rings.windows(2) {
        for slice in 0..slices as usize {
            let next = (slice + 1) % slices as usize;
            let (a, na) = rows[0][slice];
            let (b, nb) = rows[0][next];
            let (c, nc) = rows[1][next];
            let (d, nd) = rows[1][slice];
            mesh.quad([a, b, c, d], [na, nb, nc, nd]);
        }
    }
    Ok(mesh.finish())
}

pub(crate) fn cone(
    size: Vec3,
    edge_roundness: f32,
    smoothness: u32,
) -> Result<ObjMesh, Shape3dError> {
    let segments = BASE_RADIAL_SEGMENTS + smoothness * RADIAL_SEGMENTS_PER_SMOOTHNESS;
    let radii = size.truncate() * 0.5;
    let half_height = size.z * 0.5;
    let bevel = edge_roundness
        .max(0.0)
        .min(half_height)
        .min(radii.min_element() * 0.5);
    let mut mesh = MeshBuilder::default();
    let base_scale = if bevel > 0.0 {
        (1.0 - bevel / radii.min_element()).max(0.0)
    } else {
        1.0
    };
    for index in 0..segments {
        let next = (index + 1) % segments;
        let direction = |value: u32| {
            let angle = std::f32::consts::TAU * value as f32 / segments as f32;
            Vec2::new(angle.cos(), angle.sin())
        };
        let a_direction = direction(index);
        let b_direction = direction(next);
        let base_a = (a_direction * radii * base_scale).extend(-half_height);
        let base_b = (b_direction * radii * base_scale).extend(-half_height);
        mesh.triangle(
            [Vec3::new(0.0, 0.0, -half_height), base_b, base_a],
            [-Vec3::Z; 3],
        );
        let side_z = -half_height + bevel;
        let side_a = (a_direction * radii).extend(side_z);
        let side_b = (b_direction * radii).extend(side_z);
        if bevel > 0.0 {
            for step in 0..smoothness {
                let angles = [step, step + 1]
                    .map(|value| value as f32 / smoothness as f32 * std::f32::consts::FRAC_PI_2);
                let ring = |direction: Vec2, angle: f32| {
                    let scale = base_scale + (1.0 - base_scale) * angle.sin();
                    (direction * radii * scale).extend(-half_height + bevel * (1.0 - angle.cos()))
                };
                let a = ring(a_direction, angles[0]);
                let b = ring(b_direction, angles[0]);
                let c = ring(b_direction, angles[1]);
                let d = ring(a_direction, angles[1]);
                let normal = |direction: Vec2, angle: f32| {
                    Vec3::new(
                        direction.x * angle.sin(),
                        direction.y * angle.sin(),
                        -angle.cos(),
                    )
                    .normalize_or_zero()
                };
                mesh.quad(
                    [a, b, c, d],
                    [
                        normal(a_direction, angles[0]),
                        normal(b_direction, angles[0]),
                        normal(b_direction, angles[1]),
                        normal(a_direction, angles[1]),
                    ],
                );
            }
        }
        let tip = Vec3::new(0.0, 0.0, half_height);
        let normal = |direction: Vec2| {
            Vec3::new(
                direction.x / radii.x,
                direction.y / radii.y,
                radii.min_element() / size.z,
            )
            .normalize_or_zero()
        };
        mesh.triangle(
            [side_a, side_b, tip],
            [
                normal(a_direction),
                normal(b_direction),
                normal((a_direction + b_direction).normalize_or_zero()),
            ],
        );
    }
    Ok(mesh.finish())
}

fn parametric(
    slices: u32,
    stacks: u32,
    point: impl Fn(f32, f32) -> (Vec3, Vec3),
) -> Result<ObjMesh, Shape3dError> {
    let mut mesh = MeshBuilder::default();
    for stack in 0..stacks {
        let v = stack as f32 / stacks as f32;
        let next_v = (stack + 1) as f32 / stacks as f32;
        for slice in 0..slices {
            let u = slice as f32 / slices as f32;
            let next_u = (slice + 1) as f32 / slices as f32;
            let (a, na) = point(u, v);
            let (b, nb) = point(next_u, v);
            let (c, nc) = point(next_u, next_v);
            let (d, nd) = point(u, next_v);
            mesh.quad([a, b, c, d], [na, nb, nc, nd]);
        }
    }
    Ok(mesh.finish())
}
