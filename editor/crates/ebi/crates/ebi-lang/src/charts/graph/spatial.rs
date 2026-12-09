use super::*;
use crate::charts::plots::integer;
use ebi_core::math::projection::{
    self, Series, points_type, read_points, read_vector, vector_list, vector_type,
};

const METHODS: &[(&str, &str)] = &[
    (
        "ThreeDAxes.frame",
        "Draw three coordinate axes and their ticks.",
    ),
    ("ThreeDAxes.c2p", "Convert [x, y, z] into world lengths."),
    (
        "ThreeDAxes.coords_to_point",
        "Convert [x, y, z] into world lengths.",
    ),
    ("ThreeDAxes.p2c", "Convert world lengths into [x, y, z]."),
    (
        "ThreeDAxes.point_to_coords",
        "Convert world lengths into [x, y, z].",
    ),
    (
        "ThreeDAxes.plot_surface",
        "Sample z = f(x, y) on three-dimensional axes.",
    ),
    (
        "ThreeDAxes.plot_parametric_surface",
        "Sample [x(u,v), y(u,v), z(u,v)] on three-dimensional axes.",
    ),
    (
        "ThreeDAxes.plot_parametric_curve",
        "Sample a curve defined by [x(t), y(t), z(t)].",
    ),
    (
        "ThreeDAxes.plot_line_graph",
        "Connect a series of three-dimensional data points.",
    ),
    ("ThreeDAxes.scatter", "Mark three-dimensional data points."),
    (
        "ThreeDAxes.vector_field",
        "Draw directional arrows from a three-dimensional vector field.",
    ),
    (
        "ThreeDAxes.streamlines",
        "Trace a three-dimensional vector field from the given seed points.",
    ),
    (
        "ThreeDAxes.streamline",
        "Trace a three-dimensional vector field from one seed point.",
    ),
];

pub(super) fn builtins() -> impl Iterator<Item = Builtin> {
    let axes = Builtin::pure(
        "ThreeDAxes",
        "Define a three-dimensional coordinate system.",
        axis_parameters(),
        axis_type(),
        super::evaluate,
    );
    let constructors = [
        (
            "Surface",
            "Sample a parametric surface defined by [x(u,v), y(u,v), z(u,v)] in plot coordinates.",
        ),
        (
            "ParametricCurve3D",
            "Sample a three-dimensional curve in plot coordinates.",
        ),
        (
            "Wireframe",
            "Draw the edges of a previously sampled surface.",
        ),
    ];
    std::iter::once(axes).chain(constructors.into_iter().map(operation))
}

pub(super) fn methods() -> impl Iterator<Item = Builtin> {
    METHODS.iter().copied().map(operation)
}

fn axis_parameters() -> Vec<Parameter> {
    ["x", "y", "z"]
        .into_iter()
        .flat_map(|axis| {
            let (range_name, length_name) = match axis {
                "x" => ("x_range", "x_length"),
                "y" => ("y_range", "y_length"),
                _ => ("z_range", "z_length"),
            };
            [
                parameter(range_name, range(), false),
                parameter(length_name, LENGTH, false),
            ]
        })
        .collect()
}

fn axis_type() -> Type {
    coordinates::axes_type(true)
}

fn operation((name, doc): (&'static str, &'static str)) -> Builtin {
    let p = |key, ty| parameter(key, ty, false);
    let req = |key, ty| parameter(key, ty, true);
    let mut params = Vec::new();
    if name.contains('.') {
        params.push(req("axes", axis_type()));
    }
    if callback(name).is_some() {
        params.push(req("function", Type::Unknown));
    }
    match name {
        "ThreeDAxes.c2p" | "ThreeDAxes.coords_to_point" => {
            params.push(req("point", vector_type(NUMBER, 3)));
            return visual(name, doc, params, vector_type(LENGTH, 3), false);
        }
        "ThreeDAxes.p2c" | "ThreeDAxes.point_to_coords" => {
            params.push(req("point", vector_type(LENGTH, 3)));
            return visual(name, doc, params, vector_type(NUMBER, 3), false);
        }
        "ThreeDAxes.plot_line_graph" | "ThreeDAxes.scatter" => {
            params.push(req("points", points_type(3, Unit::Number)))
        }
        "ThreeDAxes.frame" => params.push(p("ticks", Type::Bool)),
        "ThreeDAxes.plot_surface" => params.extend([p("x_range", range()), p("y_range", range())]),
        "ThreeDAxes.plot_parametric_surface" | "Surface" => {
            params.extend([p("u_range", range()), p("v_range", range())])
        }
        "ThreeDAxes.plot_parametric_curve" | "ParametricCurve3D" => {
            params.push(p("t_range", range()))
        }
        "ThreeDAxes.vector_field" => params.extend([
            p("x_range", range()),
            p("y_range", range()),
            p("z_range", range()),
            p("vector_scale", NUMBER),
            p("max_length", LENGTH),
        ]),
        "ThreeDAxes.streamline" | "ThreeDAxes.streamlines" => {
            let single = name == "ThreeDAxes.streamline";
            params.extend([
                if single {
                    req("seed", vector_type(NUMBER, 3))
                } else {
                    req("seeds", points_type(3, Unit::Number))
                },
                p("dt", NUMBER),
                p("steps", NUMBER),
                p("stride", NUMBER),
                p("fill", Paint::ty()),
                p("stroke_width", LENGTH),
            ]);
            let series = Series::ty();
            let result = if single {
                series
            } else {
                projection::list_type(series)
            };
            let mut builtin = visual(name, doc, params, result, true);
            // Integration advances to new coordinates at each step. Cache the plot
            // as a whole without hashing every intermediate expression value.
            builtin.execute = Execution::Plot {
                cache_expressions: false,
            };
            return builtin;
        }
        "Wireframe" => params.push(req("surface", Series::input_type())),
        _ => unreachable!("registered 3D plot"),
    }
    if callback(name).is_some() {
        params.push(p("samples", NUMBER));
    }
    if matches!(
        name,
        "ThreeDAxes.plot_surface" | "ThreeDAxes.plot_parametric_surface" | "Surface"
    ) {
        params.extend([p("v_samples", NUMBER), p("alternate_fill", Paint::ty())]);
    }
    params.extend([p("fill", Paint::ty()), p("stroke_width", LENGTH)]);
    if name == "ThreeDAxes.scatter" {
        params.push(p("radius", LENGTH));
    }
    visual(name, doc, params, Series::ty(), callback(name).is_some())
}

pub(super) fn callback(name: &str) -> Option<(usize, Type)> {
    let point = vector_type(NUMBER, 3);
    match name {
        "ThreeDAxes.plot_surface" => Some((2, NUMBER)),
        "ThreeDAxes.plot_parametric_surface" | "Surface" => Some((2, point)),
        "ThreeDAxes.plot_parametric_curve" | "ParametricCurve3D" => Some((1, point)),
        "ThreeDAxes.vector_field" | "ThreeDAxes.streamline" | "ThreeDAxes.streamlines" => {
            Some((3, point))
        }
        _ => None,
    }
}

pub(super) fn owns(name: &str) -> bool {
    name.starts_with("ThreeDAxes.")
        || matches!(
            name,
            "ThreeDAxes" | "Surface" | "ParametricCurve3D" | "Wireframe"
        )
}

struct Axes([Axis; 3]);

impl Axes {
    fn read(args: &Values) -> Result<Self, String> {
        let settings = match args.get("axes") {
            Some(Value::Record(fields)) => fields,
            Some(_) => return Err("expected ThreeDAxes".into()),
            None => args,
        };
        Ok(Self([
            coordinates::axis(settings, "x", [-3., 3.], 220., 1.)?,
            coordinates::axis(settings, "y", [-3., 3.], 220., 1.)?,
            coordinates::axis(settings, "z", [-3., 3.], 180., 1.)?,
        ]))
    }

    fn transform(&self, data: [f64; 3]) -> Result<[f64; 3], String> {
        let at = |index: usize| self.0[index].coordinate(data[index]);
        Ok([at(0)?, at(1)?, at(2)?])
    }
}

pub(super) fn sample(
    name: &str,
    args: &Values,
    mut call: impl FnMut(&Value, &[f64]) -> Result<Value, String>,
) -> Result<Value, String> {
    let axes = Axes::read(args)?;
    let function = required(args, "function")?;
    let curve = matches!(
        name,
        "ThreeDAxes.plot_parametric_curve" | "ParametricCurve3D"
    );
    if curve {
        let ts = domain(args, "t_range", [0., std::f64::consts::TAU])?
            .samples(integer(args, "samples", 128, 4096)?)?;
        let points = ts
            .into_iter()
            .map(|t| axes.transform(read_vector(&call(function, &[t])?, Unit::Number)?))
            .collect::<Result<Vec<_>, _>>()?;
        return projection::native::series_value(
            "path",
            vector_list(&points, Unit::Length)?,
            0,
            args,
        );
    }
    if name == "ThreeDAxes.vector_field" {
        let count = integer(args, "samples", 4, 18)?;
        let [xs, ys, zs] = [
            domain(args, "x_range", axes.0[0].domain.ends)?.samples(count)?,
            domain(args, "y_range", axes.0[1].domain.ends)?.samples(count)?,
            domain(args, "z_range", axes.0[2].domain.ends)?.samples(count)?,
        ];
        if xs.len().saturating_mul(ys.len()).saturating_mul(zs.len()) > 4096 {
            return Err("3D vector field exceeds 4096 vectors; increase grid spacing".into());
        }
        let scale = positive(num(args, "vector_scale", 0.3)?, "vector_scale")?;
        let mut spacing = f64::INFINITY;
        for (axis, values) in axes.0.iter().zip([&xs, &ys, &zs]) {
            if let [a, b, ..] = values.as_slice() {
                spacing = spacing.min((axis.coordinate(*b)? - axis.coordinate(*a)?).abs());
            }
        }
        let limit = if args.contains_key("max_length") {
            positive(num(args, "max_length", 0.)?, "max_length")?
        } else {
            0.8 * spacing
        };
        let mut pairs = Vec::new();
        for z in zs {
            for &y in &ys {
                for &x in &xs {
                    let at = [x, y, z];
                    let delta: [f64; 3] = read_vector(&call(function, &at)?, Unit::Number)?;
                    let start = axes.transform(at)?;
                    let end = axes.transform(std::array::from_fn(|i| at[i] + scale * delta[i]))?;
                    pairs.extend([start, math::spatial::limit_vector(start, end, limit)]);
                }
            }
        }
        return projection::native::series_value(
            "arrows",
            vector_list(&pairs, Unit::Length)?,
            0,
            args,
        );
    }
    if matches!(name, "ThreeDAxes.streamline" | "ThreeDAxes.streamlines") {
        let single = name == "ThreeDAxes.streamline";
        let seeds = if single {
            vec![read_vector(required(args, "seed")?, Unit::Number)?]
        } else {
            read_points(required(args, "seeds")?, Unit::Number)?
        };
        let steps = integer(args, "steps", 96, 4096)?;
        let stride = integer(args, "stride", 1, steps)?;
        if seeds.len().saturating_mul(steps) > 8192 {
            return Err(
                "3D streamlines exceed 8192 integration steps; use fewer seeds or steps".into(),
            );
        }
        let dt = positive(num(args, "dt", 0.05)?, "dt")?;
        let mut lines = Vec::with_capacity(seeds.len());
        for seed in seeds {
            let points = math::spatial::streamline(seed, dt, steps, stride, |point| {
                read_vector(&call(function, &point)?, Unit::Number)
            })?
            .into_iter()
            .map(|point| axes.transform(point))
            .collect::<Result<Vec<_>, _>>()?;
            lines.push(projection::native::series_value(
                "streamline",
                vector_list(&math::spatial::smooth_path(&points)?, Unit::Length)?,
                0,
                args,
            )?);
        }
        return if single {
            Ok(lines.pop().expect("one path for one seed"))
        } else {
            Ok(Value::List(lines.into()))
        };
    }
    let height = name == "ThreeDAxes.plot_surface";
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
        axes.transform(point)
    })
}

fn surface(
    args: &Values,
    [u, v]: [Domain; 2],
    mut point: impl FnMut(f64, f64) -> Result<[f64; 3], String>,
) -> Result<Value, String> {
    let us = u.samples(integer(args, "samples", 20, 96)?)?;
    let vs = v.samples(integer(args, "v_samples", us.len() - 1, 96)?)?;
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
        style.insert("fill".into(), color(&Values::new(), "fill", "blue3")?);
        style
            .entry("alternate_fill".into())
            .or_insert(color(&Values::new(), "fill", "blue4")?);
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
    args: &Values,
    mut context: Context<'_>,
) -> Result<Value, String> {
    if let Some(sampled) = args.get("sampled") {
        return Ok(sampled.clone());
    }
    if name == "Wireframe" {
        let object = Series::read(required(args, "surface")?)?;
        let edges = object.wireframe()?;
        context.charge_work(edges.len())?;
        return projection::native::series_value(
            "vectors",
            vector_list(&edges, Unit::Length)?,
            0,
            args,
        );
    }
    let axes = Axes::read(args)?;
    match name {
        "ThreeDAxes" => {
            let mut fields = args.clone();
            for (i, (range, length)) in [
                ("x_range", "x_length"),
                ("y_range", "y_length"),
                ("z_range", "z_length"),
            ]
            .into_iter()
            .enumerate()
            {
                let axis = axes.0[i];
                fields
                    .entry(range.into())
                    .or_insert(Value::from_vector(axis.domain.ends.into(), Unit::Number)?);
                fields
                    .entry(length.into())
                    .or_insert(scalar(2. * axis.span()[1], Unit::Length)?);
            }
            Ok(Value::Record(fields))
        }
        "ThreeDAxes.plot_line_graph" | "ThreeDAxes.scatter" => {
            let points = read_points(required(args, "points")?, Unit::Number)?;
            context.charge_work(points.len())?;
            let points = points
                .into_iter()
                .map(|p| axes.transform(p))
                .collect::<Result<Vec<_>, _>>()?;
            let kind = if name == "ThreeDAxes.scatter" {
                "points"
            } else {
                "path"
            };
            projection::native::series_value(kind, vector_list(&points, Unit::Length)?, 0, args)
        }
        "ThreeDAxes.frame" => {
            let origin = axes.0.map(Axis::baseline);
            let mut points = Vec::new();
            for (i, axis) in axes.0.into_iter().enumerate() {
                for end in axis.domain.ends {
                    let mut at = origin;
                    at[i] = end;
                    points.push(axes.transform(at)?);
                }
                if crate::charts::plots::boolean(args, "ticks", true)? {
                    for tick in axis.ticks()? {
                        let mut at = origin;
                        at[i] = tick;
                        let mut p = axes.transform(at)?;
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
                .or_insert(color(&Values::new(), "fill", "light3")?);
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
