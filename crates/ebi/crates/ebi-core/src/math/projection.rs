//! Project plot primitives into the same native geometry used by other Ebi elements.
pub mod native;
use super::chart::{
    coordinates::{self, Axis},
    plot::MAX_POINTS,
};
use crate::{
    Element, Fraction, Geometry, HorizontalTransform, Layout, ListLength, Number, Paint, Reveal,
    Type, Unit, Value, Vec2,
};
use glam::{DVec2, DVec3};
use imbl::{OrdMap, Vector};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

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
                    Geometry::Polyline {
                        points: Arc::new(path.into_iter().map(point).collect()),
                        width: self.width,
                    },
                    [0.; 2],
                    self.paint.clone(),
                )?);
            }
        }
        if self.dots {
            for (i, &position) in points.iter().enumerate() {
                if position
                    .iter()
                    .zip(bounds)
                    .all(|(&value, [low, high])| (low..=high).contains(&value))
                {
                    children.push_back(child(
                        root,
                        format!("point/{i}"),
                        Geometry::Circle {
                            radius: self.radius,
                        },
                        position,
                        self.paint.clone(),
                    )?);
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

fn child(
    root: &Element,
    key: String,
    geometry: Geometry,
    position: [f64; 2],
    fill: Paint,
) -> Result<Element, String> {
    let mut element = Element {
        id: format!("{}/{key}", root.id),
        geometry: Arc::new(geometry),
        position: point([0.; 2]),
        rotation: Fraction::from(0),
        scale: Fraction::from(1),
        opacity: Fraction::from(1),
        fill,
        stroke: None,
        reveal: Reveal::default(),
        horizontal: HorizontalTransform::default(),
        layout: Layout::default(),
    };
    let bounds = crate::verify::bounds(&element)?;
    element.layout.position_offset =
        std::array::from_fn(|axis| bounds.min.values[axis] / 2. + bounds.max.values[axis] / 2.);
    element.position = point(position);
    Ok(element)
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
        checked_projection(view.project(view_point))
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
        let point = DVec3::from_array(point) - DVec3::from_array(self.camera.target);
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

    fn clip(&self, points: &mut Vec<DVec3>, closed: bool) {
        if !self.camera.perspective {
            return;
        }
        let near = self.near();
        let original = std::mem::take(points);
        if closed {
            let mut a = *original.last().expect("face has at least three vertices");
            for b in original {
                if (a.z <= near) != (b.z <= near) {
                    points.push(a.lerp(b, (near - a.z) / (b.z - a.z)));
                }
                if b.z <= near {
                    points.push(b);
                }
                a = b;
            }
        } else if let [a, b] = original.as_slice() {
            match (a.z <= near, b.z <= near) {
                (true, true) => points.extend([*a, *b]),
                (true, false) => points.extend([*a, a.lerp(*b, (near - a.z) / (b.z - a.z))]),
                (false, true) => points.extend([a.lerp(*b, (near - a.z) / (b.z - a.z)), *b]),
                (false, false) => {}
            }
        } else if original[0].z <= near {
            points.extend(original);
        }
    }
}

fn checked_projection(point: [f64; 2]) -> Result<[f64; 2], String> {
    if point
        .iter()
        .all(|x| x.is_finite() && x.abs() <= f64::from(f32::MAX))
    {
        Ok(point)
    } else {
        Err("camera projection produces coordinates outside the rendering range".into())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Series {
    kind: String,
    points: Vec<[f64; 3]>,
    columns: usize,
    #[serde(default)]
    triangles: Vec<[usize; 3]>,
    #[serde(default)]
    lit: bool,
    width: Fraction,
    radius: Fraction,
    paint: Paint,
    back: Option<Paint>,
}

impl Series {
    pub fn ty() -> Type {
        Type::Record(
            [
                (
                    "kind",
                    Type::string_choices(["path", "points", "surface", "vectors", "mesh"]),
                ),
                ("points", points_type(3, Unit::Length)),
                ("columns", NUM),
                ("triangles", list_type(vector_type(NUM, 3))),
                ("lit", Type::Bool),
                ("width", LEN),
                ("radius", LEN),
                ("fill", Paint::ty()),
                ("alternate_fill", Type::Option(Box::new(Paint::ty()))),
            ]
            .into_iter()
            .map(|(key, ty)| (key.to_owned(), ty))
            .collect(),
        )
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
        match kind {
            "path" | "points" => {}
            "mesh" if !triangles.is_empty() => {}
            "vectors" if points.len() % 2 == 0 => {}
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
        Ok(Self {
            kind: kind.to_owned(),
            points,
            columns,
            triangles,
            lit: fields
                .get("lit")
                .map(Value::boolean)
                .transpose()?
                .unwrap_or(false),
            width,
            radius,
            paint: Paint::from_value(get("fill")?)?,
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
            .flat_map(|(a, b)| [self.points[a], self.points[b]])
            .collect())
    }

    fn primitive_count(&self) -> usize {
        match self.kind.as_str() {
            "path" => self.points.len().saturating_sub(1),
            "points" => self.points.len(),
            "vectors" => self.points.len() / 2,
            "mesh" => self.triangles.len(),
            "surface" => (self.points.len() / self.columns - 1) * (self.columns - 1),
            _ => 0,
        }
    }

    fn projected_count(&self) -> usize {
        self.primitive_count() * if self.kind == "surface" { 2 } else { 1 }
    }

    fn primitives(&self) -> impl Iterator<Item = ([usize; 4], usize, bool)> + '_ {
        (0..self.primitive_count()).map(|index| match self.kind.as_str() {
            "path" => ([index, index + 1, 0, 0], 2, false),
            "points" => ([index, 0, 0, 0], 1, false),
            "vectors" => ([index * 2, index * 2 + 1, 0, 0], 2, false),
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
            count = count.saturating_add(next.points.len().max(next.projected_count()));
            check_elements(count, limit)?;
            series.push(next);
        }
        Ok(Arc::new(series))
    }

    pub fn children(&self, root: &Element) -> Result<Vector<Element>, String> {
        check_elements(
            self.series.iter().map(Series::projected_count).sum(),
            self.limit,
        )?;
        let view = self.camera.view();
        let points: Vec<Vec<DVec3>> = self
            .series
            .iter()
            .map(|series| {
                series
                    .points
                    .iter()
                    .map(|&[x, y, z]| view.transform([x, y, z * self.depth]))
                    .collect()
            })
            .collect();
        let mut distances = points.iter().flatten().map(|p| {
            view.closeness(if self.camera.perspective {
                p.z.min(view.near())
            } else {
                p.z
            })
        });
        let Some(first) = distances.next() else {
            return Ok(Vector::new());
        };
        let (far, near) =
            distances.fold((first, first), |(far, near), z| (far.min(z), near.max(z)));
        let weight_z = if self.camera.perspective {
            -1. / self.camera.focal_distance
        } else {
            0.
        };
        let clip_depth = if near == far {
            [0.5 * weight_z, 0.5]
        } else if self.camera.perspective {
            [near * weight_z / (near - far), (near - 1.) / (near - far)]
        } else {
            [-1. / (near - far), near / (near - far)]
        };
        let depth = |z| {
            if near == far {
                0.5
            } else {
                (near - view.closeness(z)) / (near - far)
            }
        };
        let mut children = Vector::new();
        for (label, (series, points)) in self.series.iter().zip(points).enumerate() {
            for (index, (indices, count, alternate)) in series.primitives().enumerate() {
                let fill = if alternate {
                    series.back.as_ref().unwrap_or(&series.paint)
                } else {
                    &series.paint
                };
                // Triangulate the original face before clipping. Nonplanar quads
                // can have a different depth plane on each side of the diagonal.
                let triangles = [
                    [indices[0], indices[1], indices[2]],
                    [indices[0], indices[2], indices[3]],
                ];
                let source = if count == 4 {
                    triangles.as_slice()
                } else {
                    &triangles[..1]
                };
                for (part, triangle) in source.iter().enumerate() {
                    let mut visible: Vec<_> = triangle[..count.min(3)]
                        .iter()
                        .map(|&i| points[i])
                        .collect();
                    view.clip(&mut visible, count > 2);
                    if visible.len() < count.min(3) {
                        continue;
                    }
                    let projected = visible
                        .iter()
                        .map(|&p| checked_projection(view.project(p)))
                        .collect::<Result<Vec<_>, _>>()?;
                    let depths: Vec<_> = visible.iter().map(|p| depth(p.z)).collect();
                    let Some(depth_plane) = depth_plane(&projected, &depths) else {
                        continue;
                    };
                    let (geometry, at) = match count {
                        1 => (
                            Geometry::Circle {
                                radius: series.radius,
                            },
                            projected[0],
                        ),
                        2 => (
                            Geometry::Polyline {
                                points: Arc::new(projected.into_iter().map(point).collect()),
                                width: series.width,
                            },
                            [0.; 2],
                        ),
                        _ => (
                            Geometry::Polygon {
                                points: Arc::new(projected.into_iter().map(point).collect()),
                            },
                            [0.; 2],
                        ),
                    };
                    let key = if part == 0 {
                        format!("series/{label}/{index}")
                    } else {
                        format!("series/{label}/{index}/{part}")
                    };
                    let mut element = child(root, key, geometry, at, fill.clone())?;
                    element.layout.spatial_depth = Some(depth_plane);
                    if count > 2 {
                        let positions: Vec<_> = visible
                            .iter()
                            .map(|position| position.as_vec3().to_array())
                            .collect();
                        let face = crate::math::spatial::Face {
                            positions,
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
                            let [a, b, c] = triangle.map(|i| points[i]);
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
            PlotSeries => list_type(Series::ty()),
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
            ("lit".to_owned(), Value::Bool(self.lit)),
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

fn output_vector(values: Vec<f64>, unit: Unit) -> Result<Value, String> {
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
