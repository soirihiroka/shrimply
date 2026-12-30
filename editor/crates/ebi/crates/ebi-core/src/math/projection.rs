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

    pub(super) fn view(self) -> View {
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
    ray_triplanar: Option<[f64; 2]>,
    #[serde(default)]
    ray_grain: Option<[f64; 2]>,
    #[serde(default)]
    ray_pbr: bool,
    #[serde(default)]
    ray_subsurface: f64,
    #[serde(default)]
    ray_ior: f64,
    ray_transmission: f64,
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
    pub(super) model_instance: Option<Arc<super::model_3d::ModelInstance3D>>,
    #[serde(default = "identity_model")]
    model: Model,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    instances: Vec<Model>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    instance_colors: Vec<crate::Color>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    attributes: Option<Arc<Value>>,
}

impl Series {
    pub fn ty() -> Type {
        Type::record([
            (
                "attributes",
                Type::list(super::spatial::attributes::column_type(false)),
            ),
            ("kind", SeriesKind::ty()),
            ("instance_colors", Type::list(Type::Color)),
            ("points", points_type(3, Unit::Length)),
            ("columns", NUM),
            ("triangles", Type::list(Type::vec(NUM, 3))),
            ("normals", points_type(3, Unit::Number)),
            ("uvs", points_type(2, Unit::Number)),
            ("texture", Type::opt(MeshTextureRef::ty())),
            ("ray_triplanar", Type::opt(Type::vec(LEN, 2))),
            ("ray_grain", Type::opt(Type::vec(LEN, 2))),
            ("ray_pbr", Type::Bool),
            ("ray_subsurface", LEN),
            ("ray_ior", NUM),
            ("ray_transmission", NUM),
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
            ("instance_models", instance_matrices_type()),
        ])
    }

    fn record_types() -> (Type, [BTreeMap<String, Type>; 3]) {
        let mut current = Self::ty();
        let Type::Record(mut no_model) = current.clone() else {
            unreachable!("3D series record")
        };
        no_model.remove("ray_triplanar");
        no_model.remove("ray_grain");
        no_model.remove("ray_pbr");
        no_model.remove("ray_subsurface");
        no_model.remove("ray_ior");
        no_model.remove("ray_transmission");
        current = Type::union_of([current, Type::Record(no_model.clone())]);
        no_model.remove("instance_colors");
        current = Type::union_of([current, Type::Record(no_model.clone())]);
        no_model.remove("attributes");
        no_model.remove("instance_models");
        current = Type::union_of([current, Type::Record(no_model.clone())]);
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
        let instances = mesh_shader::instance_models(fields)?;
        let mut instance_colors = Vec::new();
        if let Some(colors) = a.opt_list("instance_colors")?
            && !colors.is_empty()
        {
            if colors.len() != instances.len() + 1 {
                return Err("expected a tint for each placement".into());
            }
            for color in colors {
                let tint = color.color()?;
                if tint.srgba()?[3] != 1. {
                    return Err("instance tints must be opaque".into());
                }
                instance_colors.push(tint.clone());
            }
        }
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
        let relief = |key: &str| -> Result<Option<[f64; 2]>, String> {
            let pair = a
                .opt(key)
                .map(|v| read_vector::<2>(v, Unit::Length))
                .transpose()?;
            if let Some([period, height]) = pair
                && (!(period as f32).is_normal()
                    || period <= 0.
                    || !(0. ..=period).contains(&height)
                    || !(1. / period as f32).is_finite())
            {
                return Err(format!(
                    "{key} requires a positive period and a depth between zero and the period"
                ));
            }
            Ok(pair)
        };
        let ray_triplanar = relief("ray_triplanar")?;
        let ray_grain = relief("ray_grain")?;
        if ray_triplanar.is_some() && texture.is_none() {
            return Err("ray_triplanar requires a texture".into());
        }
        if texture.is_some() && ray_grain.is_some() && ray_triplanar.is_none() {
            return Err("ray_grain on textured meshes requires ray_triplanar".into());
        }
        let ray_subsurface = a.f64_or("ray_subsurface", 0.)?;
        let ray_pbr = a.bool_or("ray_pbr", false)?;
        if ray_pbr
            && (ray_triplanar.is_none()
                || !matches!(&texture, Some(MeshTextureRef::Raster(t))
            if t.width().min(t.height()) >= 2 && t.width().is_power_of_two() && t.height().is_power_of_two() && t.linear_pixels().is_none() && t.is_opaque()))
        {
            return Err(
                "ray_pbr requires ray_triplanar and an opaque 8-bit 2×2 map atlas with power-of-two dimensions"
                    .into(),
            );
        }
        if !(0. ..=1e5).contains(&ray_subsurface) {
            return Err(
                "ray_subsurface must be a nonnegative mean free path up to 100000pt".into(),
            );
        }
        let ray_ior = a.f64_or("ray_ior", 0.)?;
        if ray_ior != 0. && !(1.001..=4.).contains(&ray_ior) {
            return Err("ray_ior expects a smooth dielectric index in 1.001..4".into());
        }
        let ray_transmission = a.f64_or("ray_transmission", 0.)?;
        if [ray_ior, ray_transmission, ray_subsurface]
            .into_iter()
            .filter(|v| *v > 0.)
            .count()
            > 1
        {
            return Err("choose one of ray_ior, ray_transmission or ray_subsurface".into());
        }
        if !(0. ..=1.).contains(&ray_transmission) {
            return Err("ray_transmission must be in 0..1".into());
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
            ray_triplanar,
            ray_grain,
            ray_pbr,
            ray_ior,
            ray_transmission,
            ray_subsurface,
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
            instances,
            instance_colors,
            attributes: fields
                .get("attributes")
                .filter(|v| v.list().is_ok_and(|a| !a.is_empty()))
                .cloned()
                .map(Arc::new),
            back,
        })
    }

    pub fn value(&self) -> Result<Value, String> {
        Ok(Value::record([
            (
                "attributes",
                self.attributes
                    .as_deref()
                    .cloned()
                    .unwrap_or_else(|| Value::List(Vec::new().into())),
            ),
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
            (
                "ray_triplanar",
                Value::opt(
                    self.ray_triplanar
                        .map(|p| output_vector(p, Unit::Length))
                        .transpose()?,
                ),
            ),
            (
                "ray_grain",
                Value::opt(
                    self.ray_grain
                        .map(|p| output_vector(p, Unit::Length))
                        .transpose()?,
                ),
            ),
            (
                "ray_subsurface",
                Value::approx(self.ray_subsurface, Unit::Length)?,
            ),
            (
                "ray_ior",
                Value::num(super::from_visual_f64(self.ray_ior)?, Unit::Number),
            ),
            (
                "ray_transmission",
                Value::num(super::from_visual_f64(self.ray_transmission)?, Unit::Number),
            ),
            ("repeat_x", Value::Bool(self.repeat_x)),
            ("ray_pbr", Value::Bool(self.ray_pbr)),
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
            (
                "instance_models",
                mesh_shader::models_value(&self.instances)?,
            ),
            (
                "instance_colors",
                Value::List(
                    self.instance_colors
                        .iter()
                        .cloned()
                        .map(Value::Color)
                        .collect(),
                ),
            ),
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

    fn texture_wrap(&self) -> [u32; 2] {
        [self.repeat_x, self.repeat_y].map(|repeat| if repeat { 2 } else { 0 })
    }

    fn drawn_as_mesh(&self, raytrace: bool) -> bool {
        self.programmable()
            || (raytrace && matches!(self.kind, SeriesKind::Mesh | SeriesKind::Surface))
    }

    fn programmable(&self) -> bool {
        !self.instance_colors.is_empty()
            || !self.instances.is_empty()
            || self.model != mesh_shader::IDENTITY
            || self.vertex_shader.is_some()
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
pub struct Landscape {
    pub scale: f32,
    pub wind: f32,
    #[serde(default)]
    pub adaptive: Option<(u32, f32)>,
    /// Fraction of the original image retained. None bypasses the denoiser.
    #[serde(default)]
    pub optix: Option<f32>,
    #[serde(default)]
    pub optix_upscale: bool,
    #[serde(default)]
    pub history: Option<u32>,
    /// Persistent placement identities in flattened strand batch order.
    #[serde(default)]
    pub strand_ids: Option<Arc<[i64]>>,
    #[serde(default)]
    pub strand_source: Option<Arc<Value>>,
    #[serde(default)]
    pub strand_budget: usize,
    #[serde(default)]
    pub water: [f32; 4],
    #[serde(default = "Landscape::default_bed")]
    pub bed: [f32; 4],
    #[serde(default = "Landscape::default_strata")]
    pub strata: [f32; 4],
    #[serde(default = "Landscape::default_botany")]
    pub botany: [f32; 4],
    pub path: [f32; 4],
    pub slope: [f32; 4],
    pub scatter: [u32; 4],
    pub seed: u32,
    pub blocks: Vec<[[f32; 4]; 3]>,
    #[serde(default)]
    pub trees: Vec<[f32; 4]>,
    #[serde(default)]
    pub strands: Arc<[StrandSegment]>,
    #[serde(default)]
    pub strand_instances: Vec<StrandInstances>,
    pub decoders: Arc<[[f32; 4]]>,
}

pub use panko::math::landscape::StrandSegment;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StrandInstances {
    pub segments: Arc<[StrandSegment]>,
    /// Forward affine rows in landscape coordinates.
    pub transforms: Arc<[[[f32; 4]; 3]]>,
    /// Packed linear RGB8 multipliers, or empty for identity.
    pub tints: Arc<[u32]>,
}

pub(super) fn instance_matrices_type() -> Type {
    Type::list(Type::vec(Type::vec(NUM, 3), 4))
}

impl StrandInstances {
    pub fn list_type() -> Type {
        Type::list(Type::union_of([Self::ty(true), Self::ty(false)]))
    }

    pub fn ty(with_colors: bool) -> Type {
        Type::record(
            [
                ("profiles", Type::list(Landscape::strand_type())),
                ("matrices", instance_matrices_type()),
            ]
            .into_iter()
            .chain(with_colors.then(|| ("colors", Type::list(Type::Color)))),
        )
    }

    fn transform(value: &Value, scale: f32) -> Result<[[f32; 4]; 3], String> {
        let [x, y, z] = mesh_shader::model(Some(value))?.as_mat4().to_affine_rows();
        // Conjugate by (x,y,z) -> (y,-x,z)/scale. Only translation retains the scale.
        let rows = [
            [y[1], -y[0], y[2], y[3] / scale],
            [-x[1], x[0], -x[2], -x[3] / scale],
            [z[1], -z[0], z[2], z[3] / scale],
        ];
        if !rows.iter().flatten().all(|v| v.is_finite())
            || !panko::Mat4::from_affine_rows(rows)
                .inverse()
                .to_affine_rows()
                .iter()
                .flatten()
                .all(|v| v.is_finite())
        {
            return Err("ray_strand_instances requires finite, invertible transforms".into());
        }
        Ok(rows)
    }
}

fn strand_tint(value: &Value) -> Result<u32, String> {
    let color = value.color()?.srgba()?;
    if color[3] != 1. {
        return Err("ray_strands expects opaque strand colors".into());
    }
    Ok(super::color::pack_linear_rgba8(color) & 0x00ff_ffff)
}

pub fn field_vector<const N: usize>(args: Args<'_>, name: &str) -> Result<[f32; N], String> {
    let v = read_vector::<N>(args.req(name)?, Unit::Number)?.map(|x| x as f32);
    if v.iter().any(|n| !(-32768.0..=32768.0).contains(n)) {
        return Err(format!("invalid ray_landscape {name}"));
    }
    Ok(v)
}

impl Landscape {
    pub fn surface(a: Args<'_>, key: &str, default: [f32; 4]) -> Result<[f32; 4], String> {
        let Some(value) = a.get(key) else {
            return Ok(default);
        };
        let v = read_vector::<4>(value, Unit::Number)?;
        let params = v.map(|n| n as f32);
        let botany = key == "ray_botany";
        let valid = if botany {
            params[..2].iter().all(|n| n.is_finite() && *n > 0.)
        } else {
            (0.00001..=1.).contains(&v[0]) && (0.25..=0.75).contains(&v[1])
        };
        if !valid || !v[2..].iter().all(|n| (0.0..=1.0).contains(n)) {
            if botany {
                return Err("ray_botany expects positive finite bark and leaf scales, then bark and leaf strengths 0..1".into());
            }
            let controls = if key == "ray_bed" {
                "roughness and soil mix"
            } else {
                "relief and anisotropy"
            };
            return Err(format!(
                "{key} expects scale 0.00001..1, persistence 0.25..0.75, {controls} 0..1"
            ));
        }
        Ok(params)
    }

    pub fn read_terrain(
        t: Args<'_>,
        controls: Args<'_>,
    ) -> Result<(f32, panko::math::landscape::Bed), String> {
        let scale = t.f64("scale")? as f32;
        if !(0.1..=1000.).contains(&scale) {
            return Err("landscape scale must be 0.1..1000pt".into());
        }
        Ok((
            scale,
            panko::math::landscape::Bed {
                path: field_vector(t, "path")?,
                slope: field_vector(t, "slope")?,
                relief: Self::surface(controls, "ray_bed", Self::default_bed())?,
            },
        ))
    }

    pub(super) fn profile_type(attached: bool) -> Type {
        Type::record(
            [
                ("curves", Type::list(points_type(3, Unit::Length))),
                ("radii", Type::list(LEN)),
                ("color", Type::Color),
            ]
            .into_iter()
            .chain(attached.then(|| ("wind_offsets", Type::list(LEN)))),
        )
    }

    pub fn strand_type() -> Type {
        Type::union_of([Self::profile_type(false), Self::profile_type(true)])
    }

    pub fn read_strands(
        profiles: Option<&crate::Values>,
        scale: f32,
    ) -> Result<Arc<[StrandSegment]>, String> {
        let mut remaining = MAX_POINTS;
        Self::read_profiles(profiles, scale, &mut remaining)
    }

    pub fn read_ids(value: &Value) -> Result<Arc<[i64]>, String> {
        let values = value.list()?;
        if values.len() > MAX_POINTS {
            return Err("too many strand IDs".into());
        }
        let mut seen = std::collections::HashSet::with_capacity(values.len());
        let mut ids = Vec::with_capacity(values.len());
        for value in values {
            let id = super::slice::integer(value.number()?)
                .and_then(|v| i64::try_from(v).ok())
                .ok_or("ray_strand_ids requires signed 64-bit integers")?;
            if !seen.insert(id) {
                return Err("ray_strand_ids requires unique placement IDs".into());
            }
            ids.push(id);
        }
        Ok(ids.into())
    }

    pub fn validate_ids(batches: &[StrandInstances], ids: Option<&[i64]>) -> Result<(), String> {
        if let Some(ids) = ids
            && ids.len() != batches.iter().map(|b| b.transforms.len()).sum::<usize>()
        {
            return Err("ray_strand_ids requires one ID per strand placement".into());
        }
        Ok(())
    }

    pub fn read_fixed_strands(
        a: Args<'_>,
        scale: f32,
    ) -> Result<(Arc<[StrandSegment]>, usize), String> {
        let mut remaining = MAX_POINTS;
        let strands = Self::read_profiles(a.opt_list("ray_strands")?, scale, &mut remaining)?;
        Ok((strands, remaining))
    }

    pub fn read_strand_geometry(
        a: Args<'_>,
        scale: f32,
    ) -> Result<(Arc<[StrandSegment]>, Vec<StrandInstances>), String> {
        let (strands, remaining) = Self::read_fixed_strands(a, scale)?;
        let mut batches = Self::read_batches(a.opt("ray_strand_instances"), scale, remaining)?;
        batches.retain(|batch| !batch.segments.is_empty());
        Ok((strands, batches))
    }

    pub fn read_batches(
        source: Option<&Value>,
        scale: f32,
        mut remaining: usize,
    ) -> Result<Vec<StrandInstances>, String> {
        let mut placements = MAX_POINTS;
        let mut batches = Vec::new();
        for batch in source.map(Value::list).transpose()?.into_iter().flatten() {
            let args = Args::new(batch.fields()?);
            let matrices = args.list("matrices")?;
            if matrices.is_empty() || matrices.len() > placements {
                return Err(format!(
                    "ray_strand_instances requires nonempty batches with at most {MAX_POINTS} placements in total"
                ));
            }
            placements -= matrices.len();
            let colors = args.opt_list("colors")?.filter(|values| !values.is_empty());
            if colors.is_some_and(|v| v.len() != matrices.len()) {
                return Err("expected one color per strand placement".into());
            }
            let segments =
                Self::read_profiles(Some(args.list("profiles")?), scale, &mut remaining)?;
            let transforms = matrices
                .iter()
                .map(|m| StrandInstances::transform(m, scale))
                .collect::<Result<_, _>>()?;
            let tints = colors
                .into_iter()
                .flatten()
                .map(strand_tint)
                .collect::<Result<_, _>>()?;
            batches.push(StrandInstances {
                segments,
                transforms,
                tints,
            });
        }
        Ok(batches)
    }

    fn read_profiles(
        profiles: Option<&crate::Values>,
        scale: f32,
        remaining: &mut usize,
    ) -> Result<Arc<[StrandSegment]>, String> {
        let mut segments = Vec::new();
        for profile in profiles.into_iter().flatten() {
            let args = Args::new(profile.fields()?);
            let tint = strand_tint(args.req("color")?)? as f32;
            let mut radii = args.list("radii")?.iter();
            let curves = args.list("curves")?;
            let offsets = args.opt_list("wind_offsets")?;
            if offsets.is_some_and(|v| v.len() != curves.len()) {
                return Err("expected one wind offset per strand".into());
            }
            for (i, row) in curves.iter().enumerate() {
                let base = if let Some(offsets) = offsets {
                    let d = offsets[i].number()?;
                    let length = super::to_f64(d.value)? as f32 / scale;
                    if d.unit != Unit::Length || length < 0. || !length.is_finite() {
                        return Err("invalid strand wind offset".into());
                    }
                    length
                } else {
                    0.
                };
                let n = row.list()?.len();
                if n == 0 || n > *remaining {
                    return Err(format!(
                        "ray_strands requires nonempty curves with at most {MAX_POINTS} controls in total"
                    ));
                }
                *remaining -= n;
                let mut prev: Option<[f32; 4]> = None;
                let mut distance = 0.;
                let mark = segments.len();
                for point in row.list()? {
                    let [x, y, z] =
                        read_vector::<3>(point, Unit::Length)?.map(|v| v as f32 / scale);
                    let radius = radii.next().ok_or("missing ray_strands radius")?.number()?;
                    let r = super::to_f64(radius.value)? as f32 / scale;
                    // Ebi world positions to the east/north/elevation basis of the terrain.
                    let current = [y, -x, z, r];
                    if radius.unit != Unit::Length
                        || r < 0.
                        || !current.iter().all(|v| v.abs() <= 32768.)
                    {
                        return Err("invalid ray_strands point or radius".into());
                    }
                    if n == 1 && r > 0. {
                        segments.push(StrandSegment(current, current, [0., 0., 0., tint], base));
                    } else if let Some(last) = prev {
                        let length = panko::Vec3::new(
                            current[0] - last[0],
                            current[1] - last[1],
                            z - last[2],
                        )
                        .length();
                        let end = distance + length;
                        if last[3] > 0. || r > 0. {
                            segments.push(StrandSegment(
                                last,
                                current,
                                [distance, end, 0., tint],
                                base,
                            ));
                        }
                        distance = end;
                    }
                    prev = Some(current);
                }
                for StrandSegment(_, _, arc, _) in &mut segments[mark..] {
                    if distance > 0. {
                        arc[0] /= distance;
                        arc[1] /= distance;
                    }
                    arc[2] = distance;
                }
            }
            if radii.next().is_some() {
                return Err("extra ray_strands radii".into());
            }
        }
        Ok(segments.into())
    }

    pub const fn default_bed() -> [f32; 4] {
        [0.035, 0.51, 0.65, 0.]
    }

    pub const fn default_strata() -> [f32; 4] {
        [0.24, 0.47, 0.6, 0.55]
    }

    pub const fn default_botany() -> [f32; 4] {
        [0.026, 0.006, 0.65, 0.55]
    }

    pub fn read_water(value: &Value) -> Result<[f32; 4], String> {
        let water = read_vector::<4>(value, Unit::Number)?.map(|x| x as f32);
        if !water.iter().all(|v| v.is_finite())
            || !(0.0..=0.2).contains(&water[1])
            || !(0.0..=100.0).contains(&water[2])
        {
            return Err("ray_water expects level, ripple slope 0..0.2, extinction 0..100 and time in seconds".into());
        }
        Ok(water)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    #[serde(default)]
    pub landscape: Option<Box<Landscape>>,
    pub camera: Camera,
    #[serde(default = "Scene::full_depth")]
    pub depth: f64,
    #[serde(default)]
    pub renderer: ika::core_3d::asset::SceneRendererMode,
    #[serde(default)]
    pub ray_light: Option<[f32; 4]>,
    #[serde(default)]
    pub ray_sun: Option<[f32; 3]>,
    #[serde(default)]
    pub ray_sky: Option<[f32; 3]>,
    #[serde(default)]
    pub ray_haze: Option<[f32; 4]>,
    #[serde(default)]
    pub ray_volume: Vec<[[f32; 4]; 3]>,
    #[serde(default)]
    pub ray_grid: Option<super::spatial::RayGrid>,
    #[serde(default)]
    pub ray_scatter: [f32; 4],
    #[serde(default)]
    pub ray_sun_radius: Option<f32>,
    #[serde(default)]
    pub ray_exposure: f32,
    #[serde(default)]
    pub ray_bounces: Option<u32>,
    #[serde(default)]
    pub ray_samples: Option<u32>,
    pub series: Arc<Vec<Series>>,
    pub limit: usize,
}

pub struct ModelSeriesView<'a> {
    pub instance: &'a Arc<super::model_3d::ModelInstance3D>,
    pub model: &'a Model,
    pub instances: &'a [Model],
    pub instance_colors: &'a [crate::Color],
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
    pub fn has_volume(&self) -> bool {
        self.ray_grid.is_some() || !self.ray_volume.is_empty()
    }

    pub const DEFAULT_RAY_SAMPLES: u32 = 16;

    pub fn read_light(value: &Value) -> Result<[f32; 4], String> {
        let light = read_vector::<4>(value, Unit::Number)?.map(|x| x as f32);
        let [x, y, z, intensity] = light;
        let length = x.hypot(y).hypot(z);
        if !intensity.is_finite() || intensity < 0. || !length.is_finite() || length <= 1e-6 {
            return Err(
                "ray_light requires a finite nonzero direction and nonnegative intensity".into(),
            );
        }
        Ok(light)
    }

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

    pub fn read_series(
        value: &Value,
        limit: usize,
        renderer: ika::core_3d::asset::SceneRendererMode,
    ) -> Result<Arc<Vec<Series>>, String> {
        let rows = value.list()?;
        check_elements(rows.len(), limit)?;
        let mut series: Vec<Series> = Vec::new();
        let mut count = 0usize;
        for row in rows {
            let next = Series::read(row)?;
            if !next.instances.is_empty()
                && !matches!(next.kind, SeriesKind::Mesh | SeriesKind::Model)
            {
                return Err("expected mesh instances".into());
            }
            if (next.ray_triplanar.is_some()
                || next.ray_grain.is_some()
                || next.ray_ior > 0.
                || next.ray_transmission > 0.
                || next.ray_subsurface > 0.)
                && (renderer != ika::core_3d::asset::SceneRendererMode::RayTracing
                    || next.kind != SeriesKind::Mesh
                    || !next.lit)
            {
                return Err(
                    "ray material options require a lit mesh with renderer=ray_tracing".into(),
                );
            }
            let elements = if next
                .drawn_as_mesh(renderer == ika::core_3d::asset::SceneRendererMode::RayTracing)
            {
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

    pub fn model_series(&self) -> impl Iterator<Item = ModelSeriesView<'_>> {
        self.series.iter().filter_map(|s| {
            s.model_instance.as_ref().map(|instance| ModelSeriesView {
                instance,
                model: &s.model,
                instances: &s.instances,
                instance_colors: &s.instance_colors,
                texture: s.texture.as_ref(),
                wrap: s.texture_wrap(),
                lit: s.lit,
                fill: &s.paint,
            })
        })
    }

    /// Pack procedural meshes using the same view and depth range as imported models.
    pub fn shader_meshes(
        &self,
        view: &View,
        projection: ika::scene_3d::Projection,
    ) -> Result<ika::scene_3d::Scene<mesh_shader::Material>, String> {
        let raytrace = self.renderer == ika::core_3d::asset::SceneRendererMode::RayTracing;
        let mut scene = ika::scene_3d::Scene::new(projection)?;
        for series in self.series.iter().filter(|s| {
            if raytrace {
                matches!(s.kind, SeriesKind::Mesh | SeriesKind::Surface)
            } else {
                s.programmable() && s.model_instance.is_none()
            }
        }) {
            if raytrace && (series.vertex_shader.is_some() || series.fragment_shader.is_some()) {
                return Err(
                    "Scene3D renderer=\"ray_tracing\" requires material fill or texture and final positions in generate_vertex, without vertex or fragment shaders".into(),
                );
            }
            let camera = view.camera_matrix(series.model, self.depth);
            let generated;
            let triangles = if series.kind != SeriesKind::Surface {
                &series.triangles
            } else {
                let mut tris = Vec::with_capacity(series.primitive_count() * 2);
                for (idx, count, _) in series.primitives() {
                    if count == 4 {
                        tris.push([idx[0], idx[1], idx[2]]);
                        tris.push([idx[0], idx[2], idx[3]]);
                    }
                }
                generated = tris;
                &generated
            };
            if raytrace && triangles.is_empty() && series.generator.is_none() {
                continue;
            }
            let (vertices, normals, uvs, indices) = pack_series_geometry(series, triangles);
            let uvs = if series.texture.is_some() && uvs.is_empty() {
                planar_uvs(&vertices)
            } else {
                uvs
            };
            scene.push(ika::scene_3d::Mesh {
                vertices,
                normals,
                indices,
                camera,
                tints: super::color::instance_tints(&series.instance_colors)?,
                instances: series
                    .instances
                    .iter()
                    .map(|&m| view.camera_matrix(m, self.depth))
                    .collect(),
                material: mesh_shader::Material {
                    vertex: series.vertex_shader.clone(),
                    fragment: series.fragment_shader.clone(),
                    fill: series.paint.clone(),
                    ray_triplanar: series.ray_triplanar.map(|v| v.map(|x| x as f32)),
                    ray_grain: series.ray_grain.map(|v| v.map(|x| x as f32)),
                    ray_pbr: series.ray_pbr,
                    ray_subsurface: series.ray_subsurface as f32,
                    ray_ior: series.ray_ior as f32,
                    ray_transmission: series.ray_transmission as f32,
                    lit: series.lit,
                    opaque: series.opaque,
                    generator: series.generator.clone(),
                    surface_texture: series.texture.clone(),
                    uvs,
                    wrap: series.texture_wrap(),
                },
            })?;
        }
        Ok(scene)
    }

    pub fn depth_range_for(&self, view: &View) -> Option<(f64, f64)> {
        let generated = self.series.iter().any(|s| s.generator.is_some());
        let mut distances = self.series.iter().flat_map(|s| {
            let model_corners = s.model_instance.as_ref().map(|m| m.local_bounds_corners());
            let mut bounds = None;
            if !s.instances.is_empty() && !s.points.is_empty() {
                let mut min = DVec3::splat(f64::INFINITY);
                let mut max = -min;
                for &p in s.points.iter() {
                    let p = DVec3::from_array(p);
                    min = min.min(p);
                    max = max.max(p);
                }
                bounds = Some(std::array::from_fn::<_, 8, _>(|i| {
                    std::array::from_fn(|j| if i & (1 << j) == 0 { min[j] } else { max[j] })
                }));
            }
            let points = bounds.map_or_else(|| s.points.clone(), |b| Arc::new(b.to_vec()));
            std::iter::once(s.model)
                .chain(s.instances.iter().copied())
                .flat_map(move |model| {
                    let points = points.clone();
                    (0..points.len())
                        .map(move |i| points[i])
                        .chain(s.generator.is_some().then_some([0.; 3]))
                        .chain(model_corners.into_iter().flatten())
                        .map(move |p| (model, p))
                })
                .map(move |(model, p)| {
                    let [x, y, z] = model.transform_point3(DVec3::from_array(p)).to_array();
                    let z = view.transform([x, y, z * self.depth]).z;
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
        // Leave room for wide ink contours that extend beyond their centerline bounds.
        if self
            .series
            .iter()
            .any(|s| s.kind == SeriesKind::Streamline && s.attributes.is_some())
        {
            let pad = (near - far) / 16.;
            near += pad;
            far -= pad;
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

    pub fn children(&self, root: &Element) -> Result<Vector<Element>, String> {
        let raytrace = self.renderer == ika::core_3d::asset::SceneRendererMode::RayTracing;
        check_elements(
            self.series
                .iter()
                .filter(|s| !s.drawn_as_mesh(raytrace))
                .map(Series::projected_count)
                .sum(),
            self.limit,
        )?;
        let view = self.camera.view();
        let Some((far, near)) = self.depth_range_for(&view) else {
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
            if series.drawn_as_mesh(raytrace) {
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
                let mut pressure = None;
                let mut filled = false;
                if let Some(fields) = series.attributes.as_deref() {
                    for field in fields.list()? {
                        let attr = Args::new(field.fields()?);
                        if attr.str("name")? == "fill_id" && attr.str("domain")? == "stroke" {
                            filled = true;
                        }
                        if attr.str("name")? == "pressure" && attr.str("domain")? == "point" {
                            let levels = attr.list("values")?;
                            if levels.len() != points.len() {
                                return Err("expected pressure at each path point".into());
                            }
                            pressure = Some(
                                levels
                                    .iter()
                                    .map(|v| super::to_f64(v.number()?.value))
                                    .collect::<Result<Vec<_>, String>>()?,
                            );
                        }
                    }
                }
                let mut part = 0;
                let mut finish = |pts: Vec<Vec2>,
                                  mut deps: Vec<f32>,
                                  widths: Vec<f32>,
                                  whole: bool| {
                    if pts.len() >= 2 {
                        // Normalized device depth varies linearly across a projected
                        // plane, including in perspective. Extend it across the ink.
                        let gradient = if filled {
                            let point = |i: usize| {
                                DVec3::new(pts[i].values[0], pts[i].values[1], f64::from(deps[i]))
                            };
                            let origin = point(0);
                            (2..pts.len())
                                .map(|i| (point(i - 1) - origin).cross(point(i) - origin))
                                .max_by(|a, b| a.z.abs().total_cmp(&b.z.abs()))
                                .filter(|v| v.z.abs() > f64::EPSILON)
                                .map(|n| [(-n.x / n.z) as f32, (-n.y / n.z) as f32])
                        } else {
                            None
                        };
                        // Cover depth variation over subpixel raster rounding,
                        // limited to one thousandth of the scene's depth span.
                        let offset = gradient.map_or(0., |[dx, dy]| {
                            (1e-6 + (dx.abs() + dy.abs()) / 32.).min(0.001)
                        });
                        if offset > 0. {
                            for d in &mut deps {
                                *d -= offset
                            }
                        }
                        let stroke = (whole
                            && pressure.is_none()
                            && matches!(series.paint, Paint::Solid(_)))
                        .then(|| {
                            view.retained_stroke(
                                &series.points,
                                self.depth,
                                points[0],
                                [
                                    if near == far { 0. } else { -1. / (near - far) },
                                    depth(points[0].z) - f64::from(offset),
                                ],
                                gradient,
                            )
                        })
                        .flatten();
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
                        path.layout.spatial_gradient = gradient;
                        if !widths.is_empty() {
                            path.layout.spatial_pressure = Some(Arc::new(widths));
                        }
                        path.layout.spatial_depth = Some([0.; 3]);
                        children.push_back(path);
                        part += 1;
                    }
                };
                let push_pt = |(v, w): (DVec3, f64),
                               widths: &mut Vec<f32>,
                               dev: &mut Vec<Vec2>,
                               deps: &mut Vec<f32>|
                 -> Result<(), &'static str> {
                    dev.push(point(checked_projection(view.project(v))?));
                    deps.push(depth(v.z) as f32);
                    if pressure.is_some() {
                        widths.push(w as f32);
                    }
                    Ok(())
                };
                let (mut device, mut depths) = (
                    Vec::with_capacity(points.len()),
                    Vec::with_capacity(points.len()),
                );
                let mut widths = Vec::new();
                for (i, pair) in points.windows(2).enumerate() {
                    let [in_a, in_b] = [within(pair[0]), within(pair[1])];
                    if !in_a && !in_b {
                        continue;
                    }
                    let edge =
                        [0, 1].map(|j| (pair[j], pressure.as_ref().map_or(1., |w| w[i + j])));
                    let [a, b] = if in_a && in_b {
                        edge
                    } else {
                        let mut clipped = edge.to_vec();
                        view.clip(
                            &mut clipped,
                            false,
                            |p| p.0.z,
                            |(p, w), (q, v), t| (p.lerp(q, t), w + (v - w) * t),
                        );
                        [clipped[0], clipped[1]]
                    };
                    for v in [a, b].into_iter().skip(usize::from(!device.is_empty())) {
                        push_pt(v, &mut widths, &mut device, &mut depths)?;
                    }
                    if !in_b {
                        finish(
                            std::mem::take(&mut device),
                            std::mem::take(&mut depths),
                            std::mem::take(&mut widths),
                            false,
                        );
                    }
                }
                finish(device, depths, widths, !self.camera.perspective);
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
    Scene(Box<Scene>),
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
        // The two retained columns can change size together. Check the
        // complete frame after the reactive bindings have both been applied.
        if let Self::Scene(scene) = &plot
            && let Some(t) = &scene.landscape
        {
            Landscape::validate_ids(&t.strand_instances, t.strand_ids.as_deref())?;
        }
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
            PlotRayLight | PlotWater => Type::vec(NUM, 4),
            PlotHistory | PlotWind | PlotDepth | PlotProgress => NUM,
            PlotDensityGrid => super::spatial::density_type(),
            PlotStrandInstances => StrandInstances::list_type(),
            PlotStrandIds => Type::list(NUM),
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
            (Some(Self::Scene(s)), PlotRayLight) => output_vector(
                s.ray_light.ok_or("ray_light is unset")?.map(f64::from),
                Unit::Number,
            ),
            (Some(Self::Scene(s)), PlotDensityGrid) => s
                .ray_grid
                .as_ref()
                .map(|g| g.source.as_ref().clone())
                .ok_or_else(|| "ray_grid is unset".into()),
            (Some(Self::Scene(s)), PlotWater) => output_vector(
                s.landscape
                    .as_ref()
                    .ok_or("ray_water requires ray_landscape")?
                    .water
                    .map(f64::from),
                Unit::Number,
            ),
            (Some(Self::Scene(s)), PlotHistory) => Ok(Value::scalar(u64::from(
                s.landscape
                    .as_ref()
                    .and_then(|t| t.history)
                    .ok_or("ray_history is unset")?,
            ))),
            (Some(Self::Scene(s)), PlotStrandInstances) => s
                .landscape
                .as_ref()
                .and_then(|t| t.strand_source.as_deref())
                .cloned()
                .ok_or_else(|| "ray_strand_instances is unset".into()),
            (Some(Self::Scene(s)), PlotStrandIds) => Ok(Value::List(crate::List::typed(
                NUM,
                s.landscape
                    .as_ref()
                    .and_then(|t| t.strand_ids.as_deref())
                    .ok_or("ray_strand_ids is unset")?
                    .iter()
                    .copied()
                    .map(Value::scalar)
                    .collect(),
            ))),
            (Some(Self::Scene(s)), PlotWind) => Value::approx(
                s.landscape
                    .as_ref()
                    .ok_or("ray_wind requires ray_landscape")?
                    .wind as f64,
                Unit::Number,
            ),
            (Some(Self::Scene(s)), PlotDepth) => Value::approx(s.depth, Unit::Number),
            (Some(Self::Scene(s)), PlotSeries) => Ok(Value::List(
                s.series
                    .iter()
                    .map(Series::value)
                    .collect::<Result<crate::List, _>>()?,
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
            (Self::Scene(s), PlotRayLight) => {
                s.ray_light = Some(Scene::read_light(&value)?);
            }
            (Self::Scene(s), PlotDensityGrid) => {
                let grid = s.ray_grid.as_mut().ok_or("ray_grid is unset")?;
                if grid.source.as_ref() != &value {
                    *grid = super::spatial::density_grid(&value)?;
                }
            }
            (Self::Scene(s), PlotWater) => {
                s.landscape
                    .as_mut()
                    .ok_or("ray_water requires ray_landscape")?
                    .water = Landscape::read_water(&value)?;
            }
            (Self::Scene(s), PlotHistory) => {
                let frame = value.number()?.usize()?;
                if frame >= 1 << 24 {
                    return Err("ray_history requires a 24-bit frame index".into());
                }
                *s.landscape
                    .as_mut()
                    .and_then(|t| t.history.as_mut())
                    .ok_or("ray_history is unset")? = frame as u32;
            }
            (Self::Scene(s), PlotStrandInstances) => {
                let t = s
                    .landscape
                    .as_mut()
                    .ok_or("ray_strand_instances requires ray_landscape")?;
                if t.strand_source.as_deref() != Some(&value) {
                    t.strand_instances =
                        Landscape::read_batches(Some(&value), t.scale, t.strand_budget)?;
                    t.strand_source = Some(Arc::new(value));
                }
            }
            (Self::Scene(s), PlotStrandIds) => {
                s.landscape
                    .as_mut()
                    .ok_or("ray_strand_ids requires ray_landscape")?
                    .strand_ids = Some(Landscape::read_ids(&value)?);
            }
            (Self::Scene(s), PlotWind) => {
                let wind = crate::math::to_f64(value.number()?.value)? as f32;
                if !(-1.0..=1.0).contains(&wind) {
                    return Err("ray_wind must be between -1 and 1".into());
                }
                s.landscape
                    .as_mut()
                    .ok_or("ray_wind requires ray_landscape")?
                    .wind = wind;
            }
            (Self::Scene(s), PlotDepth) => {
                s.depth = Scene::depth(crate::math::to_f64(value.number()?.value)?)?
            }
            (Self::Scene(s), PlotSeries) => {
                s.series = Scene::read_series(&value, s.limit, s.renderer)?
            }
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
                let retained = |v: &Value| {
                    crate::value_budget::measure(v, crate::dataframe::MAX_PLAN_DEPTH)
                        .expect("validated plot data")
                        .0
                };
                size_of_val(s.ray_volume.as_slice())
                    + s.ray_grid.as_ref().map_or(0, |g| {
                        size_of_val(g.grid.as_ref())
                            + size_of_val(g.grid.samples.as_ref())
                            + retained(&g.source)
                    })
                    + s.landscape.as_ref().map_or(0, |t| {
                        size_of_val(t.as_ref())
                            + size_of_val(t.blocks.as_slice())
                            + size_of_val(t.trees.as_slice())
                            + size_of_val(t.strands.as_ref())
                            + t.strand_ids.as_deref().map_or(0, size_of_val)
                            + t.strand_source.as_deref().map_or(0, retained)
                            + size_of_val(t.strand_instances.as_slice())
                            + t.strand_instances
                                .iter()
                                .map(|batch| {
                                    size_of_val(batch.segments.as_ref())
                                        + size_of_val(batch.transforms.as_ref())
                                        + size_of_val(batch.tints.as_ref())
                                })
                                .sum::<usize>()
                            + size_of_val(t.decoders.as_ref())
                    })
                    + std::mem::size_of_val(s.series.as_slice())
                    + s.series
                        .iter()
                        .map(|x| {
                            std::mem::size_of_val(x.points.as_slice())
                                + std::mem::size_of_val(x.instances.as_slice())
                                + std::mem::size_of_val(x.instance_colors.as_slice())
                                + x.attributes.as_deref().map_or(0, |v| {
                                    crate::value_budget::measure(
                                        v,
                                        crate::dataframe::MAX_PLAN_DEPTH,
                                    )
                                    .expect("validated series attributes")
                                    .0
                                })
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

pub fn planar_uvs(vertices: &[[f32; 3]]) -> Vec<[f32; 2]> {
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
