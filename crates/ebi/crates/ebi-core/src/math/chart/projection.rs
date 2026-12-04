//! Project plot primitives into the same native geometry used by other Ebi elements.
pub mod native;
use super::{
    coordinates::{self, Axis},
    plot::MAX_POINTS,
};
use crate::{
    Element, Fraction, Geometry, HorizontalTransform, Layout, ListLength, Number, Paint, Reveal,
    Type, Unit, Value, Vec2,
};
use glam::DVec3;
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
                    value: crate::math::from_f64(value)?,
                    unit,
                }),
            ))
        })
        .collect::<Result<_, String>>()?;
        fields.insert("perspective".into(), Value::Bool(self.perspective));
        fields.insert(
            "target".into(),
            Value::from_vector(self.target.into(), Unit::Length)?,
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

    fn project(&self, point: DVec3) -> [f64; 2] {
        let scale = if self.camera.perspective {
            self.camera.focal_distance / (self.camera.focal_distance - point.z)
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
                    Type::string_choices(["path", "points", "surface", "vectors"]),
                ),
                ("points", points_type(3, Unit::Length)),
                ("columns", NUM),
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
        match kind {
            "path" | "points" => {}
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

    fn primitives(&self) -> Vec<([usize; 4], usize, bool)> {
        match self.kind.as_str() {
            "path" => (1..self.points.len())
                .map(|i| ([i - 1, i, 0, 0], 2, false))
                .collect(),
            "points" => (0..self.points.len())
                .map(|i| ([i, 0, 0, 0], 1, false))
                .collect(),
            "vectors" => (0..self.points.len())
                .step_by(2)
                .map(|i| ([i, i + 1, 0, 0], 2, false))
                .collect(),
            "surface" => {
                let rows = self.points.len() / self.columns;
                (0..rows - 1)
                    .flat_map(|row| {
                        (0..self.columns - 1).map(move |column| {
                            let i = row * self.columns + column;
                            (
                                [i, i + 1, i + 1 + self.columns, i + self.columns],
                                4,
                                (row + column) % 2 != 0,
                            )
                        })
                    })
                    .collect()
            }
            _ => unreachable!("validated plot series"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    pub camera: Camera,
    pub series: Arc<Vec<Series>>,
    pub limit: usize,
}

impl Scene {
    pub fn read_series(value: &Value, limit: usize) -> Result<Arc<Vec<Series>>, String> {
        let rows = value.list()?;
        check_elements(rows.len(), limit)?;
        let mut series = Vec::new();
        let mut count = 0usize;
        for row in rows {
            let next = Series::read(row)?;
            count = count.saturating_add(next.points.len());
            check_elements(count, limit)?;
            series.push(next);
        }
        Ok(Arc::new(series))
    }

    pub fn children(&self, root: &Element) -> Result<Vector<Element>, String> {
        let view = self.camera.view();
        let mut children = Vec::new();
        for (label, series) in self.series.iter().enumerate() {
            for (index, (indices, count, alternate)) in series.primitives().into_iter().enumerate()
            {
                let mut visible: Vec<_> = indices[..count]
                    .iter()
                    .map(|&i| view.transform(series.points[i]))
                    .collect();
                view.clip(&mut visible, count > 2);
                if visible.len() < count.min(3) {
                    continue;
                }
                let depth = visible.iter().map(|p| p.z).sum::<f64>() / visible.len() as f64;
                let projected = visible
                    .iter()
                    .map(|&p| checked_projection(view.project(p)))
                    .collect::<Result<Vec<_>, _>>()?;
                let fill = if alternate {
                    series.back.as_ref().unwrap_or(&series.paint)
                } else {
                    &series.paint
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
                children.push((
                    depth,
                    child(
                        root,
                        format!("series/{label}/{index}"),
                        geometry,
                        at,
                        fill.clone(),
                    )?,
                ));
            }
        }
        children.sort_by(|(a, _), (b, _)| a.total_cmp(b));
        Ok(children.into_iter().map(|(_, child)| child).collect())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Plot {
    Plane(Box<Plane>),
    Scene(Scene),
}

impl Plot {
    pub fn update(root: &mut Element, plot: Self) -> Result<(), String> {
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
    pub fn property_type(property: crate::scene::Property) -> Type {
        use crate::scene::Property::*;
        match property {
            PlotCamera => Camera::ty(),
            PlotSeries => list_type(Series::ty()),
            PlotPoints => points_type(2, Unit::Number),
            PlotPaint => Paint::ty(),
            PlotRadius | PlotStrokeWidth => LEN,
            _ => unreachable!("plot property"),
        }
    }

    pub fn property(root: &Element, property: crate::scene::Property) -> Result<Value, String> {
        use crate::scene::Property::*;
        let plot = root.layout.plot.as_deref();
        match (plot, property) {
            (Some(Self::Scene(scene)), PlotCamera) => scene.camera.value(),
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
        use crate::scene::Property::*;
        let mut plot = root
            .layout
            .plot
            .as_deref()
            .cloned()
            .ok_or("plot property requires projected geometry")?;
        match (&mut plot, property) {
            (Self::Scene(scene), PlotCamera) => {
                let Value::Record(fields) = value else {
                    return Err("camera requires Camera3D".into());
                };
                scene.camera = Camera::read(&fields)?;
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
            _ => return Err(format!("{} does not have property {property:?}", root.id)),
        }
        if root.layout.plot.as_deref() != Some(&plot) {
            Self::update(root, plot)?;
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
                        .map(|series| std::mem::size_of_val(series.points.as_slice()))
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
            .map(|point| {
                let values = point
                    .iter()
                    .map(|&value| {
                        Ok(Value::Number(Number {
                            value: crate::math::functions::approximate(value)?,
                            unit,
                        }))
                    })
                    .collect::<Result<Vec<_>, String>>()?;
                Ok(Value::List(values.into()))
            })
            .collect::<Result<Vec<_>, String>>()?
            .into(),
    ))
}
