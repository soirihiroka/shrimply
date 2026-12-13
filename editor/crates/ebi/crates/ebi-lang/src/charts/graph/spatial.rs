use super::*;
use ebi_core::math::projection::{
    self, Series, points_type, read_points, read_vector, vector_list, vector_type,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Op3D {
    Frame,
    Transform,
    SurfaceHeight,
    ParamSurface,
    Curve,
    Line,
    Scatter,
    Field,
    Streamlines,
    Streamline,
    Wireframe,
}

macro_rules! ops3d {
    ($($name:literal => $op:ident, $doc:literal;)*) => {
        const OPS: &[(&str, &str, Op3D)] = &[$(($name, $doc, Op3D::$op)),*];
    };
}

ops3d! {
    "ThreeDAxes.frame"                     => Frame,         "Draw three coordinate axes and their ticks.";
    "ThreeDAxes.c2p"                       => Transform,     "Convert [x, y, z] into world lengths.";
    "ThreeDAxes.coords_to_point"           => Transform,     "Convert [x, y, z] into world lengths.";
    "ThreeDAxes.p2c"                       => Transform,     "Convert world lengths into [x, y, z].";
    "ThreeDAxes.point_to_coords"           => Transform,     "Convert world lengths into [x, y, z].";
    "ThreeDAxes.plot_surface"              => SurfaceHeight, "Sample z = f(x, y) on three-dimensional axes.";
    "ThreeDAxes.plot_parametric_surface"   => ParamSurface,  "Sample [x(u,v), y(u,v), z(u,v)] on three-dimensional axes.";
    "ThreeDAxes.plot_parametric_curve"     => Curve,         "Sample a curve defined by [x(t), y(t), z(t)].";
    "ThreeDAxes.plot_line_graph"           => Line,          "Connect a series of three-dimensional data points.";
    "ThreeDAxes.scatter"                   => Scatter,       "Mark three-dimensional data points.";
    "ThreeDAxes.vector_field"              => Field,         "Draw directional arrows from a three-dimensional vector field.";
    "ThreeDAxes.streamlines"               => Streamlines,   "Trace a three-dimensional vector field from the given seed points.";
    "ThreeDAxes.streamline"                => Streamline,    "Trace a three-dimensional vector field from one seed point.";
    "Surface"                              => ParamSurface,  "Sample a parametric surface defined by [x(u,v), y(u,v), z(u,v)] in plot coordinates.";
    "ParametricCurve3D"                    => Curve,         "Sample a three-dimensional curve in plot coordinates.";
    "Wireframe"                            => Wireframe,     "Draw the edges of a previously sampled surface.";
}

fn op3d(name: &str) -> Option<Op3D> {
    OPS.iter().find_map(|&(n, _, op)| (n == name).then_some(op))
}

const AXIS_KEYS: [(&str, &str); 3] = [
    ("x_range", "x_length"),
    ("y_range", "y_length"),
    ("z_range", "z_length"),
];

pub(super) fn builtins() -> impl Iterator<Item = Builtin> {
    let axes = Builtin::pure(
        "ThreeDAxes",
        "Define a three-dimensional coordinate system.",
        AXIS_KEYS
            .into_iter()
            .flat_map(|(r, l)| {
                [
                    crate::prelude::opt(r, range()),
                    crate::prelude::opt(l, Type::length()),
                ]
            })
            .collect(),
        coordinates::axes_type(true),
        super::evaluate,
    );
    std::iter::once(axes).chain(
        OPS.iter()
            .filter(|(n, _, _)| !n.contains('.'))
            .map(operation),
    )
}

pub(super) fn methods() -> impl Iterator<Item = Builtin> {
    OPS.iter()
        .filter(|(n, _, _)| n.contains('.'))
        .map(operation)
}

impl Op3D {
    fn callback(self) -> Option<(usize, Type)> {
        let point = vector_type(Type::number(), 3);
        match self {
            Self::SurfaceHeight => Some((2, Type::number())),
            Self::ParamSurface => Some((2, point)),
            Self::Curve => Some((1, point)),
            Self::Field | Self::Streamline | Self::Streamlines => Some((3, point)),
            _ => None,
        }
    }
}

pub(super) fn callback(name: &str) -> Option<(usize, Type)> {
    op3d(name).and_then(Op3D::callback)
}

pub(super) fn owns(name: &str) -> bool {
    name == "ThreeDAxes" || op3d(name).is_some()
}

fn operation(&(name, doc, op): &(&'static str, &'static str, Op3D)) -> Builtin {
    if let Some(builtin) = projection_builtin(name, doc) {
        return builtin;
    }
    let (num, len) = (Type::number(), Type::length());
    let mut ps = Vec::new();
    if name.contains('.') {
        ps.extend(params!["axes": coordinates::axes_type(true)]);
    }
    if op.callback().is_some() {
        ps.extend(params!["function": Type::Unknown]);
    }
    match op {
        Op3D::Line | Op3D::Scatter => ps.extend(params!["points": points_type(3, Unit::Number)]),
        Op3D::Frame => ps.extend(params![?"ticks": Type::Bool]),
        Op3D::SurfaceHeight => ps.extend(params![?"x_range": range(), ?"y_range": range()]),
        Op3D::ParamSurface => ps.extend(params![?"u_range": range(), ?"v_range": range()]),
        Op3D::Curve => ps.extend(params![?"t_range": range()]),
        Op3D::Field => ps.extend(params![
            ?"x_range": range(), ?"y_range": range(), ?"z_range": range(),
            ?"vector_scale": num.clone(), ?"max_length": len.clone(),
        ]),
        Op3D::Streamline | Op3D::Streamlines => {
            let single = op == Op3D::Streamline;
            if single {
                ps.extend(params!["seed": vector_type(num.clone(), 3)]);
            } else {
                ps.extend(params!["seeds": points_type(3, Unit::Number)]);
            }
            ps.extend(params![
                ?"dt": num.clone(), ?"steps": num.clone(), ?"stride": num,
                ?"fill": Paint::ty(), ?"stroke_width": len,
            ]);
            let series = Series::ty();
            let result = if single {
                series
            } else {
                projection::list_type(series)
            };
            let mut builtin = visual(name, doc, ps, result, true);
            // Integration advances to new coordinates at each step. Cache the plot
            // as a whole without hashing every intermediate expression value.
            builtin.execute = Execution::Plot {
                cache_expressions: false,
            };
            return builtin;
        }
        Op3D::Wireframe => ps.extend(params!["surface": Series::input_type()]),
        Op3D::Transform => unreachable!("handled by projection_builtin"),
    }
    if op.callback().is_some() {
        ps.extend(params![?"samples": num.clone()]);
    }
    if matches!(op, Op3D::SurfaceHeight | Op3D::ParamSurface) {
        ps.extend(params![?"v_samples": num, ?"alternate_fill": Paint::ty()]);
    }
    ps.extend(params![?"fill": Paint::ty(), ?"stroke_width": len.clone()]);
    if op == Op3D::Scatter {
        ps.extend(params![?"radius": len]);
    }
    visual(name, doc, ps, Series::ty(), op.callback().is_some())
}

pub(super) fn sample(
    name: &str,
    args: &ArgMap,
    mut call: impl FnMut(&Value, &[f64]) -> Result<Value, String>,
) -> Result<Value, String> {
    let a = Args::new(args);
    let axes = Axes::read_3d(args)?;
    let function = a.req("function")?;
    match op3d(name).expect("registered 3D plot") {
        Op3D::Curve => {
            let ts = domain(args, "t_range", [0., std::f64::consts::TAU])?
                .samples(a.usize_in("samples", 1, 4096, 128)?)?;
            let points = ts
                .into_iter()
                .map(|t| axes.point(read_vector(&call(function, &[t])?, Unit::Number)?))
                .collect::<Result<Vec<_>, _>>()?;
            projection::native::series_value("path", vector_list(&points, Unit::Length)?, 0, args)
        }
        Op3D::Field => {
            let count = a.usize_in("samples", 1, 18, 4)?;
            let [xs, ys, zs] = [
                domain(args, "x_range", axes.0[0].domain.ends)?.samples(count)?,
                domain(args, "y_range", axes.0[1].domain.ends)?.samples(count)?,
                domain(args, "z_range", axes.0[2].domain.ends)?.samples(count)?,
            ];
            if xs.len().saturating_mul(ys.len()).saturating_mul(zs.len()) > 4096 {
                return Err("3D vector field exceeds 4096 vectors; increase grid spacing".into());
            }
            let scale = a.positive_f64("vector_scale", 0.3)?;
            let mut spacing = f64::INFINITY;
            for (axis, values) in axes.0.iter().zip([&xs, &ys, &zs]) {
                if let [p0, p1, ..] = values.as_slice() {
                    spacing = spacing.min((axis.coordinate(*p1)? - axis.coordinate(*p0)?).abs());
                }
            }
            let limit = if args.contains_key("max_length") {
                a.positive_f64("max_length", 0.)?
            } else {
                0.8 * spacing
            };
            let mut pairs = Vec::new();
            for z in zs {
                for &y in &ys {
                    for &x in &xs {
                        let at = [x, y, z];
                        let delta: [f64; 3] = read_vector(&call(function, &at)?, Unit::Number)?;
                        let start = axes.point(at)?;
                        let end = axes.point(std::array::from_fn(|i| at[i] + scale * delta[i]))?;
                        pairs.extend([start, math::spatial::limit_vector(start, end, limit)]);
                    }
                }
            }
            projection::native::series_value("arrows", vector_list(&pairs, Unit::Length)?, 0, args)
        }
        op @ (Op3D::Streamline | Op3D::Streamlines) => {
            let single = op == Op3D::Streamline;
            let seeds = if single {
                vec![read_vector(a.req("seed")?, Unit::Number)?]
            } else {
                read_points(a.req("seeds")?, Unit::Number)?
            };
            let steps = a.usize_in("steps", 1, 4096, 96)?;
            let stride = a.usize_in("stride", 1, steps, 1)?;
            if seeds.len().saturating_mul(steps) > 8192 {
                return Err(
                    "3D streamlines exceed 8192 integration steps; use fewer seeds or steps".into(),
                );
            }
            let dt = a.positive_f64("dt", 0.05)?;
            let mut lines = Vec::with_capacity(seeds.len());
            for seed in seeds {
                let points = math::spatial::streamline(seed, dt, steps, stride, |point| {
                    read_vector(&call(function, &point)?, Unit::Number)
                })?
                .into_iter()
                .map(|point| axes.point(point))
                .collect::<Result<Vec<_>, _>>()?;
                lines.push(projection::native::series_value(
                    "streamline",
                    vector_list(&math::spatial::smooth_path(&points)?, Unit::Length)?,
                    0,
                    args,
                )?);
            }
            if single {
                Ok(lines.pop().expect("one path for one seed"))
            } else {
                Ok(Value::List(lines.into()))
            }
        }
        op => {
            let height = op == Op3D::SurfaceHeight;
            let ranges = if height {
                [
                    domain(args, "x_range", axes.0[0].domain.ends)?,
                    domain(args, "y_range", axes.0[1].domain.ends)?,
                ]
            } else {
                [
                    domain(args, "u_range", [0., 1.])?,
                    domain(args, "v_range", [0., 1.])?,
                ]
            };
            surface(args, ranges, |u, v| {
                let result = call(function, &[u, v])?;
                let point = if height {
                    [u, v, math::to_f64(result.number()?.value)?]
                } else {
                    read_vector(&result, Unit::Number)?
                };
                axes.point(point)
            })
        }
    }
}

fn surface(
    args: &ArgMap,
    [u, v]: [Domain; 2],
    mut point: impl FnMut(f64, f64) -> Result<[f64; 3], String>,
) -> Result<Value, String> {
    let a = Args::new(args);
    let us = u.samples(a.usize_in("samples", 1, 96, 20)?)?;
    let vs = v.samples(a.usize_in("v_samples", 1, 96, us.len() - 1)?)?;
    if us.len().saturating_mul(vs.len()) > 9_409 {
        return Err("surface exceeds 9409 vertices; lower the resolution".into());
    }
    let mut points = Vec::with_capacity(us.len() * vs.len());
    for v in vs {
        for &u in &us {
            points.push(point(u, v)?);
        }
    }
    let mut style = args.clone();
    if !style.contains_key("fill") {
        style.insert("fill".into(), Value::Color(Color::parse("blue3")?));
        style
            .entry("alternate_fill".into())
            .or_insert(Value::Color(Color::parse("blue4")?));
    }
    projection::native::series_value(
        "surface",
        vector_list(&points, Unit::Length)?,
        us.len(),
        &style,
    )
}

pub(super) fn evaluate(
    name: &str,
    args: &ArgMap,
    mut context: Context<'_>,
) -> Result<Value, String> {
    if let Some(sampled) = args.get("sampled") {
        return Ok(sampled.clone());
    }
    let a = Args::new(args);
    if name == "Wireframe" {
        let edges = Series::read(a.req("surface")?)?.wireframe()?;
        context.charge_work(edges.len())?;
        return projection::native::series_value(
            "vectors",
            vector_list(&edges, Unit::Length)?,
            0,
            args,
        );
    }
    let axes = Axes::read_3d(args)?;
    match op3d(name) {
        None => {
            let mut fields = args.clone();
            axes.fill_record(&mut fields, AXIS_KEYS, false)?;
            Ok(Value::Record(fields))
        }
        Some(op @ (Op3D::Line | Op3D::Scatter)) => {
            let points = read_points(a.req("points")?, Unit::Number)?;
            context.charge_work(points.len())?;
            let points = points
                .into_iter()
                .map(|p| axes.point(p))
                .collect::<Result<Vec<_>, _>>()?;
            let kind = if op == Op3D::Scatter {
                "points"
            } else {
                "path"
            };
            projection::native::series_value(kind, vector_list(&points, Unit::Length)?, 0, args)
        }
        Some(Op3D::Frame) => {
            let origin = axes.0.map(Axis::baseline);
            let ticks = a.bool_or("ticks", true)?;
            let mut points = Vec::new();
            for (i, axis) in axes.0.into_iter().enumerate() {
                for end in axis.domain.ends {
                    let mut at = origin;
                    at[i] = end;
                    points.push(axes.point(at)?);
                }
                if ticks {
                    for tick in axis.ticks()? {
                        let mut at = origin;
                        at[i] = tick;
                        let mut p = axes.point(at)?;
                        let across = (i + 1) % 3;
                        p[across] -= 2.;
                        points.push(p);
                        p[across] += 4.;
                        points.push(p);
                    }
                }
            }
            let mut style = args.clone();
            style
                .entry("fill".into())
                .or_insert(Value::Color(Color::parse("light3")?));
            projection::native::series_value(
                "vectors",
                vector_list(&points, Unit::Length)?,
                0,
                &style,
            )
        }
        _ => unreachable!("registered plot"),
    }
}
