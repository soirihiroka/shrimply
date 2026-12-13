//! Manim-style coordinate systems and composable mathematical plots.
mod draw;
mod sample;
mod spatial;

use super::*;
use crate::prelude::{Execution, element_parameters, parameter};
use ebi_core::math::chart::coordinates::{self, Axis, Domain};

pub(crate) use sample::sample;

type ArgMap = OrdMap<String, Value>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Op {
    Frame,
    Plot,
    Parametric,
    Polar,
    Implicit,
    Derivative,
    Integral,
    Area,
    Riemann,
    Secant,
    Guides,
    Vertical,
    Horizontal,
    GraphPoint,
    GraphCoords,
    Tangent,
    Angle,
    Line,
    Scatter,
    Bars,
    Vector,
    Field,
    Streamlines,
    TangentLine,
    VerticalToGraph,
    HorizontalToGraph,
    VerticalLines,
    Origin,
    Transform,
    Labels,
    AxisLabels,
    XLabel,
    YLabel,
    XAxis,
    YAxis,
}

macro_rules! graph_ops {
    ($($name:literal => $op:ident, $doc:literal;)*) => {
        const METHODS: &[(&str, &str, Op)] = &[$(($name, $doc, Op::$op)),*];
    };
}

graph_ops! {
    "Axes.get_axes"                    => Frame,             "Draw the group of coordinate axes.";
    "Axes.get_origin"                  => Origin,            "Get the intersection of the displayed axes.";
    "Axes.get_tangent_line"            => TangentLine,       "Draw a tangent to the graph at x.";
    "Axes.get_v_line_to_graph"         => VerticalToGraph,   "Draw a vertical guide to the graph at x.";
    "Axes.get_h_line_to_graph"         => HorizontalToGraph, "Draw a horizontal guide to the graph at x.";
    "Axes.get_vertical_lines_to_graph" => VerticalLines,     "Draw evenly spaced vertical guides up to a graph.";
    "Axes.streamlines"                 => Streamlines,       "Integrate trajectories through a two-dimensional vector field.";
    "StreamLines"                      => Streamlines,       "Integrate trajectories through a two-dimensional vector field.";
    "Axes.frame"                       => Frame,             "Draw the axes, ticks, labels, and optional grid.";
    "Axes.plot"                        => Plot,              "Plot y = f(x).";
    "Axes.plot_parametric_curve"       => Parametric,        "Plot a curve defined by [x(t), y(t)].";
    "Axes.plot_polar_graph"            => Polar,             "Plot a radius as a function of angle in radians.";
    "Axes.plot_implicit_curve"         => Implicit,          "Plot the level set of a function f(x, y).";
    "Axes.plot_derivative_graph"       => Derivative,        "Plot the numerical derivative of f(x).";
    "Axes.plot_antiderivative_graph"   => Integral,          "Plot the integral of f(x), starting at the lower bound.";
    "Axes.get_area"                    => Area,              "Shade between f(x) and a baseline or a second function.";
    "Axes.get_riemann_rectangles"      => Riemann,           "Approximate the signed area with rectangles.";
    "Axes.get_secant_slope_group"      => Secant,            "Draw the secant, rise, and run near an x value.";
    "Axes.get_lines_to_point"          => Guides,            "Draw horizontal and vertical guides from a data point.";
    "Axes.get_vertical_line"           => Vertical,          "Draw a guide from the x-axis to a data point.";
    "Axes.get_horizontal_line"         => Horizontal,        "Draw a guide from the y-axis to a data point.";
    "Axes.input_to_graph_point"        => GraphPoint,        "Convert [x, f(x)] into local Ebi coordinates.";
    "Axes.input_to_graph_coords"       => GraphCoords,       "Return [x, f(x)] in data coordinates.";
    "Axes.i2gp"                        => GraphPoint,        "Convert [x, f(x)] into local Ebi coordinates.";
    "Axes.i2gc"                        => GraphCoords,       "Return [x, f(x)] in data coordinates.";
    "Axes.slope_of_tangent"            => Tangent,           "Estimate the tangent slope of f(x) at x.";
    "Axes.angle_of_tangent"            => Angle,             "Estimate the displayed tangent angle of f(x) at x.";
    "Axes.plot_line_graph"             => Line,              "Connect data points, optionally with a marker at each vertex.";
    "Axes.scatter"                     => Scatter,           "Plot data points as markers.";
    "Axes.bar"                         => Bars,              "Draw vertical bars at their data x coordinates.";
    "Axes.get_vector"                  => Vector,            "Draw an arrow from the origin to a data point.";
    "Axes.vector_field"                => Field,             "Draw arrows for a sampled two-dimensional vector field.";
    "Axes.coords_to_point"             => Transform,         "Convert data coordinates to local Ebi lengths.";
    "Axes.point_to_coords"             => Transform,         "Convert local Ebi lengths to data coordinates.";
    "Axes.c2p"                         => Transform,         "Convert data coordinates to local Ebi lengths.";
    "Axes.p2c"                         => Transform,         "Convert local Ebi lengths to data coordinates.";
    "Axes.n2p"                         => Transform,         "Convert [real, imaginary] to local Ebi lengths.";
    "Axes.p2n"                         => Transform,         "Convert local Ebi lengths to [real, imaginary].";
    "Axes.polar_to_point"              => Transform,         "Convert [radius, theta] to local Ebi lengths.";
    "Axes.point_to_polar"              => Transform,         "Convert local Ebi lengths to [radius, theta].";
    "Axes.get_graph_label"             => Labels,            "Place a text label by a point of f(x).";
    "Axes.get_axis_labels"             => AxisLabels,        "Draw labels next to the axes.";
    "Axes.get_x_axis_label"            => XLabel,            "Draw a label next to the x-axis.";
    "Axes.get_y_axis_label"            => YLabel,            "Draw a label next to the y-axis.";
    "Axes.get_x_axis"                  => XAxis,             "Draw the x-axis.";
    "Axes.get_y_axis"                  => YAxis,             "Draw the y-axis.";
    "FunctionGraph"                    => Plot,              "Plot y = f(x), with optional axes.";
    "ParametricFunction"               => Parametric,        "Plot a curve given by [x(t), y(t)].";
    "ImplicitFunction"                 => Implicit,          "Draw the level set of f(x, y).";
    "ArrowVectorField"                 => Field,             "Draw arrows for a sampled two-dimensional vector field.";
    "BarChart"                         => Bars,              "Draw a categorical bar chart from values and optional names.";
}

fn range() -> Type {
    coordinates::range_type()
}

fn axis_type() -> Type {
    coordinates::axes_type(false)
}

impl Op {
    fn callback(self) -> Option<(usize, Type)> {
        match self {
            Self::Implicit => Some((2, Type::number())),
            Self::Field | Self::Streamlines => Some((2, Type::vec(Type::number(), 2))),
            Self::Parametric => Some((1, Type::vec(Type::number(), 2))),
            Self::Plot
            | Self::Polar
            | Self::Derivative
            | Self::Integral
            | Self::Area
            | Self::Riemann
            | Self::Secant
            | Self::GraphPoint
            | Self::GraphCoords
            | Self::Tangent
            | Self::Angle
            | Self::Labels
            | Self::TangentLine
            | Self::VerticalToGraph
            | Self::HorizontalToGraph
            | Self::VerticalLines => Some((1, Type::number())),
            _ => None,
        }
    }
}

pub(super) fn builtins() -> impl Iterator<Item = Builtin> {
    let mut plot_parameters = vec![
        req("axes", axis_type()),
        opt("children", Type::list(Type::Element)),
        opt("hide_axes", Type::Bool),
        opt("edge_axes", Type::Bool),
        opt("axis_fill", Paint::ty()),
    ];
    plot_parameters.extend(frame_parameters().into_iter().filter(|p| p.ty != Type::Bool));
    let plot = visual(
        "Plot",
        "Lay out axes, series, and overlays in one shared coordinate space.",
        plot_parameters,
        Type::Element,
        false,
    );
    [
        ("Axes", "Define Cartesian plot coordinates."),
        ("NumberPlane", "Define Cartesian plot coordinates with a grid."),
        ("ComplexPlane", "Define a complex plane using [real, imaginary] pairs."),
        ("PolarPlane", "Define polar plot coordinates with circles and radial guides."),
    ]
    .into_iter()
    .map(|(name, doc)| {
        let mut params = vec![
            opt("x_range", range()),
            opt("y_range", range()),
            opt("x_length", Type::length()),
            opt("y_length", Type::length()),
            opt("x_log_base", Type::number()),
            opt("y_log_base", Type::number()),
        ];
        if name == "PolarPlane" {
            params.push(opt("radius", Type::number()));
        }
        Builtin::pure(name, doc, params, axis_type(), evaluate)
    })
    .chain(["NumberLine", "UnitInterval"].into_iter().map(|name| {
        let mut params = vec![opt("x_range", range()), opt("length", Type::length())];
        params.extend(frame_parameters());
        visual(
            name,
            "Draw a number line with ticks and labels.",
            params,
            Type::Element,
            false,
        )
    }))
    .chain(METHODS.iter().filter(|(n, _, _)| !n.contains('.')).map(operation))
    .chain([plot])
    .chain(spatial::builtins())
}

pub(crate) fn methods() -> &'static [Builtin] {
    static REGISTRY: std::sync::OnceLock<Vec<Builtin>> = std::sync::OnceLock::new();
    REGISTRY.get_or_init(|| {
        METHODS
            .iter()
            .filter(|(n, _, _)| n.contains('.'))
            .map(operation)
            .chain(spatial::methods())
            .collect()
    })
}

pub(crate) fn methods_for(receiver: &Type) -> impl Iterator<Item = &'static Builtin> {
    methods()
        .iter()
        .filter(move |b| b.parameters[0].ty.accepts(receiver))
}

pub(super) fn expensive(name: &str) -> Option<&'static str> {
    let op = op(name)?;
    match op {
        Op::Transform | Op::Origin => None,
        _ if op.callback().is_some() => Some("graph function sampling"),
        _ => Some("plot geometry or text shaping"),
    }
}

fn frame_parameters() -> Vec<Parameter> {
    vec![
        opt("font", Type::Font),
        opt("font_size", Type::length()),
        opt("show_labels", Type::Bool),
        opt("tips", Type::Bool),
        opt("stroke_width", Type::length()),
    ]
}

fn visual(
    name: &'static str,
    doc: &'static str,
    mut params: Vec<Parameter>,
    result: Type,
    sampled: bool,
) -> Builtin {
    if result == Type::Element {
        let mut common = element_parameters();
        common.retain(|c| !params.iter().any(|p| p.name == c.name));
        params.extend(common);
    }
    if sampled {
        Builtin::new(name, doc, params, result, Execution::Plot { cache_expressions: true })
            .with_check(sample::check)
    } else {
        Builtin::pure(name, doc, params, result, evaluate)
    }
}

fn projection_builtin(name: &'static str, doc: &'static str) -> Option<Builtin> {
    let (sig_params, result) = math::projection::native::Op::from_method(name)?.signature();
    let params = sig_params
        .into_iter()
        .map(|(n, ty, r)| parameter(n, ty, r))
        .collect();
    Some(Builtin::pure(name, doc, params, result, evaluate))
}

fn operation(&(name, doc, op): &(&'static str, &'static str, Op)) -> Builtin {
    if let Some(builtin) = projection_builtin(name, doc) {
        return builtin;
    }
    let (num, len) = (Type::number(), Type::length());
    let pair = |ty| Type::vec(ty, 2);
    let points = || Type::list(pair(num.clone()));
    let method = name.contains('.');
    let mut params = Vec::new();
    if method {
        params.push(req("axes", axis_type()));
    }
    if op.callback().is_some() {
        params.push(req("function", Type::Unknown));
    }
    let result = match op {
        Op::Origin => pair(len.clone()),
        Op::GraphPoint | Op::GraphCoords | Op::Tangent | Op::Angle => {
            params.extend([req("x", num.clone()), opt("dx", num.clone())]);
            match op {
                Op::GraphPoint => pair(len.clone()),
                Op::GraphCoords => pair(num.clone()),
                Op::Tangent => num.clone(),
                _ => Type::angle(),
            }
        }
        _ => Type::Element,
    };
    match op {
        Op::Frame | Op::XAxis | Op::YAxis => params.extend(frame_parameters()),
        Op::Labels | Op::XLabel | Op::YLabel => {
            params.extend([
                req("text", Type::String),
                opt("font", Type::Font),
                opt("font_size", len.clone()),
            ]);
            if op == Op::Labels {
                params.push(req("x", num.clone()));
            }
        }
        Op::AxisLabels => params.extend([
            opt("x_label", Type::String),
            opt("y_label", Type::String),
            opt("font", Type::Font),
            opt("font_size", len.clone()),
        ]),
        Op::Guides | Op::Vertical | Op::Horizontal | Op::Vector => {
            params.extend([req("point", pair(num.clone())), opt("stroke_width", len.clone())]);
        }
        Op::Line | Op::Scatter => {
            params.extend([req("points", points()), opt("radius", len.clone())]);
            if op == Op::Line {
                params.extend([opt("add_vertex_dots", Type::Bool), opt("stroke_width", len.clone())]);
            }
        }
        Op::Bars => {
            if method {
                params.push(req("points", points()));
            } else {
                params.extend([
                    req("values", Type::list(num.clone())),
                    opt("bar_names", Type::list(Type::String)),
                    opt("y_range", range()),
                    opt("font", Type::Font),
                    opt("font_size", len.clone()),
                ]);
            }
            params.extend([
                opt("bar_width", num.clone()),
                opt("baseline", num.clone()),
                opt("colors", Type::list(Type::Color)),
            ]);
        }
        Op::Secant | Op::TangentLine => {
            params.extend([req("x", num.clone()), opt("dx", num.clone()), opt("stroke_width", len.clone())]);
            if op == Op::TangentLine {
                params.push(opt("line_length", len.clone()));
            }
        }
        Op::VerticalToGraph | Op::HorizontalToGraph => {
            params.extend([req("x", num.clone()), opt("stroke_width", len.clone())]);
        }
        Op::Origin | Op::GraphPoint | Op::GraphCoords | Op::Tangent | Op::Angle | Op::Transform => {}
        _ => {
            let ranged = matches!(op, Op::Parametric | Op::Polar);
            let two_d = matches!(op, Op::Implicit | Op::Field | Op::Streamlines);
            params.extend([
                opt(if ranged { "t_range" } else { "x_range" }, range()),
                opt("samples", num.clone()),
                opt("stroke_width", len.clone()),
            ]);
            if two_d {
                params.extend([opt("y_range", range()), opt("y_samples", num.clone())]);
            }
            if !method {
                if !two_d {
                    params.push(opt("y_range", range()));
                }
                params.push(opt("axes", axis_type()));
            }
            match op {
                Op::Area | Op::Riemann => {
                    params.extend([
                        opt("baseline", num.clone()),
                        opt("bounded_function", Type::Unknown),
                        opt("fill_opacity", num.clone()),
                    ]);
                    if op == Op::Riemann {
                        params.extend([
                            opt("dx", num.clone()),
                            opt("input_sample_type", Type::string_choices(["left", "center", "right"])),
                            opt("negative_fill", Type::Color),
                        ]);
                    }
                }
                Op::Implicit => params.push(opt("level", num.clone())),
                Op::Integral => params.push(opt("initial", num.clone())),
                Op::Field => params.push(opt("vector_scale", num.clone())),
                Op::Streamlines => params.extend([opt("steps", num.clone()), opt("dt", num.clone())]),
                Op::Plot | Op::Parametric | Op::Polar => {
                    params.push(opt("discontinuities", Type::list(num.clone())));
                    if op == Op::Plot {
                        params.push(opt("parameter", num));
                    }
                }
                _ => {}
            }
        }
    }
    visual(name, doc, params, result, op.callback().is_some())
}

fn op(name: &str) -> Option<Op> {
    METHODS
        .iter()
        .find_map(|&(candidate, _, op)| (candidate == name).then_some(op))
}

fn domain(args: &ArgMap, name: &str, default: [f64; 2]) -> Result<Domain, String> {
    match args.get(name) {
        Some(range) => Domain::new(&range.vector()?.0),
        None => Domain::new(&default),
    }
    .map_err(|e| format!("{name}: {e}"))
}

fn sample_axis(
    args: &ArgMap,
    range_key: &str,
    default_ends: [f64; 2],
    samples_key: &str,
    default_samples: usize,
    max_samples: usize,
) -> Result<(Domain, Vec<f64>), String> {
    let d = domain(args, range_key, default_ends)?;
    let values = d.samples(Args::new(args).usize_in(samples_key, 1, max_samples, default_samples)?)?;
    Ok((d, values))
}

#[derive(Clone, Copy)]
struct Axes<const N: usize>([Axis; N]);

impl<const N: usize> Axes<N> {
    fn read(args: &ArgMap, specs: [(&str, [f64; 2], f64, f64); N]) -> Result<Self, String> {
        let settings = match args.get("axes") {
            Some(v) => v.fields().map_err(|_| "expected plot axes".to_owned())?,
            None => args,
        };
        let mut out = Vec::with_capacity(N);
        for (name, ends, len, dir) in specs {
            out.push(coordinates::axis(settings, name, ends, len, dir)?);
        }
        Ok(Self(out.try_into().ok().expect("axis count")))
    }

    fn point(self, data: [f64; N]) -> Result<[f64; N], String> {
        let mut out = [0.; N];
        for i in 0..N {
            out[i] = self.0[i].coordinate(data[i])?;
        }
        Ok(out)
    }

    fn fill_record(
        self,
        fields: &mut ArgMap,
        keys: [(&str, &str); N],
        with_log: bool,
    ) -> Result<(), String> {
        for (i, (range, length)) in keys.into_iter().enumerate() {
            let axis = self.0[i];
            fields
                .entry(range.into())
                .or_insert(Value::from_vector(axis.domain.ends.into(), Unit::Number)?);
            let [start, end] = axis.span();
            fields
                .entry(length.into())
                .or_insert(Value::approx((end - start).abs(), Unit::Length)?);
            if with_log {
                fields
                    .entry(format!("{}_log_base", &range[..1]))
                    .or_insert(Value::approx(0., Unit::Number)?);
            }
        }
        Ok(())
    }
}

impl Axes<2> {
    fn read_2d(args: &ArgMap) -> Result<Self, String> {
        Self::read(args, [("x", [-5., 5.], 320., 1.), ("y", [-3., 3.], 180., -1.)])
    }
    fn x(self) -> Axis {
        self.0[0]
    }
    fn y(self) -> Axis {
        self.0[1]
    }
}

impl Axes<3> {
    fn read_3d(args: &ArgMap) -> Result<Self, String> {
        Self::read(
            args,
            [
                ("x", [-3., 3.], 220., 1.),
                ("y", [-3., 3.], 220., 1.),
                ("z", [-3., 3.], 180., 1.),
            ],
        )
    }
}

fn make_axes(name: &str, args: &ArgMap) -> Result<Value, String> {
    let plane = match name {
        "Axes" => "cartesian",
        "NumberPlane" => "grid",
        "ComplexPlane" => "complex",
        "PolarPlane" => "polar",
        _ => unreachable!(),
    };
    let a = Args::new(args);
    let mut fields = args.clone();
    if name == "PolarPlane" {
        let radius = a.positive_f64("radius", 4.)?;
        for key in ["x_range", "y_range"] {
            fields
                .entry(key.into())
                .or_insert(Value::from_vector(vec![-radius, radius], Unit::Number)?);
        }
        fields
            .entry("y_length".into())
            .or_insert(Value::approx(a.f64_or("x_length", 320.)?, Unit::Length)?);
        fields.remove("radius");
    }
    Axes::read_2d(&fields)?.fill_record(
        &mut fields,
        [("x_range", "x_length"), ("y_range", "y_length")],
        true,
    )?;
    fields.insert("plane".into(), Value::String(plane.into()));
    Ok(Value::Record(fields))
}

pub(crate) fn evaluate(name: &str, args: &ArgMap, context: Context<'_>) -> Result<Value, String> {
    if let Some(operation) = math::projection::native::Op::from_method(name) {
        return operation.evaluate(args, |_| Ok(()));
    }
    if name == "Plot" {
        return draw::layout(args, context);
    }
    if spatial::owns(name) {
        return spatial::evaluate(name, args, context);
    }
    if matches!(name, "Axes" | "NumberPlane" | "ComplexPlane" | "PolarPlane") {
        return make_axes(name, args);
    }
    draw::evaluate(name, args, context)
}

pub(crate) fn retained_property(name: &str, field: &str) -> Option<Property> {
    if matches!(
        name,
        "Axes.plot" | "FunctionGraph" | "Axes.plot_line_graph" | "Axes.scatter"
    ) {
        match field {
            "fill" => return Some(Property::PlotPaint),
            "radius" => return Some(Property::PlotRadius),
            "stroke_width" => return Some(Property::PlotStrokeWidth),
            _ => {}
        }
    }
    match (name, field) {
        ("Axes.plot_line_graph" | "Axes.scatter", "points") => Some(Property::PlotPoints),
        _ => None,
    }
}
