use super::*;
use crate::code::values::NativeCost;
use crate::{args::Args, math::view::Camera as Camera2D};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Op {
    Camera2D,
    Project2D,
    Unproject2D,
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
    Arrow,
    Flash,
    PathPoint,
}

impl Op {
    pub const ALL: [Self; 11] = [
        Self::Camera2D,
        Self::Project2D,
        Self::Unproject2D,
        Self::Camera,
        Self::Project,
        Self::Path,
        Self::Scatter,
        Self::SurfaceGrid,
        Self::Arrow,
        Self::Flash,
        Self::PathPoint,
    ];

    pub const AXIS_METHODS: &'static [(&'static str, Self)] = &[
        ("Axes.c2p", Self::ToPlane),
        ("Axes.coords_to_point", Self::ToPlane),
        ("Axes.n2p", Self::ToPlane),
        ("Axes.p2c", Self::FromPlane),
        ("Axes.point_to_coords", Self::FromPlane),
        ("Axes.p2n", Self::FromPlane),
        ("Axes.polar_to_point", Self::FromPolar),
        ("Axes.point_to_polar", Self::ToPolar),
        ("ThreeDAxes.coords_to_point", Self::ToWorld),
        ("ThreeDAxes.c2p", Self::ToWorld),
        ("ThreeDAxes.point_to_coords", Self::FromWorld),
        ("ThreeDAxes.p2c", Self::FromWorld),
    ];

    pub fn from_method(name: &str) -> Option<Self> {
        Self::AXIS_METHODS
            .iter()
            .find_map(|&(candidate, op)| (candidate == name).then_some(op))
    }

    pub fn declaration(self) -> (&'static str, &'static str) {
        match self {
            Self::Spatial(op) => op.declaration(),
            Self::Camera2D => (
                "Camera2D",
                "Set the center target, zoom and rotation of a 2D view.",
            ),
            Self::Project2D => (
                "project2d",
                "Project a world point to a position relative to the center of a 2D view.",
            ),
            Self::Unproject2D => (
                "unproject2d",
                "Undo 2D camera projection on a view-centered position.",
            ),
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
            Self::Arrow => (
                "Arrow3D",
                "Draw a depth-tested arrow between two world points.",
            ),
            Self::Flash => (
                "StreamlineFlash",
                "Move a highlighted interval along a 3D path.",
            ),
            Self::PathPoint => ("point_on_path3d", "Sample a world point along a 3D path."),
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

    fn axis_mode(self) -> Option<(bool, bool)> {
        match self {
            Self::ToPlane | Self::FromPolar => Some((false, false)),
            Self::FromPlane | Self::ToPolar => Some((false, true)),
            Self::ToWorld => Some((true, false)),
            Self::FromWorld => Some((true, true)),
            _ => None,
        }
    }

    pub fn signature(self) -> (Vec<(&'static str, Type, bool)>, Type) {
        if let Some((spatial, inverse)) = self.axis_mode() {
            let size = if spatial { 3 } else { 2 };
            let (i, o) = if inverse { (LEN, NUM) } else { (NUM, LEN) };
            let params = vec![
                ("axes", coordinates::axes_type(spatial), true),
                ("point", Type::vec(i, size), true),
            ];
            return (params, Type::vec(o, size));
        }
        let (pt3, pts3, paint) = (Type::vec(LEN, 3), points_type(3, Unit::Length), Paint::ty());
        let (path_in, out) = (Series::input_type(), Series::ty());
        match self {
            Self::Spatial(op) => op.signature(),
            Self::Camera2D => (Camera2D::parameters(), Camera2D::ty()),
            Self::Project2D | Self::Unproject2D => (
                vec![
                    ("point", Type::vec(LEN, 2), true),
                    ("camera", Camera2D::ty(), true),
                ],
                Type::vec(LEN, 2),
            ),
            Self::Camera => (Camera::parameters(), Camera::ty()),
            Self::Project => (
                vec![
                    ("point", pt3, true),
                    ("camera", Camera::ty(), false),
                    ("depth", NUM, false),
                ],
                Type::vec(LEN, 2),
            ),
            Self::Path | Self::Scatter => (
                vec![
                    ("points", pts3, true),
                    (
                        if self == Self::Path {
                            "stroke_width"
                        } else {
                            "radius"
                        },
                        LEN,
                        false,
                    ),
                    ("fill", paint, false),
                ],
                out,
            ),
            Self::Arrow => (
                vec![
                    ("start", pt3.clone(), true),
                    ("end", pt3, true),
                    ("stroke_width", LEN, false),
                    ("fill", paint, false),
                ],
                out,
            ),
            Self::Flash => (
                vec![
                    ("path", path_in, true),
                    ("progress", NUM, true),
                    ("span", NUM, false),
                    ("stroke_width", LEN, false),
                    ("fill", paint, false),
                ],
                out,
            ),
            Self::PathPoint => (vec![("path", path_in, true), ("progress", NUM, true)], pt3),
            Self::SurfaceGrid => (
                vec![
                    ("points", pts3, true),
                    ("columns", NUM, true),
                    ("fill", paint.clone(), false),
                    ("alternate_fill", paint, false),
                ],
                out,
            ),
            _ => unreachable!(),
        }
    }

    pub fn evaluate(
        self,
        args: &OrdMap<String, Value>,
        mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
    ) -> Result<Value, String> {
        let a = Args::new(args);
        if let Some((spatial, inverse)) = self.axis_mode() {
            return self.eval_axis(a, spatial, inverse);
        }
        match self {
            Self::Spatial(op) => op.evaluate(args, reserve),
            Self::Camera2D => Camera2D::read(a)?.value(),
            Self::Project2D | Self::Unproject2D => {
                Camera2D::read(Args::new(a.req("camera")?.fields()?))?.project(
                    read_vector(a.req("point")?, Unit::Length)?,
                    self == Self::Unproject2D,
                )
            }
            Self::Camera => Camera::read(args)?.value(),
            Self::Project => {
                let cam = camera(a.get("camera"))?;
                let [x, y, z] = read_vector(a.req("point")?, Unit::Length)?;
                let depth = Scene::depth(a.f64_or("depth", Scene::full_depth())?)?;
                projected_point(cam.project([x, y, z * depth])?)
            }
            Self::Arrow => {
                let (start, end) = (a.req("start")?, a.req("end")?);
                if read_vector::<3>(start, Unit::Length)? == read_vector::<3>(end, Unit::Length)? {
                    return Err("Arrow3D requires distinct endpoints".into());
                }
                series_value(
                    "arrows",
                    Value::List(vec![start.clone(), end.clone()].into()),
                    0,
                    args,
                )
            }
            Self::Flash | Self::PathPoint => self.eval_path(a, &mut reserve),
            Self::Path | Self::Scatter | Self::SurfaceGrid => {
                let points = a.req("points")?;
                let count = points.list()?.len();
                if count > MAX_POINTS {
                    return Err(format!("plot point count exceeds {MAX_POINTS}"));
                }
                reserve(point_cost(count))?;
                let (kind, cols) = match self {
                    Self::Path => ("path", 0),
                    Self::Scatter => ("points", 0),
                    Self::SurfaceGrid => {
                        let cols = a.usize("columns")?;
                        if cols < 2 || count < cols.saturating_mul(2) || !count.is_multiple_of(cols)
                        {
                            return Err("SurfaceGrid requires a rectangular grid with at least two rows and two columns".into());
                        }
                        ("surface", cols)
                    }
                    _ => unreachable!(),
                };
                series_value(kind, points.clone(), cols, args)
            }
            _ => unreachable!(),
        }
    }

    fn eval_axis(self, a: Args<'_>, spatial: bool, inverse: bool) -> Result<Value, String> {
        let settings = a
            .fields("axes")
            .map_err(|_| "expected plot axes".to_owned())?;
        let (input, output) = if inverse {
            (Unit::Length, Unit::Number)
        } else {
            (Unit::Number, Unit::Length)
        };
        let specs: &[(&str, [f64; 2], f64, f64)] = if spatial {
            &coordinates::SPECS_3D
        } else {
            &coordinates::SPECS_2D
        };
        let (mut coords, actual) = a.req("point")?.vector()?;
        if actual != input || coords.iter().any(|v| !v.is_finite()) {
            return Err(format!("plot expects finite coordinates of type {input:?}"));
        }
        if coords.len() != specs.len() {
            return Err(format!("plot expects {} coordinates", specs.len()));
        }
        if self == Self::FromPolar {
            coords = coordinates::polar(coords[0], coords[1]).to_vec();
        }
        let mut result = Vec::with_capacity(specs.len());
        for (&(name, range, span, sign), value) in specs.iter().zip(coords) {
            let axis = coordinates::axis(settings, name, range, span, sign)?;
            result.push(if inverse {
                axis.value(value)?
            } else {
                axis.coordinate(value)?
            });
        }
        if self == Self::ToPolar {
            result = coordinates::to_polar([result[0], result[1]]).to_vec();
        }
        output_vector(result, output)
    }

    fn eval_path(
        self,
        a: Args<'_>,
        reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
    ) -> Result<Value, String> {
        let fields = a
            .fields("path")
            .map_err(|_| "expected a 3D path".to_owned())?;
        if !matches!(
            fields.get("kind").map(Value::string).transpose()?,
            Some("path" | "streamline")
        ) {
            return Err("expected a 3D path".into());
        }
        let points = fields
            .get("points")
            .ok_or("3D path is missing its points")?
            .list()?;
        let (progress, last) = (a.f64("progress")?, points.len().saturating_sub(1) as f64);
        let sample = |pos: f64| {
            let i = pos.floor() as usize;
            let pt = points.get(i).ok_or("3D path has no points")?;
            if pos.fract() == 0. {
                return Ok(pt.clone());
            }
            let p0 = DVec3::from_array(read_vector(pt, Unit::Length)?);
            let p1 = DVec3::from_array(read_vector(&points[i + 1], Unit::Length)?);
            output_vector(p0.lerp(p1, pos.fract()).to_array(), Unit::Length)
        };
        if self == Self::PathPoint {
            return sample(progress.clamp(0., 1.) * last);
        }
        let span = a.f64_or("span", 0.12)?;
        if !(0. < span && span <= 1.) {
            return Err("StreamlineFlash span must be greater than 0 and at most 1".into());
        }
        let head = progress * (1. + span);
        let (start, end) = ((head - span).max(0.) * last, head.min(1.) * last);
        let count = if start < end {
            end.ceil() as usize - start.floor() as usize + 1
        } else {
            0
        };
        reserve(point_cost(count))?;
        let mut visible = Vec::with_capacity(count);
        if count > 0 {
            visible.push(sample(start)?);
            let lo = start.floor() as usize + 1;
            visible.extend(
                points
                    .iter()
                    .skip(lo)
                    .take(end.ceil() as usize - lo)
                    .cloned(),
            );
            visible.push(sample(end)?);
        }
        let mut fields = fields.clone();
        fields.insert("points".into(), Value::List(visible.into()));
        fields
            .entry("normals".into())
            .or_insert_with(|| Value::List(Vec::new().into()));
        if let Some(fill) = a.get("fill") {
            fields.insert("fill".into(), fill.clone());
        }
        if let Some(width) = a.get("stroke_width") {
            if width.number()?.value <= Fraction::from(0) {
                return Err("stroke_width must be positive".into());
            }
            fields.insert("width".into(), width.clone());
        }
        Ok(Value::Record(fields))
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
        let n = args
            .get(key)
            .map(Value::number)
            .transpose()?
            .unwrap_or(Number {
                value: Fraction::from(default),
                unit: Unit::Length,
            });
        if n.value <= Fraction::from(0) {
            Err(format!("{key} must be positive"))
        } else {
            Ok(Value::Number(n))
        }
    };
    let opt = |k| Value::opt(args.get(k).cloned());
    let list = |k| {
        args.get(k)
            .cloned()
            .unwrap_or_else(|| Value::List(Vec::new().into()))
    };
    let flag = |k| args.get(k).cloned().unwrap_or(Value::Bool(false));
    let fill = args.get("fill").cloned().map_or_else(
        || {
            crate::Color::parse(if args.contains_key("texture") {
                "white"
            } else {
                "blue3"
            })
            .map(Value::Color)
        },
        Ok,
    )?;
    Ok(Value::record([
        ("vertex_shader", opt("vertex")),
        ("fragment_shader", opt("fragment")),
        ("generator", opt("generator")),
        ("model_3d", opt("model_3d")),
        ("pose_3d", opt("pose_3d")),
        ("dual_quat", flag("dual_quat")),
        ("model", mesh_shader::model_value(&mesh_shader::IDENTITY)?),
        ("attributes", list("attributes")),
        ("instance_models", list("instance_models")),
        ("instance_colors", list("instance_colors")),
        ("kind", Value::String(kind.into())),
        ("points", points),
        ("normals", list("normals")),
        ("uvs", list("uvs")),
        ("texture", opt("texture")),
        ("ray_triplanar", opt("ray_triplanar")),
        ("ray_grain", opt("ray_grain")),
        ("ray_pbr", flag("ray_pbr")),
        (
            "ray_subsurface",
            args.get("ray_subsurface")
                .cloned()
                .unwrap_or_else(|| Value::length(Fraction::from(0))),
        ),
        (
            "ray_ior",
            args.get("ray_ior")
                .cloned()
                .unwrap_or_else(|| Value::scalar(0u64)),
        ),
        (
            "ray_transmission",
            args.get("ray_transmission")
                .cloned()
                .unwrap_or_else(|| Value::scalar(0u64)),
        ),
        ("repeat_x", flag("repeat_x")),
        ("repeat_y", flag("repeat_y")),
        ("lit", flag("lit")),
        ("opaque", flag("opaque")),
        ("triangles", list("triangles")),
        ("columns", Value::scalar(columns as u64)),
        ("width", length("stroke_width", 2u64)?),
        ("radius", length("radius", 3u64)?),
        ("fill", fill),
        ("alternate_fill", opt("alternate_fill")),
    ]))
}
