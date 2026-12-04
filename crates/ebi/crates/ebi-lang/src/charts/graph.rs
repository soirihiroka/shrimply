//! Manim-style coordinate systems and composable mathematical plots.
mod draw;
mod sample;
mod spatial;

use super::*;
use crate::prelude::{element_parameters, parameter};
use ebi_core::math::chart::coordinates::{self, Axis, Domain};

pub(crate) use sample::sample;

type Values = OrdMap<String, Value>;

const NUMBER: Type = Type::Numeric(Unit::Number);
const LENGTH: Type = Type::Numeric(Unit::Length);
const ANGLE: Type = Type::Numeric(Unit::Angle);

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
    ToPoint,
    ToCoords,
    FromPolar,
    ToPolar,
    Labels,
    AxisLabels,
    XLabel,
    YLabel,
    XAxis,
    YAxis,
}

const METHODS: &[(&str, &str, Op)] = &[
    (
        "Axes.get_axes",
        "Draw the group of coordinate axes.",
        Op::Frame,
    ),
    (
        "Axes.get_origin",
        "Get the intersection of the displayed axes.",
        Op::Origin,
    ),
    (
        "Axes.get_tangent_line",
        "Draw a tangent to the graph at x.",
        Op::TangentLine,
    ),
    (
        "Axes.get_v_line_to_graph",
        "Draw a vertical guide to the graph at x.",
        Op::VerticalToGraph,
    ),
    (
        "Axes.get_h_line_to_graph",
        "Draw a horizontal guide to the graph at x.",
        Op::HorizontalToGraph,
    ),
    (
        "Axes.get_vertical_lines_to_graph",
        "Draw evenly spaced vertical guides up to a graph.",
        Op::VerticalLines,
    ),
    (
        "Axes.streamlines",
        "Integrate trajectories through a two-dimensional vector field.",
        Op::Streamlines,
    ),
    (
        "StreamLines",
        "Integrate trajectories through a two-dimensional vector field.",
        Op::Streamlines,
    ),
    (
        "Axes.frame",
        "Draw the axes, ticks, labels, and optional grid.",
        Op::Frame,
    ),
    ("Axes.plot", "Plot y = f(x).", Op::Plot),
    (
        "Axes.plot_parametric_curve",
        "Plot a curve defined by [x(t), y(t)].",
        Op::Parametric,
    ),
    (
        "Axes.plot_polar_graph",
        "Plot a radius as a function of angle in radians.",
        Op::Polar,
    ),
    (
        "Axes.plot_implicit_curve",
        "Plot the level set of a function f(x, y).",
        Op::Implicit,
    ),
    (
        "Axes.plot_derivative_graph",
        "Plot the numerical derivative of f(x).",
        Op::Derivative,
    ),
    (
        "Axes.plot_antiderivative_graph",
        "Plot the integral of f(x), starting at the lower bound.",
        Op::Integral,
    ),
    (
        "Axes.get_area",
        "Shade between f(x) and a baseline or a second function.",
        Op::Area,
    ),
    (
        "Axes.get_riemann_rectangles",
        "Approximate the signed area with rectangles.",
        Op::Riemann,
    ),
    (
        "Axes.get_secant_slope_group",
        "Draw the secant, rise, and run near an x value.",
        Op::Secant,
    ),
    (
        "Axes.get_lines_to_point",
        "Draw horizontal and vertical guides from a data point.",
        Op::Guides,
    ),
    (
        "Axes.get_vertical_line",
        "Draw a guide from the x-axis to a data point.",
        Op::Vertical,
    ),
    (
        "Axes.get_horizontal_line",
        "Draw a guide from the y-axis to a data point.",
        Op::Horizontal,
    ),
    (
        "Axes.input_to_graph_point",
        "Convert [x, f(x)] into local Ebi coordinates.",
        Op::GraphPoint,
    ),
    (
        "Axes.input_to_graph_coords",
        "Return [x, f(x)] in data coordinates.",
        Op::GraphCoords,
    ),
    (
        "Axes.i2gp",
        "Convert [x, f(x)] into local Ebi coordinates.",
        Op::GraphPoint,
    ),
    (
        "Axes.i2gc",
        "Return [x, f(x)] in data coordinates.",
        Op::GraphCoords,
    ),
    (
        "Axes.slope_of_tangent",
        "Estimate the tangent slope of f(x) at x.",
        Op::Tangent,
    ),
    (
        "Axes.angle_of_tangent",
        "Estimate the displayed tangent angle of f(x) at x.",
        Op::Angle,
    ),
    (
        "Axes.plot_line_graph",
        "Connect data points, optionally with a marker at each vertex.",
        Op::Line,
    ),
    ("Axes.scatter", "Plot data points as markers.", Op::Scatter),
    (
        "Axes.bar",
        "Draw vertical bars at their data x coordinates.",
        Op::Bars,
    ),
    (
        "Axes.get_vector",
        "Draw an arrow from the origin to a data point.",
        Op::Vector,
    ),
    (
        "Axes.vector_field",
        "Draw arrows for a sampled two-dimensional vector field.",
        Op::Field,
    ),
    (
        "Axes.coords_to_point",
        "Convert data coordinates to local Ebi lengths.",
        Op::ToPoint,
    ),
    (
        "Axes.point_to_coords",
        "Convert local Ebi lengths to data coordinates.",
        Op::ToCoords,
    ),
    (
        "Axes.c2p",
        "Convert data coordinates to local Ebi lengths.",
        Op::ToPoint,
    ),
    (
        "Axes.p2c",
        "Convert local Ebi lengths to data coordinates.",
        Op::ToCoords,
    ),
    (
        "Axes.n2p",
        "Convert [real, imaginary] to local Ebi lengths.",
        Op::ToPoint,
    ),
    (
        "Axes.p2n",
        "Convert local Ebi lengths to [real, imaginary].",
        Op::ToCoords,
    ),
    (
        "Axes.polar_to_point",
        "Convert [radius, theta] to local Ebi lengths.",
        Op::FromPolar,
    ),
    (
        "Axes.point_to_polar",
        "Convert local Ebi lengths to [radius, theta].",
        Op::ToPolar,
    ),
    (
        "Axes.get_graph_label",
        "Place a text label by a point of f(x).",
        Op::Labels,
    ),
    (
        "Axes.get_axis_labels",
        "Draw labels next to the axes.",
        Op::AxisLabels,
    ),
    (
        "Axes.get_x_axis_label",
        "Draw a label next to the x-axis.",
        Op::XLabel,
    ),
    (
        "Axes.get_y_axis_label",
        "Draw a label next to the y-axis.",
        Op::YLabel,
    ),
    ("Axes.get_x_axis", "Draw the x-axis.", Op::XAxis),
    ("Axes.get_y_axis", "Draw the y-axis.", Op::YAxis),
    (
        "FunctionGraph",
        "Plot y = f(x), with optional axes.",
        Op::Plot,
    ),
    (
        "ParametricFunction",
        "Plot a curve given by [x(t), y(t)].",
        Op::Parametric,
    ),
    (
        "ImplicitFunction",
        "Draw the level set of f(x, y).",
        Op::Implicit,
    ),
    (
        "ArrowVectorField",
        "Draw arrows for a sampled two-dimensional vector field.",
        Op::Field,
    ),
    (
        "BarChart",
        "Draw a categorical bar chart from values and optional names.",
        Op::Bars,
    ),
];

fn list(ty: Type, size: ListLength) -> Type {
    Type::List(Box::new(ty), size)
}

fn pair(ty: Type) -> Type {
    list(ty, ListLength::Exact(2))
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
            Self::Implicit => Some((2, NUMBER)),
            Self::Field | Self::Streamlines => Some((2, pair(NUMBER))),
            Self::Parametric => Some((1, pair(NUMBER))),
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
            | Self::VerticalLines => Some((1, NUMBER)),
            _ => None,
        }
    }
}

pub(super) fn builtins() -> impl Iterator<Item = Builtin> {
    let mut plot_parameters = vec![
        parameter("axes", axis_type(), true),
        parameter("children", list(Type::Element, ListLength::Unknown), false),
        parameter("hide_axes", Type::Bool, false),
        parameter("axis_fill", Paint::ty(), false),
    ];
    plot_parameters.extend(
        frame_parameters()
            .into_iter()
            .filter(|parameter| parameter.ty != Type::Bool),
    );
    let plot = visual(
        "Plot",
        "Lay out axes, series, and overlays in one shared coordinate space.",
        plot_parameters,
        Type::Element,
        false,
    );
    [
        ("Axes", "Define Cartesian plot coordinates."),
        (
            "NumberPlane",
            "Define Cartesian plot coordinates with a grid.",
        ),
        (
            "ComplexPlane",
            "Define a complex plane using [real, imaginary] pairs.",
        ),
        (
            "PolarPlane",
            "Define polar plot coordinates with circles and radial guides.",
        ),
    ]
    .into_iter()
    .map(|(name, doc)| {
        let mut params = vec![
            parameter("x_range", range(), false),
            parameter("y_range", range(), false),
            parameter("x_length", LENGTH, false),
            parameter("y_length", LENGTH, false),
            parameter("x_log_base", NUMBER, false),
            parameter("y_log_base", NUMBER, false),
        ];
        if name == "PolarPlane" {
            params.push(parameter("radius", NUMBER, false));
        }
        Builtin::pure(name, doc, params, axis_type(), evaluate)
    })
    .chain(["NumberLine", "UnitInterval"].into_iter().map(|name| {
        let mut params = vec![
            parameter("x_range", range(), false),
            parameter("length", LENGTH, false),
        ];
        params.extend(frame_parameters());
        visual(
            name,
            "Draw a number line with ticks and labels.",
            params,
            Type::Element,
            false,
        )
    }))
    .chain(
        METHODS
            .iter()
            .filter(|(name, _, _)| !name.contains('.'))
            .map(operation),
    )
    .chain([plot])
    .chain(spatial::builtins())
}

pub(crate) fn methods() -> &'static [Builtin] {
    static REGISTRY: std::sync::OnceLock<Vec<Builtin>> = std::sync::OnceLock::new();
    REGISTRY.get_or_init(|| {
        METHODS
            .iter()
            .filter(|(name, _, _)| name.contains('.'))
            .map(operation)
            .chain(spatial::methods())
            .collect()
    })
}

pub(crate) fn methods_for(receiver: &Type) -> impl Iterator<Item = &'static Builtin> {
    methods()
        .iter()
        .filter(move |builtin| builtin.parameters[0].ty.accepts(receiver))
}

pub(super) fn expensive(name: &str) -> Option<&'static str> {
    let op = op(name)?;
    match op {
        Op::ToPoint | Op::ToCoords | Op::FromPolar | Op::ToPolar | Op::Origin => None,
        _ if op.callback().is_some() => Some("graph function sampling"),
        _ => Some("plot geometry or text shaping"),
    }
}

fn frame_parameters() -> Vec<Parameter> {
    vec![
        parameter("font", Type::Font, false),
        parameter("font_size", LENGTH, false),
        parameter("show_labels", Type::Bool, false),
        parameter("tips", Type::Bool, false),
        parameter("stroke_width", LENGTH, false),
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
        common.retain(|candidate| !params.iter().any(|param| param.name == candidate.name));
        params.extend(common);
    }
    let mut builtin = Builtin::pure(name, doc, params, result, evaluate);
    if sampled {
        builtin.execute = Execution::Plot;
        builtin.check = sample::check;
    }
    builtin
}

fn operation(&(name, doc, op): &(&'static str, &'static str, Op)) -> Builtin {
    let p = |name, ty| parameter(name, ty, false);
    let req = |name, ty| parameter(name, ty, true);
    let method = name.contains('.');
    let mut params = Vec::new();
    if method {
        params.push(req("axes", axis_type()));
    }
    if op.callback().is_some() {
        params.push(req("function", Type::Unknown));
    }
    let points = || list(pair(NUMBER), ListLength::Unknown);
    let result = match op {
        Op::Origin => pair(LENGTH),
        Op::ToPoint | Op::FromPolar => {
            params.push(req("point", pair(NUMBER)));
            pair(LENGTH)
        }
        Op::ToCoords | Op::ToPolar => {
            params.push(req("point", pair(LENGTH)));
            pair(NUMBER)
        }
        Op::GraphPoint | Op::GraphCoords | Op::Tangent | Op::Angle => {
            params.extend([req("x", NUMBER), p("dx", NUMBER)]);
            match op {
                Op::GraphPoint => pair(LENGTH),
                Op::GraphCoords => pair(NUMBER),
                Op::Tangent => NUMBER,
                _ => ANGLE,
            }
        }
        _ => Type::Element,
    };
    match op {
        Op::Frame | Op::XAxis | Op::YAxis => params.extend(frame_parameters()),
        Op::Labels | Op::XLabel | Op::YLabel => {
            params.extend([
                req("text", Type::String),
                p("font", Type::Font),
                p("font_size", LENGTH),
            ]);
            if op == Op::Labels {
                params.push(req("x", NUMBER));
            }
        }
        Op::AxisLabels => params.extend([
            p("x_label", Type::String),
            p("y_label", Type::String),
            p("font", Type::Font),
            p("font_size", LENGTH),
        ]),
        Op::Guides | Op::Vertical | Op::Horizontal | Op::Vector => {
            params.extend([req("point", pair(NUMBER)), p("stroke_width", LENGTH)]);
        }
        Op::Line | Op::Scatter => {
            params.extend([req("points", points()), p("radius", LENGTH)]);
            if op == Op::Line {
                params.extend([p("add_vertex_dots", Type::Bool), p("stroke_width", LENGTH)]);
            }
        }
        Op::Bars => {
            if method {
                params.push(req("points", points()));
            } else {
                params.extend([
                    req("values", list(NUMBER, ListLength::Unknown)),
                    p("bar_names", list(Type::String, ListLength::Unknown)),
                    p("y_range", range()),
                    p("font", Type::Font),
                    p("font_size", LENGTH),
                ]);
            }
            params.extend([
                p("bar_width", NUMBER),
                p("baseline", NUMBER),
                p("colors", list(Type::Color, ListLength::Unknown)),
            ]);
        }
        Op::Secant | Op::TangentLine => {
            params.extend([req("x", NUMBER), p("dx", NUMBER), p("stroke_width", LENGTH)]);
            if op == Op::TangentLine {
                params.push(p("line_length", LENGTH));
            }
        }
        Op::VerticalToGraph | Op::HorizontalToGraph => {
            params.extend([req("x", NUMBER), p("stroke_width", LENGTH)])
        }
        Op::Origin => {}
        Op::GraphPoint | Op::GraphCoords | Op::Tangent | Op::Angle => {}
        _ => {
            let ranged = matches!(op, Op::Parametric | Op::Polar);
            params.extend([
                p(if ranged { "t_range" } else { "x_range" }, range()),
                p("samples", NUMBER),
                p("stroke_width", LENGTH),
            ]);
            if matches!(op, Op::Implicit | Op::Field | Op::Streamlines) {
                params.extend([p("y_range", range()), p("y_samples", NUMBER)]);
            }
            if !method {
                if !matches!(op, Op::Implicit | Op::Field | Op::Streamlines) {
                    params.push(p("y_range", range()));
                }
                params.push(p("axes", axis_type()));
            }
            match op {
                Op::Area | Op::Riemann => {
                    params.extend([
                        p("baseline", NUMBER),
                        p("bounded_function", Type::Unknown),
                        p("fill_opacity", NUMBER),
                    ]);
                    if op == Op::Riemann {
                        params.extend([
                            p("dx", NUMBER),
                            p(
                                "input_sample_type",
                                Type::string_choices(["left", "center", "right"]),
                            ),
                            p("negative_fill", Type::Color),
                        ]);
                    }
                }
                Op::Implicit => params.push(p("level", NUMBER)),
                Op::Integral => params.push(p("initial", NUMBER)),
                Op::Field => params.push(p("vector_scale", NUMBER)),
                Op::Streamlines => params.extend([p("steps", NUMBER), p("dt", NUMBER)]),
                Op::Plot | Op::Parametric | Op::Polar => {
                    params.push(p("discontinuities", list(NUMBER, ListLength::Unknown)));
                    if op == Op::Plot {
                        params.push(p("parameter", NUMBER));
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
        .find_map(|(candidate, _, op)| (*candidate == name).then_some(*op))
}

fn domain(args: &Values, name: &str, default: [f64; 2]) -> Result<Domain, String> {
    let result = match args.get(name) {
        Some(range) => Domain::new(&range.vector()?.0),
        None => Domain::new(&default),
    };
    result.map_err(|error| format!("{name}: {error}"))
}

#[derive(Clone, Copy)]
struct Coordinates {
    x: Axis,
    y: Axis,
}

impl Coordinates {
    fn read(args: &Values) -> Result<Self, String> {
        let settings = match args.get("axes") {
            Some(Value::Record(fields)) => fields,
            Some(_) => return Err("expected plot axes".into()),
            None => args,
        };
        Ok(Self {
            x: coordinates::axis(settings, "x", [-5., 5.], 320., 1.)?,
            y: coordinates::axis(settings, "y", [-3., 3.], 180., -1.)?,
        })
    }

    fn point(self, [x, y]: [f64; 2]) -> Result<[f64; 2], String> {
        Ok([self.x.coordinate(x)?, self.y.coordinate(y)?])
    }
}

fn make_axes(name: &str, args: &Values) -> Result<Value, String> {
    let plane = match name {
        "Axes" => "cartesian",
        "NumberPlane" => "grid",
        "ComplexPlane" => "complex",
        "PolarPlane" => "polar",
        _ => unreachable!(),
    };
    let mut fields = args.clone();
    if name == "PolarPlane" {
        let radius = positive(num(args, "radius", 4.)?, "radius")?;
        for key in ["x_range", "y_range"] {
            fields
                .entry(key.into())
                .or_insert(Value::from_vector(vec![-radius, radius], Unit::Number)?);
        }
        fields
            .entry("y_length".into())
            .or_insert(scalar(num(args, "x_length", 320.)?, Unit::Length)?);
        fields.remove("radius");
    }
    let axes = Coordinates::read(&fields)?;
    for (range, size, log, axis) in [
        ("x_range", "x_length", "x_log_base", axes.x),
        ("y_range", "y_length", "y_log_base", axes.y),
    ] {
        fields
            .entry(range.into())
            .or_insert(Value::from_vector(axis.domain.ends.into(), Unit::Number)?);
        let [start, end] = axis.span();
        fields
            .entry(size.into())
            .or_insert(scalar((end - start).abs(), Unit::Length)?);
        fields
            .entry(log.into())
            .or_insert(scalar(0., Unit::Number)?);
    }
    fields.insert("plane".into(), Value::String(plane.into()));
    Ok(Value::Record(fields))
}

pub(crate) fn evaluate(name: &str, args: &Values, context: Context<'_>) -> Result<Value, String> {
    if let Some(operation) = math::chart::projection::native::Op::from_method(name) {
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
        ("Scene3D" | "Plot3D", "camera") => Some(Property::PlotCamera),
        ("Scene3D" | "Plot3D", "depth") => Some(Property::PlotDepth),
        ("Scene3D" | "Plot3D", "series" | "children") => Some(Property::PlotSeries),
        ("Axes.plot_line_graph" | "Axes.scatter", "points") => Some(Property::PlotPoints),
        _ => None,
    }
}
