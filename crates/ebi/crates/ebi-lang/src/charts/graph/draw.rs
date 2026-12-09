use super::*;
use crate::charts::plots::{boolean, fraction, numbers, text};
use ika::layout::graph::Axis as PlotAxis;

enum FrameLayer {
    Complete,
    Grid,
    Axes,
}

fn frame(
    name: &str,
    args: &Values,
    context: &Context<'_>,
    op: Op,
    layer: FrameLayer,
) -> Result<Value, String> {
    let mut chart = Chart::new(name, args, context)?;
    Plot {
        axes: Coordinates::read(args)?,
        args,
        chart: &mut chart,
        ink: &color(args, "fill", "light3")?,
        width: positive(num(args, "stroke_width", 2.)?, "stroke_width")?,
    }
    .frame(op, layer)?;
    chart.finish()
}

pub(super) fn evaluate(
    name: &str,
    args: &Values,
    mut context: Context<'_>,
) -> Result<Value, String> {
    let operation = op(name);
    if let Some(op @ (Op::Frame | Op::XAxis | Op::YAxis)) = operation {
        return frame(name, args, &context, op, FrameLayer::Complete);
    }
    let mut axes = Coordinates::read(args)?;
    let mut chart = Chart::new(name, args, &context)?;
    let ink = color(
        args,
        "fill",
        if matches!(name, "NumberLine" | "UnitInterval")
            || matches!(operation, Some(Op::XLabel | Op::YLabel | Op::AxisLabels))
        {
            "light3"
        } else {
            "blue2"
        },
    )?;
    let width = positive(num(args, "stroke_width", 2.)?, "stroke_width")?;
    if matches!(name, "NumberLine" | "UnitInterval") {
        let (ends, length) = if name == "UnitInterval" {
            ([0., 1.], 320.)
        } else {
            ([-5., 5.], 320.)
        };
        let half = positive(num(args, "length", length)?, "length")? / 2.;
        let x = Axis::new(domain(args, "x_range", ends)?, [-half, half], None)?;
        let baseline = AxisStyle::read(args, &ink, width)?;
        baseline.draw(&mut chart, "x", x, 0., false, false)?;
        return chart.finish();
    }
    let op = operation.ok_or_else(|| format!("unknown plot '{name}'"))?;
    if op == Op::Origin {
        let [x, y] = axes.point([axes.x.baseline(), axes.y.baseline()])?;
        return vec2(x, y);
    }
    let sampled = args
        .get("sampled")
        .map(|list| {
            list.list()?
                .iter()
                .map(|value| Ok(value.vector()?.0))
                .collect::<Result<Vec<_>, String>>()
        })
        .transpose()?
        .unwrap_or_default();
    if !sampled.is_empty() {
        context.charge_work(sampled.len())?;
    }
    let mut plot = Plot {
        axes,
        args,
        chart: &mut chart,
        ink: &ink,
        width,
    };
    match op {
        Op::AxisLabels | Op::XLabel | Op::YLabel => plot.labels(op)?,
        Op::Derivative | Op::Integral | Op::Polar | Op::Parametric => {
            let breaks = if args.contains_key("discontinuities") {
                numbers(args, "discontinuities")?
            } else {
                vec![]
            };
            plot.path(&sampled, &breaks)?;
        }
        Op::Implicit => {
            for (i, line) in sampled.iter().enumerate() {
                plot.guide(
                    &format!("segment/{i}"),
                    [line[0], line[1]],
                    [line[2], line[3]],
                )?;
            }
        }
        Op::Plot | Op::Line | Op::Scatter => {
            use ebi_core::math::projection::{Plane, Plot, read_points};
            let (points, breaks) = if op == Op::Plot {
                let points = sampled.iter().map(|row| [row[0], row[1]]).collect();
                let breaks = args
                    .get("discontinuities")
                    .map(|_| numbers(args, "discontinuities"))
                    .transpose()?
                    .unwrap_or_default();
                (points, breaks)
            } else {
                let points = read_points(required(args, "points")?, Unit::Number)?;
                context.charge_work(points.len())?;
                (points, Vec::new())
            };
            return native::projected_element(
                args,
                &context,
                Plot::Plane(Box::new(Plane {
                    axes: [axes.x, axes.y],
                    points: Arc::new(points),
                    breaks: Arc::new(breaks),
                    lines: op != Op::Scatter,
                    dots: op == Op::Scatter || boolean(args, "add_vertex_dots", false)?,
                    radius: math::from_f64(positive(num(args, "radius", 3.)?, "radius")?)?,
                    width: math::from_f64(width)?,
                    paint: Paint::from_value(&ink)?,
                    limit: context.limits.max_elements,
                })),
                [
                    axes.x.span()[1] - axes.x.span()[0],
                    axes.y.span()[0] - axes.y.span()[1],
                ],
            );
        }
        Op::Bars => {
            let values = if name == "BarChart" {
                let values = numbers(args, "values")?;
                context.charge_work(values.len())?;
                let baseline = num(args, "baseline", 0.)?;
                let mut extents = values.clone();
                extents.push(baseline);
                let ends = math::chart::plot::extent(&extents, 0.08, false)?;
                axes.y = Axis::new(domain(args, "y_range", ends)?, axes.y.span(), None)?;
                axes.x = Axis::new(
                    Domain::new(&[-0.5, (values.len() as f64 - 0.5).max(0.5)])?,
                    axes.x.span(),
                    None,
                )?;
                plot.axes = axes;
                let axis_ink = color(&Values::new(), "fill", "light3")?;
                let style = AxisStyle::read(args, &axis_ink, 1.)?;
                style.draw(plot.chart, "y", axes.y, axes.x.span()[0], true, false)?;
                values
                    .into_iter()
                    .enumerate()
                    .map(|(i, y)| [i as f64, y])
                    .collect()
            } else {
                let values = required(args, "points")?.list()?;
                context.charge_work(values.len())?;
                values
                    .iter()
                    .map(|value| Ok(value.vec2()?.values))
                    .collect::<Result<Vec<_>, String>>()?
            };
            plot.bars(&values)?;
        }
        Op::Area => {
            let mut polygon = Vec::with_capacity(sampled.len() * 2);
            for row in &sampled {
                polygon.push(axes.point([row[0], row[1]])?);
            }
            for row in sampled.iter().rev() {
                polygon.push(axes.point([row[0], row[2]])?);
            }
            plot.chart.path(
                "area",
                &polygon,
                &ink,
                None,
                fraction(args, "fill_opacity", 0.3)?,
            )?;
        }
        Op::Riemann => {
            let negative = color(args, "negative_fill", "orange3")?;
            let opacity = fraction(args, "fill_opacity", 0.55)?;
            for (i, row) in sampled.iter().enumerate() {
                plot.rectangle(
                    &format!("rect/{i}"),
                    [row[0], row[3]],
                    [row[1], row[2]],
                    if row[2] < row[3] { &negative } else { &ink },
                    opacity,
                )?;
            }
        }
        Op::GraphCoords | Op::GraphPoint | Op::Labels => {
            let [x, y] = [sampled[0][0], sampled[0][1]];
            if op == Op::GraphCoords {
                return Value::from_vector(vec![x, y], Unit::Number);
            }
            let [left, top] = axes.point([x, y])?;
            if op == Op::GraphPoint {
                return vec2(left, top);
            }
            let style = AxisStyle::read(args, &ink, width)?;
            style.label(
                plot.chart,
                "label",
                [left + style.size / 2., top - style.size],
                required(args, "text")?.string()?,
            )?;
        }
        Op::Secant | Op::Tangent | Op::Angle | Op::TangentLine => {
            let a = [sampled[0][0], sampled[0][1]];
            let b = [sampled[1][0], sampled[1][1]];
            if op == Op::Tangent {
                return scalar(
                    math::float_arithmetic("/", b[1] - a[1], b[0] - a[0])?,
                    Unit::Number,
                );
            }
            if op == Op::Angle {
                let a = axes.point(a)?;
                let b = axes.point(b)?;
                return scalar((a[1] - b[1]).atan2(b[0] - a[0]).to_degrees(), Unit::Angle);
            }
            if op == Op::TangentLine {
                let start = axes.point(a)?;
                let end = axes.point(b)?;
                let at = axes.point([sampled[2][0], sampled[2][1]])?;
                let slope = [end[0] - start[0], end[1] - start[1]];
                let half = positive(num(args, "line_length", 70.)?, "line_length")? / 2.;
                let magnitude = slope[0].hypot(slope[1]);
                if magnitude == 0. {
                    return Err("tangent direction is undefined".into());
                }
                let endpoints = [-1., 1.].map(|sign| {
                    std::array::from_fn(|i| at[i] + sign * half * slope[i] / magnitude)
                });
                plot.chart
                    .line("tangent", endpoints[0], endpoints[1], &ink, width, 1.)?;
                return chart.finish();
            }
            let corner = [b[0], a[1]];
            plot.guide("secant", a, b)?;
            plot.guide("run", a, corner)?;
            plot.guide("rise", corner, b)?;
        }
        Op::Guides | Op::Vertical | Op::Horizontal | Op::Vector => {
            let point @ [x, y] = required(args, "point")?.vec2()?.values;
            if op == Op::Vector {
                plot.arrow("vector", [axes.x.baseline(), axes.y.baseline()], point)?;
            } else {
                if op != Op::Horizontal {
                    plot.guide("vertical", [x, axes.y.baseline()], point)?;
                }
                if op != Op::Vertical {
                    plot.guide("horizontal", [axes.x.baseline(), y], point)?;
                }
            }
        }
        Op::VerticalToGraph | Op::VerticalLines | Op::HorizontalToGraph => {
            for (i, row) in sampled.iter().enumerate() {
                let point @ [x, y] = [row[0], row[1]];
                let from = if op == Op::HorizontalToGraph {
                    [axes.x.baseline(), y]
                } else {
                    [x, axes.y.baseline()]
                };
                plot.guide(&format!("guide/{i}"), from, point)?;
            }
        }
        Op::Streamlines => {
            for (i, path) in sampled.chunk_by(|a, b| a[0] == b[0]).enumerate() {
                let points = path
                    .iter()
                    .map(|row| axes.point([row[1], row[2]]))
                    .collect::<Result<Vec<_>, String>>()?;
                plot.chart
                    .path(&format!("streamline/{i}"), &points, &ink, Some(width), 1.)?;
            }
        }
        Op::Field => {
            let scale = positive(num(args, "vector_scale", 0.3)?, "vector_scale")?;
            for (i, row) in sampled.iter().enumerate() {
                let [x, y, u, v] = [row[0], row[1], row[2], row[3]];
                plot.arrow(
                    &format!("vector/{i}"),
                    [x, y],
                    [x + u * scale, y + v * scale],
                )?;
            }
        }
        Op::Frame
        | Op::XAxis
        | Op::YAxis
        | Op::ToPoint
        | Op::ToCoords
        | Op::FromPolar
        | Op::ToPolar
        | Op::Origin => unreachable!(),
    }
    chart.finish()
}

struct Plot<'a, 'b> {
    axes: Coordinates,
    args: &'a Values,
    chart: &'a mut Chart<'b>,
    ink: &'a Value,
    width: f64,
}

impl Plot<'_, '_> {
    fn path(&mut self, points: &[Vec<f64>], breaks: &[f64]) -> Result<(), String> {
        let bounds = [self.axes.x.span(), {
            let mut y = self.axes.y.span();
            y.reverse();
            y
        }];
        let segments = points
            .windows(2)
            .map(|pair| {
                let [a, b] = pair else { unreachable!() };
                Ok(
                    if a.len() == 3 && breaks.iter().any(|&x| (a[2]..=b[2]).contains(&x)) {
                        None
                    } else {
                        coordinates::clip(
                            self.axes.point([a[0], a[1]])?,
                            self.axes.point([b[0], b[1]])?,
                            bounds,
                        )
                    },
                )
            })
            .collect::<Result<Vec<_>, String>>()?;
        for (i, path) in coordinates::paths(segments).into_iter().enumerate() {
            self.chart
                .path(&format!("curve/{i}"), &path, self.ink, Some(self.width), 1.)?;
        }
        Ok(())
    }

    fn guide(&mut self, key: &str, a: [f64; 2], b: [f64; 2]) -> Result<(), String> {
        self.chart.line(
            key,
            self.axes.point(a)?,
            self.axes.point(b)?,
            self.ink,
            self.width,
            1.,
        )
    }

    fn arrow(&mut self, key: &str, a: [f64; 2], b: [f64; 2]) -> Result<(), String> {
        let a = self.axes.point(a)?;
        let b = self.axes.point(b)?;
        self.chart.line(key, a, b, self.ink, self.width, 1.)?;
        arrow_tip(
            self.chart,
            &format!("{key}/tip"),
            a,
            b,
            self.ink,
            self.width,
        )
    }

    fn rectangle(
        &mut self,
        key: &str,
        a: [f64; 2],
        b: [f64; 2],
        ink: &Value,
        opacity: f64,
    ) -> Result<(), String> {
        let [x0, y0] = self.axes.point(a)?;
        let [x1, y1] = self.axes.point(b)?;
        if x0 != x1 && y0 != y1 {
            self.chart.path(
                key,
                &[[x0, y0], [x1, y0], [x1, y1], [x0, y1]],
                ink,
                None,
                opacity,
            )?;
        }
        Ok(())
    }

    fn bars(&mut self, values: &[[f64; 2]]) -> Result<(), String> {
        let baseline = num(self.args, "baseline", self.axes.y.baseline())?;
        let half = positive(num(self.args, "bar_width", 0.7)?, "bar_width")? / 2.;
        let colors = self.args.get("colors").map(Value::list).transpose()?;
        let labels = self.args.get("bar_names").map(Value::list).transpose()?;
        if labels.is_some_and(|labels| labels.len() != values.len()) {
            return Err("BarChart needs exactly one name per bar".into());
        }
        if colors.is_some_and(|colors| colors.is_empty()) {
            return Err("colors must contain at least one color".into());
        }
        let style = AxisStyle::read(self.args, self.ink, self.width)?;
        for (index, &[x, y]) in values.iter().enumerate() {
            let ink = colors.map_or(self.ink, |colors| &colors[index % colors.len()]);
            self.rectangle(
                &format!("bar/{index}"),
                [x - half, baseline],
                [x + half, y],
                ink,
                1.,
            )?;
            if let Some(labels) = labels {
                let [x, y] = self.axes.point([x, baseline])?;
                style.label(
                    self.chart,
                    &format!("name/{index}"),
                    [x, y + style.size],
                    labels[index].string()?,
                )?;
            }
        }
        Ok(())
    }

    fn frame(&mut self, op: Op, layer: FrameLayer) -> Result<(), String> {
        let ink = self.ink;
        let axes = self.axes;
        let plane = self
            .args
            .get("axes")
            .map(|value| field(value, "plane")?.string())
            .transpose()?
            .unwrap_or("cartesian");
        if op == Op::Frame && !matches!(layer, FrameLayer::Axes) {
            let xs = axes.x.span();
            let ys = axes.y.span();
            if plane == "polar" {
                let radius = axes.x.domain.ends[1].min(axes.y.domain.ends[1]);
                let radial = Domain::new(&[0., radius, 1.])?;
                for (index, radius) in radial.samples(4)?.into_iter().enumerate().skip(1) {
                    let points = (0..=64)
                        .map(|step| {
                            axes.point(coordinates::polar(
                                radius,
                                std::f64::consts::TAU * step as f64 / 64.,
                            ))
                        })
                        .collect::<Result<Vec<_>, _>>()?;
                    self.chart.path(
                        &format!("circle/{index}"),
                        &points,
                        ink,
                        Some(self.width / 2.),
                        0.2,
                    )?;
                }
                for step in 0..12 {
                    let angle = std::f64::consts::TAU * step as f64 / 12.;
                    self.chart.line(
                        &format!("ray/{step}"),
                        axes.point([0., 0.])?,
                        axes.point(coordinates::polar(radius, angle))?,
                        ink,
                        self.width / 2.,
                        0.2,
                    )?;
                }
            } else if plane != "cartesian" {
                for (name, scale, across, direction) in [
                    ("x", axes.x, ys, PlotAxis::Horizontal),
                    ("y", axes.y, xs, PlotAxis::Vertical),
                ] {
                    for (index, tick) in scale.ticks()?.into_iter().enumerate() {
                        let at = scale.coordinate(tick)?;
                        let [start, end] = direction.mark(at, across);
                        self.chart.line(
                            &format!("grid/{name}/{index}"),
                            start,
                            end,
                            ink,
                            self.width / 2.,
                            0.2,
                        )?;
                    }
                }
            }
        }
        if matches!(layer, FrameLayer::Grid) {
            return Ok(());
        }
        let edge_axes = boolean(self.args, "edge_axes", false)?;
        let baseline = |axis: Axis| {
            if edge_axes {
                Ok(axis.span()[0])
            } else {
                axis.coordinate(axis.baseline())
            }
        };
        let mut style = AxisStyle::read(self.args, ink, self.width)?;
        style.tips &= !edge_axes;
        if op != Op::YAxis {
            style.draw(self.chart, "x", axes.x, baseline(axes.y)?, false, false)?;
        }
        if op != Op::XAxis {
            style.show_zero =
                edge_axes || op == Op::YAxis || axes.x.baseline() != 0. || axes.y.baseline() != 0.;
            style.draw(
                self.chart,
                "y",
                axes.y,
                baseline(axes.x)?,
                true,
                plane == "complex",
            )?;
        }
        Ok(())
    }

    fn labels(&mut self, op: Op) -> Result<(), String> {
        let style = AxisStyle::read(self.args, self.ink, self.width)?;
        for (vertical, name, fallback) in [(false, "x_label", "x"), (true, "y_label", "y")] {
            if (op == Op::XLabel && vertical) || (op == Op::YLabel && !vertical) {
                continue;
            }
            let (axis, across) = if vertical {
                (self.axes.y, self.axes.x)
            } else {
                (self.axes.x, self.axes.y)
            };
            let offset = style.size * 0.75;
            let baseline = across.coordinate(across.baseline())?;
            let at = if vertical {
                [baseline, axis.span()[1] - offset]
            } else {
                [axis.span()[1] + offset, baseline]
            };
            style.label(
                self.chart,
                name,
                at,
                text(
                    self.args,
                    if op == Op::AxisLabels { name } else { "text" },
                    fallback,
                )?,
            )?;
        }
        Ok(())
    }
}

struct AxisStyle<'a> {
    font: Value,
    ink: &'a Value,
    width: f64,
    size: f64,
    show_labels: bool,
    show_zero: bool,
    tips: bool,
}

impl<'a> AxisStyle<'a> {
    fn read(args: &Values, ink: &'a Value, width: f64) -> Result<Self, String> {
        Ok(Self {
            font: args
                .get("font")
                .cloned()
                .unwrap_or_else(|| Value::Font(Font::default())),
            ink,
            width,
            size: positive(num(args, "font_size", 12.)?, "font_size")?,
            show_labels: boolean(args, "show_labels", true)?,
            show_zero: true,
            tips: boolean(args, "tips", true)?,
        })
    }

    fn draw(
        &self,
        chart: &mut Chart<'_>,
        key: &str,
        axis: Axis,
        baseline: f64,
        vertical: bool,
        imaginary: bool,
    ) -> Result<(), String> {
        let direction = if vertical {
            PlotAxis::Vertical
        } else {
            PlotAxis::Horizontal
        };
        let [a, b] = direction.line(axis.span(), baseline);
        chart.line(&format!("{key}/axis"), a, b, self.ink, self.width, 0.85)?;
        if self.tips {
            arrow_tip(chart, &format!("{key}/tip"), a, b, self.ink, self.width)?;
        }
        let ticks = axis.ticks()?;
        let min_gap = ticks
            .windows(2)
            .map(|pair| Ok((axis.coordinate(pair[1])? - axis.coordinate(pair[0])?).abs()))
            .collect::<Result<Vec<f64>, String>>()?
            .into_iter()
            .fold(f64::INFINITY, f64::min);
        let label_every = (self.size * if vertical { 1.2 } else { 2.6 } / min_gap)
            .ceil()
            .max(1.) as usize;
        for (index, tick) in ticks.into_iter().enumerate() {
            let at = axis.coordinate(tick)?;
            let half = self.size / 6.;
            let [start, end] = direction.mark(at, [baseline - half, baseline + half]);
            chart.line(
                &format!("{key}/tick/{index}"),
                start,
                end,
                self.ink,
                self.width,
                0.8,
            )?;
            if self.show_labels && index % label_every == 0 && (tick != 0. || self.show_zero) {
                let mut label = number_label(tick, false);
                if imaginary {
                    label.push('i');
                }
                let offset = if vertical {
                    -self.size * 0.45 * (label.len() as f64 + 1.)
                } else {
                    self.size * 0.85
                };
                self.label(
                    chart,
                    &format!("{key}/label/{index}"),
                    direction.point(at, baseline + offset),
                    &label,
                )?;
            }
        }
        Ok(())
    }

    fn label(
        &self,
        chart: &mut Chart<'_>,
        key: &str,
        [x, y]: [f64; 2],
        text: &str,
    ) -> Result<(), String> {
        chart.shape(
            "Text",
            key,
            [
                ("position", vec2(x, y)?),
                ("text", Value::String(text.into())),
                ("font", self.font.clone()),
                ("font_size", scalar(self.size, Unit::Length)?),
                ("fill", self.ink.clone()),
            ],
            None,
        )
    }
}

fn arrow_tip(
    chart: &mut Chart<'_>,
    key: &str,
    a: [f64; 2],
    b: [f64; 2],
    ink: &Value,
    width: f64,
) -> Result<(), String> {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let length = dx.hypot(dy);
    if length == 0. {
        return Ok(());
    }
    let tip = (width * 4.).min(length / 2.);
    let [u, v] = [dx * tip / length, dy * tip / length];
    chart.path(
        key,
        &[
            b,
            [b[0] - u + v / 2., b[1] - v - u / 2.],
            [b[0] - u - v / 2., b[1] - v + u / 2.],
        ],
        ink,
        None,
        1.,
    )
}

pub(super) fn layout(args: &Values, context: Context<'_>) -> Result<Value, String> {
    let axes = Coordinates::read(args)?;
    let chart = Chart::new("Plot", args, &context)?;
    let mut children = Vec::new();
    let foreground = if boolean(args, "hide_axes", false)? {
        None
    } else {
        let edge_axes = boolean(args, "edge_axes", false)?;
        let mut settings = Values::new();
        for key in ["axes", "font", "font_size", "stroke_width", "edge_axes"] {
            if let Some(value) = args.get(key) {
                settings.insert(key.into(), value.clone());
            }
        }
        if edge_axes && field(required(args, "axes")?, "plane")?.string()? != "cartesian" {
            settings.insert(
                "id".into(),
                Value::String(format!("{}/grid", chart.id).into()),
            );
            children.push(frame(
                "Axes.frame",
                &settings,
                &context,
                Op::Frame,
                FrameLayer::Grid,
            )?);
        }
        settings.insert(
            "id".into(),
            Value::String(format!("{}/axes", chart.id).into()),
        );
        let layer = if edge_axes {
            FrameLayer::Axes
        } else {
            FrameLayer::Complete
        };
        let axes = frame("Axes.frame", &settings, &context, Op::Frame, layer)?;
        if edge_axes {
            Some(axes)
        } else {
            children.push(axes);
            None
        }
    };
    if let Some(values) = args.get("children") {
        children.extend(values.list()?.iter().cloned());
    }
    children.extend(foreground);
    let mut layout = args.clone();
    layout.insert("id".into(), Value::String(chart.id.clone().into()));
    layout.insert("children".into(), Value::List(children.into()));
    for (key, [start, end]) in [("width", axes.x.span()), ("height", axes.y.span())] {
        layout
            .entry(key.into())
            .or_insert(scalar((end - start).abs(), Unit::Length)?);
    }
    Ok(Value::Element(native::overlay(
        &layout,
        chart.module,
        chart.identity,
        chart.span,
    )?))
}
