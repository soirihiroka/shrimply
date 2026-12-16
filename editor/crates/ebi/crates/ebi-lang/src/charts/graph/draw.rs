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
    let axes = Axes::read_2d(args)?;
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
    let breaks = || {
        a.opt("discontinuities")
            .map(f64_list)
            .transpose()
            .map(Option::unwrap_or_default)
    };
    match op {
        Op::AxisLabels | Op::XLabel | Op::YLabel => plot.labels(op)?,
        Op::Derivative | Op::Integral | Op::Polar | Op::Parametric => {
            plot.path(&sampled, &breaks()?)?;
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
        Op::DeformGrid | Op::DeformPath => {
            let warp = math::projection::Warp::new(
                &sampled,
                |p| axes.point(p),
                a.f64_in("progress", 0., 1., 1.)?,
                math::from_f64(width)?,
                Paint::from_value(&ink)?,
                context.limits.max_elements,
            )?;
            return native::projected_element(
                args,
                &context,
                math::projection::Plot::Warp(Box::new(warp)),
                axes.size(),
            );
        }
        Op::Lines => {
            let lines = a.list("lines")?;
            if lines.is_empty() || lines.len() >= context.limits.max_elements {
                return Err(
                    "line collection needs at least one trace and must fit the element budget"
                        .into(),
                );
            }
            let offset = a.f64_or("y_offset", 0.)?;
            let colors = if a.opt("colors").is_some() || a.opt("fill").is_none() {
                Some(series_colors(a, lines.len())?)
            } else {
                None
            };
            let bounds = plot.bounds();
            for (i, line) in lines.iter().enumerate() {
                let count = line.list()?.len();
                context.charge_work(count)?;
                if count < 2 {
                    return Err(format!("line {i} needs at least two data points"));
                }
                let mut points = math::projection::read_points::<2>(line, Unit::Number)?;
                let delta = math::float_arithmetic("*", i as f64, offset)?;
                for p in &mut points {
                    *p = axes.point([p[0], math::float_arithmetic("+", p[1], delta)?])?;
                }
                let paths = coordinates::paths(
                    points
                        .windows(2)
                        .map(|pair| coordinates::clip(pair[0], pair[1], bounds)),
                );
                for (j, path) in paths.into_iter().enumerate() {
                    plot.chart.path(
                        &format!("trace/{i}/{j}"),
                        &path,
                        colors.as_ref().map_or(&ink, |c| &c[i]),
                        Some(width),
                        1.,
                    )?;
                }
            }
        }
        Op::Plot | Op::Line | Op::Scatter => {
            use ebi_core::math::projection::{Plane, Plot as ProjectionPlot, read_points};
            let (points, breaks) = if op == Op::Plot {
                (
                    sampled.iter().map(|row| [row[0], row[1]]).collect(),
                    breaks()?,
                )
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
                    styles: math::projection::MarkerStyles::read(a, points.len())?,
                    discs: None,
                    points: Arc::new(points),
                    breaks: Arc::new(breaks),
                    lines: op != Op::Scatter,
                    dots: op == Op::Scatter || a.bool_or("add_vertex_dots", false)?,
                    radius: math::from_f64(a.positive_f64("radius", 3.)?)?,
                    width: math::from_f64(width)?,
                    paint: Paint::from_value(&ink)?,
                    limit: context.limits.max_elements,
                })),
                axes.size(),
            );
        }
        Op::Bars => plot.bars(&mut context)?,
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
        Op::Frame | Op::XAxis | Op::YAxis | Op::Origin => unreachable!(),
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

impl<'a> Plot<'a, '_> {
    fn axis_style(&self, a: Args<'_>) -> Result<AxisStyle<'a>, String> {
        AxisStyle::read(a, self.ink, self.width, 12., false)
    }

    fn bounds(&self) -> [[f64; 2]; 2] {
        let mut y_span = self.axes.y().span();
        y_span.reverse();
        [self.axes.x().span(), y_span]
    }

    fn path(&mut self, points: &[Vec<f64>], breaks: &[f64]) -> Result<(), String> {
        let bounds = self.bounds();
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

    fn bars(&mut self, context: &mut Context<'_>) -> Result<(), String> {
        let a = Args::new(self.args);
        let stacked = a.bool_or("stacked", false)?;
        let horizontal = a.bool_or("horizontal", false)?;
        let orientation = if horizontal {
            PlotAxis::Horizontal
        } else {
            PlotAxis::Vertical
        };
        let mut positions = Vec::new();
        let bands = if let Some(values) = a.opt_list("values")? {
            let (along, across, key, range, unused) = if horizontal {
                (0, 1, "x", "x_range", "y_range")
            } else {
                (1, 0, "y", "y_range", "x_range")
            };
            if a.opt(unused).is_some() {
                return Err(format!(
                    "use {range} for the value axis in this BarChart orientation"
                ));
            }
            let baseline = a.f64_or("baseline", self.axes.0[along].baseline())?;
            let bands = intervals(values, baseline, stacked, context)?;
            let limits = bands
                .iter()
                .flatten()
                .flatten()
                .fold([baseline; 2], |[lo, hi], &v| [lo.min(v), hi.max(v)]);
            let ends = plot::extent(&limits, 0.08, false)?;
            let labels = Domain::new(&[-0.5, (bands[0].len() as f64 - 0.5).max(0.5)])?;
            let axes = &mut self.axes.0;
            axes[along] = Axis::new(domain(self.args, range, ends)?, axes[along].span(), None)?;
            let mut span = axes[across].span();
            if horizontal {
                span.reverse();
            }
            axes[across] = Axis::new(labels, span, None)?;
            let axis_ink = Value::Color(Color::parse("light3")?);
            AxisStyle::read(a, &axis_ink, 1., 12., false)?.draw_graph(
                self.chart,
                key,
                axes[along],
                span[usize::from(horizontal)],
                !horizontal,
                false,
            )?;
            bands
        } else {
            let points = a.list("points")?;
            context.charge_work(points.len())?;
            let baseline = a.f64_or("baseline", self.axes.y().baseline())?;
            let mut bars = Vec::with_capacity(points.len());
            positions.reserve(points.len());
            for point in points.iter() {
                let [x, y] = point.vec2()?.values;
                positions.push(x);
                bars.push([baseline, y]);
            }
            vec![bars]
        };
        let count = bands[0].len();
        let width = a.positive_f64("bar_width", 0.7)?;
        let span = if stacked {
            width
        } else {
            width / bands.len() as f64
        };
        let palette = if bands.len() > 1 {
            Some(series_colors(a, bands.len())?)
        } else {
            None
        };
        let colors = a.opt_list("colors")?;
        if colors.is_some_and(|c| c.is_empty()) {
            return Err("colors must contain at least one color".into());
        }
        for (s, band) in bands.iter().enumerate() {
            let offset = if stacked { 0. } else { s as f64 * span };
            for (i, &[start, end]) in band.iter().enumerate() {
                let ink = match &palette {
                    Some(p) => &p[s],
                    None => colors.map_or(self.ink, |c| &c[i % c.len()]),
                };
                let left = positions.get(i).copied().unwrap_or(i as f64) - width / 2. + offset;
                let key = if bands.len() == 1 {
                    format!("bar/{i}")
                } else {
                    format!("bar/{s}/{i}")
                };
                self.rectangle(
                    &key,
                    orientation.point(start, left),
                    orientation.point(end, left + span),
                    ink,
                    1.,
                )?;
            }
        }
        if let Some(labels) = a.opt_list("bar_names")? {
            if labels.len() != count {
                return Err("BarChart needs exactly one name per category".into());
            }
            let style = self.axis_style(a)?;
            for (i, label) in labels.iter().enumerate() {
                let key = format!("name/{i}");
                if horizontal {
                    let x = self.axes.x().span()[0];
                    let y = self.axes.y().coordinate(i as f64)?;
                    self.chart.text_measured(
                        &key,
                        label.clone(),
                        &style.font,
                        style.size,
                        style.ink,
                        |[w, _]| [x - (style.size + w) / 2., y],
                    )?;
                } else {
                    let x = self.axes.x().coordinate(i as f64)?;
                    style.label(
                        self.chart,
                        &key,
                        [x, self.axes.y().span()[0] + style.size],
                        label.string()?,
                    )?;
                }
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
        let mut style = self.axis_style(a)?;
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
        let style = self.axis_style(a)?;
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
        let mut make_layer = |suffix: &str, layer| {
            settings.insert(
                "id".into(),
                Value::String(format!("{}/{suffix}", chart.id).into()),
            );
            frame("Axes.frame", &settings, &context, Op::Frame, layer)
        };
        if edge_axes && axes_plane(a)? != "cartesian" {
            children.push(make_layer("grid", FrameLayer::Grid)?);
        }
        let axes = make_layer(
            "axes",
            if edge_axes {
                FrameLayer::Axes
            } else {
                FrameLayer::Complete
            },
        )?;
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
