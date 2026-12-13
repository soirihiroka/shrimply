use super::*;

enum FrameLayer {
    Complete,
    Grid,
    Axes,
}

fn axes_plane<'a>(a: Args<'a>) -> Result<&'a str, String> {
    Ok(match a.opt("axes") {
        Some(v) => Args::new(v.fields()?).str("plane")?,
        None => "cartesian",
    })
}

fn frame(
    name: &str,
    args: &ArgMap,
    context: &Context<'_>,
    op: Op,
    layer: FrameLayer,
) -> Result<Value, String> {
    let a = Args::new(args);
    let mut chart = Chart::new(name, args, context)?;
    Plot {
        axes: Axes::read_2d(args)?,
        args,
        chart: &mut chart,
        ink: &paint_or(a, "fill", "light3")?,
        width: a.positive_f64("stroke_width", 2.)?,
    }
    .frame(op, layer)?;
    chart.finish()
}

pub(super) fn evaluate(
    name: &str,
    args: &ArgMap,
    mut context: Context<'_>,
) -> Result<Value, String> {
    let operation = op(name);
    if let Some(op @ (Op::Frame | Op::XAxis | Op::YAxis)) = operation {
        return frame(name, args, &context, op, FrameLayer::Complete);
    }
    let a = Args::new(args);
    let mut axes = Axes::read_2d(args)?;
    let mut chart = Chart::new(name, args, &context)?;
    let default_ink = if matches!(name, "NumberLine" | "UnitInterval")
        || matches!(operation, Some(Op::XLabel | Op::YLabel | Op::AxisLabels))
    {
        "light3"
    } else {
        "blue2"
    };
    let ink = paint_or(a, "fill", default_ink)?;
    let width = a.positive_f64("stroke_width", 2.)?;
    if matches!(name, "NumberLine" | "UnitInterval") {
        let ends = if name == "UnitInterval" {
            [0., 1.]
        } else {
            [-5., 5.]
        };
        let half = a.positive_f64("length", 320.)? / 2.;
        let x = Axis::new(domain(args, "x_range", ends)?, [-half, half], None)?;
        AxisStyle::read(a, &ink, width, 12., false)?
            .draw_graph(&mut chart, "x", x, 0., false, false)?;
        return chart.finish();
    }
    let op = operation.ok_or_else(|| format!("unknown plot '{name}'"))?;
    if op == Op::Origin {
        let [x, y] = axes.point([axes.x().baseline(), axes.y().baseline()])?;
        return vec2(x, y);
    }
    let sampled = a
        .opt("sampled")
        .map(|list| {
            list.list()?
                .iter()
                .map(|v| Ok(v.vector()?.0))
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
            let breaks = a
                .opt("discontinuities")
                .map(f64_list)
                .transpose()?
                .unwrap_or_default();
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
            use ebi_core::math::projection::{Plane, Plot as ProjectionPlot, read_points};
            let (points, breaks) = if op == Op::Plot {
                let points = sampled.iter().map(|row| [row[0], row[1]]).collect();
                let breaks = a
                    .opt("discontinuities")
                    .map(f64_list)
                    .transpose()?
                    .unwrap_or_default();
                (points, breaks)
            } else {
                let points = read_points(a.req("points")?, Unit::Number)?;
                context.charge_work(points.len())?;
                (points, Vec::new())
            };
            return native::projected_element(
                args,
                &context,
                ProjectionPlot::Plane(Box::new(Plane {
                    axes: axes.0,
                    points: Arc::new(points),
                    breaks: Arc::new(breaks),
                    lines: op != Op::Scatter,
                    dots: op == Op::Scatter || a.bool_or("add_vertex_dots", false)?,
                    radius: math::from_f64(a.positive_f64("radius", 3.)?)?,
                    width: math::from_f64(width)?,
                    paint: Paint::from_value(&ink)?,
                    limit: context.limits.max_elements,
                })),
                [
                    axes.x().span()[1] - axes.x().span()[0],
                    axes.y().span()[0] - axes.y().span()[1],
                ],
            );
        }
        Op::Bars => {
            let values = if name == "BarChart" {
                let values = f64_list(a.req("values")?)?;
                context.charge_work(values.len())?;
                let mut extents = values.clone();
                extents.push(a.f64_or("baseline", 0.)?);
                let ends = math::chart::plot::extent(&extents, 0.08, false)?;
                axes.0[1] = Axis::new(domain(args, "y_range", ends)?, axes.y().span(), None)?;
                axes.0[0] = Axis::new(
                    Domain::new(&[-0.5, (values.len() as f64 - 0.5).max(0.5)])?,
                    axes.x().span(),
                    None,
                )?;
                plot.axes = axes;
                let axis_ink = Value::Color(Color::parse("light3")?);
                AxisStyle::read(a, &axis_ink, 1., 12., false)?.draw_graph(
                    plot.chart,
                    "y",
                    axes.y(),
                    axes.x().span()[0],
                    true,
                    false,
                )?;
                values
                    .into_iter()
                    .enumerate()
                    .map(|(i, y)| [i as f64, y])
                    .collect()
            } else {
                let values = a.req("points")?.list()?;
                context.charge_work(values.len())?;
                values
                    .iter()
                    .map(|v| Ok(v.vec2()?.values))
                    .collect::<Result<Vec<_>, String>>()?
            };
            plot.bars(&values)?;
        }
        Op::Area => {
            let upper = sampled
                .iter()
                .map(|r| axes.point([r[0], r[1]]))
                .collect::<Result<Vec<_>, _>>()?;
            let lower = sampled
                .iter()
                .map(|r| axes.point([r[0], r[2]]))
                .collect::<Result<Vec<_>, _>>()?;
            plot.chart.filled_area(
                "area",
                &upper,
                Some(&lower),
                0.,
                &ink,
                a.f64_in("fill_opacity", 0., 1., 0.3)?,
            )?;
        }
        Op::Riemann => {
            let negative = Value::Color(a.color_or("negative_fill", "orange3")?);
            let opacity = a.f64_in("fill_opacity", 0., 1., 0.55)?;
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
            let style = AxisStyle::read(a, &ink, width, 12., false)?;
            style.label(
                plot.chart,
                "label",
                [left + style.size / 2., top - style.size],
                a.str("text")?,
            )?;
        }
        Op::Secant | Op::Tangent | Op::Angle | Op::TangentLine => {
            let (p, q) = (
                [sampled[0][0], sampled[0][1]],
                [sampled[1][0], sampled[1][1]],
            );
            if op == Op::Tangent {
                return Value::approx(
                    math::float_arithmetic("/", q[1] - p[1], q[0] - p[0])?,
                    Unit::Number,
                );
            }
            if op == Op::Angle {
                let (p, q) = (axes.point(p)?, axes.point(q)?);
                return Value::approx((p[1] - q[1]).atan2(q[0] - p[0]).to_degrees(), Unit::Angle);
            }
            if op == Op::TangentLine {
                let (start, end) = (axes.point(p)?, axes.point(q)?);
                let at = axes.point([sampled[2][0], sampled[2][1]])?;
                let slope = [end[0] - start[0], end[1] - start[1]];
                let half = a.positive_f64("line_length", 70.)? / 2.;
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
            let corner = [q[0], p[1]];
            plot.guide("secant", p, q)?;
            plot.guide("run", p, corner)?;
            plot.guide("rise", corner, q)?;
        }
        Op::Guides | Op::Vertical | Op::Horizontal | Op::Vector => {
            let point @ [x, y] = a.vec2("point")?.values;
            if op == Op::Vector {
                plot.arrow("vector", [axes.x().baseline(), axes.y().baseline()], point)?;
            } else {
                if op != Op::Horizontal {
                    plot.guide("vertical", [x, axes.y().baseline()], point)?;
                }
                if op != Op::Vertical {
                    plot.guide("horizontal", [axes.x().baseline(), y], point)?;
                }
            }
        }
        Op::VerticalToGraph | Op::VerticalLines | Op::HorizontalToGraph => {
            for (i, row) in sampled.iter().enumerate() {
                let point @ [x, y] = [row[0], row[1]];
                let from = if op == Op::HorizontalToGraph {
                    [axes.x().baseline(), y]
                } else {
                    [x, axes.y().baseline()]
                };
                plot.guide(&format!("guide/{i}"), from, point)?;
            }
        }
        Op::Streamlines => {
            for (i, path) in sampled.chunk_by(|x, y| x[0] == y[0]).enumerate() {
                let points = path
                    .iter()
                    .map(|row| axes.point([row[1], row[2]]))
                    .collect::<Result<Vec<_>, String>>()?;
                plot.chart
                    .path(&format!("streamline/{i}"), &points, &ink, Some(width), 1.)?;
            }
        }
        Op::Field => {
            let scale = a.positive_f64("vector_scale", 0.3)?;
            for (i, row) in sampled.iter().enumerate() {
                let [x, y, u, v] = [row[0], row[1], row[2], row[3]];
                plot.arrow(
                    &format!("vector/{i}"),
                    [x, y],
                    [x + u * scale, y + v * scale],
                )?;
            }
        }
        Op::Frame | Op::XAxis | Op::YAxis | Op::Transform | Op::Origin => unreachable!(),
    }
    chart.finish()
}

struct Plot<'a, 'b> {
    axes: Axes<2>,
    args: &'a ArgMap,
    chart: &'a mut Chart<'b>,
    ink: &'a Value,
    width: f64,
}

impl Plot<'_, '_> {
    fn path(&mut self, points: &[Vec<f64>], breaks: &[f64]) -> Result<(), String> {
        let mut y_span = self.axes.y().span();
        y_span.reverse();
        let bounds = [self.axes.x().span(), y_span];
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
        let (a, b) = (self.axes.point(a)?, self.axes.point(b)?);
        self.chart.line(key, a, b, self.ink, self.width, 1.)?;
        self.chart
            .arrow_tip(&format!("{key}/tip"), a, b, self.ink, self.width)
    }

    fn rectangle(
        &mut self,
        key: &str,
        a: [f64; 2],
        b: [f64; 2],
        ink: &Value,
        opacity: f64,
    ) -> Result<(), String> {
        let ([x0, y0], [x1, y1]) = (self.axes.point(a)?, self.axes.point(b)?);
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
        let a = Args::new(self.args);
        let baseline = a.f64_or("baseline", self.axes.y().baseline())?;
        let half = a.positive_f64("bar_width", 0.7)? / 2.;
        let colors = a.opt("colors").map(Value::list).transpose()?;
        let labels = a.opt("bar_names").map(Value::list).transpose()?;
        if labels.is_some_and(|l| l.len() != values.len()) {
            return Err("BarChart needs exactly one name per bar".into());
        }
        if colors.is_some_and(|c| c.is_empty()) {
            return Err("colors must contain at least one color".into());
        }
        let style = AxisStyle::read(a, self.ink, self.width, 12., false)?;
        for (index, &[x, y]) in values.iter().enumerate() {
            let ink = colors.map_or(self.ink, |c| &c[index % c.len()]);
            self.rectangle(
                &format!("bar/{index}"),
                [x - half, baseline],
                [x + half, y],
                ink,
                1.,
            )?;
            if let Some(labels) = labels {
                let [px, py] = self.axes.point([x, baseline])?;
                style.label(
                    self.chart,
                    &format!("name/{index}"),
                    [px, py + style.size],
                    labels[index].string()?,
                )?;
            }
        }
        Ok(())
    }

    fn frame(&mut self, op: Op, layer: FrameLayer) -> Result<(), String> {
        let a = Args::new(self.args);
        let (ink, axes) = (self.ink, self.axes);
        let plane = axes_plane(a)?;
        if op == Op::Frame && !matches!(layer, FrameLayer::Axes) {
            if plane == "polar" {
                let radius = axes.x().domain.ends[1].min(axes.y().domain.ends[1]);
                let radial = Domain::new(&[0., radius, 1.])?;
                for (index, r) in radial.samples(4)?.into_iter().enumerate().skip(1) {
                    let points = (0..=64)
                        .map(|s| {
                            axes.point(coordinates::polar(
                                r,
                                std::f64::consts::TAU * s as f64 / 64.,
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
                let (xs, ys) = (axes.x().span(), axes.y().span());
                for (name, scale, across, dir) in [
                    ("x", axes.x(), ys, PlotAxis::Horizontal),
                    ("y", axes.y(), xs, PlotAxis::Vertical),
                ] {
                    for (index, tick) in scale.ticks()?.into_iter().enumerate() {
                        let [start, end] = dir.mark(scale.coordinate(tick)?, across);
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
        let edge_axes = a.bool_or("edge_axes", false)?;
        let baseline = |axis: Axis| {
            if edge_axes {
                Ok(axis.span()[0])
            } else {
                axis.coordinate(axis.baseline())
            }
        };
        let mut style = AxisStyle::read(a, ink, self.width, 12., false)?;
        style.tips &= !edge_axes;
        if op != Op::YAxis {
            style.draw_graph(self.chart, "x", axes.x(), baseline(axes.y())?, false, false)?;
        }
        if op != Op::XAxis {
            style.show_zero = edge_axes
                || op == Op::YAxis
                || axes.x().baseline() != 0.
                || axes.y().baseline() != 0.;
            style.draw_graph(
                self.chart,
                "y",
                axes.y(),
                baseline(axes.x())?,
                true,
                plane == "complex",
            )?;
        }
        Ok(())
    }

    fn labels(&mut self, op: Op) -> Result<(), String> {
        let a = Args::new(self.args);
        let style = AxisStyle::read(a, self.ink, self.width, 12., false)?;
        for (vertical, name, fallback) in [(false, "x_label", "x"), (true, "y_label", "y")] {
            if (op == Op::XLabel && vertical) || (op == Op::YLabel && !vertical) {
                continue;
            }
            let (axis, across) = if vertical {
                (self.axes.y(), self.axes.x())
            } else {
                (self.axes.x(), self.axes.y())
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
                a.str_or(if op == Op::AxisLabels { name } else { "text" }, fallback)?,
            )?;
        }
        Ok(())
    }
}

pub(super) fn layout(args: &ArgMap, context: Context<'_>) -> Result<Value, String> {
    let a = Args::new(args);
    let axes = Axes::read_2d(args)?;
    let chart = Chart::new("Plot", args, &context)?;
    let mut children = Vec::new();
    let foreground = if a.bool_or("hide_axes", false)? {
        None
    } else {
        let edge_axes = a.bool_or("edge_axes", false)?;
        let mut settings = ArgMap::new();
        for key in ["axes", "font", "font_size", "stroke_width", "edge_axes"] {
            if let Some(value) = args.get(key) {
                settings.insert(key.into(), value.clone());
            }
        }
        if edge_axes && axes_plane(a)? != "cartesian" {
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
    if let Some(values) = a.opt("children") {
        children.extend(values.list()?.iter().cloned());
    }
    children.extend(foreground);
    let mut layout = args.clone();
    layout.insert("id".into(), Value::String(chart.id.clone().into()));
    layout.insert("children".into(), Value::List(children.into()));
    for (key, [start, end]) in [("width", axes.x().span()), ("height", axes.y().span())] {
        layout
            .entry(key.into())
            .or_insert(Value::approx((end - start).abs(), Unit::Length)?);
    }
    Ok(Value::Element(native::overlay(
        &layout,
        chart.module,
        chart.identity,
        chart.span,
    )?))
}
