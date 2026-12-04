use super::*;
use crate::code::values::NativeCost;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Op {
    Camera,
    Project,
    Path,
    Scatter,
    SurfaceGrid,
    Spatial(crate::math::spatial::Op),
    ToPlane,
    FromPlane,
    FromPolar,
    ToPolar,
    ToWorld,
    FromWorld,
}

impl Op {
    pub const ALL: [Self; 5] = [
        Self::Camera,
        Self::Project,
        Self::Path,
        Self::Scatter,
        Self::SurfaceGrid,
    ];

    pub fn from_method(name: &str) -> Option<Self> {
        Some(match name {
            "Axes.c2p" | "Axes.coords_to_point" | "Axes.n2p" => Self::ToPlane,
            "Axes.p2c" | "Axes.point_to_coords" | "Axes.p2n" => Self::FromPlane,
            "Axes.polar_to_point" => Self::FromPolar,
            "Axes.point_to_polar" => Self::ToPolar,
            "ThreeDAxes.coords_to_point" | "ThreeDAxes.c2p" => Self::ToWorld,
            "ThreeDAxes.point_to_coords" | "ThreeDAxes.p2c" => Self::FromWorld,
            _ => return None,
        })
    }

    pub fn declaration(self) -> (&'static str, &'static str) {
        match self {
            Self::Spatial(op) => op.declaration(),
            Self::Camera => (
                "Camera3D",
                "Set a plot camera's orbit angles, target, zoom and projection.",
            ),
            Self::Project => (
                "project3d",
                "Project a world point through a Camera3D for an overlay.",
            ),
            Self::Path => ("Path3D", "Connect world points as a 3D line series."),
            Self::Scatter => ("Scatter3D", "Draw markers at world points."),
            Self::SurfaceGrid => (
                "SurfaceGrid",
                "Draw a surface from a rectangular grid of world points.",
            ),
            Self::ToPlane => ("Axes.c2p", "Convert data coordinates to plot positions."),
            Self::FromPlane => ("Axes.p2c", "Convert plot positions to data coordinates."),
            Self::FromPolar => (
                "Axes.polar_to_point",
                "Convert polar coordinates to plot positions.",
            ),
            Self::ToPolar => (
                "Axes.point_to_polar",
                "Convert plot positions to polar coordinates.",
            ),
            Self::ToWorld => (
                "ThreeDAxes.c2p",
                "Convert data coordinates to world positions.",
            ),
            Self::FromWorld => (
                "ThreeDAxes.p2c",
                "Convert world positions to data coordinates.",
            ),
        }
    }

    pub fn signature(self) -> (Vec<(&'static str, Type, bool)>, Type) {
        match self {
            Self::Spatial(op) => op.signature(),
            Self::Camera => (Camera::parameters(), Camera::ty()),
            Self::Project => (
                vec![
                    ("point", vector_type(LEN, 3), true),
                    ("camera", Camera::ty(), false),
                    ("depth", NUM, false),
                ],
                vector_type(LEN, 2),
            ),
            Self::ToPlane
            | Self::FromPlane
            | Self::FromPolar
            | Self::ToPolar
            | Self::ToWorld
            | Self::FromWorld => {
                let spatial = matches!(self, Self::ToWorld | Self::FromWorld);
                let size = if spatial { 3 } else { 2 };
                let inverse = matches!(self, Self::FromPlane | Self::ToPolar | Self::FromWorld);
                let (input, output) = if inverse { (LEN, NUM) } else { (NUM, LEN) };
                (
                    vec![
                        ("axes", coordinates::axes_type(spatial), true),
                        ("point", vector_type(input, size), true),
                    ],
                    vector_type(output, size),
                )
            }
            Self::Path | Self::Scatter => {
                let size = if self == Self::Path {
                    "stroke_width"
                } else {
                    "radius"
                };
                (
                    vec![
                        ("points", points_type(3, Unit::Length), true),
                        (size, LEN, false),
                        ("fill", Paint::ty(), false),
                    ],
                    Series::ty(),
                )
            }
            Self::SurfaceGrid => (
                vec![
                    ("points", points_type(3, Unit::Length), true),
                    ("columns", NUM, true),
                    ("fill", Paint::ty(), false),
                    ("alternate_fill", Paint::ty(), false),
                ],
                Series::ty(),
            ),
        }
    }

    pub fn evaluate(
        self,
        args: &OrdMap<String, Value>,
        mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
    ) -> Result<Value, String> {
        let required = |name| args.get(name).ok_or_else(|| format!("missing {name}"));
        match self {
            Self::Spatial(op) => op.evaluate(args, reserve),
            Self::Camera => Camera::read(args)?.value(),
            Self::Project => {
                let camera = camera(args.get("camera"))?;
                let [x, y, z] = read_vector(required("point")?, Unit::Length)?;
                let depth = args
                    .get("depth")
                    .map(|value| crate::math::to_f64(value.number()?.value))
                    .transpose()?
                    .unwrap_or_else(Scene::full_depth);
                super::output_vector(
                    camera.project([x, y, z * Scene::depth(depth)?])?.into(),
                    Unit::Length,
                )
            }
            Self::ToPlane
            | Self::FromPlane
            | Self::FromPolar
            | Self::ToPolar
            | Self::ToWorld
            | Self::FromWorld => {
                let Value::Record(settings) = required("axes")? else {
                    return Err("expected plot axes".into());
                };
                let point = required("point")?;
                let inverse = matches!(self, Self::FromPlane | Self::ToPolar | Self::FromWorld);
                let (input, output) = if inverse {
                    (Unit::Length, Unit::Number)
                } else {
                    (Unit::Number, Unit::Length)
                };
                let transform = |axis: Axis, value| {
                    if inverse {
                        axis.value(value)
                    } else {
                        axis.coordinate(value)
                    }
                };
                if matches!(self, Self::ToWorld | Self::FromWorld) {
                    let [x, y, z] = read_vector(point, input)?;
                    let result = vec![
                        transform(coordinates::axis(settings, "x", [-3., 3.], 220., 1.)?, x)?,
                        transform(coordinates::axis(settings, "y", [-3., 3.], 220., 1.)?, y)?,
                        transform(coordinates::axis(settings, "z", [-3., 3.], 180., 1.)?, z)?,
                    ];
                    return super::output_vector(result, output);
                }
                let point = read_vector(point, input)?;
                let [x, y] = if self == Self::FromPolar {
                    coordinates::polar(point[0], point[1])
                } else {
                    point
                };
                let result = [
                    transform(coordinates::axis(settings, "x", [-5., 5.], 320., 1.)?, x)?,
                    transform(coordinates::axis(settings, "y", [-3., 3.], 180., -1.)?, y)?,
                ];
                let result = if self == Self::ToPolar {
                    coordinates::to_polar(result)
                } else {
                    result
                };
                super::output_vector(result.into(), output)
            }
            Self::Path | Self::Scatter | Self::SurfaceGrid => {
                let points = required("points")?;
                let count = points.list()?.len();
                if count > MAX_POINTS {
                    return Err(format!("plot point count exceeds {MAX_POINTS}"));
                }
                reserve(NativeCost {
                    work: count,
                    bytes: 0,
                    output_bytes: count.saturating_mul(std::mem::size_of::<Value>() * 4),
                })?;
                let (kind, columns) = match self {
                    Self::Path => ("path", 0),
                    Self::Scatter => ("points", 0),
                    Self::SurfaceGrid => {
                        let columns = required("columns")?.number()?.usize()?;
                        if columns < 2
                            || count < columns.saturating_mul(2)
                            || !count.is_multiple_of(columns)
                        {
                            return Err("SurfaceGrid requires a rectangular grid with at least two rows and two columns".into());
                        }
                        ("surface", columns)
                    }
                    _ => unreachable!(),
                };
                series_value(kind, points.clone(), columns, args)
            }
        }
    }
}

pub fn camera(value: Option<&Value>) -> Result<Camera, String> {
    match value {
        Some(Value::Record(fields)) => Camera::read(fields),
        Some(_) => Err("expected Camera3D".into()),
        None => Camera::read(&OrdMap::new()),
    }
}

pub fn series_value(
    kind: &str,
    points: Value,
    columns: usize,
    args: &OrdMap<String, Value>,
) -> Result<Value, String> {
    let length = |key, default| {
        let number = args
            .get(key)
            .map(Value::number)
            .transpose()?
            .unwrap_or(Number {
                value: Fraction::from(default),
                unit: Unit::Length,
            });
        if number.value <= Fraction::from(0) {
            Err(format!("{key} must be positive"))
        } else {
            Ok(Value::Number(number))
        }
    };
    Ok(Value::Record(OrdMap::from_iter([
        ("kind".to_owned(), Value::String(kind.into())),
        ("points".to_owned(), points),
        (
            "lit".to_owned(),
            args.get("lit").cloned().unwrap_or(Value::Bool(false)),
        ),
        (
            "triangles".to_owned(),
            args.get("triangles")
                .cloned()
                .unwrap_or_else(|| Value::List(Vec::new().into())),
        ),
        (
            "columns".to_owned(),
            Value::Number(Number {
                value: Fraction::from(columns as u64),
                unit: Unit::Number,
            }),
        ),
        ("width".to_owned(), length("stroke_width", 2u64)?),
        ("radius".to_owned(), length("radius", 3u64)?),
        (
            "fill".to_owned(),
            args.get("fill")
                .cloned()
                .map_or_else(|| crate::Color::parse("blue3").map(Value::Color), Ok)?,
        ),
        (
            "alternate_fill".to_owned(),
            args.get("alternate_fill")
                .cloned()
                .map_or(Value::None, |paint| Value::Some(Arc::new(paint))),
        ),
    ])))
}
