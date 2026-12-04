use super::*;
use crate::charts::plots::integer;
use ebi_core::{
    code::values::Native,
    math::chart::projection::{
        self, Camera, Plot, Scene, Series, list_type, points_type, read_points, read_vector,
        vector_list, vector_type,
    },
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
        "Sample a three-dimensional vector field on a regular grid.",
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
    let scene = visual(
        "Plot3D",
        "Render 3D plot series through a shared live camera.",
        vec![
            parameter("series", list_type(Series::ty()), true),
            parameter("camera", Camera::ty(), false),
        ],
        Type::Element,
        false,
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
        ("Sphere", "Draw a spherical surface in world coordinates."),
        ("Torus", "Draw a toroidal surface in world coordinates."),
        (
            "Wireframe",
            "Draw the edges of a previously sampled surface.",
        ),
    ];
    [axes, scene]
        .into_iter()
        .chain(
            projection::native::Op::ALL
                .into_iter()
                .map(|op| crate::native::configuration_builtin(Native::Plot(op))),
        )
        .chain(constructors.into_iter().map(operation))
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
        ]),
        "Sphere" | "Torus" => {
            params.push(p("radius", LENGTH));
            if name == "Torus" {
                params.push(p("tube_radius", LENGTH));
            }
        }
        "Wireframe" => params.push(req("surface", Series::ty())),
        _ => unreachable!("registered 3D plot"),
    }
    if callback(name).is_some() || matches!(name, "Sphere" | "Torus") {
        params.push(p("samples", NUMBER));
    }
    if matches!(
        name,
        "ThreeDAxes.plot_surface"
            | "ThreeDAxes.plot_parametric_surface"
            | "Surface"
            | "Sphere"
            | "Torus"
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
        "ThreeDAxes.vector_field" => Some((3, point)),
        _ => None,
    }
}

pub(super) fn owns(name: &str) -> bool {
    name.starts_with("ThreeDAxes.")
        || matches!(
            name,
            "ThreeDAxes"
                | "Plot3D"
                | "Surface"
                | "ParametricCurve3D"
                | "Sphere"
                | "Torus"
                | "Wireframe"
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
        let mut pairs = Vec::new();
        for z in zs {
            for &y in &ys {
                for &x in &xs {
                    let at = [x, y, z];
                    let delta: [f64; 3] = read_vector(&call(function, &at)?, Unit::Number)?;
                    pairs.extend([
                        axes.transform(at)?,
                        axes.transform(std::array::from_fn(|i| at[i] + scale * delta[i]))?,
                    ]);
                }
            }
        }
        return projection::native::series_value(
            "vectors",
            vector_list(&pairs, Unit::Length)?,
            0,
            args,
        );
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
    if name == "Plot3D" {
        let scene = Scene {
            camera: projection::native::camera(args.get("camera"))?,
            series: Scene::read_series(required(args, "series")?, context.limits.max_elements)?,
            limit: context.limits.max_elements,
        };
        return projected_group(name, args, &context, Plot::Scene(scene), [360., 290.]);
    }
    if matches!(name, "Sphere" | "Torus") {
        let radius = positive(num(args, "radius", 64.)?, "radius")?;
        let angle = Domain::new(&[0., std::f64::consts::TAU])?;
        if name == "Sphere" {
            return surface(
                args,
                [angle, Domain::new(&[0., std::f64::consts::PI])?],
                |u, v| {
                    Ok([
                        radius * u.cos() * v.sin(),
                        radius * u.sin() * v.sin(),
                        radius * v.cos(),
                    ])
                },
            );
        }
        let tube = positive(num(args, "tube_radius", 24.)?, "tube_radius")?;
        return surface(args, [angle, angle], |u, v| {
            let r = radius + tube * v.cos();
            Ok([r * u.cos(), r * u.sin(), tube * v.sin()])
        });
    }
    if name == "Wireframe" {
        let value = required(args, "surface")?;
        if field(value, "kind")?.string()? != "surface" {
            return Err("Wireframe expects a surface series".into());
        }
        let points = read_points::<3>(field(value, "points")?, Unit::Length)?;
        let columns = field(value, "columns")?.number()?.usize()?;
        if columns < 2 || points.len() < columns.saturating_mul(2) || points.len() % columns != 0 {
            return Err("Wireframe requires a valid surface grid".into());
        }
        let mut edges = Vec::new();
        for (i, &point) in points.iter().enumerate() {
            if i % columns != columns - 1 {
                edges.extend([point, points[i + 1]]);
            }
            if let Some(&next) = points.get(i + columns) {
                edges.extend([point, next]);
            }
        }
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

pub(super) fn projected_group(
    name: &str,
    args: &Values,
    context: &Context<'_>,
    plot: Plot,
    size: [f64; 2],
) -> Result<Value, String> {
    let mut args = args.clone();
    for (key, size) in ["width", "height"].into_iter().zip(size) {
        let value = args
            .entry(key.into())
            .or_insert(scalar(size, Unit::Length)?);
        let number = value.number()?;
        if number.unit != Unit::Length || number.value <= Fraction::from(0) {
            return Err(format!(
                "a projected plot requires a positive {key} in Length units"
            ));
        }
    }
    args.remove("children");
    let Value::Element(mut element) = Chart::new(name, &args, context)?.finish()? else {
        unreachable!()
    };
    Plot::update(Arc::make_mut(&mut element), plot)?;
    Ok(Value::Element(element))
}
