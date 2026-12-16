//! Manim-style coordinate systems and composable mathematical plots.
mod draw;
mod sample;
mod spatial;

use super::*;
use crate::prelude::{Execution, element_parameters, op_builtin};
use ebi_core::math::chart::coordinates::{self, Axis, Domain};

pub(crate) use sample::sample;

type ArgMap = OrdMap<String, Value>;

const PLANES: &[(&str, &str, &str)] = &[
    ("Axes", "cartesian", "Define Cartesian plot coordinates."),
    (
        "NumberPlane",
        "grid",
        "Define Cartesian plot coordinates with a grid.",
    ),
    (
        "ComplexPlane",
        "complex",
        "Define a complex plane using [real, imaginary] pairs.",
    ),
    (
        "PolarPlane",
        "polar",
        "Define polar plot coordinates with circles and radial guides.",
    ),
];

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
    Lines,
    Scatter,
    Bars,
    Vector,
    Field,
    Streamlines,
    DeformGrid,
    DeformPath,
    TangentLine,
    VerticalToGraph,
    HorizontalToGraph,
    VerticalLines,
    Origin,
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
    "Axes.deform_grid"                 => DeformGrid,        "Map a grid through a two-coordinate function, blending from the original by progress.";
    "Axes.deform_path"                 => DeformPath,        "Subdivide each straight edge and map it through a two-coordinate function.";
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
    "Axes.plot_line_collection"        => Lines,             "Draw data traces with optional per-series colors and vertical offset in data units.";
    "Axes.plot_line_graph"             => Line,              "Connect data points, optionally with a marker at each vertex.";
    "Axes.scatter"                     => Scatter,           "Plot data points as markers.";
    "Axes.bar"                         => Bars,              "Draw vertical bars at their data x coordinates.";
    "Axes.get_vector"                  => Vector,            "Draw an arrow from the origin to a data point.";
    "Axes.vector_field"                => Field,             "Draw arrows for a sampled two-dimensional vector field.";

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
    "BarChart"                         => Bars,              "Draw categorical bars from values or a matrix of grouped or stacked series.";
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
            Self::Field | Self::Streamlines | Self::DeformPath | Self::DeformGrid => {
                Some((2, Type::vec(Type::number(), 2)))
            }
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
    let plot = visual(
        "Plot",
        "Lay out axes, series, and overlays in one shared coordinate space.",
        params![
            "axes": axis_type(),
            ?"children": Type::list(Type::Element),
            ?"hide_axes": Type::Bool,
            ?"edge_axes": Type::Bool,
            ?"axis_fill": Paint::ty(),
            ..frame_parameters().into_iter().filter(|p| p.ty != Type::Bool),
        ],
        Type::Element,
        false,
    );
    PLANES
        .iter()
        .map(|&(name, _, doc)| {
            let mut params = params![
                ?"x_range": range(),
                ?"y_range": range(),
                ?"x_length": Type::length(),
                ?"y_length": Type::length(),
                ?"x_log_base": Type::number(),
                ?"y_log_base": Type::number(),
            ];
            if name == "PolarPlane" {
                params.extend(params![?"radius": Type::number()]);
            }
            Builtin::pure(name, doc, params, axis_type(), evaluate)
        })
        .chain(["NumberLine", "UnitInterval"].into_iter().map(|name| {
            visual(
                name,
                "Draw a number line with ticks and labels.",
                params![?"x_range": range(), ?"length": Type::length(), ..frame_parameters()],
                Type::Element,
                false,
            )
        }))
        .chain(
            METHODS
                .iter()
                .filter(|(n, _, _)| !n.contains('.'))
                .map(operation),
        )
        .chain([plot])
        .chain(spatial::builtins())
}

pub(crate) fn methods() -> &'static [Builtin] {
    static REGISTRY: std::sync::OnceLock<Vec<Builtin>> = std::sync::OnceLock::new();
    REGISTRY.get_or_init(|| {
        let mut methods = METHODS
            .iter()
            .filter(|(n, _, _)| n.contains('.'))
            .map(operation)
            .chain(spatial::methods())
            .chain(
                math::projection::native::Op::AXIS_METHODS
                    .iter()
                    .map(|&(name, op)| {
                        op_builtin(name, op.declaration().1, op.signature(), evaluate)
                    }),
            )
            .collect::<Vec<_>>();
        super::retained::register(&mut methods);
        methods
    })
}

pub(crate) fn callback(name: &str) -> Option<(usize, Type)> {
    op(name)
        .and_then(Op::callback)
        .or_else(|| spatial::callback(name))
}

pub(super) fn expensive(name: &str) -> Option<&'static str> {
    let op = op(name)?;
    match op {
        Op::Origin => None,
        _ if op.callback().is_some() => Some("graph function sampling"),
        _ => Some("plot geometry or text shaping"),
    }
}

fn frame_parameters() -> Vec<Parameter> {
    params![
        ?"font": Type::Font,
        ?"font_size": Type::length(),
        ?"show_labels": Type::Bool,
        ?"tips": Type::Bool,
        ?"stroke_width": Type::length(),
    ]
}

fn visual(
    name: &'static str,
    doc: &'static str,
    mut params: Vec<Parameter>,
    result: Type,
    sampled: bool,
) -> Builtin {
    // Keep the original positional slot for function graphs. New callback
    // parameters follow all existing arguments.
    let function_graph = matches!(name, "Axes.plot" | "FunctionGraph");
    if function_graph {
        params.push(crate::prelude::opt("parameter", Type::number()));
    }
    if result == Type::Element {
        let mut common = element_parameters();
        common.retain(|c| !params.iter().any(|p| p.name == c.name));
        params.extend(common);
    }
    if name == "Axes.scatter" {
        params.extend(
            params![?"colors": Type::list(Type::Color), ?"radii": Type::list(Type::length())],
        );
    }
    if name == "BarChart" {
        params.extend(params![?"horizontal":Type::Bool, ?"stacked":Type::Bool, ?"x_range":range()]);
    }
    if sampled {
        if !function_graph {
            params.push(crate::prelude::opt("parameter", Type::number()));
        }
        if matches!(op(name), Some(Op::Parametric | Op::Polar)) {
            params.extend(params![?"progress": Type::number(), ?"span": Type::number()]);
        }
        Builtin::new(
            name,
            doc,
            params,
            result,
            Execution::Plot {
                cache_expressions: true,
            },
        )
        .with_check(sample::check)
    } else {
        Builtin::pure(name, doc, params, result, evaluate)
    }
}

fn operation(&(name, doc, op): &(&'static str, &'static str, Op)) -> Builtin {
    let (num, len) = (Type::number(), Type::length());
    let pair = |ty| Type::vec(ty, 2);
    let points = || Type::list(pair(num.clone()));
    let method = name.contains('.');
    let mut ps = Vec::new();
    if method {
        ps.extend(params!["axes": axis_type()]);
    }
    if op.callback().is_some() {
        ps.extend(params!["function": Type::Unknown]);
    }
    let result = match op {
        Op::Origin => pair(len.clone()),
        Op::GraphPoint | Op::GraphCoords | Op::Tangent | Op::Angle => {
            ps.extend(params!["x": num.clone(), ?"dx": num.clone()]);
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
        Op::Frame | Op::XAxis | Op::YAxis => ps.extend(frame_parameters()),
        Op::Labels | Op::XLabel | Op::YLabel => {
            ps.extend(params!["text": Type::String, ?"font": Type::Font, ?"font_size": len.clone()]);
            if op == Op::Labels {
                ps.extend(params!["x": num.clone()]);
            }
        }
        Op::AxisLabels => ps.extend(params![
            ?"x_label": Type::String, ?"y_label": Type::String, ?"font": Type::Font, ?"font_size": len.clone(),
        ]),
        Op::Guides | Op::Vertical | Op::Horizontal | Op::Vector => {
            ps.extend(params!["point": pair(num.clone()), ?"stroke_width": len.clone()]);
        }
        Op::DeformGrid | Op::DeformPath => {
            if op == Op::DeformPath {
                ps.extend(params!["points": points(), ?"closed": Type::Bool]);
            }
            ps.extend(params![?"progress": num.clone(), ?"samples": num.clone(), ?"stroke_width": len.clone()]);
        }
        Op::Lines => ps.extend(params!["lines": Type::list(points()), ?"colors": Type::list(Type::Color), ?"y_offset": num.clone(), ?"stroke_width": len.clone()]),
        Op::Line | Op::Scatter => {
            ps.extend(params!["points": points(), ?"radius": len.clone()]);
            if op == Op::Line {
                ps.extend(params![?"add_vertex_dots": Type::Bool, ?"stroke_width": len.clone()]);
            }
        }
        Op::Bars => {
            if method {
                ps.extend(params!["points": points()]);
            } else {
                ps.extend(params![
                    "values": Type::union_of([Type::list(num.clone()),Type::list(Type::list(num.clone()))]), ?"bar_names": Type::list(Type::String),
                    ?"y_range": range(), ?"font": Type::Font, ?"font_size": len.clone(),
                ]);
            }
            ps.extend(params![?"bar_width": num.clone(), ?"baseline": num.clone(), ?"colors": Type::list(Type::Color)]);
        }
        Op::Secant | Op::TangentLine => {
            ps.extend(params!["x": num.clone(), ?"dx": num.clone(), ?"stroke_width": len.clone()]);
            if op == Op::TangentLine {
                ps.extend(params![?"line_length": len.clone()]);
            }
        }
        Op::VerticalToGraph | Op::HorizontalToGraph => {
            ps.extend(params!["x": num.clone(), ?"stroke_width": len.clone()]);
        }
        Op::Origin | Op::GraphPoint | Op::GraphCoords | Op::Tangent | Op::Angle => {
        }
        _ => {
            let ranged = matches!(op, Op::Parametric | Op::Polar);
            let two_d = matches!(op, Op::Implicit | Op::Field | Op::Streamlines);
            ps.push(crate::prelude::opt(if ranged { "t_range" } else { "x_range" }, range()));
            ps.extend(params![?"samples": num.clone(), ?"stroke_width": len.clone()]);
            if two_d {
                ps.extend(params![?"y_range": range(), ?"y_samples": num.clone()]);
            }
            if !method {
                if !two_d {
                    ps.extend(params![?"y_range": range()]);
                }
                ps.extend(params![?"axes": axis_type()]);
            }
            match op {
                Op::Area | Op::Riemann => {
                    ps.extend(params![
                        ?"baseline": num.clone(), ?"bounded_function": Type::Unknown, ?"fill_opacity": num.clone(),
                    ]);
                    if op == Op::Riemann {
                        ps.extend(params![
                            ?"dx": num.clone(),
                            ?"input_sample_type": Type::string_choices(["left", "center", "right"]),
                            ?"negative_fill": Type::Color,
                        ]);
                    }
                }
                Op::Implicit => ps.extend(params![?"level": num.clone()]),
                Op::Integral => ps.extend(params![?"initial": num.clone()]),
                Op::Field => ps.extend(params![?"vector_scale": num.clone()]),
                Op::Streamlines => ps.extend(params![?"steps": num.clone(), ?"dt": num.clone()]),
                Op::Plot | Op::Parametric | Op::Polar => {
                    ps.extend(params![?"discontinuities": Type::list(num.clone())]);
                }
                _ => {}
            }
        }
    }
    visual(name, doc, ps, result, op.callback().is_some())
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
        Ok(Self(out.try_into().expect("axis count")))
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
        Self::read(args, coordinates::SPECS_2D)
    }
    fn size(self) -> [f64; 2] {
        self.0.map(|axis| {
            let [start, end] = axis.span();
            (end - start).abs()
        })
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
        Self::read(args, coordinates::SPECS_3D)
    }
}

fn make_axes(name: &str, plane: &str, args: &ArgMap) -> Result<Value, String> {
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
    if let Some(&(_, plane, _)) = PLANES.iter().find(|&&(n, _, _)| n == name) {
        return make_axes(name, plane, args);
    }
    draw::evaluate(name, args, context)
}

pub(crate) fn retained_property(name: &str, field: &str) -> Option<Property> {
    if matches!(
        name,
        "Axes.plot"
            | "FunctionGraph"
            | "Axes.plot_line_graph"
            | "Axes.scatter"
            | "Axes.deform_grid"
            | "Axes.deform_path"
    ) {
        match field {
            "fill" => return Some(Property::PlotPaint),
            "radius" => return Some(Property::PlotRadius),
            "stroke_width" => return Some(Property::PlotStrokeWidth),
            _ => {}
        }
    }
    match (name, field) {
        ("Axes.deform_grid" | "Axes.deform_path", "progress") => Some(Property::PlotProgress),
        ("Axes.plot_line_graph" | "Axes.scatter", "points") => Some(Property::PlotPoints),
        _ => None,
    }
}
