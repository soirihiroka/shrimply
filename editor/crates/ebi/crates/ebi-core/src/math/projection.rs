//! Project plot primitives into the same native geometry used by other Ebi elements.
pub mod native;
mod warp;
use super::chart::{
    coordinates::{self, Axis},
    plot::MAX_POINTS,
};
use super::mesh_shader::{self, Generator, Model, Program, Stage};
use super::scene_texture::MeshTextureRef;
use crate::args::Args;
use crate::{
    Element, Fraction, Geometry, Number, Paint, Type, Unit, Value, Vec2, code::values::NativeCost,
};
use ika::scene_3d::View;
use imbl::{OrdMap, Vector};
use panko::{DVec2, DVec3};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::Arc};
pub use warp::Warp;

const NUM: Type = Type::Numeric(Unit::Number);
const LEN: Type = Type::Numeric(Unit::Length);
const ANG: Type = Type::Numeric(Unit::Angle);

pub fn points_type(dimensions: usize, unit: Unit) -> Type {
    Type::list(Type::vec(Type::num(unit), dimensions))
}
pub(super) fn point_cost(count: usize) -> NativeCost {
    NativeCost {
        work: count,
        bytes: 0,
        output_bytes: count.saturating_mul(std::mem::size_of::<Value>() * 4),
    }
}
fn face_normal(a: DVec3, b: DVec3, c: DVec3) -> Option<[f32; 3]> {
    (b - a)
        .cross(c - a)
        .try_normalize()
        .map(|n| n.as_vec3().to_array())
}

pub fn read_points<const N: usize>(value: &Value, unit: Unit) -> Result<Vec<[f64; N]>, String> {
    let values = value.list()?;
    if values.len() > MAX_POINTS {
        return Err(format!("plot point count exceeds {MAX_POINTS}"));
    }
    values.iter().map(|v| read_vector(v, unit)).collect()
}

pub fn read_vector<const N: usize>(value: &Value, unit: Unit) -> Result<[f64; N], String> {
    let (values, actual) = value.fixed_vector::<N>()?;
    if actual != unit || values.iter().any(|v| !v.is_finite()) {
        return Err(format!("plot expects finite coordinates of type {unit:?}"));
    }
    Ok(values)
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MarkerStyles {
    pub colors: Option<Arc<[crate::Color]>>,
    pub radii: Option<Arc<[Fraction]>>,
}

impl MarkerStyles {
    pub fn read(a: Args<'_>, count: usize) -> Result<Self, String> {
        let colors = a.opt_list("colors")?;
        let radii = a.opt_list("radii")?;
        if radii.is_some() && a.opt("radius").is_some() {
            return Err("Scatter accepts radius or radii, not both".into());
        }
        if [colors, radii]
            .into_iter()
            .flatten()
            .any(|list| list.len() != count)
        {
            return Err("Scatter colors and radii require one entry per data row".into());
        }
        Ok(Self {
            colors: colors
                .map(|list| {
                    list.iter()
                        .map(|v| v.color().cloned())
                        .collect::<Result<Arc<[_]>, String>>()
                })
                .transpose()?,
            radii: radii
                .map(|list| {
                    list.iter()
                        .enumerate()
                        .map(|(i, v)| {
                            let n = v.number()?;
                            if n.unit != Unit::Length
                                || n.value <= 0.into()
                                || !super::finite(&n.value)
                            {
                                return Err(format!(
                                    "Scatter radius {i} must be finite and positive"
                                ));
                            }
                            Ok(n.value)
                        })
                        .collect::<Result<Arc<[_]>, String>>()
                })
                .transpose()?,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Plane {
    pub axes: [Axis; 2],
    pub points: Arc<Vec<[f64; 2]>>,
    pub breaks: Arc<Vec<f64>>,
    pub lines: bool,
    pub dots: bool,
    #[serde(default)]
    pub styles: MarkerStyles,
    #[serde(skip)]
    pub discs: Option<DiscBatch>,
    pub radius: Fraction,
    pub width: Fraction,
    pub paint: Paint,
    pub limit: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DiscBatch {
    pub points: Arc<[ika::draw::Disc]>,
    pub bounds: Option<[f32; 4]>,
}

impl DiscBatch {
    fn new(discs: Vec<ika::draw::Disc>) -> Self {
        let bounds = discs
            .iter()
            .map(|d| {
                let [x, y] = d.center;
                [x - d.radius, y - d.radius, x + d.radius, y + d.radius]
            })
            .reduce(|[l, t, r, b], [x, y, u, v]| [l.min(x), t.min(y), r.max(u), b.max(v)]);
        Self {
            points: discs.into(),
            bounds,
        }
    }
}

impl Plane {
    fn batch(&self) -> bool {
        self.dots && (self.styles.colors.is_some() || matches!(self.paint, Paint::Solid(_)))
    }

    pub fn marker(&self, root: &Element, index: usize, position: [f64; 2]) -> Element {
        let radius = self.styles.radii.as_ref().map_or(self.radius, |r| r[index]);
        let paint = self.styles.colors.as_ref().map_or_else(
            || self.paint.clone(),
            |colors| Paint::Solid(colors[index].clone()),
        );
        child(
            root,
            format!("point/{index}"),
            Arc::new(Geometry::Circle { radius }),
            position,
            paint,
        )
    }

    fn children(&mut self, root: &Element) -> Result<Vector<Element>, String> {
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
            let segments = points.windows(2).enumerate().map(|(i, pair)| {
                let at = self.points[i][0]..=self.points[i + 1][0];
                (!self.breaks.iter().any(|x| at.contains(x)))
                    .then(|| coordinates::clip(pair[0], pair[1], bounds))
                    .flatten()
            });
            for (i, path) in coordinates::paths(segments).into_iter().enumerate() {
                children.push_back(polyline(
                    root,
                    i,
                    path.into_iter().map(point).collect(),
                    self.width,
                    self.paint.clone(),
                ));
            }
        }
        self.discs = None;
        if self.dots {
            if self
                .styles
                .radii
                .as_ref()
                .is_some_and(|s| s.len() != points.len())
                || self
                    .styles
                    .colors
                    .as_ref()
                    .is_some_and(|s| s.len() != points.len())
            {
                return Err("Scatter colors and radii require one entry per data row".into());
            }
            let mut discs = self.batch().then(|| Vec::with_capacity(points.len()));
            let base = match &self.paint {
                Paint::Solid(color) => Some(color.srgba()?),
                _ => None,
            };
            let common = super::to_f64(self.radius)? as f32;
            for (i, &pos) in points.iter().enumerate() {
                if !pos
                    .iter()
                    .zip(bounds)
                    .all(|(v, [lo, hi])| (lo..=hi).contains(v))
                {
                    continue;
                }
                if let Some(batch) = &mut discs {
                    let color = match &self.styles.colors {
                        Some(colors) => colors[i].srgba()?,
                        None => base.expect("solid markers"),
                    };
                    let radius = match &self.styles.radii {
                        Some(radii) => super::to_f64(radii[i])? as f32,
                        None => common,
                    };
                    let center = pos.map(|v| v as f32);
                    if !radius.is_finite() || radius <= 0. || !center.iter().all(|x| x.is_finite())
                    {
                        return Err("Scatter marker exceeds rendering range".into());
                    }
                    if color[3] > 0. {
                        batch.push(ika::draw::Disc {
                            center,
                            radius,
                            color,
                            index: i,
                        });
                    }
                } else {
                    children.push_back(self.marker(root, i, pos));
                }
            }
            self.discs = discs.map(DiscBatch::new);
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
    Vec2::length(values[0], values[1])
}

fn polyline(
    root: &Element,
    index: usize,
    points: Vec<Vec2>,
    width: Fraction,
    paint: Paint,
) -> Element {
    let geometry = Geometry::Polyline {
        points: Arc::new(points),
        width,
    };
    child(
        root,
        format!("curve/{index}"),
        Arc::new(geometry),
        [0.; 2],
        paint,
    )
}

fn child(
    root: &Element,
    key: String,
    geometry: Arc<Geometry>,
    position: [f64; 2],
    fill: Paint,
) -> Element {
    let mut el = Element::new(format!("{}/{key}", root.id), geometry);
    el.position = point(position);
    el.fill = fill;
    el.layout.projected_anchor = true;
    el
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
            ("target", Type::vec(LEN, 3), false),
            ("perspective", Type::Bool, false),
        ]
    }

    pub fn ty() -> Type {
        Type::record(Self::parameters().into_iter().map(|(k, ty, _)| (k, ty)))
    }

    pub fn read(args: &OrdMap<String, Value>) -> Result<Self, String> {
        let a = Args::new(args);
        let camera = Self {
            angles: [
                a.f64_or("azimuth", -55.)?,
                a.f64_or("elevation", 28.)?,
                a.f64_or("roll", 0.)?,
            ],
            target: a
                .get("target")
                .map(|v| read_vector(v, Unit::Length))
                .transpose()?
                .unwrap_or([0.; 3]),
            zoom: a.f64_or("zoom", 1.)?,
            focal_distance: a.f64_or("focal_distance", 650.)?,
            perspective: a.bool_or("perspective", false)?,
        };
        if camera.zoom <= 0. || camera.focal_distance <= 0. {
            return Err("Camera3D zoom and focal_distance must be positive".into());
        }
        Ok(camera)
    }

    pub fn value(self) -> Result<Value, String> {
        let [azimuth, elevation, roll] = self.angles;
        Ok(Value::record([
            ("azimuth", Value::approx(azimuth, Unit::Angle)?),
            ("elevation", Value::approx(elevation, Unit::Angle)?),
            ("roll", Value::approx(roll, Unit::Angle)?),
            ("zoom", Value::approx(self.zoom, Unit::Number)?),
            (
                "focal_distance",
                Value::approx(self.focal_distance, Unit::Length)?,
            ),
            ("perspective", Value::Bool(self.perspective)),
            ("target", output_vector(self.target, Unit::Length)?),
        ]))
    }

    fn view(self) -> View {
        View::orbit(
            self.angles,
            self.target,
            self.zoom,
            self.focal_distance,
            self.perspective,
        )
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

define_string_enum! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "lowercase")]
    pub enum SeriesKind ("3D series kind") {
        Path => "path",
        Points => "points",
        Surface => "surface",
        Vectors => "vectors",
        Mesh => "mesh",
        Arrows => "arrows",
        Streamline => "streamline",
        Model => "model",
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Series {
    kind: SeriesKind,
    points: Arc<Vec<[f64; 3]>>,
    columns: usize,
    #[serde(default)]
    triangles: Vec<[usize; 3]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    normals: Vec<[f64; 3]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    uvs: Vec<[f64; 2]>,
    #[serde(default)]
    texture: Option<MeshTextureRef>,
    #[serde(default)]
    repeat_x: bool,
    #[serde(default)]
    repeat_y: bool,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    model_instance: Option<Arc<super::model_3d::ModelInstance3D>>,
    #[serde(default = "identity_model")]
    model: Model,
}

impl Series {
    pub fn ty() -> Type {
        Type::record([
            ("kind", SeriesKind::ty()),
            ("points", points_type(3, Unit::Length)),
            ("columns", NUM),
            ("triangles", Type::list(Type::vec(NUM, 3))),
            ("normals", points_type(3, Unit::Number)),
            ("uvs", points_type(2, Unit::Number)),
            ("texture", Type::opt(MeshTextureRef::ty())),
            ("repeat_x", Type::Bool),
            ("repeat_y", Type::Bool),
            ("lit", Type::Bool),
            ("opaque", Type::Bool),
            ("width", LEN),
            ("radius", LEN),
            ("fill", Paint::ty()),
            ("alternate_fill", Type::opt(Paint::ty())),
            ("vertex_shader", Type::opt(Stage::Vertex.ty())),
            ("fragment_shader", Type::opt(Stage::Fragment.ty())),
            ("generator", Type::opt(Generator::ty())),
            ("model_3d", Type::opt(Type::Model3D)),
            ("pose_3d", Type::opt(Type::Pose3D)),
            ("dual_quat", Type::Bool),
            ("model", Type::vec(Type::vec(NUM, 3), 4)),
        ])
    }

    fn record_types() -> (Type, [BTreeMap<String, Type>; 3]) {
        let current = Self::ty();
        let Type::Record(mut no_model) = current.clone() else {
            unreachable!("3D series record")
        };
        for field in ["model_3d", "pose_3d", "dual_quat"] {
            no_model.remove(field);
        }
        let mut untextured = no_model.clone();
        for field in ["uvs", "texture", "repeat_x", "repeat_y"] {
            untextured.remove(field);
        }
        let mut previous = untextured.clone();
        previous.remove("opaque");
        (current, [no_model, untextured, previous])
    }

    pub fn object_type() -> Type {
        let (current, [no_model, untextured, previous]) = Self::record_types();
        Type::Union(vec![
            current,
            Type::Record(no_model),
            Type::Record(untextured),
            Type::Record(previous),
        ])
    }

    pub fn input_type() -> Type {
        let (current, [no_model, untextured, mut legacy]) = Self::record_types();
        let programmable = legacy.clone();
        for field in ["vertex_shader", "fragment_shader", "generator", "model"] {
            legacy.remove(field);
        }
        let previous = legacy.clone();
        legacy.remove("normals");
        Type::Union(vec![
            current,
            Type::Record(no_model),
            Type::Record(untextured),
            Type::Record(programmable),
            Type::Record(previous),
            Type::Record(legacy),
        ])
    }

    pub fn read(value: &Value) -> Result<Self, String> {
        let fields = value
            .fields()
            .map_err(|_| "expected a 3D plot series".to_owned())?;
        let a = Args::named(fields, "3D series");
        let kind = SeriesKind::parse(a.str("kind")?)
            .map_err(|_| "3D plot series has invalid topology".to_owned())?;
        let points = read_points(a.req("points")?, Unit::Length)?;
        let columns = a.usize("columns")?;
        let triangles = fields
            .get("triangles")
            .map(|v| mesh_triangles(v, points.len()))
            .transpose()?
            .unwrap_or_default();
        let normals = fields
            .get("normals")
            .map(|v| read_points(v, Unit::Number))
            .transpose()?
            .unwrap_or_default();
        if !normals.is_empty() && (kind != SeriesKind::Mesh || normals.len() != points.len()) {
            return Err("mesh normals must match its vertices".into());
        }
        let uvs = fields
            .get("uvs")
            .map(|v| read_points::<2>(v, Unit::Number))
            .transpose()?
            .unwrap_or_default();
        if !uvs.is_empty() && (kind != SeriesKind::Mesh || uvs.len() != points.len()) {
            return Err("mesh UVs must match its vertices".into());
        }
        let texture = a
            .opt_some("texture")?
            .map(MeshTextureRef::from_value)
            .transpose()?;
        if !matches!(kind, SeriesKind::Mesh | SeriesKind::Model) && texture.is_some() {
            return Err("3D surface textures require an indexed mesh or Model3D".into());
        }
        let generator = a
            .opt_some("generator")?
            .map(|v| {
                if kind != SeriesKind::Mesh || !points.is_empty() || !triangles.is_empty() {
                    return Err(
                        "mesh generator cannot be combined with point and triangle lists".into(),
                    );
                }
                Generator::read(v).map(Arc::new)
            })
            .transpose()?;
        let model_instance = a
            .opt_some("model_3d")?
            .map(|v| {
                if kind != SeriesKind::Model {
                    return Err("model_3d requires a 3D model series".into());
                }
                let model = v.model_3d()?.clone();
                let pose = a
                    .opt_some("pose_3d")?
                    .map(|p| p.pose_3d().cloned())
                    .transpose()?;
                let dual_quat = a.bool_or("dual_quat", false)?;
                Ok::<_, String>(Arc::new(super::model_3d::ModelInstance3D {
                    model,
                    pose,
                    dual_quat,
                }))
            })
            .transpose()?;
        match kind {
            SeriesKind::Path | SeriesKind::Streamline | SeriesKind::Points => {}
            SeriesKind::Mesh if !triangles.is_empty() || generator.is_some() => {}
            SeriesKind::Model if model_instance.is_some() => {}
            SeriesKind::Vectors | SeriesKind::Arrows if points.len() % 2 == 0 => {}
            SeriesKind::Surface
                if columns >= 2
                    && points.len() >= columns.saturating_mul(2)
                    && points.len() % columns == 0 => {}
            _ => return Err("3D plot series has invalid topology".into()),
        }
        let (width, radius) = (a.number("width")?.value, a.number("radius")?.value);
        if width <= Fraction::from(0) || radius <= Fraction::from(0) {
            return Err("3D plot sizes must be positive".into());
        }
        let read_program = |key, stage| {
            a.opt_some(key)?
                .map(|v| Program::read(stage, v).map(Arc::new))
                .transpose()
        };
        let vertex_shader = read_program("vertex_shader", Stage::Vertex)?;
        let fragment_shader = read_program("fragment_shader", Stage::Fragment)?;
        if let Some(fragment) = &fragment_shader
            && fragment.varying.as_ref() != "null"
            && vertex_shader
                .as_ref()
                .is_none_or(|v| v.varying != fragment.varying)
        {
            return Err(
                "the fragment shader's varying type must match the vertex shader's varying output"
                    .into(),
            );
        }
        if kind != SeriesKind::Mesh && (vertex_shader.is_some() || fragment_shader.is_some()) {
            return Err("programmable shaders require an indexed mesh".into());
        }
        if texture.is_some() && fragment_shader.is_some() {
            return Err("texture cannot be combined with fragment=; sample the texture with .sample(uv=...) inside fragment=".into());
        }
        if texture.is_some() && generator.is_some() {
            return Err("texture cannot be combined with GPU mesh generation; sample the texture in fragment=".into());
        }
        let back = match a.req("alternate_fill")? {
            Value::None => None,
            Value::Some(p) => Some(Paint::from_value(p)?),
            _ => return Err("alternate_fill requires Option<Paint>".into()),
        };
        Ok(Self {
            kind,
            points: Arc::new(points),
            columns,
            triangles,
            normals,
            uvs,
            texture,
            repeat_x: a.bool_or("repeat_x", false)?,
            repeat_y: a.bool_or("repeat_y", false)?,
            lit: a.bool_or("lit", false)?,
            opaque: a.bool_or("opaque", false)?,
            width,
            radius,
            paint: Paint::from_value(a.req("fill")?)?,
            vertex_shader,
            fragment_shader,
            generator,
            model_instance,
            model: mesh_shader::model(fields.get("model"))?,
            back,
        })
    }

    pub fn value(&self) -> Result<Value, String> {
        Ok(Value::record([
            ("kind", Value::String(self.kind.name().into())),
            ("points", vector_list(&self.points, Unit::Length)?),
            ("columns", Value::scalar(self.columns as u64)),
            ("triangles", triangle_list(&self.triangles)),
            ("normals", vector_list(&self.normals, Unit::Number)?),
            ("uvs", vector_list(&self.uvs, Unit::Number)?),
            (
                "texture",
                Value::opt(self.texture.as_ref().map(MeshTextureRef::value)),
            ),
            ("repeat_x", Value::Bool(self.repeat_x)),
            ("repeat_y", Value::Bool(self.repeat_y)),
            (
                "vertex_shader",
                Stage::Vertex.value(self.vertex_shader.as_deref()),
            ),
            (
                "fragment_shader",
                Stage::Fragment.value(self.fragment_shader.as_deref()),
            ),
            (
                "generator",
                Value::opt(self.generator.as_deref().map(Generator::value)),
            ),
            (
                "model_3d",
                Value::opt(
                    self.model_instance
                        .as_ref()
                        .map(|m| Value::Model3D(m.model.clone())),
                ),
            ),
            (
                "pose_3d",
                Value::opt(
                    self.model_instance
                        .as_ref()
                        .and_then(|m| m.pose.as_ref().map(|p| Value::Pose3D(p.clone()))),
                ),
            ),
            (
                "dual_quat",
                Value::Bool(self.model_instance.as_ref().is_some_and(|m| m.dual_quat)),
            ),
            ("model", mesh_shader::model_value(&self.model)?),
            ("lit", Value::Bool(self.lit)),
            ("opaque", Value::Bool(self.opaque)),
            ("width", Value::length(self.width)),
            ("radius", Value::length(self.radius)),
            ("fill", self.paint.value()),
            (
                "alternate_fill",
                Value::opt(self.back.as_ref().map(Paint::value)),
            ),
        ]))
    }

    pub fn wireframe(&self) -> Result<Vec<[f64; 3]>, String> {
        if !matches!(self.kind, SeriesKind::Surface | SeriesKind::Mesh) {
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
        self.vertex_shader.is_some()
            || self.fragment_shader.is_some()
            || self.generator.is_some()
            || self.texture.is_some()
            || self.model_instance.is_some()
    }

    fn world_point(&self, point: [f64; 3]) -> [f64; 3] {
        if self.programmable() {
            self.model
                .transform_point3(DVec3::from_array(point))
                .to_array()
        } else {
            point
        }
    }

    fn view_point(&self, point: [f64; 3], view: &View, depth: f64) -> DVec3 {
        let [x, y, z] = self.world_point(point);
        view.transform([x, y, z * depth])
    }

    fn primitive_count(&self) -> usize {
        match self.kind {
            SeriesKind::Path | SeriesKind::Streamline => self.points.len().saturating_sub(1),
            SeriesKind::Points => self.points.len(),
            SeriesKind::Vectors | SeriesKind::Arrows => self.points.len() / 2,
            SeriesKind::Mesh => self.triangles.len(),
            SeriesKind::Model => 0,
            SeriesKind::Surface => (self.points.len() / self.columns - 1) * (self.columns - 1),
        }
    }

    fn projected_count(&self) -> usize {
        self.primitive_count()
            * if matches!(self.kind, SeriesKind::Surface | SeriesKind::Arrows) {
                2
            } else {
                1
            }
    }

    fn primitives(&self) -> impl Iterator<Item = ([usize; 4], usize, bool)> + '_ {
        (0..self.primitive_count()).map(|index| match self.kind {
            SeriesKind::Path | SeriesKind::Streamline => ([index, index + 1, 0, 0], 2, false),
            SeriesKind::Points => ([index, 0, 0, 0], 1, false),
            SeriesKind::Vectors | SeriesKind::Arrows => {
                ([index * 2, index * 2 + 1, 0, 0], 2, false)
            }
            SeriesKind::Mesh => {
                let [a, b, c] = self.triangles[index];
                ([a, b, c, 0], 3, index % 2 != 0)
            }
            SeriesKind::Model => ([0, 0, 0, 0], 0, false),
            SeriesKind::Surface => {
                let (row, col) = (index / (self.columns - 1), index % (self.columns - 1));
                let i = row * self.columns + col;
                (
                    [i, i + 1, i + 1 + self.columns, i + self.columns],
                    4,
                    (row + col) % 2 != 0,
                )
            }
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    pub camera: Camera,
    #[serde(default = "Scene::full_depth")]
    pub depth: f64,
    #[serde(default)]
    pub renderer: ika::core_3d::asset::SceneRendererMode,
    pub series: Arc<Vec<Series>>,
    pub limit: usize,
}

pub struct ModelSeriesView<'a> {
    pub instance: &'a Arc<super::model_3d::ModelInstance3D>,
    pub model: &'a Model,
    pub texture: Option<&'a MeshTextureRef>,
    pub wrap: [u32; 2],
    pub lit: bool,
    pub fill: &'a Paint,
}

type PackedSeriesGeometry = (Vec<[f32; 3]>, Vec<[f32; 3]>, Vec<[f32; 2]>, Vec<u32>);

fn pack_series_geometry(series: &Series, triangles: &[[usize; 3]]) -> PackedSeriesGeometry {
    if series.normals.is_empty() {
        let mut vertices = Vec::with_capacity(triangles.len() * 3);
        let mut normals = Vec::with_capacity(vertices.capacity());
        let mut uvs = if series.uvs.is_empty() {
            Vec::new()
        } else {
            Vec::with_capacity(vertices.capacity())
        };
        for tri in triangles {
            let [a, b, c] = tri.map(|i| DVec3::from_array(series.points[i]));
            vertices.extend([a, b, c].map(|p| p.as_vec3().to_array()));
            normals.extend([face_normal(a, b, c).unwrap_or_default(); 3]);
            if !series.uvs.is_empty() {
                uvs.extend(tri.map(|i| series.uvs[i].map(|v| v as f32)));
            }
        }
        let indices = (0..vertices.len() as u32).collect();
        (vertices, normals, uvs, indices)
    } else {
        (
            series.points.iter().map(|p| p.map(|v| v as f32)).collect(),
            series
                .normals
                .iter()
                .map(|&n| {
                    DVec3::from_array(n)
                        .try_normalize()
                        .unwrap_or_default()
                        .as_vec3()
                        .to_array()
                })
                .collect(),
            series.uvs.iter().map(|uv| uv.map(|v| v as f32)).collect(),
            triangles.iter().flatten().map(|&i| i as u32).collect(),
        )
    }
}

pub struct ShaderMaterialSpec<'a> {
    pub vertex: Option<&'a mesh_shader::Program>,
    pub fragment: Option<&'a mesh_shader::Program>,
    pub opaque: bool,
    pub generator: Option<&'a mesh_shader::Generator>,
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
            let elements = if next.generator.is_some() || next.model_instance.is_some() {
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

    pub fn view(&self) -> View {
        self.camera.view()
    }

    pub fn depth_range_for(&self, view: &View) -> Option<(f64, f64)> {
        self.depth_range(view)
    }

    pub fn model_series(&self) -> impl Iterator<Item = ModelSeriesView<'_>> {
        self.series.iter().filter_map(|s| {
            s.model_instance.as_ref().map(|instance| ModelSeriesView {
                instance,
                model: &s.model,
                texture: s.texture.as_ref(),
                wrap: [
                    if s.repeat_x { 2 } else { 0 },
                    if s.repeat_y { 2 } else { 0 },
                ],
                lit: s.lit,
                fill: &s.paint,
            })
        })
    }

    /// Build triangle meshes for ALL `SeriesKind::Mesh` and `SeriesKind::Surface` entries
    /// (both textured and untextured) when rendering with `SceneRendererMode::RayTracing`.
    /// Fails explicitly if a series attaches custom WGSL vertex/fragment/generator shaders.
    pub fn raytrace_meshes(
        &self,
    ) -> Result<Option<ika::scene_3d::Scene<mesh_shader::Material>>, String> {
        let has_any = self
            .series
            .iter()
            .any(|s| matches!(s.kind, SeriesKind::Mesh | SeriesKind::Surface));
        if !has_any {
            return Ok(None);
        }
        let view = self.camera.view();
        let Some((far, near)) = self.depth_range(&view) else {
            return Ok(None);
        };
        let mut scene = ika::scene_3d::Scene::new(view.projection(far, near))?;
        for series in self
            .series
            .iter()
            .filter(|s| matches!(s.kind, SeriesKind::Mesh | SeriesKind::Surface))
        {
            if series.vertex_shader.is_some()
                || series.fragment_shader.is_some()
                || series.generator.is_some()
            {
                return Err(
                    "Scene3D renderer=\"ray_tracing\" does not support custom WGSL mesh shaders; use renderer=\"raster\"".into(),
                );
            }
            let camera = view.camera_matrix(series.model, self.depth);
            let triangles: Vec<[usize; 3]> = if series.kind == SeriesKind::Mesh {
                series.triangles.clone()
            } else {
                let mut tris = Vec::with_capacity(series.primitive_count() * 2);
                for (idx, count, _) in series.primitives() {
                    if count == 4 {
                        tris.push([idx[0], idx[1], idx[2]]);
                        tris.push([idx[0], idx[2], idx[3]]);
                    }
                }
                tris
            };
            if triangles.is_empty() {
                continue;
            }
            let (vertices, normals, uvs, indices) = pack_series_geometry(series, &triangles);
            let uvs = if series.texture.is_some() && uvs.is_empty() {
                planar_uvs(&vertices)
            } else {
                uvs
            };
            let wrap = [
                if series.repeat_x { 2 } else { 0 },
                if series.repeat_y { 2 } else { 0 },
            ];
            scene.push(ika::scene_3d::Mesh {
                vertices,
                normals,
                indices,
                camera,
                material: mesh_shader::Material {
                    vertex: None,
                    fragment: None,
                    fill: series.paint.clone(),
                    lit: series.lit,
                    opaque: series.opaque,
                    generator: None,
                    surface_texture: series.texture.clone(),
                    uvs,
                    wrap,
                },
            })?;
        }
        Ok(Some(scene))
    }

    fn depth_range(&self, view: &View) -> Option<(f64, f64)> {
        let generated = self.series.iter().any(|s| s.generator.is_some());
        let mut distances = self.series.iter().flat_map(|s| {
            let model_corners = s.model_instance.as_ref().map(|m| m.local_bounds_corners());
            s.points
                .iter()
                .copied()
                .chain(s.generator.is_some().then_some([0.; 3]))
                .chain(model_corners.into_iter().flatten())
                .map(move |p| {
                    let z = s.view_point(p, view, self.depth).z;
                    view.closeness(if self.camera.perspective {
                        z.min(view.near())
                    } else {
                        z
                    })
                })
        });
        let first = distances.next()?;
        let (mut far, mut near) = distances.fold((first, first), |(f, n), z| (f.min(z), n.max(z)));
        if self.series.iter().any(Series::programmable) {
            if self.camera.perspective {
                far = if generated { 0. } else { far * 0.5 };
                near = view.closeness(view.near());
            } else {
                far -= self.camera.focal_distance;
                near += self.camera.focal_distance;
            }
        }
        Some((far, near))
    }

    pub fn shader_material_specs(&self) -> impl Iterator<Item = ShaderMaterialSpec<'_>> {
        self.series
            .iter()
            .filter(|s| s.programmable() && s.model_instance.is_none())
            .map(|s| ShaderMaterialSpec {
                vertex: s.vertex_shader.as_deref(),
                fragment: s.fragment_shader.as_deref(),
                opaque: s.opaque,
                generator: s.generator.as_deref(),
            })
    }

    pub fn scene_textures(&self) -> impl Iterator<Item = &Arc<super::scene_texture::SceneTexture>> {
        self.series.iter().flat_map(|s| {
            s.texture
                .iter()
                .chain(s.fragment_shader.iter().flat_map(|f| f.textures.iter()))
                .filter_map(|t| match t {
                    MeshTextureRef::Scene(st) => Some(st),
                    MeshTextureRef::Raster(_) => None,
                })
        })
    }

    pub fn has_scene_textures(&self) -> bool {
        self.scene_textures().next().is_some()
    }

    pub fn shader_meshes(
        &self,
    ) -> Result<Option<ika::scene_3d::Scene<mesh_shader::Material>>, String> {
        if !self
            .series
            .iter()
            .any(|s| s.programmable() && s.model_instance.is_none())
        {
            return Ok(None);
        }
        let view = self.camera.view();
        let Some((far, near)) = self.depth_range(&view) else {
            return Ok(None);
        };
        let mut scene = ika::scene_3d::Scene::new(view.projection(far, near))?;
        for series in self
            .series
            .iter()
            .filter(|s| s.programmable() && s.model_instance.is_none())
        {
            let camera = view.camera_matrix(series.model, self.depth);
            let (vertices, normals, uvs, indices) = pack_series_geometry(series, &series.triangles);
            let uvs = if series.texture.is_some() && uvs.is_empty() {
                planar_uvs(&vertices)
            } else {
                uvs
            };
            let wrap = [
                if series.repeat_x { 2 } else { 0 },
                if series.repeat_y { 2 } else { 0 },
            ];
            scene.push(ika::scene_3d::Mesh {
                vertices,
                normals,
                indices,
                camera,
                material: mesh_shader::Material {
                    vertex: series.vertex_shader.clone(),
                    fragment: series.fragment_shader.clone(),
                    fill: series.paint.clone(),
                    lit: series.lit,
                    opaque: series.opaque,
                    generator: series.generator.clone(),
                    surface_texture: series.texture.clone(),
                    uvs,
                    wrap,
                },
            })?;
        }
        Ok(Some(scene))
    }

    pub fn children(&self, root: &Element) -> Result<Vector<Element>, String> {
        check_elements(
            self.series
                .iter()
                .filter(|s| !s.programmable())
                .map(Series::projected_count)
                .sum(),
            self.limit,
        )?;
        let view = self.camera.view();
        let Some((far, near)) = self.depth_range(&view) else {
            return Ok(Vector::new());
        };
        let projection_3d = view.projection(far, near);
        let depth = |z| {
            if near == far {
                0.5
            } else {
                (near - view.closeness(z)) / (near - far)
            }
        };
        let within = |v: DVec3| !self.camera.perspective || v.z <= view.near();
        let projection = |v: DVec3| -> Result<ProjectedPoint, &'static str> {
            Ok(ProjectedPoint {
                device: checked_projection(view.project(v))?,
                depth: depth(v.z),
                view: v.as_vec3().to_array(),
            })
        };
        let mut children = Vector::new();
        for (label, series) in self.series.iter().enumerate() {
            if series.programmable()
                || (self.renderer == ika::core_3d::asset::SceneRendererMode::RayTracing
                    && matches!(series.kind, SeriesKind::Mesh | SeriesKind::Surface))
            {
                continue;
            }
            let points: Vec<_> = series
                .points
                .iter()
                .map(|&p| series.view_point(p, &view, self.depth))
                .collect();
            if series.kind == SeriesKind::Streamline {
                if points.len() < 2 {
                    continue;
                }
                let mut part = 0;
                let mut finish = |pts: Vec<Vec2>, deps, stroke| {
                    if pts.len() >= 2 {
                        let geom = Arc::new(Geometry::Polyline {
                            points: Arc::new(pts),
                            width: series.width,
                        });
                        let mut path = child(
                            root,
                            format!("series/{label}/{part}"),
                            geom,
                            [0.; 2],
                            series.paint.clone(),
                        );
                        path.layout.spatial_path = Some(Arc::new(deps));
                        path.layout.spatial_stroke = stroke;
                        path.layout.spatial_depth = Some([0.; 3]);
                        children.push_back(path);
                        part += 1;
                    }
                };
                let push_pt = |v: DVec3,
                               dev: &mut Vec<Vec2>,
                               deps: &mut Vec<f32>|
                 -> Result<(), &'static str> {
                    dev.push(point(checked_projection(view.project(v))?));
                    deps.push(depth(v.z) as f32);
                    Ok(())
                };
                let (mut device, mut depths) = (
                    Vec::with_capacity(points.len()),
                    Vec::with_capacity(points.len()),
                );
                let stroke = matches!(series.paint, Paint::Solid(_))
                    .then(|| {
                        view.retained_stroke(
                            &series.points,
                            self.depth,
                            points[0],
                            [
                                if near == far { 0. } else { -1. / (near - far) },
                                depth(points[0].z),
                            ],
                        )
                    })
                    .flatten();
                for pair in points.windows(2) {
                    let ([a, b], [in_a, in_b]) =
                        ([pair[0], pair[1]], [within(pair[0]), within(pair[1])]);
                    if !in_a && !in_b {
                        continue;
                    }
                    let [a, b] = if in_a && in_b {
                        [a, b]
                    } else {
                        let mut edge = vec![a, b];
                        view.clip(&mut edge, false, |p| p.z, DVec3::lerp);
                        [edge[0], edge[1]]
                    };
                    for v in [a, b].into_iter().skip(usize::from(!device.is_empty())) {
                        push_pt(v, &mut device, &mut depths)?;
                    }
                    if !in_b {
                        finish(
                            std::mem::take(&mut device),
                            std::mem::take(&mut depths),
                            None,
                        );
                    }
                }
                finish(device, depths, stroke);
                continue;
            }
            let projected: Vec<_> = points
                .iter()
                .map(|&v| within(v).then(|| projection(v)))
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
            let marker = (series.kind == SeriesKind::Points).then(|| {
                Arc::new(Geometry::Circle {
                    radius: series.radius,
                })
            });
            let arrow_width = (series.kind == SeriesKind::Arrows)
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
                        for ((v, s), &i) in vertices.iter_mut().zip(&mut shading).zip(patch) {
                            *v = projected[i].expect("visible vertex")?;
                            *s = normal(i);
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
                            |(p, _)| p.z,
                            |(a, na), (b, nb), t| (a.lerp(b, t), na.lerp(nb, t)),
                        );
                        if input.len() < patch.len() {
                            continue;
                        }
                        for ((v, s), &(p, n)) in vertices.iter_mut().zip(&mut shading).zip(&input) {
                            *v = projection(p)?;
                            *s = n;
                        }
                        input.len()
                    };
                    let mut positions = vertices.map(|v| v.device);
                    let depths = vertices.map(|v| v.depth);
                    let Some(plane) = depth_plane(&positions[..visible], &depths[..visible]) else {
                        continue;
                    };
                    if let Some(width) = arrow_width
                        && projected[indices[1]].is_some()
                    {
                        let tip = DVec2::from_array(positions[1]);
                        let edge = tip - DVec2::from_array(positions[0]);
                        let Some(dir) = edge.try_normalize() else {
                            continue;
                        };
                        let len = (4. * width).min(0.4 * edge.length());
                        let base = tip - dir * len;
                        let wing = dir.perp() * (0.5 * len);
                        let pts = [tip, base + wing, base - wing]
                            .into_iter()
                            .map(|v| checked_projection(v.to_array()).map(point))
                            .collect::<Result<_, _>>()?;
                        let mut head = child(
                            root,
                            format!("series/{label}/{index}/tip"),
                            Arc::new(Geometry::Polygon {
                                points: Arc::new(pts),
                            }),
                            [0.; 2],
                            fill.clone(),
                        );
                        head.layout.spatial_depth = Some(plane);
                        children.push_back(head);
                        positions[1] = base.to_array();
                    }
                    let (geometry, at) = if let Some(marker) = &marker {
                        (marker.clone(), positions[0])
                    } else {
                        let pts =
                            Arc::new(positions[..visible].iter().copied().map(point).collect());
                        let g = if count == 2 {
                            Geometry::Polyline {
                                points: pts,
                                width: series.width,
                            }
                        } else {
                            Geometry::Polygon { points: pts }
                        };
                        (Arc::new(g), [0.; 2])
                    };
                    let key = if part == 0 {
                        format!("series/{label}/{index}")
                    } else {
                        format!("series/{label}/{index}/{part}")
                    };
                    let mut element = child(root, key, geometry, at, fill.clone());
                    element.layout.spatial_depth = Some(plane);
                    if count > 2 {
                        let face = crate::math::spatial::Face {
                            positions: vertices[..visible].iter().map(|v| v.view).collect(),
                            normals: if smooth {
                                shading[..visible]
                                    .iter()
                                    .map(|n| n.as_vec3().to_array())
                                    .collect()
                            } else {
                                Vec::new()
                            },
                            zoom: projection_3d.zoom,
                            weight_z: projection_3d.weight[0],
                            clip_depth: projection_3d.depth,
                        };
                        if face
                            .positions
                            .iter()
                            .flatten()
                            .chain([&face.zoom, &face.weight_z])
                            .chain(&face.clip_depth)
                            .any(|v| !v.is_finite())
                        {
                            return Err("mesh projection exceeds the WebGPU numeric range".into());
                        }
                        element.layout.spatial_face = Some(Arc::new(face));
                        if series.lit {
                            element.layout.spatial_normal =
                                face_normal(points[patch[0]], points[patch[1]], points[patch[2]]);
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
            let (a, b, da, db) = (edge(i), edge(j), depths[i] - z, depths[j] - z);
            DVec2::new(da * b.y - db * a.y, a.x * db - b.x * da) / area
        }
    };
    let plane = [grad.x, grad.y, z - grad.dot(origin)].map(|v| v as f32);
    plane.iter().all(|v| v.is_finite()).then_some(plane)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Plot {
    Plane(Box<Plane>),
    Warp(Box<Warp>),
    Scene(Scene),
}

impl Plot {
    pub(crate) fn needs_projection(&self, root: &Element) -> bool {
        if let Self::Plane(p) = self {
            return p.batch() && p.discs.is_none();
        }
        matches!(self, Self::Scene(_))
            && root
                .geometry
                .children()
                .and_then(|c| c.front())
                .is_some_and(|c| c.layout.spatial_depth.is_none())
    }

    pub fn update(root: &mut Element, mut plot: Self) -> Result<(), String> {
        if root.layout.plot.as_deref() == Some(&plot) && !plot.needs_projection(root) {
            return Ok(());
        }
        let projected = match &mut plot {
            Self::Plane(plane) => plane.children(root)?,
            Self::Warp(warp) => warp.children(root),
            Self::Scene(scene) => scene.children(root)?,
        };
        let Geometry::Box { children, .. } = Arc::make_mut(&mut root.geometry) else {
            return Err("a projected plot requires a Box viewport".into());
        };
        *children = projected;
        root.layout.plot = Some(Arc::new(plot));
        Ok(())
    }

    pub fn property_type(property: crate::scene::Property) -> Option<Type> {
        use crate::scene::Property::*;
        Some(match property {
            PlotCamera => Camera::ty(),
            PlotDepth | PlotProgress => NUM,
            PlotSeries => Type::list(Series::input_type()),
            PlotPoints => points_type(2, Unit::Number),
            PlotPaint => Paint::ty(),
            PlotRadius | PlotStrokeWidth => LEN,
            _ => return None,
        })
    }

    pub fn property(root: &Element, property: crate::scene::Property) -> Result<Value, String> {
        use crate::scene::Property::*;
        match (root.layout.plot.as_deref(), property) {
            (Some(Self::Scene(s)), PlotCamera) => s.camera.value(),
            (Some(Self::Scene(s)), PlotDepth) => Value::approx(s.depth, Unit::Number),
            (Some(Self::Scene(s)), PlotSeries) => Ok(Value::List(
                s.series
                    .iter()
                    .map(Series::value)
                    .collect::<Result<Vec<_>, _>>()?
                    .into(),
            )),
            (Some(Self::Warp(w)), PlotProgress) => Value::approx(w.progress, Unit::Number),
            (Some(Self::Warp(w)), PlotPaint) => Ok(w.paint.value()),
            (Some(Self::Warp(w)), PlotStrokeWidth) => Ok(Value::length(w.width)),
            (Some(Self::Plane(p)), PlotPoints) => vector_list(&p.points, Unit::Number),
            (Some(Self::Plane(p)), PlotPaint) => Ok(p.paint.value()),
            (Some(Self::Plane(p)), PlotRadius) => Ok(Value::length(p.radius)),
            (Some(Self::Plane(p)), PlotStrokeWidth) => Ok(Value::length(p.width)),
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
            (Self::Scene(s), PlotCamera) => {
                let Value::Record(fields) = value else {
                    return Err("camera requires Camera3D".into());
                };
                s.camera = Camera::read(&fields)?;
            }
            (Self::Scene(s), PlotDepth) => {
                s.depth = Scene::depth(crate::math::to_f64(value.number()?.value)?)?
            }
            (Self::Scene(s), PlotSeries) => s.series = Scene::read_series(&value, s.limit)?,
            (Self::Plane(p), PlotPoints) => p.points = Arc::new(read_points(&value, Unit::Number)?),
            (Self::Warp(w), PlotProgress) => {
                let t = crate::math::to_f64(value.number()?.value)?;
                if !(0. ..=1.).contains(&t) {
                    return Err("deformation progress must be in [0, 1]".into());
                }
                w.progress = t;
            }
            (Self::Warp(w), PlotPaint) => w.paint = Paint::from_value(&value)?,
            (Self::Plane(p), PlotPaint) => p.paint = Paint::from_value(&value)?,
            (plot, PlotRadius | PlotStrokeWidth) => {
                let length = value.number()?.value;
                if length <= Fraction::from(0) {
                    return Err("plot dot radius and stroke width must be positive".into());
                }
                match plot {
                    Self::Plane(p) if property == PlotRadius => p.radius = length,
                    Self::Plane(p) => p.width = length,
                    Self::Warp(w) if property == PlotStrokeWidth => w.width = length,
                    _ => return Err(format!("plot does not have property {property:?}")),
                }
            }
            _ => return Err(format!("plot does not have property {property:?}")),
        }
        Ok(())
    }

    pub fn source_bytes(&self) -> usize {
        match self {
            Self::Warp(w) => w.source_bytes(),
            Self::Plane(p) => {
                size_of_val(p.points.as_slice())
                    + size_of_val(p.breaks.as_slice())
                    + p.styles.colors.as_deref().map_or(0, size_of_val)
                    + p.styles.radii.as_deref().map_or(0, size_of_val)
                    + p.discs
                        .as_ref()
                        .map_or(0, |d| size_of_val(d.points.as_ref()))
            }
            Self::Scene(s) => {
                std::mem::size_of_val(s.series.as_slice())
                    + s.series
                        .iter()
                        .map(|x| {
                            std::mem::size_of_val(x.points.as_slice())
                                + std::mem::size_of_val(x.triangles.as_slice())
                                + std::mem::size_of_val(x.normals.as_slice())
                                + std::mem::size_of_val(x.uvs.as_slice())
                                + x.texture.as_ref().map_or(0, MeshTextureRef::retained_bytes)
                                + [x.vertex_shader.as_deref(), x.fragment_shader.as_deref()]
                                    .into_iter()
                                    .flatten()
                                    .map(Program::bytes)
                                    .sum::<usize>()
                                + x.generator
                                    .as_ref()
                                    .map_or(0, |g| g.vertices.bytes() + g.triangles.bytes())
                        })
                        .sum::<usize>()
            }
        }
    }
}

pub fn vector_list<const N: usize>(points: &[[f64; N]], unit: Unit) -> Result<Value, String> {
    points
        .iter()
        .map(|&p| output_vector(p, unit))
        .collect::<Result<crate::List, String>>()
        .map(Value::List)
}

// Projected coordinates feed expressions such as point + label offset.
// Bound their denominators so a near-zero component leaves room for addition.
pub(super) fn projected_point([x, y]: [f64; 2]) -> Result<Value, String> {
    use super::functions::approximate;
    Ok(Value::List(
        vec![
            Value::length(approximate(x)?),
            Value::length(approximate(y)?),
        ]
        .into(),
    ))
}

pub fn output_vector(values: impl IntoIterator<Item = f64>, unit: Unit) -> Result<Value, String> {
    values
        .into_iter()
        .map(|v| Ok(Value::num(super::from_visual_f64(v)?, unit)))
        .collect::<Result<crate::List, String>>()
        .map(Value::List)
}

pub(crate) fn mesh_triangles(value: &Value, vertices: usize) -> Result<Vec<[usize; 3]>, String> {
    let triangles = value.list()?;
    if triangles.len() > MAX_POINTS {
        return Err(format!("Mesh3D allows at most {MAX_POINTS} triangles"));
    }
    triangles
        .iter()
        .map(|tri| {
            let tri = tri.list()?;
            if tri.len() != 3 {
                return Err("Mesh3D triangles require three vertex indices".into());
            }
            let [a, b, c] = [
                tri[0].number()?.usize()?,
                tri[1].number()?.usize()?,
                tri[2].number()?.usize()?,
            ];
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
            .map(|t| Value::List(t.iter().map(|&i| Value::scalar(i as u64)).collect()))
            .collect(),
    )
}

fn planar_uvs(vertices: &[[f32; 3]]) -> Vec<[f32; 2]> {
    if vertices.is_empty() {
        return Vec::new();
    }
    let (mut min, mut max) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    for v in vertices {
        for i in 0..3 {
            min[i] = min[i].min(v[i]);
            max[i] = max[i].max(v[i]);
        }
    }
    let span = [max[0] - min[0], max[1] - min[1], max[2] - min[2]];
    let (u_ax, v_ax) = if span[0] <= 1e-5 && span[1] > 1e-5 && span[2] > 1e-5 {
        (1, 2)
    } else if span[1] <= 1e-5 && span[2] > 1e-5 {
        (0, 2)
    } else {
        (0, 1)
    };
    let u_inv = if span[u_ax] > 1e-5 {
        1.0 / span[u_ax]
    } else {
        0.0
    };
    let v_inv = if span[v_ax] > 1e-5 {
        1.0 / span[v_ax]
    } else {
        0.0
    };
    vertices
        .iter()
        .map(|v| {
            [
                (v[u_ax] - min[u_ax]) * u_inv,
                1.0 - (v[v_ax] - min[v_ax]) * v_inv,
            ]
        })
        .collect()
}
