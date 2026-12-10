//! World-space meshes, solid geometry and transformations shared by 3D scenes.
use crate::{
    Number, Type, Unit, Value,
    code::values::NativeCost,
    math::projection::{
        Series, list_type, mesh_triangles, native::series_value, points_type, read_vector,
        triangle_list, vector_list, vector_type,
    },
};
use imbl::OrdMap;
use panko::{DQuat, DVec3, EulerRot, Vec2, Vec3, Vec4};
use serde::{Deserialize, Serialize};
use std::f64::consts::{PI, TAU};
use std::sync::Arc;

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

/// An orthographic stroke's fixed world positions and per-frame camera rows.
#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    pub points: Arc<Vec<[f64; 3]>>,
    pub camera: [[f32; 4]; 3],
}

impl Stroke {
    pub fn depth_at(&self, point: Vec2, radius: f32) -> Option<f32> {
        let origin = DVec3::from_array(*self.points.first()?);
        let rows = self.camera.map(Vec4::from_array);
        let project = |point| {
            let relative = (DVec3::from_array(point) - origin).as_vec3().extend(1.);
            Vec3::from_array(rows.map(|row| row.dot(relative)))
        };
        let mut a = project(origin.to_array());
        let max_distance = radius * radius;
        let mut depth = (point.distance_squared(a.truncate()) <= max_distance).then_some(a.z);
        for &next in &self.points[1..] {
            let b = project(next);
            let start = a.truncate();
            let edge = b.truncate() - start;
            let t = (point - start).dot(edge) / edge.length_squared();
            if point.distance_squared(b.truncate()) <= max_distance {
                depth = Some(depth.map_or(b.z, |nearest| nearest.min(b.z)));
            }
            if (0. ..=1.).contains(&t) && point.distance_squared(start + edge * t) <= max_distance {
                let z = a.z + (b.z - a.z) * t;
                depth = Some(depth.map_or(z, |nearest| nearest.min(z)));
            }
            a = b;
        }
        depth
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Op {
    Mesh,
    Transform,
    Cube,
    Prism,
    Sphere,
    Torus,
    Cylinder,
    Cone,
    Line,
    Dot,
}

const LEN: Type = Type::Numeric(Unit::Length);
const NUM: Type = Type::Numeric(Unit::Number);
const MAX_RESOLUTION: usize = 96;
type Args = OrdMap<String, Value>;

/// Compress displayed vectors smoothly while keeping their world direction.
pub fn limit_vector(start: [f64; 3], end: [f64; 3], limit: f64) -> [f64; 3] {
    let origin = DVec3::from_array(start);
    let vector = DVec3::from_array(end) - origin;
    if !limit.is_finite() {
        return end;
    }
    vector.try_normalize().map_or(start, |direction| {
        (origin + direction * (limit * (vector.length() / limit).tanh())).to_array()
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
    for step in 1..=steps {
        let velocity = DVec3::from_array(field(point.to_array())?);
        let midpoint = point + (dt / 2.) * velocity;
        if !midpoint.is_finite() {
            return Err("streamline leaves the finite numeric range".into());
        }
        let next = point + dt * DVec3::from_array(field(midpoint.to_array())?);
        if !next.is_finite() {
            return Err("streamline leaves the finite numeric range".into());
        }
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

/// Uniform samples of a cubic spline through integration anchors. Uniform
/// subdivisions keep paths with the same integration settings synchronized.
pub fn smooth_path(anchors: &[[f64; 3]]) -> Result<Vec<[f64; 3]>, String> {
    const SUBDIVISIONS: usize = 4;
    let intervals = anchors.len().saturating_sub(1);
    let count = SUBDIVISIONS.min((super::chart::plot::MAX_POINTS - 1) / intervals.max(1));
    if count == 0 {
        return Err("smooth streamline exceeds the plot point limit; reduce steps".into());
    }
    let mut points = anchors.first().copied().into_iter().collect::<Vec<_>>();
    for (i, pair) in anchors.windows(2).enumerate() {
        let a = DVec3::from_array(pair[0]);
        let b = DVec3::from_array(pair[1]);
        let before = DVec3::from_array(anchors[i.saturating_sub(1)]);
        let after = DVec3::from_array(anchors[(i + 2).min(anchors.len() - 1)]);
        let first = a + (b - before) / 6.;
        let second = b - (after - a) / 6.;
        for step in 1..=count {
            let t = step as f64 / count as f64;
            let middle = first.lerp(second, t);
            let left = a.lerp(first, t).lerp(middle, t);
            let right = middle.lerp(second.lerp(b, t), t);
            points.push(left.lerp(right, t).to_array());
        }
    }
    Ok(points)
}

impl Op {
    pub const ALL: [Self; 10] = [
        Self::Mesh,
        Self::Transform,
        Self::Cube,
        Self::Prism,
        Self::Sphere,
        Self::Torus,
        Self::Cylinder,
        Self::Cone,
        Self::Line,
        Self::Dot,
    ];

    pub fn declaration(self) -> (&'static str, &'static str) {
        match self {
            Self::Mesh => (
                "Mesh3D",
                "Make an indexed triangle mesh from world-space vertices.",
            ),
            Self::Transform => (
                "Transform3D",
                "Scale, rotate, and translate a 3D object around the world origin.",
            ),
            Self::Cube => ("Cube", "Make a cube at the world origin."),
            Self::Prism => ("Prism", "Make a rectangular prism from three lengths."),
            Self::Sphere => ("Sphere", "Make a sphere at the world origin."),
            Self::Torus => ("Torus", "Make a torus around the world z-axis."),
            Self::Cylinder => ("Cylinder", "Make a capped cylinder along the world z-axis."),
            Self::Cone => ("Cone", "Make a cone along the world z-axis."),
            Self::Line => (
                "Line3D",
                "Make a solid cylindrical segment between two world points.",
            ),
            Self::Dot => ("Dot3D", "Make a small sphere centered at a world point."),
        }
    }

    pub fn signature(self) -> (Vec<(&'static str, Type, bool)>, Type) {
        let point = || vector_type(LEN, 3);
        let mut parameters = match self {
            Self::Mesh => vec![
                ("points", points_type(3, Unit::Length), false),
                ("triangles", list_type(vector_type(NUM, 3)), false),
                ("normals", points_type(3, Unit::Number), false),
                ("vertex_count", NUM, false),
                ("triangle_count", NUM, false),
            ],
            Self::Transform => vec![
                ("object", Series::input_type(), true),
                ("translation", point(), false),
                (
                    "rotation",
                    vector_type(Type::Numeric(Unit::Angle), 3),
                    false,
                ),
                ("scale", NUM, false),
            ],
            Self::Cube => vec![("size", LEN, false)],
            Self::Prism => vec![("size", point(), true)],
            Self::Sphere => vec![
                ("radius", LEN, false),
                ("samples", NUM, false),
                ("v_samples", NUM, false),
                ("alternate_fill", crate::Paint::ty(), false),
            ],
            Self::Torus => vec![
                ("radius", LEN, false),
                ("tube_radius", LEN, false),
                ("samples", NUM, false),
                ("v_samples", NUM, false),
                ("alternate_fill", crate::Paint::ty(), false),
            ],
            Self::Cylinder | Self::Cone => vec![
                ("radius", LEN, false),
                ("height", LEN, false),
                ("samples", NUM, false),
            ],
            Self::Line => vec![
                ("start", point(), true),
                ("end", point(), true),
                ("radius", LEN, false),
                ("samples", NUM, false),
            ],
            Self::Dot => vec![
                ("point", point(), true),
                ("radius", LEN, false),
                ("samples", NUM, false),
            ],
        };
        if matches!(self, Self::Sphere | Self::Torus | Self::Dot) {
            parameters.push(("smooth", Type::Bool, false));
        }
        if self == Self::Mesh {
            parameters.extend(
                super::mesh_shader::Stage::ALL.map(|stage| (stage.parameter(), stage.ty(), false)),
            );
        }
        if self != Self::Transform {
            parameters.extend([
                ("fill", crate::Paint::ty(), false),
                ("lit", Type::Bool, false),
            ]);
        }
        if self == Self::Mesh {
            parameters.push(("opaque", Type::Bool, false));
        }
        (parameters, Series::ty())
    }

    pub fn evaluate(
        self,
        args: &Args,
        mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
    ) -> Result<Value, String> {
        let required = |key| args.get(key).ok_or_else(|| format!("missing {key}"));
        if self == Self::Mesh {
            use super::mesh_shader::{Generator, Stage};
            let fields = Generator::COUNTS
                .into_iter()
                .chain([
                    Stage::GenerateVertices.parameter(),
                    Stage::GenerateTriangles.parameter(),
                ])
                .filter_map(|key| args.get(key).map(|value| (key.to_owned(), value.clone())))
                .collect::<imbl::OrdMap<_, _>>();
            if !fields.is_empty() {
                if ["points", "triangles", "normals"]
                    .iter()
                    .any(|key| args.contains_key(*key))
                {
                    return Err(
                        "use GPU mesh generation arguments or explicit mesh geometry".into(),
                    );
                }
                let generator = Generator::read(&Value::Record(fields))?;
                reserve(cost(
                    generator.vertex_count as usize + generator.triangle_count as usize,
                ))?;
                let mut args = args.clone();
                args.insert("generator".into(), generator.value());
                return mesh_value(Value::List(Vec::new().into()), args);
            }
            let points = required("points")?;
            let normal_count = args
                .get("normals")
                .map(Value::list)
                .transpose()?
                .map_or(0, |list| list.len());
            let count = points.list()?.len() + required("triangles")?.list()?.len() + normal_count;
            reserve(cost(count))?;
            let positions = super::projection::read_points::<3>(points, Unit::Length)?;
            let triangles = mesh_triangles(required("triangles")?, positions.len())?;
            if triangles.is_empty() {
                return Err("Mesh3D requires at least one triangle".into());
            }
            if let Some(normals) = args.get("normals")
                && normals.list()?.len() != positions.len()
            {
                return Err("Mesh3D requires one normal per vertex".into());
            }
            return mesh_value(points.clone(), args.clone());
        }
        if self == Self::Transform {
            let Value::Record(mut fields) = required("object")?.clone() else {
                return Err("Transform3D requires a 3D object".into());
            };
            let points = fields
                .get("points")
                .ok_or("3D object is missing its points")?;
            let normal_count = fields
                .get("normals")
                .map(Value::list)
                .transpose()?
                .map_or(0, |list| list.len());
            reserve(cost(points.list()?.len() + normal_count))?;
            let points = super::projection::read_points::<3>(points, Unit::Length)?;
            let vector = |key, unit| {
                args.get(key)
                    .map(|value| read_vector(value, unit))
                    .transpose()
                    .map(|value| value.unwrap_or([0.; 3]))
            };
            let translation = DVec3::from_array(vector("translation", Unit::Length)?);
            let [x, y, z] = vector("rotation", Unit::Angle)?.map(f64::to_radians);
            let rotation = DQuat::from_euler(EulerRot::XYZ, x, y, z);
            let scale = positive(args, "scale", 1.)?;
            if ["vertex_shader", "fragment_shader", "generator"]
                .iter()
                .any(|key| matches!(fields.get(*key), Some(Value::Some(_))))
            {
                let mut model =
                    super::mesh_shader::model(fields.get("model"))?.map(DVec3::from_array);
                for axis in &mut model {
                    *axis = rotation * (*axis * scale);
                }
                model[3] += translation;
                fields.insert(
                    "model".into(),
                    vector_list(&model.map(|axis| axis.to_array()), Unit::Number)?,
                );
                return Ok(Value::Record(fields));
            }
            if let Some(normals) = fields.get("normals")
                && !normals.list()?.is_empty()
            {
                let normals = super::projection::read_points::<3>(normals, Unit::Number)?
                    .into_iter()
                    .map(|normal| (rotation * DVec3::from_array(normal)).to_array())
                    .collect::<Vec<_>>();
                fields.insert("normals".into(), vector_list(&normals, Unit::Number)?);
            }
            let points: Vec<_> = points
                .into_iter()
                .map(|point| {
                    (translation + rotation * (DVec3::from_array(point) * scale)).to_array()
                })
                .collect();
            fields.insert("points".to_owned(), vector_list(&points, Unit::Length)?);
            fields
                .entry("normals".into())
                .or_insert_with(|| Value::List(Vec::new().into()));
            return Ok(Value::Record(fields));
        }

        if matches!(self, Self::Cube | Self::Prism) {
            let size = if self == Self::Cube {
                [positive(args, "size", 120.)?; 3]
            } else {
                let size = read_vector(required("size")?, Unit::Length)?;
                if size.iter().any(|&side| side <= 0.) {
                    return Err("Prism dimensions must be positive".into());
                }
                size
            };
            reserve(cost(20))?;
            let points: [[f64; 3]; 8] = std::array::from_fn(|i| {
                std::array::from_fn(|axis| {
                    if i & (1 << axis) == 0 {
                        -size[axis] / 2.
                    } else {
                        size[axis] / 2.
                    }
                })
            });
            let faces = [
                [0, 2, 3, 1],
                [4, 5, 7, 6],
                [0, 1, 5, 4],
                [2, 6, 7, 3],
                [0, 4, 6, 2],
                [1, 3, 7, 5],
            ];
            let triangles: Vec<_> = faces
                .into_iter()
                .flat_map(|[a, b, c, d]| [[a, b, c], [a, c, d]])
                .collect();
            return object(&points, &triangles, args);
        }

        let segments = resolution(args, "samples", if self == Self::Dot { 12 } else { 24 })?;
        let radius = positive(
            args,
            "radius",
            match self {
                Self::Dot => 6.,
                Self::Line => 2.,
                _ => 60.,
            },
        )?;
        if matches!(self, Self::Sphere | Self::Dot | Self::Torus) {
            let torus = self == Self::Torus;
            let smooth = args
                .get("smooth")
                .map(Value::boolean)
                .transpose()?
                .unwrap_or(false);
            let rows = resolution(args, "v_samples", (segments / 2).max(3))?;
            let tube = if torus {
                positive(args, "tube_radius", 20.)?
            } else {
                0.
            };
            reserve(cost(segments * (rows + 1) * if smooth { 4 } else { 3 }))?;
            let offset = if self == Self::Dot {
                DVec3::from_array(read_vector(required("point")?, Unit::Length)?)
            } else {
                DVec3::ZERO
            };
            let mut points = Vec::new();
            let mut triangles = Vec::new();
            let mut normals = Vec::new();
            for v in 0..=rows {
                let theta = (if torus { TAU } else { PI }) * v as f64 / rows as f64;
                for u in 0..segments {
                    let phi = TAU * u as f64 / segments as f64;
                    let (radial, vertical) = if torus {
                        (theta.cos(), theta.sin())
                    } else {
                        (theta.sin(), theta.cos())
                    };
                    let (ring, z) = if torus {
                        (radius + tube * radial, tube * vertical)
                    } else {
                        (radius * radial, radius * vertical)
                    };
                    points.push(
                        (offset + DVec3::new(ring * phi.cos(), ring * phi.sin(), z)).to_array(),
                    );
                    if smooth {
                        normals.push([radial * phi.cos(), radial * phi.sin(), vertical]);
                    }
                    if v < rows {
                        let a = v * segments + u;
                        let b = v * segments + (u + 1) % segments;
                        triangles.extend([[a, b, b + segments], [a, b + segments, a + segments]]);
                    }
                }
            }
            let mut style = args.clone();
            if smooth {
                style.insert("normals".into(), vector_list(&normals, Unit::Number)?);
            }
            return object(&points, &triangles, &style);
        }

        let (center, height, rotation) = if self == Self::Line {
            let a = DVec3::from_array(read_vector(required("start")?, Unit::Length)?);
            let b = DVec3::from_array(read_vector(required("end")?, Unit::Length)?);
            let direction = (b - a)
                .try_normalize()
                .ok_or("Line3D requires distinct endpoints")?;
            (
                (a + b) / 2.,
                a.distance(b),
                DQuat::from_rotation_arc(DVec3::Z, direction),
            )
        } else {
            (
                DVec3::ZERO,
                positive(args, "height", 130.)?,
                DQuat::IDENTITY,
            )
        };
        reserve(cost(segments * 6 + 2))?;
        let mut points = Vec::new();
        let mut triangles = Vec::new();
        let cone = self == Self::Cone;
        let pose = |x, y, z| (center + rotation * DVec3::new(x, y, z)).to_array();
        let (bottom, top) = (-height / 2., height / 2.);
        for z in [bottom, top].into_iter().take(if cone { 1 } else { 2 }) {
            for i in 0..segments {
                let theta = TAU * i as f64 / segments as f64;
                points.push(pose(radius * theta.cos(), radius * theta.sin(), z));
            }
        }
        let base = points.len();
        points.extend([pose(0., 0., bottom), pose(0., 0., top)]);
        for a in 0..segments {
            let b = (a + 1) % segments;
            triangles.push([base, b, a]);
            if cone {
                triangles.push([a, b, base + 1]);
            } else {
                triangles.extend([
                    [a, b, b + segments],
                    [a, b + segments, a + segments],
                    [base + 1, a + segments, b + segments],
                ]);
            }
        }
        object(&points, &triangles, args)
    }
}

fn cost(count: usize) -> NativeCost {
    NativeCost {
        work: count,
        bytes: 0,
        output_bytes: count.saturating_mul(std::mem::size_of::<Value>() * 4),
    }
}

fn positive(args: &Args, key: &str, default: f64) -> Result<f64, String> {
    let value = args
        .get(key)
        .map(|value| super::to_f64(value.number()?.value))
        .transpose()?
        .unwrap_or(default);
    if value <= 0. {
        Err(format!("{key} must be positive"))
    } else {
        Ok(value)
    }
}

fn resolution(args: &Args, key: &str, default: usize) -> Result<usize, String> {
    let count = args
        .get(key)
        .map(|value| value.number().and_then(Number::usize))
        .transpose()?
        .unwrap_or(default);
    if !(3..=MAX_RESOLUTION).contains(&count) {
        return Err(format!(
            "{key} must be an integer from 3 to {MAX_RESOLUTION}"
        ));
    }
    Ok(count)
}

fn object(points: &[[f64; 3]], triangles: &[[usize; 3]], args: &Args) -> Result<Value, String> {
    let mut args = args.clone();
    args.insert("triangles".to_owned(), triangle_list(triangles));
    mesh_value(vector_list(points, Unit::Length)?, args)
}

fn mesh_value(points: Value, mut args: Args) -> Result<Value, String> {
    args.entry("lit".to_owned()).or_insert(Value::Bool(true));
    series_value("mesh", points, 0, &args)
}
