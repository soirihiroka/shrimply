//! World-space meshes, solid geometry and transformations shared by 3D scenes.
use crate::args::Args;
use crate::{
    Type, Unit, Value,
    code::values::NativeCost,
    math::projection::{
        Series, mesh_triangles, native::series_value, point_cost, points_type, read_points,
        read_vector, triangle_list, vector_list,
    },
};
use imbl::OrdMap;
use panko::{DMat4, DQuat, DVec3, EulerRot};
use serde::{Deserialize, Serialize};
use std::f64::consts::{PI, TAU};

/// Camera-space vertices and the coefficients consumed by the GPU projection.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Face {
    pub positions: Vec<[f32; 3]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub normals: Vec<[f32; 3]>,
    pub zoom: f32,
    pub weight_z: f32,
    pub clip_depth: [f32; 2],
}

pub use ika::scene_3d::Stroke;

define_native_ops! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
    pub enum Op {
        Mesh => ("Mesh3D", "Make an indexed triangle mesh from world-space vertices."),
        Transform => ("Transform3D", "Scale, rotate, and translate a 3D object around the world origin."),
        Cube => ("Cube", "Make a cube at the world origin."),
        Prism => ("Prism", "Make a rectangular prism from three lengths."),
        Sphere => ("Sphere", "Make a sphere at the world origin."),
        Torus => ("Torus", "Make a torus around the world z-axis."),
        Cylinder => ("Cylinder", "Make a capped cylinder along the world z-axis."),
        Cone => ("Cone", "Make a cone along the world z-axis."),
        Line => ("Line3D", "Make a solid cylindrical segment between two world points."),
        Dot => ("Dot3D", "Make a small sphere centered at a world point."),
    }
}

const LEN: Type = Type::Numeric(Unit::Length);
const NUM: Type = Type::Numeric(Unit::Number);
const MAX_RESOLUTION: usize = 96;
type ArgMap = OrdMap<String, Value>;

/// Parse optional uniform scalar or `[sx, sy, sz]` non-uniform positive 3D scale.
pub fn read_scale_vec3(args: &ArgMap, label: &str) -> Result<DVec3, String> {
    let a = Args::new(args);
    match args.get("scale") {
        None => Ok(DVec3::ONE),
        Some(Value::List(_)) | Some(Value::Array { .. }) => {
            let s = read_vector::<3>(args.get("scale").unwrap(), Unit::Number)?;
            if s.iter().any(|&v| v <= 0.) {
                return Err(format!("{label} scale components must be positive"));
            }
            Ok(DVec3::from_array(s))
        }
        Some(_) => Ok(DVec3::splat(a.positive_f64("scale", 1.)?)),
    }
}

/// Build an affine `DMat4` from optional `translation`, `rotation` (XYZ degrees), and `scale`.
pub fn trs_model_matrix(args: &ArgMap, label: &str) -> Result<DMat4, String> {
    let translation = DVec3::from_array(
        args.get("translation")
            .map(|v| read_vector::<3>(v, Unit::Length))
            .transpose()?
            .unwrap_or([0.; 3]),
    );
    let [rx, ry, rz] = args
        .get("rotation")
        .map(|v| read_vector::<3>(v, Unit::Angle))
        .transpose()?
        .unwrap_or([0.; 3])
        .map(f64::to_radians);
    let scale = read_scale_vec3(args, label)?;
    let rot = DQuat::from_euler(EulerRot::XYZ, rx, ry, rz);
    Ok(DMat4::from_scale_rotation_translation(
        scale,
        rot,
        translation,
    ))
}

/// Compress displayed vectors smoothly while keeping their world direction.
pub fn limit_vector(start: [f64; 3], end: [f64; 3], limit: f64) -> [f64; 3] {
    if !limit.is_finite() {
        return end;
    }
    let origin = DVec3::from_array(start);
    let vector = DVec3::from_array(end) - origin;
    vector.try_normalize().map_or(start, |dir| {
        (origin + dir * (limit * (vector.length() / limit).tanh())).to_array()
    })
}

/// Integrate a field in data coordinates with the explicit midpoint method.
pub fn streamline(
    seed: [f64; 3],
    dt: f64,
    steps: usize,
    stride: usize,
    mut field: impl FnMut([f64; 3]) -> Result<[f64; 3], String>,
) -> Result<Vec<[f64; 3]>, String> {
    let mut point = DVec3::from_array(seed);
    let mut path = vec![seed];
    let checked = |v: DVec3| {
        v.is_finite()
            .then_some(v)
            .ok_or_else(|| "streamline leaves the finite numeric range".to_owned())
    };
    for step in 1..=steps {
        let mid = checked(point + (dt / 2.) * DVec3::from_array(field(point.to_array())?))?;
        let next = checked(point + dt * DVec3::from_array(field(mid.to_array())?))?;
        if next == point {
            if path.last() != Some(&point.to_array()) {
                path.push(point.to_array());
            }
            break;
        }
        point = next;
        if step.is_multiple_of(stride) || step == steps {
            path.push(point.to_array());
        }
    }
    Ok(path)
}

/// Uniform samples of a cubic spline through integration anchors.
pub fn smooth_path(anchors: &[[f64; 3]]) -> Result<Vec<[f64; 3]>, String> {
    let intervals = anchors.len().saturating_sub(1);
    let count = 4usize.min((super::chart::plot::MAX_POINTS - 1) / intervals.max(1));
    if count == 0 {
        return Err("smooth streamline exceeds the plot point limit; reduce steps".into());
    }
    let mut points: Vec<_> = anchors.first().copied().into_iter().collect();
    for (i, pair) in anchors.windows(2).enumerate() {
        let [a, b, before, after] = [
            pair[0],
            pair[1],
            anchors[i.saturating_sub(1)],
            anchors[(i + 2).min(anchors.len() - 1)],
        ]
        .map(DVec3::from_array);
        let (first, second) = (a + (b - before) / 6., b - (after - a) / 6.);
        for step in 1..=count {
            let t = step as f64 / count as f64;
            let mid = first.lerp(second, t);
            let pt = a
                .lerp(first, t)
                .lerp(mid, t)
                .lerp(mid.lerp(second.lerp(b, t), t), t);
            points.push(pt.to_array());
        }
    }
    Ok(points)
}

fn push_quad_ring(tris: &mut Vec<[usize; 3]>, start: usize, segments: usize) {
    for u in 0..segments {
        let (a, b) = (start + u, start + (u + 1) % segments);
        tris.extend([[a, b, b + segments], [a, b + segments, a + segments]]);
    }
}

impl Op {
    pub fn signature(self) -> (Vec<(&'static str, Type, bool)>, Type) {
        let (pt, paint) = (Type::vec(LEN, 3), crate::Paint::ty());
        let mut params = match self {
            Self::Mesh => vec![
                ("points", points_type(3, Unit::Length), false),
                ("triangles", Type::list(Type::vec(NUM, 3)), false),
                ("normals", points_type(3, Unit::Number), false),
                ("uvs", points_type(2, Unit::Number), false),
                ("vertex_count", NUM, false),
                ("triangle_count", NUM, false),
            ],
            Self::Transform => vec![
                ("object", Series::input_type(), true),
                ("translation", pt, false),
                ("rotation", Type::vec(Type::angle(), 3), false),
                ("scale", Type::union_of([NUM, Type::vec(NUM, 3)]), false),
            ],
            Self::Cube => vec![("size", LEN, false)],
            Self::Prism => vec![("size", pt, true)],
            Self::Sphere => vec![
                ("radius", LEN, false),
                ("samples", NUM, false),
                ("v_samples", NUM, false),
                ("alternate_fill", paint.clone(), false),
            ],
            Self::Torus => vec![
                ("radius", LEN, false),
                ("tube_radius", LEN, false),
                ("samples", NUM, false),
                ("v_samples", NUM, false),
                ("alternate_fill", paint.clone(), false),
            ],
            Self::Cylinder | Self::Cone => vec![
                ("radius", LEN, false),
                ("height", LEN, false),
                ("samples", NUM, false),
            ],
            Self::Line => vec![
                ("start", pt.clone(), true),
                ("end", pt, true),
                ("radius", LEN, false),
                ("samples", NUM, false),
            ],
            Self::Dot => vec![
                ("point", pt, true),
                ("radius", LEN, false),
                ("samples", NUM, false),
            ],
        };
        if matches!(self, Self::Sphere | Self::Torus | Self::Dot) {
            params.push(("smooth", Type::Bool, false));
        }
        if self == Self::Mesh {
            params.extend(super::mesh_shader::Stage::ALL.map(|s| (s.parameter(), s.ty(), false)));
        }
        if self != Self::Transform {
            params.extend([
                ("fill", paint, false),
                ("lit", Type::Bool, false),
                ("texture", super::scene_texture::MeshTextureRef::ty(), false),
                ("repeat_x", Type::Bool, false),
                ("repeat_y", Type::Bool, false),
            ]);
        }
        if self == Self::Mesh {
            params.push(("opaque", Type::Bool, false));
        }
        (params, Series::ty())
    }

    pub fn evaluate(
        self,
        args: &ArgMap,
        mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
    ) -> Result<Value, String> {
        let a = Args::new(args);
        if self == Self::Mesh {
            use super::mesh_shader::{Generator, Stage};
            let gen_fields: OrdMap<_, _> = Generator::COUNTS
                .into_iter()
                .chain(Generator::STAGES.map(Stage::parameter))
                .filter_map(|k| args.get(k).map(|v| (k.to_owned(), v.clone())))
                .collect();
            if !gen_fields.is_empty() {
                if ["points", "triangles", "normals", "uvs", "texture"]
                    .iter()
                    .any(|k| args.contains_key(*k))
                {
                    return Err(
                        "use GPU mesh generation arguments or explicit mesh geometry".into(),
                    );
                }
                let g = Generator::read(&Value::Record(gen_fields))?;
                reserve(point_cost(
                    g.vertex_count as usize + g.triangle_count as usize,
                ))?;
                let mut out = args.clone();
                out.insert("generator".into(), g.value());
                return mesh_value(Value::List(Vec::new().into()), out);
            }
            let (points, tris, normals, uvs) = (
                a.req("points")?,
                a.req("triangles")?,
                a.opt_list("normals")?,
                a.opt_list("uvs")?,
            );
            reserve(point_cost(
                points.list()?.len()
                    + tris.list()?.len()
                    + normals.map_or(0, |l| l.len())
                    + uvs.map_or(0, |l| l.len()),
            ))?;
            let positions = read_points::<3>(points, Unit::Length)?;
            if mesh_triangles(tris, positions.len())?.is_empty() {
                return Err("Mesh3D requires at least one triangle".into());
            }
            if normals.is_some_and(|n| n.len() != positions.len()) {
                return Err("Mesh3D requires one normal per vertex".into());
            }
            if uvs.is_some_and(|u| u.len() != positions.len()) {
                return Err("Mesh3D requires one UV coordinate per vertex".into());
            }
            if args.contains_key("texture") && args.contains_key("fragment") {
                return Err(
                    "Mesh3D cannot combine texture= with fragment=; call texture.sample(uv=...) inside fragment=".into(),
                );
            }
            return mesh_value(points.clone(), args.clone());
        }
        if self == Self::Transform {
            let Value::Record(mut fields) = a.req("object")?.clone() else {
                return Err("Transform3D requires a 3D object".into());
            };
            let f = Args::new(&fields);
            let points = f
                .req("points")
                .map_err(|_| "3D object is missing its points")?;
            reserve(point_cost(
                points.list()?.len() + f.opt_list("normals")?.map_or(0, |l| l.len()),
            ))?;
            let points = read_points::<3>(points, Unit::Length)?;
            let vec_or = |k, u| {
                args.get(k)
                    .map(|v| read_vector(v, u))
                    .transpose()
                    .map(|v| v.unwrap_or([0.; 3]))
            };
            let translation = DVec3::from_array(vec_or("translation", Unit::Length)?);
            let [x, y, z] = vec_or("rotation", Unit::Angle)?.map(f64::to_radians);
            let scale = read_scale_vec3(args, "Transform3D")?;
            let rot = DQuat::from_euler(EulerRot::XYZ, x, y, z);
            if [
                "vertex_shader",
                "fragment_shader",
                "generator",
                "texture",
                "model_3d",
            ]
            .iter()
            .any(|k| matches!(fields.get(*k), Some(Value::Some(_))))
            {
                let xform = DMat4::from_scale_rotation_translation(scale, rot, translation);
                let model = xform * super::mesh_shader::model(fields.get("model"))?;
                fields.insert("model".into(), super::mesh_shader::model_value(&model)?);
                return Ok(Value::Record(fields));
            }
            if let Some(normals) = fields.get("normals")
                && !normals.list()?.is_empty()
            {
                let inv_scale = DVec3::new(1. / scale.x, 1. / scale.y, 1. / scale.z);
                let rotated: Vec<_> = read_points::<3>(normals, Unit::Number)?
                    .into_iter()
                    .map(|n| {
                        (rot * (DVec3::from_array(n) * inv_scale))
                            .try_normalize()
                            .unwrap_or_default()
                            .to_array()
                    })
                    .collect();
                fields.insert("normals".into(), vector_list(&rotated, Unit::Number)?);
            }
            let moved: Vec<_> = points
                .into_iter()
                .map(|p| (translation + rot * (DVec3::from_array(p) * scale)).to_array())
                .collect();
            fields.insert("points".into(), vector_list(&moved, Unit::Length)?);
            fields
                .entry("normals".into())
                .or_insert_with(|| Value::List(Vec::new().into()));
            return Ok(Value::Record(fields));
        }
        let textured = args.contains_key("texture");
        if matches!(self, Self::Cube | Self::Prism) {
            let size = if self == Self::Cube {
                [a.positive_f64("size", 120.)?; 3]
            } else {
                let s = read_vector(a.req("size")?, Unit::Length)?;
                if s.iter().any(|&side| side <= 0.) {
                    return Err("Prism dimensions must be positive".into());
                }
                s
            };
            if textured {
                reserve(point_cost(60))?;
                let [hx, hy, hz] = size.map(|s| s / 2.);
                let faces = [
                    (
                        [
                            [-hx, -hy, -hz],
                            [-hx, hy, -hz],
                            [hx, hy, -hz],
                            [hx, -hy, -hz],
                        ],
                        [0., 0., -1.],
                        [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
                    ),
                    (
                        [[-hx, -hy, hz], [hx, -hy, hz], [hx, hy, hz], [-hx, hy, hz]],
                        [0., 0., 1.],
                        [[0., 1.], [1., 1.], [1., 0.], [0., 0.]],
                    ),
                    (
                        [
                            [-hx, -hy, -hz],
                            [hx, -hy, -hz],
                            [hx, -hy, hz],
                            [-hx, -hy, hz],
                        ],
                        [0., -1., 0.],
                        [[0., 1.], [1., 1.], [1., 0.], [0., 0.]],
                    ),
                    (
                        [[hx, hy, -hz], [-hx, hy, -hz], [-hx, hy, hz], [hx, hy, hz]],
                        [0., 1., 0.],
                        [[0., 1.], [1., 1.], [1., 0.], [0., 0.]],
                    ),
                    (
                        [
                            [-hx, hy, -hz],
                            [-hx, -hy, -hz],
                            [-hx, -hy, hz],
                            [-hx, hy, hz],
                        ],
                        [-1., 0., 0.],
                        [[0., 1.], [1., 1.], [1., 0.], [0., 0.]],
                    ),
                    (
                        [[hx, -hy, -hz], [hx, hy, -hz], [hx, hy, hz], [hx, -hy, hz]],
                        [1., 0., 0.],
                        [[0., 1.], [1., 1.], [1., 0.], [0., 0.]],
                    ),
                ];
                let (mut points, mut normals, mut uvs, mut tris) = (
                    Vec::with_capacity(24),
                    Vec::with_capacity(24),
                    Vec::with_capacity(24),
                    Vec::with_capacity(12),
                );
                for (quad, normal, quad_uvs) in faces {
                    let base = points.len();
                    points.extend(quad);
                    normals.extend([normal; 4]);
                    uvs.extend(quad_uvs);
                    tris.extend([[base, base + 1, base + 2], [base, base + 2, base + 3]]);
                }
                let mut style = args.clone();
                style.insert("normals".into(), vector_list(&normals, Unit::Number)?);
                style.insert("uvs".into(), vector_list(&uvs, Unit::Number)?);
                return object(&points, &tris, &style);
            }
            reserve(point_cost(20))?;
            let points: [[f64; 3]; 8] = std::array::from_fn(|i| {
                std::array::from_fn(|ax| {
                    if i & (1 << ax) == 0 {
                        -size[ax] / 2.
                    } else {
                        size[ax] / 2.
                    }
                })
            });
            let tris: Vec<_> = [
                [0, 2, 3, 1],
                [4, 5, 7, 6],
                [0, 1, 5, 4],
                [2, 6, 7, 3],
                [0, 4, 6, 2],
                [1, 3, 7, 5],
            ]
            .into_iter()
            .flat_map(|[a, b, c, d]| [[a, b, c], [a, c, d]])
            .collect();
            return object(&points, &tris, args);
        }
        let segments = a.usize_in(
            "samples",
            3,
            MAX_RESOLUTION,
            if self == Self::Dot { 12 } else { 24 },
        )?;
        let radius = a.positive_f64(
            "radius",
            match self {
                Self::Dot => 6.,
                Self::Line => 2.,
                _ => 60.,
            },
        )?;
        let (mut points, mut triangles) = (Vec::new(), Vec::new());
        if matches!(self, Self::Sphere | Self::Dot | Self::Torus) {
            let (torus, smooth) = (self == Self::Torus, a.bool_or("smooth", false)?);
            let rows = a.usize_in("v_samples", 3, MAX_RESOLUTION, (segments / 2).max(3))?;
            let tube = if torus {
                a.positive_f64("tube_radius", 20.)?
            } else {
                0.
            };
            let cols = segments + usize::from(textured);
            reserve(point_cost(
                cols * (rows + 1) * (3 + usize::from(smooth) + usize::from(textured)),
            ))?;
            let offset = if self == Self::Dot {
                DVec3::from_array(read_vector(a.req("point")?, Unit::Length)?)
            } else {
                DVec3::ZERO
            };
            let (mut normals, mut uvs) = (Vec::new(), Vec::new());
            for v in 0..=rows {
                let theta = (if torus { TAU } else { PI }) * v as f64 / rows as f64;
                let (rad, vert) = if torus {
                    (theta.cos(), theta.sin())
                } else {
                    (theta.sin(), theta.cos())
                };
                let (ring, z) = if torus {
                    (radius + tube * rad, tube * vert)
                } else {
                    (radius * rad, radius * vert)
                };
                for u in 0..cols {
                    let (sin, cos) = (TAU * u as f64 / segments as f64).sin_cos();
                    points.push((offset + DVec3::new(ring * cos, ring * sin, z)).to_array());
                    if smooth {
                        normals.push([rad * cos, rad * sin, vert]);
                    }
                    if textured {
                        uvs.push([u as f64 / segments as f64, v as f64 / rows as f64]);
                    }
                }
                if v < rows {
                    if textured {
                        let start = v * cols;
                        for u in 0..segments {
                            let (a, b) = (start + u, start + u + 1);
                            triangles.extend([[a, b, b + cols], [a, b + cols, a + cols]]);
                        }
                    } else {
                        push_quad_ring(&mut triangles, v * segments, segments);
                    }
                }
            }
            let mut style = args.clone();
            if smooth {
                style.insert("normals".into(), vector_list(&normals, Unit::Number)?);
            }
            if textured {
                style.insert("uvs".into(), vector_list(&uvs, Unit::Number)?);
            }
            return object(&points, &triangles, &style);
        }
        let (center, height, rot) = if self == Self::Line {
            let start = DVec3::from_array(read_vector(a.req("start")?, Unit::Length)?);
            let end = DVec3::from_array(read_vector(a.req("end")?, Unit::Length)?);
            let dir = (end - start)
                .try_normalize()
                .ok_or("Line3D requires distinct endpoints")?;
            (
                (start + end) / 2.,
                start.distance(end),
                DQuat::from_rotation_arc(DVec3::Z, dir),
            )
        } else {
            (
                DVec3::ZERO,
                a.positive_f64("height", 130.)?,
                DQuat::IDENTITY,
            )
        };
        let cone = self == Self::Cone;
        let pose = |x, y, z| (center + rot * DVec3::new(x, y, z)).to_array();
        let (bottom, top) = (-height / 2., height / 2.);
        if textured {
            let cols = segments + 1;
            reserve(point_cost(cols * 8 + 4))?;
            let mut uvs = Vec::new();
            for (z, v_coord) in [(bottom, 1.0), (top, 0.0)] {
                let r = if cone && z == top { 0.0 } else { radius };
                for i in 0..cols {
                    let (sin, cos) = (TAU * i as f64 / segments as f64).sin_cos();
                    points.push(pose(r * cos, r * sin, z));
                    uvs.push([i as f64 / segments as f64, v_coord]);
                }
            }
            for u in 0..segments {
                let (a, b) = (u, u + 1);
                if cone {
                    triangles.push([a, b, cols + u]);
                } else {
                    triangles.extend([[a, b, b + cols], [a, b + cols, a + cols]]);
                }
            }
            for &(z, v_sign, flip) in [(bottom, 1.0, true), (top, -1.0, false)]
                .iter()
                .take(if cone { 1 } else { 2 })
            {
                let cap_center = points.len();
                points.push(pose(0., 0., z));
                uvs.push([0.5, 0.5]);
                let ring = points.len();
                for i in 0..segments {
                    let (sin, cos) = (TAU * i as f64 / segments as f64).sin_cos();
                    points.push(pose(radius * cos, radius * sin, z));
                    uvs.push([0.5 + 0.5 * cos, 0.5 + v_sign * 0.5 * sin]);
                }
                for i in 0..segments {
                    let next = (i + 1) % segments;
                    triangles.push(if flip {
                        [cap_center, ring + next, ring + i]
                    } else {
                        [cap_center, ring + i, ring + next]
                    });
                }
            }
            let mut style = args.clone();
            style.insert("uvs".into(), vector_list(&uvs, Unit::Number)?);
            return object(&points, &triangles, &style);
        }
        reserve(point_cost(segments * 6 + 2))?;
        for z in [bottom, top].into_iter().take(if cone { 1 } else { 2 }) {
            for i in 0..segments {
                let (sin, cos) = (TAU * i as f64 / segments as f64).sin_cos();
                points.push(pose(radius * cos, radius * sin, z));
            }
        }
        let base = points.len();
        points.extend([pose(0., 0., bottom), pose(0., 0., top)]);
        if !cone {
            push_quad_ring(&mut triangles, 0, segments);
        }
        for a in 0..segments {
            let b = (a + 1) % segments;
            triangles.push([base, b, a]);
            triangles.push(if cone {
                [a, b, base + 1]
            } else {
                [base + 1, a + segments, b + segments]
            });
        }
        object(&points, &triangles, args)
    }
}

fn object(points: &[[f64; 3]], triangles: &[[usize; 3]], args: &ArgMap) -> Result<Value, String> {
    let mut args = args.clone();
    args.insert("triangles".into(), triangle_list(triangles));
    mesh_value(vector_list(points, Unit::Length)?, args)
}

fn mesh_value(points: Value, mut args: ArgMap) -> Result<Value, String> {
    args.entry("lit".into()).or_insert(Value::Bool(true));
    series_value("mesh", points, 0, &args)
}
