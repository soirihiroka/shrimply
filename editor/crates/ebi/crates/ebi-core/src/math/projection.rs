//! Project plot primitives into the same native geometry used by other Ebi elements.
pub mod native;
use super::chart::{
    coordinates::{self, Axis},
    plot::MAX_POINTS,
};
use super::mesh_shader::{self, Generator, Model, Program, Stage};
use crate::{
    Element, Fraction, Geometry, HorizontalTransform, Layout, ListLength, Number, Paint, Reveal,
    Type, Unit, Value, Vec2,
};
use imbl::{OrdMap, Vector};
use panko::{DVec2, DVec3};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::Arc};

const NUM: Type = Type::Numeric(Unit::Number);
const LEN: Type = Type::Numeric(Unit::Length);
const ANG: Type = Type::Numeric(Unit::Angle);

pub fn vector_type(component: Type, dimensions: usize) -> Type {
    Type::List(Box::new(component), ListLength::Exact(dimensions))
}

pub fn list_type(item: Type) -> Type {
    Type::List(Box::new(item), ListLength::Unknown)
}

pub fn points_type(dimensions: usize, unit: Unit) -> Type {
    list_type(vector_type(Type::Numeric(unit), dimensions))
}

pub fn read_points<const N: usize>(value: &Value, unit: Unit) -> Result<Vec<[f64; N]>, String> {
    let values = value.list()?;
    if values.len() > MAX_POINTS {
        return Err(format!("plot point count exceeds {MAX_POINTS}"));
    }
    values
        .iter()
        .map(|value| read_vector(value, unit))
        .collect()
}

pub fn read_vector<const N: usize>(value: &Value, unit: Unit) -> Result<[f64; N], String> {
    let (values, actual) = value.vector()?;
    if actual != unit || values.iter().any(|value| !value.is_finite()) {
        return Err(format!("plot expects finite coordinates of type {unit:?}"));
    }
    values
        .try_into()
        .map_err(|_| format!("plot expects {N} coordinates"))
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Plane {
    pub axes: [Axis; 2],
    pub points: Arc<Vec<[f64; 2]>>,
    pub breaks: Arc<Vec<f64>>,
    pub lines: bool,
    pub dots: bool,
    pub radius: Fraction,
    pub width: Fraction,
    pub paint: Paint,
    pub limit: usize,
}

impl Plane {
    pub fn children(&self, root: &Element) -> Result<Vector<Element>, String> {
        let bounds = self.axes.map(|axis| {
            let [a, b] = axis.span();
            [a.min(b), a.max(b)]
        });
        let points = self
            .points
            .iter()
            .map(|&[x, y]| Ok([self.axes[0].coordinate(x)?, self.axes[1].coordinate(y)?]))
            .collect::<Result<Vec<_>, String>>()?;
        let mut children = Vector::new();
        if self.lines {
            let segments = points.windows(2).enumerate().map(|(index, pair)| {
                let at = self.points[index][0]..=self.points[index + 1][0];
                if self.breaks.iter().any(|x| at.contains(x)) {
                    None
                } else {
                    coordinates::clip(pair[0], pair[1], bounds)
                }
            });
            for (i, path) in coordinates::paths(segments).into_iter().enumerate() {
                children.push_back(child(
                    root,
                    format!("curve/{i}"),
                    Arc::new(Geometry::Polyline {
                        points: Arc::new(path.into_iter().map(point).collect()),
                        width: self.width,
                    }),
                    [0.; 2],
                    self.paint.clone(),
                ));
            }
        }
        if self.dots {
            let marker = marker_geometry(root, self.radius);
            for (i, &position) in points.iter().enumerate() {
                if position
                    .iter()
                    .zip(bounds)
                    .all(|(&value, [low, high])| (low..=high).contains(&value))
                {
                    children.push_back(child(
                        root,
                        format!("point/{i}"),
                        marker.clone(),
                        position,
                        self.paint.clone(),
                    ));
                }
            }
        }
        check_elements(children.len(), self.limit)?;
        Ok(children)
    }
}

fn check_elements(count: usize, limit: usize) -> Result<(), String> {
    if count >= limit {
        Err(format!(
            "plot geometry requires {count} children; reduce the sampling resolution to fit the {limit} element budget"
        ))
    } else {
        Ok(())
    }
}

fn point(values: [f64; 2]) -> Vec2 {
    Vec2 {
        values,
        unit: Unit::Length,
    }
}

fn marker_geometry(root: &Element, radius: Fraction) -> Arc<Geometry> {
    root.geometry.children().into_iter().flatten()
        .find(|child| matches!(child.geometry.as_ref(), Geometry::Circle { radius: previous } if *previous == radius))
        .map_or_else(|| Arc::new(Geometry::Circle { radius }), |child| child.geometry.clone())
}

fn child(
    root: &Element,
    key: String,
    geometry: Arc<Geometry>,
    position: [f64; 2],
    fill: Paint,
) -> Element {
    Element {
        id: format!("{}/{key}", root.id),
        geometry,
        position: point(position),
        rotation: Fraction::from(0),
        scale: Fraction::from(1),
        opacity: Fraction::from(1),
        fill,
        stroke: None,
        reveal: Reveal::default(),
        horizontal: HorizontalTransform::default(),
        layout: Layout {
            projected_anchor: true,
            ..Layout::default()
        },
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Camera {
    pub angles: [f64; 3],
    pub target: [f64; 3],
    pub zoom: f64,
    pub focal_distance: f64,
    pub perspective: bool,
}

impl Camera {
    pub fn parameters() -> Vec<(&'static str, Type, bool)> {
        vec![
            ("azimuth", ANG, false),
            ("elevation", ANG, false),
            ("roll", ANG, false),
            ("zoom", NUM, false),
            ("focal_distance", LEN, false),
            ("target", vector_type(LEN, 3), false),
            ("perspective", Type::Bool, false),
        ]
    }

    pub fn ty() -> Type {
        Type::Record(
            Self::parameters()
                .into_iter()
                .map(|(key, ty, _)| (key.to_owned(), ty))
                .collect(),
        )
    }

    pub fn read(args: &OrdMap<String, Value>) -> Result<Self, String> {
        let num = |key, default| {
            args.get(key)
                .map(|value| crate::math::to_f64(value.number()?.value))
                .transpose()
                .map(|value| value.unwrap_or(default))
        };
        let camera = Self {
            angles: [
                num("azimuth", -55.)?,
                num("elevation", 28.)?,
                num("roll", 0.)?,
            ],
            target: args
                .get("target")
                .map(|value| read_vector(value, Unit::Length))
                .transpose()?
                .unwrap_or([0.; 3]),
            zoom: num("zoom", 1.)?,
            focal_distance: num("focal_distance", 650.)?,
            perspective: args
                .get("perspective")
                .map(Value::boolean)
                .transpose()?
                .unwrap_or(false),
        };
        if camera.zoom <= 0. || camera.focal_distance <= 0. {
            return Err("Camera3D zoom and focal_distance must be positive".into());
        }
        Ok(camera)
    }

    pub fn value(self) -> Result<Value, String> {
        let [azimuth, elevation, roll] = self.angles;
        let mut fields: OrdMap<String, Value> = [
            ("azimuth", azimuth, Unit::Angle),
            ("elevation", elevation, Unit::Angle),
            ("roll", roll, Unit::Angle),
            ("zoom", self.zoom, Unit::Number),
            ("focal_distance", self.focal_distance, Unit::Length),
        ]
        .into_iter()
        .map(|(key, value, unit)| {
            Ok((
                key.to_owned(),
                Value::Number(Number {
                    value: crate::math::functions::approximate(value)?,
                    unit,
                }),
            ))
        })
        .collect::<Result<_, String>>()?;
        fields.insert("perspective".into(), Value::Bool(self.perspective));
        fields.insert(
            "target".into(),
            output_vector(self.target.into(), Unit::Length)?,
        );
        Ok(Value::Record(fields))
    }

    fn view(self) -> View {
        let [azimuth, elevation, roll] = self.angles.map(f64::to_radians);
        let (sin_a, cos_a) = azimuth.sin_cos();
        let (sin_e, cos_e) = elevation.sin_cos();
        let (sin_r, cos_r) = roll.sin_cos();
        let right = DVec3::new(-sin_a, cos_a, 0.);
        let up = DVec3::new(-sin_e * cos_a, -sin_e * sin_a, cos_e);
        let depth = right.cross(up);
        View {
            camera: self,
            right: right * cos_r + up * sin_r,
            up: up * cos_r - right * sin_r,
            depth,
        }
    }

    pub fn project(self, world: [f64; 3]) -> Result<[f64; 2], String> {
        let view = self.view();
        let view_point = view.transform(world);
        if self.perspective && view_point.z > view.near() {
            return Err("point lies behind the camera's near plane".into());
        }
        Ok(checked_projection(view.project(view_point))?)
    }
}

struct View {
    camera: Camera,
    right: DVec3,
    up: DVec3,
    depth: DVec3,
}

impl View {
    fn transform(&self, point: [f64; 3]) -> DVec3 {
        self.rotate(DVec3::from_array(point) - DVec3::from_array(self.camera.target))
    }

    fn rotate(&self, point: DVec3) -> DVec3 {
        DVec3::new(
            point.dot(self.right),
            point.dot(self.up),
            point.dot(self.depth),
        )
    }

    fn near(&self) -> f64 {
        self.camera.focal_distance * 0.98
    }

    // Perspective raster depth is affine in reciprocal camera distance
    // after projection. Orthographic depth is linear in camera-space z.
    fn closeness(&self, z: f64) -> f64 {
        if self.camera.perspective {
            self.camera.focal_distance / (self.camera.focal_distance - z)
        } else {
            z
        }
    }

    fn project(&self, point: DVec3) -> [f64; 2] {
        let scale = if self.camera.perspective {
            self.closeness(point.z)
        } else {
            1.
        } * self.camera.zoom;
        [point.x * scale, -point.y * scale]
    }

    fn retained_stroke(
        &self,
        series: &Series,
        depth_scale: f64,
        origin: DVec3,
        depth: [f64; 2],
    ) -> Option<Arc<super::spatial::Stroke>> {
        let first = DVec3::from_array(*series.points.first()?);
        let extent = series.points.iter().fold(DVec3::ZERO, |bounds, &p| {
            bounds.max((DVec3::from_array(p) - first).abs())
        });
        if !extent.as_vec3().is_finite() {
            return None;
        }
        // Check the magnitude before subtracting opposing terms. Keep screen
        // error subpixel even when the world-to-camera transform cancels out.
        let row = |basis: DVec3, scale: f64, offset: f64, error: f64| {
            let axis = basis * DVec3::new(1., 1., depth_scale) * scale;
            let bound = axis.abs().dot(extent) + offset.abs();
            let [x, y, z] = axis.to_array();
            let packed = [x, y, z, offset].map(|v| v as f32);
            (bound * f64::from(f32::EPSILON) < error && packed.iter().all(|v| v.is_finite()))
                .then_some(packed)
        };
        let zoom = self.camera.zoom;
        Some(Arc::new(super::spatial::Stroke {
            points: series.points.clone(),
            camera: [
                row(self.right, zoom, origin.x * zoom, 1. / 64.)?,
                row(self.up, -zoom, -origin.y * zoom, 1. / 64.)?,
                row(self.depth, depth[0], depth[1], 1e-5)?,
            ],
        }))
    }

    fn clip<T: Copy>(
        &self,
        points: &mut Vec<T>,
        closed: bool,
        depth: impl Fn(T) -> f64,
        mix: impl Fn(T, T, f64) -> T,
    ) {
        if !self.camera.perspective {
            return;
        }
        let near = self.near();
        let inside = |point| depth(point) <= near;
        let cross = |a, b| mix(a, b, (near - depth(a)) / (depth(b) - depth(a)));
        let original = std::mem::take(points);
        if closed {
            let mut a = *original.last().expect("face has at least three vertices");
            for b in original {
                if inside(a) != inside(b) {
                    points.push(cross(a, b));
                }
                if inside(b) {
                    points.push(b);
                }
                a = b;
            }
        } else if let [a, b] = original.as_slice() {
            match (inside(*a), inside(*b)) {
                (true, true) => points.extend([*a, *b]),
                (true, false) => points.extend([*a, cross(*a, *b)]),
                (false, true) => points.extend([cross(*a, *b), *b]),
                (false, false) => {}
            }
        } else if inside(original[0]) {
            points.extend(original);
        }
    }
}

fn checked_projection(point: [f64; 2]) -> Result<[f64; 2], &'static str> {
    if point
        .iter()
        .all(|x| x.is_finite() && x.abs() <= f64::from(f32::MAX))
    {
        Ok(point)
    } else {
        Err("camera projection produces coordinates outside the rendering range")
    }
}

fn identity_model() -> Model {
    mesh_shader::IDENTITY
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Series {
    kind: String,
    points: Arc<Vec<[f64; 3]>>,
    columns: usize,
    #[serde(default)]
    triangles: Vec<[usize; 3]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    normals: Vec<[f64; 3]>,
    #[serde(default)]
    lit: bool,
    #[serde(default)]
    opaque: bool,
    width: Fraction,
    radius: Fraction,
    paint: Paint,
    back: Option<Paint>,
    #[serde(default)]
    vertex_shader: Option<Arc<Program>>,
    #[serde(default)]
    fragment_shader: Option<Arc<Program>>,
    #[serde(default)]
    generator: Option<Arc<Generator>>,
    #[serde(default = "identity_model")]
    model: Model,
}

impl Series {
    pub fn ty() -> Type {
        Type::Record(
            [
                (
                    "kind",
                    Type::string_choices([
                        "path",
                        "points",
                        "surface",
                        "vectors",
                        "mesh",
                        "arrows",
                        "streamline",
                    ]),
                ),
                ("points", points_type(3, Unit::Length)),
                ("columns", NUM),
                ("triangles", list_type(vector_type(NUM, 3))),
                ("normals", points_type(3, Unit::Number)),
                ("lit", Type::Bool),
                ("opaque", Type::Bool),
                ("width", LEN),
                ("radius", LEN),
                ("fill", Paint::ty()),
                ("alternate_fill", Type::Option(Box::new(Paint::ty()))),
                ("vertex_shader", Type::Option(Box::new(Stage::Vertex.ty()))),
                (
                    "fragment_shader",
                    Type::Option(Box::new(Stage::Fragment.ty())),
                ),
                ("generator", Type::Option(Box::new(Generator::ty()))),
                ("model", vector_type(vector_type(NUM, 3), 4)),
            ]
            .into_iter()
            .map(|(key, ty)| (key.to_owned(), ty))
            .collect(),
        )
    }

    fn record_types() -> (Type, BTreeMap<String, Type>) {
        let current = Self::ty();
        let Type::Record(mut previous) = current.clone() else {
            unreachable!("3D series record")
        };
        previous.remove("opaque");
        (current, previous)
    }

    pub fn object_type() -> Type {
        let (current, previous) = Self::record_types();
        Type::Union(vec![current, Type::Record(previous)])
    }

    pub fn input_type() -> Type {
        let (current, mut legacy) = Self::record_types();
        let programmable = legacy.clone();
        for field in ["vertex_shader", "fragment_shader", "generator", "model"] {
            legacy.remove(field);
        }
        let previous = legacy.clone();
        legacy.remove("normals");
        Type::Union(vec![
            current,
            Type::Record(programmable),
            Type::Record(previous),
            Type::Record(legacy),
        ])
    }

    pub fn read(value: &Value) -> Result<Self, String> {
        let Value::Record(fields) = value else {
            return Err("expected a 3D plot series".into());
        };
        let get = |key| {
            fields
                .get(key)
                .ok_or_else(|| format!("3D series missing {key}"))
        };
        let kind = get("kind")?.string()?;
        let points = read_points(get("points")?, Unit::Length)?;
        let columns = get("columns")?.number()?.usize()?;
        let triangles = fields
            .get("triangles")
            .map(|value| mesh_triangles(value, points.len()))
            .transpose()?
            .unwrap_or_default();
        let normals = fields
            .get("normals")
            .map(|value| read_points(value, Unit::Number))
            .transpose()?
            .unwrap_or_default();
        if !normals.is_empty() && (kind != "mesh" || normals.len() != points.len()) {
            return Err("mesh normals must match its vertices".into());
        }
        let generator = match fields.get("generator") {
            None | Some(Value::None) => None,
            Some(Value::Some(value))
                if kind == "mesh" && points.is_empty() && triangles.is_empty() =>
            {
                Some(Arc::new(Generator::read(value)?))
            }
            _ => {
                return Err(
                    "mesh generator cannot be combined with point and triangle lists".into(),
                );
            }
        };
        match kind {
            "path" | "streamline" | "points" => {}
            "mesh" if !triangles.is_empty() || generator.is_some() => {}
            "vectors" | "arrows" if points.len() % 2 == 0 => {}
            "surface"
                if columns >= 2
                    && points.len() >= columns.saturating_mul(2)
                    && points.len() % columns == 0 => {}
            _ => return Err("3D plot series has invalid topology".into()),
        }
        let width = get("width")?.number()?.value;
        let radius = get("radius")?.number()?.value;
        if width <= Fraction::from(0) || radius <= Fraction::from(0) {
            return Err("3D plot sizes must be positive".into());
        }
        let read_program = |key, stage| match fields.get(key) {
            None | Some(Value::None) => Ok(None),
            Some(Value::Some(value)) => {
                Program::read(stage, value).map(|program| Some(Arc::new(program)))
            }
            _ => Err(format!("invalid {key}")),
        };
        let vertex_shader = read_program("vertex_shader", Stage::Vertex)?;
        let fragment_shader = read_program("fragment_shader", Stage::Fragment)?;
        if let Some(fragment) = &fragment_shader
            && fragment.varying.as_ref() != "null"
            && vertex_shader
                .as_ref()
                .is_none_or(|vertex| vertex.varying != fragment.varying)
        {
            return Err(
                "the fragment shader's varying type must match the vertex shader's varying output"
                    .into(),
            );
        }
        if kind != "mesh" && (vertex_shader.is_some() || fragment_shader.is_some()) {
            return Err("programmable shaders require an indexed mesh".into());
        }
        Ok(Self {
            kind: kind.to_owned(),
            points: Arc::new(points),
            columns,
            triangles,
            normals,
            lit: fields
                .get("lit")
                .map(Value::boolean)
                .transpose()?
                .unwrap_or(false),
            opaque: fields
                .get("opaque")
                .map(Value::boolean)
                .transpose()?
                .unwrap_or(false),
            width,
            radius,
            paint: Paint::from_value(get("fill")?)?,
            vertex_shader,
            fragment_shader,
            generator,
            model: mesh_shader::model(fields.get("model"))?,
            back: match get("alternate_fill")? {
                Value::None => None,
                Value::Some(paint) => Some(Paint::from_value(paint)?),
                _ => return Err("alternate_fill requires Option<Paint>".into()),
            },
        })
    }

    pub fn wireframe(&self) -> Result<Vec<[f64; 3]>, String> {
        if !matches!(self.kind.as_str(), "surface" | "mesh") {
            return Err("Wireframe expects a surface or indexed mesh".into());
        }
        if self.generator.is_some() {
            return Err("Wireframe requires CPU mesh topology".into());
        }
        let mut edges = std::collections::BTreeSet::new();
        for (indices, count, _) in self.primitives() {
            for i in 0..count {
                let (a, b) = (indices[i], indices[(i + 1) % count]);
                edges.insert((a.min(b), a.max(b)));
            }
        }
        if edges.len() > MAX_POINTS / 2 {
            return Err("Wireframe exceeds the vertex limit; reduce the mesh resolution".into());
        }
        Ok(edges
            .into_iter()
            .flat_map(|(a, b)| {
                [
                    self.world_point(self.points[a]),
                    self.world_point(self.points[b]),
                ]
            })
            .collect())
    }

    fn programmable(&self) -> bool {
        self.vertex_shader.is_some() || self.fragment_shader.is_some() || self.generator.is_some()
    }

    fn world_point(&self, point: [f64; 3]) -> [f64; 3] {
        if self.programmable() {
            mesh_shader::transform(&self.model, point).to_array()
        } else {
            point
        }
    }

    fn view_point(&self, point: [f64; 3], view: &View, depth: f64) -> DVec3 {
        let [x, y, z] = self.world_point(point);
        view.transform([x, y, z * depth])
    }

    fn primitive_count(&self) -> usize {
        match self.kind.as_str() {
            "path" | "streamline" => self.points.len().saturating_sub(1),
            "points" => self.points.len(),
            "vectors" | "arrows" => self.points.len() / 2,
            "mesh" => self.triangles.len(),
            "surface" => (self.points.len() / self.columns - 1) * (self.columns - 1),
            _ => 0,
        }
    }

    fn projected_count(&self) -> usize {
        self.primitive_count()
            * if matches!(self.kind.as_str(), "surface" | "arrows") {
                2
            } else {
                1
            }
    }

    fn primitives(&self) -> impl Iterator<Item = ([usize; 4], usize, bool)> + '_ {
        (0..self.primitive_count()).map(|index| match self.kind.as_str() {
            "path" | "streamline" => ([index, index + 1, 0, 0], 2, false),
            "points" => ([index, 0, 0, 0], 1, false),
            "vectors" | "arrows" => ([index * 2, index * 2 + 1, 0, 0], 2, false),
            "mesh" => {
                let [a, b, c] = self.triangles[index];
                ([a, b, c, 0], 3, index % 2 != 0)
            }
            "surface" => {
                let row = index / (self.columns - 1);
                let column = index % (self.columns - 1);
                let i = row * self.columns + column;
                (
                    [i, i + 1, i + 1 + self.columns, i + self.columns],
                    4,
                    (row + column) % 2 != 0,
                )
            }
            _ => unreachable!("validated scene geometry"),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    pub camera: Camera,
    #[serde(default = "Scene::full_depth")]
    pub depth: f64,
    pub series: Arc<Vec<Series>>,
    pub limit: usize,
}

impl Scene {
    pub const fn full_depth() -> f64 {
        1.
    }

    pub fn depth(value: f64) -> Result<f64, String> {
        if value.is_finite() && value >= 0. {
            Ok(value)
        } else {
            Err("Scene3D depth must be a finite nonnegative Number".into())
        }
    }

    pub fn read_series(value: &Value, limit: usize) -> Result<Arc<Vec<Series>>, String> {
        let rows = value.list()?;
        check_elements(rows.len(), limit)?;
        let mut series = Vec::new();
        let mut count = 0usize;
        for row in rows {
            let next = Series::read(row)?;
            // A generated mesh remains one draw, with its own vertex, triangle and render budgets.
            let elements = if next.generator.is_some() {
                1
            } else {
                next.points.len().max(next.projected_count())
            };
            count = count.saturating_add(elements);
            check_elements(count, limit)?;
            series.push(next);
        }
        Ok(Arc::new(series))
    }

    fn depth_range(&self, view: &View) -> Option<(f64, f64)> {
        let generated = self.series.iter().any(|series| series.generator.is_some());
        let mut distances = self.series.iter().flat_map(|series| {
            series
                .points
                .iter()
                .copied()
                .chain(series.generator.is_some().then_some([0.; 3]))
                .map(move |point| {
                    let z = series.view_point(point, view, self.depth).z;
                    view.closeness(if self.camera.perspective {
                        z.min(view.near())
                    } else {
                        z
                    })
                })
        });
        let first = distances.next()?;
        let (mut far, mut near) =
            distances.fold((first, first), |(far, near), z| (far.min(z), near.max(z)));
        if self.series.iter().any(Series::programmable) {
            if self.camera.perspective {
                // Keep the camera's near plane and reserve depth beyond the undeformed mesh.
                far = if generated { 0. } else { far * 0.5 };
                near = view.closeness(view.near());
            } else {
                far -= self.camera.focal_distance;
                near += self.camera.focal_distance;
            }
        }
        Some((far, near))
    }

    fn clip_depth(&self, far: f64, near: f64) -> (f64, [f64; 2]) {
        let weight_z = if self.camera.perspective {
            -1. / self.camera.focal_distance
        } else {
            0.
        };
        let depth = if near == far {
            [0.5 * weight_z, 0.5]
        } else if self.camera.perspective {
            [near * weight_z / (near - far), (near - 1.) / (near - far)]
        } else {
            [-1. / (near - far), near / (near - far)]
        };
        (weight_z, depth)
    }

    pub fn shader_meshes(&self) -> Result<Vec<mesh_shader::Mesh>, String> {
        if !self.series.iter().any(Series::programmable) {
            return Ok(Vec::new());
        }
        let view = self.camera.view();
        let Some((far, near)) = self.depth_range(&view) else {
            return Ok(Vec::new());
        };
        let (weight_z, clip_depth) = self.clip_depth(far, near);
        self.series
            .iter()
            .filter(|series| series.programmable())
            .map(|series| {
                let base = series.view_point([0.; 3], &view, self.depth);
                let axes = series.model[..3]
                    .iter()
                    .map(|&[x, y, z]| view.rotate(DVec3::new(x, y, z * self.depth)))
                    .collect::<Vec<_>>();
                let camera = std::array::from_fn(|axis| {
                    [
                        axes[0][axis] as f32,
                        axes[1][axis] as f32,
                        axes[2][axis] as f32,
                        base[axis] as f32,
                    ]
                });
                let (vertices, normals, indices) = if series.normals.is_empty() {
                    let mut vertices = Vec::with_capacity(series.triangles.len() * 3);
                    let mut normals = Vec::with_capacity(vertices.capacity());
                    for triangle in &series.triangles {
                        let [a, b, c] =
                            triangle.map(|index| DVec3::from_array(series.points[index]));
                        vertices.extend([a, b, c].map(|point| point.as_vec3().to_array()));
                        let normal = (b - a).cross(c - a).try_normalize().unwrap_or_default();
                        normals.extend([normal.as_vec3().to_array(); 3]);
                    }
                    let indices = (0..vertices.len() as u32).collect();
                    (vertices, normals, indices)
                } else {
                    (
                        series
                            .points
                            .iter()
                            .map(|point| point.map(|axis| axis as f32))
                            .collect::<Vec<_>>(),
                        series
                            .normals
                            .iter()
                            .map(|normal| {
                                DVec3::from_array(*normal)
                                    .try_normalize()
                                    .unwrap_or_default()
                                    .as_vec3()
                                    .to_array()
                            })
                            .collect(),
                        series
                            .triangles
                            .iter()
                            .flatten()
                            .map(|&index| index as u32)
                            .collect(),
                    )
                };
                let clip_depth = clip_depth.map(|value| value as f32);
                let weight_z = weight_z as f32;
                let zoom = self.camera.zoom as f32;
                if vertices
                    .iter()
                    .flatten()
                    .chain(camera.iter().flatten())
                    .chain(&clip_depth)
                    .chain([&zoom, &weight_z])
                    .any(|value| !value.is_finite())
                {
                    return Err("shader mesh exceeds the WebGPU numeric range".into());
                }
                Ok(mesh_shader::Mesh {
                    vertices,
                    normals,
                    indices,
                    camera,
                    zoom,
                    weight_z,
                    clip_depth,
                    vertex: series.vertex_shader.clone(),
                    fragment: series.fragment_shader.clone(),
                    fill: series.paint.clone(),
                    lit: series.lit,
                    opaque: series.opaque,
                    generator: series.generator.clone(),
                })
            })
            .collect()
    }

    pub fn children(&self, root: &Element) -> Result<Vector<Element>, String> {
        check_elements(
            self.series
                .iter()
                .filter(|series| !series.programmable())
                .map(Series::projected_count)
                .sum(),
            self.limit,
        )?;
        let view = self.camera.view();
        let Some((far, near)) = self.depth_range(&view) else {
            return Ok(Vector::new());
        };
        let (weight_z, clip_depth) = self.clip_depth(far, near);
        let depth = |z| {
            if near == far {
                0.5
            } else {
                (near - view.closeness(z)) / (near - far)
            }
        };
        let mut children = Vector::new();
        for (label, series) in self.series.iter().enumerate() {
            if series.programmable() {
                continue;
            }
            let points: Vec<_> = series
                .points
                .iter()
                .map(|&point| series.view_point(point, &view, self.depth))
                .collect();
            let within = |vertex: DVec3| !self.camera.perspective || vertex.z <= view.near();
            let projection = |vertex: DVec3| -> Result<ProjectedPoint, &'static str> {
                Ok(ProjectedPoint {
                    device: checked_projection(view.project(vertex))?,
                    depth: depth(vertex.z),
                    view: vertex.as_vec3().to_array(),
                })
            };
            if series.kind == "streamline" {
                if points.len() < 2 {
                    continue;
                }
                let mut part = 0;
                let mut finish = |points: Vec<Vec2>, depths, stroke| {
                    if points.len() >= 2 {
                        let geometry = Arc::new(Geometry::Polyline {
                            points: Arc::new(points),
                            width: series.width,
                        });
                        let mut path = child(
                            root,
                            format!("series/{label}/{part}"),
                            geometry,
                            [0.; 2],
                            series.paint.clone(),
                        );
                        path.layout.spatial_path = Some(Arc::new(depths));
                        path.layout.spatial_stroke = stroke;
                        path.layout.spatial_depth = Some([0.; 3]);
                        children.push_back(path);
                        part += 1;
                    }
                };
                if !self.camera.perspective {
                    let mut device = Vec::with_capacity(points.len());
                    let mut depths = Vec::with_capacity(points.len());
                    for &vertex in &points {
                        device.push(point(checked_projection(view.project(vertex))?));
                        depths.push(depth(vertex.z) as f32);
                    }
                    let stroke = match points.first() {
                        Some(&origin) if matches!(series.paint, Paint::Solid(_)) => view
                            .retained_stroke(
                                series,
                                self.depth,
                                origin,
                                [clip_depth[0], depth(origin.z)],
                            ),
                        _ => None,
                    };
                    finish(device, depths, stroke);
                } else {
                    let mut device = Vec::new();
                    let mut depths = Vec::new();
                    for pair in points.windows(2) {
                        let [a, b] = [pair[0], pair[1]];
                        let [in_a, in_b] = [within(a), within(b)];
                        if !in_a && !in_b {
                            continue;
                        }
                        let mut edge;
                        let [a, b] = if in_a && in_b {
                            [a, b]
                        } else {
                            edge = vec![a, b];
                            view.clip(&mut edge, false, |point| point.z, DVec3::lerp);
                            [edge[0], edge[1]]
                        };
                        for vertex in [a, b].into_iter().skip(usize::from(!device.is_empty())) {
                            device.push(point(checked_projection(view.project(vertex))?));
                            depths.push(depth(vertex.z) as f32);
                        }
                        if !in_b {
                            finish(
                                std::mem::take(&mut device),
                                std::mem::take(&mut depths),
                                None,
                            );
                        }
                    }
                    finish(device, depths, None);
                }
                continue;
            }
            let projected: Vec<_> = points
                .iter()
                .map(|&vertex| within(vertex).then(|| projection(vertex)))
                .collect();
            let smooth = series.lit && !series.normals.is_empty();
            let normals: Vec<_> = if smooth {
                series
                    .normals
                    .iter()
                    .map(|&[x, y, z]| {
                        view.rotate(DVec3::new(x * self.depth, y * self.depth, z))
                            .try_normalize()
                            .unwrap_or_default()
                    })
                    .collect()
            } else {
                Vec::new()
            };
            let normal = |i| normals.get(i).copied().unwrap_or_default();
            let marker = (series.kind == "points").then(|| {
                Arc::new(Geometry::Circle {
                    radius: series.radius,
                })
            });
            let arrow_width = (series.kind == "arrows")
                .then(|| crate::math::to_f64(series.width))
                .transpose()?;
            for (index, (indices, count, alternate)) in series.primitives().enumerate() {
                let fill = if alternate {
                    series.back.as_ref().unwrap_or(&series.paint)
                } else {
                    &series.paint
                };
                let quads = [
                    [indices[0], indices[1], indices[2]],
                    [indices[0], indices[2], indices[3]],
                ];
                for (part, patch) in quads
                    .iter()
                    .enumerate()
                    .take(if count == 4 { 2 } else { 1 })
                {
                    let patch = &patch[..count.min(3)];
                    let mut vertices = [ProjectedPoint::default(); 4];
                    let mut shading = [DVec3::ZERO; 4];
                    let visible_count = patch.iter().filter(|&&i| projected[i].is_some()).count();
                    let visible = if visible_count == patch.len() {
                        for ((vertex, shade), &i) in
                            vertices.iter_mut().zip(&mut shading).zip(patch)
                        {
                            *vertex = projected[i].expect("visible vertex")?;
                            *shade = normal(i);
                        }
                        patch.len()
                    } else if visible_count == 0 {
                        continue;
                    } else {
                        let mut input: Vec<_> =
                            patch.iter().map(|&i| (points[i], normal(i))).collect();
                        view.clip(
                            &mut input,
                            count > 2,
                            |(point, _)| point.z,
                            |(a, na), (b, nb), t| (a.lerp(b, t), na.lerp(nb, t)),
                        );
                        if input.len() < patch.len() {
                            continue;
                        }
                        for ((vertex, shade), &(point, n)) in
                            vertices.iter_mut().zip(&mut shading).zip(&input)
                        {
                            *vertex = projection(point)?;
                            *shade = n;
                        }
                        input.len()
                    };
                    let mut positions = vertices.map(|vertex| vertex.device);
                    let depths = vertices.map(|vertex| vertex.depth);
                    let Some(depth_plane) = depth_plane(&positions[..visible], &depths[..visible])
                    else {
                        continue;
                    };
                    if let Some(width) = arrow_width
                        && projected[indices[1]].is_some()
                    {
                        let tip = DVec2::from_array(positions[1]);
                        let edge = tip - DVec2::from_array(positions[0]);
                        let Some(direction) = edge.try_normalize() else {
                            continue;
                        };
                        let length = (4. * width).min(0.4 * edge.length());
                        let base = tip - direction * length;
                        let wing = direction.perp() * (0.5 * length);
                        let points = [tip, base + wing, base - wing]
                            .into_iter()
                            .map(|vertex| checked_projection(vertex.to_array()).map(point))
                            .collect::<Result<_, _>>()?;
                        let mut head = child(
                            root,
                            format!("series/{label}/{index}/tip"),
                            Arc::new(Geometry::Polygon {
                                points: Arc::new(points),
                            }),
                            [0.; 2],
                            fill.clone(),
                        );
                        head.layout.spatial_depth = Some(depth_plane);
                        children.push_back(head);
                        positions[1] = base.to_array();
                    }
                    let (geometry, at) = if let Some(marker) = &marker {
                        (marker.clone(), positions[0])
                    } else {
                        let positions =
                            Arc::new(positions[..visible].iter().copied().map(point).collect());
                        let geometry = if count == 2 {
                            Geometry::Polyline {
                                points: positions,
                                width: series.width,
                            }
                        } else {
                            Geometry::Polygon { points: positions }
                        };
                        (Arc::new(geometry), [0.; 2])
                    };
                    let key = if part == 0 {
                        format!("series/{label}/{index}")
                    } else {
                        format!("series/{label}/{index}/{part}")
                    };
                    let mut element = child(root, key, geometry, at, fill.clone());
                    element.layout.spatial_depth = Some(depth_plane);
                    if count > 2 {
                        let face = crate::math::spatial::Face {
                            positions: vertices[..visible]
                                .iter()
                                .map(|vertex| vertex.view)
                                .collect(),
                            normals: if smooth {
                                shading[..visible]
                                    .iter()
                                    .map(|n| n.as_vec3().to_array())
                                    .collect()
                            } else {
                                Vec::new()
                            },
                            zoom: self.camera.zoom as f32,
                            weight_z: weight_z as f32,
                            clip_depth: clip_depth.map(|value| value as f32),
                        };
                        if face
                            .positions
                            .iter()
                            .flatten()
                            .chain([&face.zoom, &face.weight_z])
                            .chain(&face.clip_depth)
                            .any(|value| !value.is_finite())
                        {
                            return Err("mesh projection exceeds the WebGPU numeric range".into());
                        }
                        element.layout.spatial_face = Some(Arc::new(face));
                        if series.lit {
                            let [a, b, c] = [points[patch[0]], points[patch[1]], points[patch[2]]];
                            element.layout.spatial_normal = (b - a)
                                .cross(c - a)
                                .try_normalize()
                                .map(|normal| normal.as_vec3().to_array());
                        }
                    }
                    children.push_back(element);
                }
            }
        }
        Ok(children)
    }
}

#[derive(Clone, Copy, Default)]
struct ProjectedPoint {
    device: [f64; 2],
    depth: f64,
    view: [f32; 3],
}

/// Depth at the tessellated vertices is evaluated by the WebGPU vertex shader.
/// The coefficients preserve the plane when a triangle is clipped or revealed.
fn depth_plane(points: &[[f64; 2]], depths: &[f64]) -> Option<[f32; 3]> {
    let origin = DVec2::from_array(points[0]);
    let z = depths[0];
    let grad = match points {
        [_] => DVec2::ZERO,
        [_, end] => {
            let edge = DVec2::from_array(*end) - origin;
            if edge.length_squared() <= f64::EPSILON {
                return None;
            }
            edge * ((depths[1] - z) / edge.length_squared())
        }
        _ => {
            // A corner coincident with the near plane can be emitted twice.
            let edge = |i: usize| DVec2::from_array(points[i]) - origin;
            let (i, j, area) = (1..points.len())
                .flat_map(|i| (i + 1..points.len()).map(move |j| (i, j, edge(i).perp_dot(edge(j)))))
                .max_by(|a, b| a.2.abs().total_cmp(&b.2.abs()))?;
            if area.abs() <= f64::EPSILON {
                return None;
            }
            let a = edge(i);
            let b = edge(j);
            let da = depths[i] - z;
            let db = depths[j] - z;
            DVec2::new(da * b.y - db * a.y, a.x * db - b.x * da) / area
        }
    };
    let plane = [grad.x, grad.y, z - grad.dot(origin)].map(|value| value as f32);
    plane.iter().all(|value| value.is_finite()).then_some(plane)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Plot {
    Plane(Box<Plane>),
    Scene(Scene),
}

impl Plot {
    pub(crate) fn needs_depth(&self, root: &Element) -> bool {
        matches!(self, Self::Scene(_))
            && root
                .geometry
                .children()
                .and_then(|children| children.front())
                .is_some_and(|child| child.layout.spatial_depth.is_none())
    }

    pub fn update(root: &mut Element, plot: Self) -> Result<(), String> {
        if root.layout.plot.as_deref() == Some(&plot) && !plot.needs_depth(root) {
            return Ok(());
        }
        let projected = match &plot {
            Self::Plane(plane) => plane.children(root)?,
            Self::Scene(scene) => scene.children(root)?,
        };
        let Geometry::Box { children, .. } = Arc::make_mut(&mut root.geometry) else {
            return Err("a projected plot requires a Box viewport".into());
        };
        *children = projected;
        root.layout.plot = Some(Arc::new(plot));
        Ok(())
    }
}

impl Plot {
    pub fn property_type(property: crate::scene::Property) -> Option<Type> {
        use crate::scene::Property::*;
        Some(match property {
            PlotCamera => Camera::ty(),
            PlotDepth => NUM,
            PlotSeries => list_type(Series::input_type()),
            PlotPoints => points_type(2, Unit::Number),
            PlotPaint => Paint::ty(),
            PlotRadius | PlotStrokeWidth => LEN,
            _ => return None,
        })
    }

    pub fn property(root: &Element, property: crate::scene::Property) -> Result<Value, String> {
        use crate::scene::Property::*;
        let plot = root.layout.plot.as_deref();
        match (plot, property) {
            (Some(Self::Scene(scene)), PlotCamera) => scene.camera.value(),
            (Some(Self::Scene(scene)), PlotDepth) => Ok(Value::Number(Number {
                value: crate::math::functions::approximate(scene.depth)?,
                unit: Unit::Number,
            })),
            (Some(Self::Scene(scene)), PlotSeries) => Ok(Value::List(
                scene
                    .series
                    .iter()
                    .map(Series::value)
                    .collect::<Result<Vec<_>, _>>()?
                    .into(),
            )),
            (Some(Self::Plane(plane)), PlotPoints) => vector_list(&plane.points, Unit::Number),
            (Some(Self::Plane(plane)), PlotPaint) => Ok(plane.paint.value()),
            (Some(Self::Plane(plane)), PlotRadius | PlotStrokeWidth) => Ok(Value::Number(Number {
                value: if property == PlotRadius {
                    plane.radius
                } else {
                    plane.width
                },
                unit: Unit::Length,
            })),
            _ => Err(format!("{} does not have property {property:?}", root.id)),
        }
    }

    pub fn set(
        root: &mut Element,
        property: crate::scene::Property,
        value: Value,
    ) -> Result<(), String> {
        let mut plot = root
            .layout
            .plot
            .as_deref()
            .cloned()
            .ok_or("plot property requires projected geometry")?;
        plot.apply(property, value)?;
        Self::update(root, plot)
    }

    pub fn apply(&mut self, property: crate::scene::Property, value: Value) -> Result<(), String> {
        use crate::scene::Property::*;
        match (self, property) {
            (Self::Scene(scene), PlotCamera) => {
                let Value::Record(fields) = value else {
                    return Err("camera requires Camera3D".into());
                };
                scene.camera = Camera::read(&fields)?;
            }
            (Self::Scene(scene), PlotDepth) => {
                scene.depth = Scene::depth(crate::math::to_f64(value.number()?.value)?)?;
            }
            (Self::Scene(scene), PlotSeries) => {
                scene.series = Scene::read_series(&value, scene.limit)?
            }
            (Self::Plane(plane), PlotPoints) => {
                plane.points = Arc::new(read_points(&value, Unit::Number)?)
            }
            (Self::Plane(plane), PlotPaint) => plane.paint = Paint::from_value(&value)?,
            (Self::Plane(plane), PlotRadius | PlotStrokeWidth) => {
                let length = value.number()?.value;
                if length <= Fraction::from(0) {
                    return Err("plot dot radius and stroke width must be positive".into());
                }
                if property == PlotRadius {
                    plane.radius = length;
                } else {
                    plane.width = length;
                }
            }
            _ => return Err(format!("plot does not have property {property:?}")),
        }
        Ok(())
    }

    pub fn source_bytes(&self) -> usize {
        match self {
            Self::Plane(plane) => std::mem::size_of_val(plane.points.as_slice()),
            Self::Scene(scene) => {
                std::mem::size_of_val(scene.series.as_slice())
                    + scene
                        .series
                        .iter()
                        .map(|series| {
                            std::mem::size_of_val(series.points.as_slice())
                                + std::mem::size_of_val(series.triangles.as_slice())
                                + std::mem::size_of_val(series.normals.as_slice())
                                + [
                                    series.vertex_shader.as_deref(),
                                    series.fragment_shader.as_deref(),
                                ]
                                .into_iter()
                                .flatten()
                                .map(Program::bytes)
                                .sum::<usize>()
                                + series.generator.as_ref().map_or(0, |generator| {
                                    generator.vertices.bytes() + generator.triangles.bytes()
                                })
                        })
                        .sum::<usize>()
            }
        }
    }
}

impl Series {
    pub fn value(&self) -> Result<Value, String> {
        let number = |value, unit| Value::Number(Number { value, unit });
        Ok(Value::Record(OrdMap::from_iter([
            ("kind".to_owned(), Value::String(self.kind.as_str().into())),
            (
                "points".to_owned(),
                vector_list(&self.points, Unit::Length)?,
            ),
            (
                "columns".to_owned(),
                number(Fraction::from(self.columns as u64), Unit::Number),
            ),
            ("triangles".to_owned(), triangle_list(&self.triangles)),
            (
                "normals".to_owned(),
                vector_list(&self.normals, Unit::Number)?,
            ),
            (
                "vertex_shader".to_owned(),
                Stage::Vertex.value(self.vertex_shader.as_deref()),
            ),
            (
                "fragment_shader".to_owned(),
                Stage::Fragment.value(self.fragment_shader.as_deref()),
            ),
            (
                "generator".to_owned(),
                self.generator.as_ref().map_or(Value::None, |generator| {
                    Value::Some(Arc::new(generator.value()))
                }),
            ),
            ("model".to_owned(), vector_list(&self.model, Unit::Number)?),
            ("lit".to_owned(), Value::Bool(self.lit)),
            ("opaque".to_owned(), Value::Bool(self.opaque)),
            ("width".to_owned(), number(self.width, Unit::Length)),
            ("radius".to_owned(), number(self.radius, Unit::Length)),
            ("fill".to_owned(), self.paint.value()),
            (
                "alternate_fill".to_owned(),
                self.back
                    .as_ref()
                    .map_or(Value::None, |paint| Value::Some(Arc::new(paint.value()))),
            ),
        ])))
    }
}

pub fn vector_list<const N: usize>(points: &[[f64; N]], unit: Unit) -> Result<Value, String> {
    Ok(Value::List(
        points
            .iter()
            .map(|point| output_vector(point.to_vec(), unit))
            .collect::<Result<Vec<_>, String>>()?
            .into(),
    ))
}

pub(super) fn output_vector(values: Vec<f64>, unit: Unit) -> Result<Value, String> {
    let values = values
        .into_iter()
        .map(|value| {
            Ok(Value::Number(Number {
                value: crate::math::functions::approximate(value)?,
                unit,
            }))
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(Value::List(values.into()))
}

pub(crate) fn mesh_triangles(value: &Value, vertices: usize) -> Result<Vec<[usize; 3]>, String> {
    let triangles = value.list()?;
    if triangles.len() > MAX_POINTS {
        return Err(format!("Mesh3D allows at most {MAX_POINTS} triangles"));
    }
    triangles
        .iter()
        .map(|triangle| {
            let triangle = triangle.list()?;
            if triangle.len() != 3 {
                return Err("Mesh3D triangles require three vertex indices".into());
            }
            let [a, b, c] = [0, 1, 2].map(|i| triangle[i].number().and_then(Number::usize));
            let (a, b, c) = (a?, b?, c?);
            if a >= vertices || b >= vertices || c >= vertices || a == b || b == c || a == c {
                return Err(
                    "Mesh3D triangle indices must be distinct and reference existing vertices"
                        .into(),
                );
            }
            Ok([a, b, c])
        })
        .collect()
}

pub(crate) fn triangle_list(triangles: &[[usize; 3]]) -> Value {
    Value::List(
        triangles
            .iter()
            .map(|triangle| {
                Value::List(
                    triangle
                        .iter()
                        .map(|&index| {
                            Value::Number(Number {
                                value: Fraction::from(index as u64),
                                unit: Unit::Number,
                            })
                        })
                        .collect::<Vec<_>>()
                        .into(),
                )
            })
            .collect::<Vec<_>>()
            .into(),
    )
}
