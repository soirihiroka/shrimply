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
use panko::{DQuat, DVec3, EulerRot};
use serde::{Deserialize, Serialize};
use std::f64::consts::{PI, TAU};

/// Camera-space vertices and the coefficients consumed by the GPU projection.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Face {
    pub positions: Vec<[f32; 3]>,
    pub zoom: f32,
    pub weight_z: f32,
    pub clip_depth: [f32; 2],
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
                ("points", points_type(3, Unit::Length), true),
                ("triangles", list_type(vector_type(NUM, 3)), true),
            ],
            Self::Transform => vec![
                ("object", Series::ty(), true),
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
        if self != Self::Transform {
            parameters.extend([
                ("fill", crate::Paint::ty(), false),
                ("lit", Type::Bool, false),
            ]);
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
            let points = required("points")?;
            let count = points.list()?.len() + required("triangles")?.list()?.len();
            reserve(cost(count))?;
            let positions = super::projection::read_points::<3>(points, Unit::Length)?;
            let triangles = mesh_triangles(required("triangles")?, positions.len())?;
            if triangles.is_empty() {
                return Err("Mesh3D requires at least one triangle".into());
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
            reserve(cost(points.list()?.len()))?;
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
            let points: Vec<_> = points
                .into_iter()
                .map(|point| {
                    (translation + rotation * (DVec3::from_array(point) * scale)).to_array()
                })
                .collect();
            fields.insert("points".to_owned(), vector_list(&points, Unit::Length)?);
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
            let rows = resolution(args, "v_samples", (segments / 2).max(3))?;
            let tube = if torus {
                positive(args, "tube_radius", 20.)?
            } else {
                0.
            };
            reserve(cost(segments * (rows + 1) * 3))?;
            let offset = if self == Self::Dot {
                DVec3::from_array(read_vector(required("point")?, Unit::Length)?)
            } else {
                DVec3::ZERO
            };
            let mut points = Vec::new();
            let mut triangles = Vec::new();
            for v in 0..=rows {
                let theta = (if torus { TAU } else { PI }) * v as f64 / rows as f64;
                for u in 0..segments {
                    let phi = TAU * u as f64 / segments as f64;
                    let (ring, z) = if torus {
                        (radius + tube * theta.cos(), tube * theta.sin())
                    } else {
                        (radius * theta.sin(), radius * theta.cos())
                    };
                    points.push(
                        (offset + DVec3::new(ring * phi.cos(), ring * phi.sin(), z)).to_array(),
                    );
                    if v < rows {
                        let a = v * segments + u;
                        let b = v * segments + (u + 1) % segments;
                        triangles.extend([[a, b, b + segments], [a, b + segments, a + segments]]);
                    }
                }
            }
            return object(&points, &triangles, args);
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
