//! Typed chart constructors lower to the same elements used by every other Ebi shape.
mod field;
mod graph;
mod plots;
mod retained;

use crate::{
    native::{self, Context},
    prelude::{Builtin, Parameter, params, register_builtins},
};
use ebi_core::{
    args::Args,
    math::{
        self,
        chart::{LinearScale, coordinates::Axis as GraphAxis, plot, series},
    },
    *,
};
pub(crate) use graph::{callback, evaluate as evaluate_graph, methods, retained_property, sample};
use ika::layout::graph::Axis as PlotAxis;
use imbl::OrdMap;
use std::{collections::BTreeSet, sync::Arc};

const SUMMARY_FIELDS: [&str; 5] = ["low", "q1", "middle", "q3", "high"];

fn point_rows() -> Type {
    Type::list(Type::record([("x", Type::number()), ("y", Type::number())]))
}

fn scale_type() -> Type {
    Type::record([
        ("domain", Type::vec(Type::number(), 2)),
        ("range", Type::vec(Type::length(), 2)),
        ("clamp", Type::Bool),
    ])
}

fn summary_type() -> Type {
    Type::record(SUMMARY_FIELDS.map(|n| (n, Type::number())))
}

pub(super) fn chart_params(
    common: &[Parameter],
    extra: impl IntoIterator<Item = Parameter>,
) -> Vec<Parameter> {
    common
        .iter()
        .filter(|p| p.name != "scale")
        .cloned()
        .chain(extra)
        .collect()
}

pub(crate) fn builtins(common: Vec<Parameter>) -> Vec<Builtin> {
    let (num, len) = (Type::number(), Type::length());
    let nums = Type::list(num.clone());
    let axis_shared = || params!["scale": scale_type(), ?"ticks": nums.clone(), ?"tick_count": num.clone(), ?"vertical": Type::Bool, ?"width": len.clone()];
    let mut out = Vec::new();
    register_builtins! { out;
        pure "LinearScale"("domain": Type::vec(num.clone(), 2), "range": Type::vec(len.clone(), 2), ?"clamp": Type::Bool)
            -> scale_type(), evaluate, "Map a numeric input domain onto an output range, with optional clamping.";
        pure "scale_value"("scale": scale_type(), "value": num.clone())
            -> len.clone(), evaluate, "Apply a numeric scale to one value.";
        pure "BoxSummary"("values": nums.clone())
            -> summary_type(), evaluate, "Calculate quartiles, whiskers, and outliers for a box plot.";
        pure "Axis"(..chart_params(&common, axis_shared()), ?"font": Type::Font, ?"show_labels": Type::Bool, ?"font_size": len.clone(), ?"labels": Type::list(Type::String), ?"format": Type::String, ?"tick_length": len.clone(), ?"label_gap": len.clone(), ?"title": Type::String)
            -> Type::Element, evaluate, "Draw a quantitative axis with ticks and labels from a scale.";
        pure "Grid"(..chart_params(&common, axis_shared()), "spans": Type::list(Type::vec(len.clone(), 2)), ?"highlight": nums.clone(), ?"grid_opacity": num.clone(), ?"highlight_opacity": num.clone())
            -> Type::Element, evaluate, "Draw plot grid lines from a numeric scale.";
        pure "Scatter"(..chart_params(&common, []), "data": point_rows(), "x_scale": scale_type(), "y_scale": scale_type(), ?"radius": len.clone(), ?"point_opacity": num.clone(), ?"keys": Type::list(Type::String), ?"colors": Type::list(Type::Color), ?"radii": Type::list(len.clone()))
            -> Type::Element, evaluate, "Plot observations as individual markers.";
        pure "BoxPlot"(..chart_params(&common, []), "scale": scale_type(), "summary": summary_type(), ?"height": len.clone(), ?"width": len, ?"median_color": Type::Color)
            -> Type::Element, evaluate, "Draw a box-and-whisker representation of a distribution.";
    }
    field::register(&mut out, &common);
    out.extend(plots::builtins(&common));
    out.extend(graph::builtins());
    retained::register(&mut out);
    out
}

pub(crate) fn expensive(name: &str) -> Option<&'static str> {
    match name {
        "Heatmap" | "Histogram2D" | "Hexbin" | "ContourPlot" => Some("scalar field processing"),
        _ => plots::expensive(name).or_else(|| graph::expensive(name)),
    }
}

fn parse_scale(value: &Value) -> Result<LinearScale, String> {
    let a = Args::new(value.fields()?);
    LinearScale {
        domain: a.vec2("domain")?.values,
        range: a.vec2("range")?.values,
        clamp: a.bool("clamp")?,
    }
    .validate()
}

fn f64_list(value: &Value) -> Result<Vec<f64>, String> {
    value
        .list()?
        .iter()
        .map(|v| math::to_f64(v.number()?.value))
        .collect()
}

/// A flat list is a single series, a matrix contains one row per series.
fn intervals(
    values: &Values,
    baseline: f64,
    stacked: bool,
    context: &mut Context<'_>,
) -> Result<Vec<Vec<[f64; 2]>>, String> {
    let rows = if matches!(values.front(), Some(Value::List(_))) {
        context.charge_work(values.len())?;
        values
            .iter()
            .map(Value::list)
            .collect::<Result<Vec<_>, _>>()?
    } else {
        vec![values]
    };
    let count = rows.len().saturating_mul(rows[0].len());
    if count > context.limits.data.max_values || rows.len() > context.limits.max_elements {
        return Err("series exceed the configured value limit".into());
    }
    context.charge_work(count)?;
    series::intervals(&rows, baseline, stacked)
}

fn series_colors(a: Args<'_>, count: usize) -> Result<Vec<Value>, String> {
    const PALETTE: [&str; 6] = ["blue3", "orange3", "green3", "purple3", "red3", "yellow3"];
    let colors = a.opt_list("colors")?;
    if let Some(colors) = colors {
        if colors.len() != count {
            return Err("colors must have exactly one Color per series, label or slice".into());
        }
        return Ok(colors.iter().cloned().collect());
    }
    PALETTE
        .iter()
        .cycle()
        .take(count)
        .map(|name| Color::parse(name).map(Value::Color))
        .collect()
}

fn paint_or(args: Args<'_>, name: &str, default: &str) -> Result<Value, String> {
    args.opt(name)
        .cloned()
        .map(Ok)
        .unwrap_or_else(|| Color::parse(default).map(Value::Color))
}

fn pos_frac(value: f64, name: &str) -> Result<Fraction, String> {
    if !value.is_finite() || value <= 0. {
        return Err(format!("{name} must be positive and finite"));
    }
    math::from_f64(value)
}

fn vec2(x: f64, y: f64) -> Result<Value, String> {
    Value::from_vector(vec![x, y], Unit::Length).or_else(|_| {
        Ok(Value::List(
            [x, y]
                .into_iter()
                .map(|v| Ok(Value::num(math::functions::approximate(v)?, Unit::Length)))
                .collect::<Result<Vec<_>, String>>()?
                .into(),
        ))
    })
}

fn number_label(value: f64, percent: bool) -> String {
    let raw = format!("{:.6}", if percent { value * 100. } else { value });
    let trimmed = raw.trim_end_matches('0').trim_end_matches('.');
    let mut text = if trimmed == "-0" { "0" } else { trimmed }.to_owned();
    if percent {
        text.push('%');
    }
    text
}

struct Chart<'a> {
    module: &'a str,
    identity: &'a [String],
    span: Span,
    id: String,
    args: &'a OrdMap<String, Value>,
    name: String,
    children: Vec<Value>,
    max_elements: usize,
}

impl<'a> Chart<'a> {
    fn new(
        name: &str,
        args: &'a OrdMap<String, Value>,
        context: &Context<'a>,
    ) -> Result<Self, String> {
        let id = native::default_element_id(
            Args::new(args),
            context.module,
            context.identity,
            context.span,
        )?;
        Ok(Self {
            module: context.module,
            identity: context.identity,
            span: context.span,
            id,
            args,
            name: name.to_owned(),
            children: vec![],
            max_elements: context.limits.max_elements,
        })
    }

    fn shape(
        &mut self,
        name: &str,
        key: &str,
        values: impl IntoIterator<Item = (&'static str, Value)>,
        geometry: Option<Geometry>,
    ) -> Result<(), String> {
        if self.children.len() + 1 >= self.max_elements {
            return Err(format!(
                "chart exceeds the {} element budget; reduce ticks or samples",
                self.max_elements
            ));
        }
        let mut args: OrdMap<String, Value> =
            values.into_iter().map(|(k, v)| (k.to_owned(), v)).collect();
        args.insert(
            "id".into(),
            Value::String(format!("{}/{}", self.id, key).into()),
        );
        let mut shape = match geometry {
            Some(g) => native::make_element_with_geometry(
                name,
                &args,
                g,
                self.module,
                self.identity,
                self.span,
            )?,
            None => native::make_element(name, &args, self.module, self.identity, self.span)?,
        };
        if name == "Box" {
            let Value::Element(element) = &mut shape else {
                unreachable!()
            };
            let element = Arc::make_mut(element);
            element.layout.x_align = Align::Center;
            element.layout.y_align = Align::Center;
        }
        self.children.push(shape);
        Ok(())
    }

    fn dot(
        &mut self,
        key: &str,
        [x, y]: [f64; 2],
        ink: &Value,
        radius: Fraction,
        opacity: &Value,
    ) -> Result<(), String> {
        self.shape(
            "Path",
            key,
            [
                ("position", vec2(x, y)?),
                ("opacity", opacity.clone()),
                ("fill", ink.clone()),
            ],
            Some(Geometry::Circle { radius }),
        )
    }

    fn line(
        &mut self,
        key: &str,
        a: [f64; 2],
        b: [f64; 2],
        color: &Value,
        width: f64,
        opacity: f64,
    ) -> Result<(), String> {
        self.shape(
            "Path",
            key,
            [
                ("position", vec2((a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5)?),
                ("fill", color.clone()),
                ("opacity", Value::approx(opacity, Unit::Number)?),
            ],
            Some(Geometry::Line {
                end: vec2(b[0] - a[0], b[1] - a[1])?.vec2()?,
                width: pos_frac(width, "width")?,
            }),
        )
    }

    /// Native geometry is centered once so each point keeps the same parent-local
    /// scale coordinates as Scatter, regardless of asymmetric bounds.
    fn path(
        &mut self,
        key: &str,
        points: &[[f64; 2]],
        ink: &Value,
        width: Option<f64>,
        opacity: f64,
    ) -> Result<(), String> {
        if points.len() < if width.is_some() { 2 } else { 3 } {
            return Ok(());
        }
        if points.len() > plot::MAX_POINTS {
            return Err(format!(
                "plot exceeds {} vertices; reduce interpolation/sampling resolution",
                plot::MAX_POINTS
            ));
        }
        let (mut low, mut high) = (points[0], points[0]);
        for p in &points[1..] {
            for i in 0..2 {
                low[i] = low[i].min(p[i]);
                high[i] = high[i].max(p[i]);
            }
        }
        let center = [
            math::float_arithmetic("+", low[0] / 2., high[0] / 2.)?,
            math::float_arithmetic("+", low[1] / 2., high[1] / 2.)?,
        ];
        let vertices = points
            .iter()
            .map(|p| {
                vec2(
                    math::float_arithmetic("-", p[0], center[0])?,
                    math::float_arithmetic("-", p[1], center[1])?,
                )?
                .vec2()
            })
            .collect::<Result<Vec<_>, String>>()?;
        let points = Arc::new(vertices);
        let geometry = match width {
            Some(w) => Geometry::Polyline {
                points,
                width: pos_frac(w, "width")?,
            },
            None => Geometry::Polygon { points },
        };
        self.shape(
            "Path",
            key,
            [
                ("position", vec2(center[0], center[1])?),
                ("fill", ink.clone()),
                ("opacity", Value::approx(opacity, Unit::Number)?),
            ],
            Some(geometry),
        )
    }

    fn filled_area(
        &mut self,
        key: &str,
        upper: &[[f64; 2]],
        lower: Option<&[[f64; 2]]>,
        baseline: f64,
        ink: &Value,
        opacity: f64,
    ) -> Result<(), String> {
        if upper.is_empty() {
            return Ok(());
        }
        let mut polygon = upper.to_vec();
        match lower {
            Some(low) => polygon.extend(low.iter().rev().copied()),
            None => polygon.extend([
                [upper[upper.len() - 1][0], baseline],
                [upper[0][0], baseline],
            ]),
        }
        self.path(key, &polygon, ink, None, opacity)
    }

    fn arrow_tip(
        &mut self,
        key: &str,
        a: [f64; 2],
        b: [f64; 2],
        ink: &Value,
        width: f64,
    ) -> Result<(), String> {
        let [dx, dy] = [b[0] - a[0], b[1] - a[1]];
        let length = dx.hypot(dy);
        if length == 0. {
            return Ok(());
        }
        let tip = (width * 4.).min(length / 2.);
        let [u, v] = [dx * tip / length, dy * tip / length];
        self.path(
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

    fn text(
        &mut self,
        key: &str,
        pos: [f64; 2],
        text: Value,
        font: &Value,
        size: f64,
        ink: &Value,
    ) -> Result<(), String> {
        self.text_measured(key, text, font, size, ink, |_| pos)?;
        Ok(())
    }

    fn text_measured(
        &mut self,
        key: &str,
        text: Value,
        font: &Value,
        size: f64,
        ink: &Value,
        place: impl FnOnce([f64; 2]) -> [f64; 2],
    ) -> Result<[f64; 2], String> {
        self.shape(
            "Text",
            key,
            [
                ("text", text),
                ("font", font.clone()),
                ("font_size", Value::approx(size, Unit::Length)?),
                ("fill", ink.clone()),
            ],
            None,
        )?;
        let Value::Element(last) = self.children.last_mut().expect("text element") else {
            unreachable!()
        };
        let last = Arc::make_mut(last);
        let Geometry::Text { bounds, .. } = last.geometry.as_ref() else {
            unreachable!()
        };
        let extent = [
            bounds.max.values[0] - bounds.min.values[0],
            bounds.max.values[1] - bounds.min.values[1],
        ];
        let [x, y] = place(extent);
        last.position = Vec2::length(x, y);
        Ok(extent)
    }

    fn finish(self) -> Result<Value, String> {
        let common = crate::prelude::element_parameters();
        let builtin = crate::prelude::builtin(&self.name).expect("registered chart constructor");
        let mut args: OrdMap<String, Value> = self
            .args
            .iter()
            .filter(|(name, _)| {
                common.iter().any(|parameter| {
                    parameter.name == name.as_str()
                        && builtin.parameters.iter().any(|actual| {
                            actual.name == parameter.name && actual.ty == parameter.ty
                        })
                })
            })
            .map(|(name, value)| (name.clone(), value.clone()))
            .collect();
        args.insert("id".into(), Value::String(self.id.into()));
        args.insert("children".into(), Value::List(self.children.into()));
        native::composition(&args, self.module, self.identity, self.span)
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
    fn read(
        a: Args<'_>,
        ink: &'a Value,
        width: f64,
        default_size: f64,
        require_font: bool,
    ) -> Result<Self, String> {
        let font = if require_font {
            a.req("font")?.clone()
        } else {
            a.opt("font")
                .cloned()
                .unwrap_or_else(|| Value::Font(Font::default()))
        };
        Ok(Self {
            font,
            ink,
            width,
            size: a.positive_f64("font_size", default_size)?,
            show_labels: a.bool_or("show_labels", true)?,
            show_zero: true,
            tips: a.bool_or("tips", true)?,
        })
    }

    fn label(
        &self,
        chart: &mut Chart<'_>,
        key: &str,
        pos: [f64; 2],
        text: &str,
    ) -> Result<(), String> {
        chart.text(
            key,
            pos,
            Value::String(text.into()),
            &self.font,
            self.size,
            self.ink,
        )
    }

    fn draw_baseline(
        &self,
        chart: &mut Chart<'_>,
        key: &str,
        tip_key: Option<&str>,
        dir: PlotAxis,
        (span, baseline, opacity): ([f64; 2], f64, f64),
    ) -> Result<(), String> {
        let [a, b] = dir.line(span, baseline);
        chart.line(key, a, b, self.ink, self.width, opacity)?;
        if let Some(tip_key) = tip_key.filter(|_| self.tips) {
            chart.arrow_tip(tip_key, a, b, self.ink, self.width)?;
        }
        Ok(())
    }

    fn draw_tick(
        &self,
        chart: &mut Chart<'_>,
        key: &str,
        dir: PlotAxis,
        (along, baseline, half, opacity): (f64, f64, f64, f64),
    ) -> Result<(), String> {
        let [a, b] = dir.mark(along, [baseline - half, baseline + half]);
        chart.line(key, a, b, self.ink, self.width, opacity)
    }

    fn draw_graph(
        &self,
        chart: &mut Chart<'_>,
        key: &str,
        axis: GraphAxis,
        baseline: f64,
        vertical: bool,
        imaginary: bool,
    ) -> Result<(), String> {
        let dir = if vertical {
            PlotAxis::Vertical
        } else {
            PlotAxis::Horizontal
        };
        self.draw_baseline(
            chart,
            &format!("{key}/axis"),
            Some(&format!("{key}/tip")),
            dir,
            (axis.span(), baseline, 0.85),
        )?;
        let ticks = axis.ticks()?;
        let coords = ticks
            .iter()
            .map(|&t| axis.coordinate(t))
            .collect::<Result<Vec<_>, _>>()?;
        let min_gap = coords
            .windows(2)
            .map(|p| (p[1] - p[0]).abs())
            .fold(f64::INFINITY, f64::min);
        let label_every = (self.size * if vertical { 1.2 } else { 2.6 } / min_gap)
            .ceil()
            .max(1.) as usize;
        for (i, (tick, at)) in ticks.into_iter().zip(coords).enumerate() {
            self.draw_tick(
                chart,
                &format!("{key}/tick/{i}"),
                dir,
                (at, baseline, self.size / 6., 0.8),
            )?;
            if self.show_labels && i % label_every == 0 && (tick != 0. || self.show_zero) {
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
                    &format!("{key}/label/{i}"),
                    dir.point(at, baseline + offset),
                    &label,
                )?;
            }
        }
        Ok(())
    }
}

fn ticks(a: Args<'_>, scale: LinearScale) -> Result<Vec<f64>, String> {
    let ticks = match a.opt("ticks") {
        Some(values) => f64_list(values)?,
        None => scale.ticks(a.usize_in("tick_count", 2, 100, 6)?)?,
    };
    if ticks.len() > 1000 {
        return Err("chart allows at most 1000 explicit ticks".into());
    }
    if ticks.windows(2).any(|v| v[0] >= v[1]) {
        return Err("chart ticks must be strictly increasing and unique".into());
    }
    for &tick in &ticks {
        scale.map(tick)?;
    }
    Ok(ticks)
}

pub(crate) fn evaluate(
    name: &str,
    args: &OrdMap<String, Value>,
    mut context: Context<'_>,
) -> Result<Value, String> {
    let a = Args::new(args);
    match name {
        "LinearScale" => {
            let scale = LinearScale {
                domain: a.vec2("domain")?.values,
                range: a.vec2("range")?.values,
                clamp: a.bool_or("clamp", false)?,
            }
            .validate()?;
            return Ok(Value::record([
                (
                    "domain",
                    Value::from_vector(scale.domain.to_vec(), Unit::Number)?,
                ),
                ("range", vec2(scale.range[0], scale.range[1])?),
                ("clamp", Value::Bool(scale.clamp)),
            ]));
        }
        "scale_value" => {
            return Value::approx(
                parse_scale(a.req("scale")?)?.map(a.f64("value")?)?,
                Unit::Length,
            );
        }
        "BoxSummary" => {
            let summary = math::chart::summary(&f64_list(a.req("values")?)?)?;
            return Ok(Value::Record(
                SUMMARY_FIELDS
                    .into_iter()
                    .zip(summary)
                    .map(|(k, v)| Ok((k.to_owned(), Value::approx(v, Unit::Number)?)))
                    .collect::<Result<_, String>>()?,
            ));
        }
        _ => {}
    }
    let mut chart = Chart::new(name, args, &context)?;
    let ink = paint_or(
        a,
        "fill",
        if matches!(name, "Scatter" | "BoxPlot") {
            "blue3"
        } else {
            "light5"
        },
    )?;
    match name {
        "Scatter" => {
            let (xs, ys) = (
                parse_scale(a.req("x_scale")?)?,
                parse_scale(a.req("y_scale")?)?,
            );
            let data = a.list("data")?;
            if data.len() >= chart.max_elements {
                return Err(format!(
                    "Scatter has {} samples; element limit is {}",
                    data.len(),
                    chart.max_elements
                ));
            }
            context.charge_work(data.len())?;
            let radius = math::from_f64(a.positive_f64("radius", 2.)?)?;
            let point_opacity =
                Value::approx(a.f64_in("point_opacity", 0., 1., 1.)?, Unit::Number)?;
            let keys = a.opt_list("keys")?;
            let colors = a.opt_list("colors")?;
            let radii = a.opt_list("radii")?;
            if radii.is_some() && a.opt("radius").is_some() {
                return Err("Scatter accepts radius or radii, not both".into());
            }
            if keys.is_some_and(|v| v.len() != data.len()) {
                return Err("Scatter keys must have one unique String per data row".into());
            }
            if [colors, radii]
                .into_iter()
                .flatten()
                .any(|list| list.len() != data.len())
            {
                return Err("Scatter colors and radii require one entry per data row".into());
            }
            let mut seen = BTreeSet::new();
            for (index, item) in data.iter().enumerate() {
                let key = if let Some(keys) = keys {
                    let key = keys[index].string()?;
                    if key.is_empty() || !seen.insert(key) {
                        return Err(format!(
                            "Scatter sample {index} has an empty or duplicate key '{key}'"
                        ));
                    }
                    format!("point/{key}")
                } else {
                    format!("point/{index}")
                };
                let radius = match radii {
                    Some(radii) => {
                        let value = radii[index].number()?.value;
                        if value <= 0.into() || !math::finite(&value) {
                            return Err(format!(
                                "Scatter radius {index} must be finite and positive"
                            ));
                        }
                        value
                    }
                    None => radius,
                };
                let point = plots::map_point(index, plots::row((index, item))?, xs, ys)
                    .map_err(|e| format!("Scatter {e}"))?;
                chart.dot(
                    &key,
                    point,
                    colors.map_or(&ink, |c| &c[index]),
                    radius,
                    &point_opacity,
                )?;
            }
        }
        "BoxPlot" => {
            let scale = parse_scale(a.req("scale")?)?;
            let s = Args::new(a.fields("summary")?);
            let mut values = [0.; 5];
            for (slot, k) in values.iter_mut().zip(SUMMARY_FIELDS) {
                *slot = s.f64(k)?;
            }
            if values.windows(2).any(|v| v[0] > v[1]) {
                return Err("BoxPlot summary requires low <= q1 <= middle <= q3 <= high".into());
            }
            for v in &mut values {
                *v = scale.map(*v)?;
            }
            let [low, q1, middle, q3, high] = values;
            let height = a.positive_f64("height", 16.)?;
            let width = a.positive_f64("width", 1.8)?;
            for (key, p, q) in [
                ("lower_whisker", [low, 0.], [q1, 0.]),
                ("upper_whisker", [q3, 0.], [high, 0.]),
                ("box_top", [q1, -height / 2.], [q3, -height / 2.]),
                ("box_bottom", [q1, height / 2.], [q3, height / 2.]),
                ("box_left", [q1, -height / 2.], [q1, height / 2.]),
                ("box_right", [q3, -height / 2.], [q3, height / 2.]),
                ("lower_cap", [low, -height * 0.65], [low, height * 0.65]),
                ("upper_cap", [high, -height * 0.65], [high, height * 0.65]),
            ] {
                chart.line(key, p, q, &ink, width, 1.)?;
            }
            let median_ink = Value::Color(a.color_or("median_color", "light1")?);
            chart.line(
                "median",
                [middle, -height * 0.7],
                [middle, height * 0.7],
                &median_ink,
                width * 1.25,
                1.,
            )?;
            let mut value = chart.finish()?;
            if let Value::Element(element) = &mut value {
                let element = Arc::make_mut(element);
                element.horizontal.origin = Number {
                    value: Fraction::new(1u64, 2u64),
                    unit: Unit::Percent,
                };
                // Composition normalizes children into a Box-local viewport.
                // Preserve the median as the pivot in that coordinate system,
                // including explicit parent alignment and asymmetric scale bounds.
                let width = element
                    .layout
                    .width
                    .expect("measured chart composition")
                    .value;
                let alignment = math::to_f64(element.layout.x_align.fraction())?;
                let center =
                    element.layout.position_offset[0] + math::to_f64(width)? * (0.5 - alignment);
                element.horizontal.offset = math::from_visual_f64(middle - center)?;
            }
            return Ok(value);
        }
        "Grid" | "Axis" => {
            let scale = parse_scale(a.req("scale")?)?;
            let values = ticks(a, scale)?;
            let vertical = a.bool_or("vertical", false)?;
            let dir = if vertical {
                PlotAxis::Vertical
            } else {
                PlotAxis::Horizontal
            };
            let width = a.positive_f64("width", if name == "Grid" { 0.75 } else { 1.125 })?;
            if name == "Grid" {
                let spans = a.req("spans")?.list()?;
                if spans.len().saturating_mul(values.len()) >= chart.max_elements {
                    return Err("Grid tick/span product exceeds element budget".into());
                }
                let highlighted = a
                    .opt("highlight")
                    .map(f64_list)
                    .transpose()?
                    .unwrap_or_default();
                let grid_opacity = a.f64_or("grid_opacity", 0.15)?;
                let highlight_opacity = a.f64_or("highlight_opacity", 0.34)?;
                for value in values {
                    let along = scale.map(value)?;
                    let opacity = if highlighted.contains(&value) {
                        highlight_opacity
                    } else {
                        grid_opacity
                    };
                    for (j, span) in spans.iter().enumerate() {
                        let [s, e] = span.vec2()?.values;
                        if !s.is_finite() || !e.is_finite() || s >= e {
                            return Err(format!(
                                "Grid span {} must have finite increasing endpoints",
                                j + 1
                            ));
                        }
                        let [p, q] = dir.mark(along, [s, e]);
                        chart.line(
                            &format!("tick/{value}/span/{j}"),
                            p,
                            q,
                            &ink,
                            width,
                            opacity,
                        )?;
                    }
                }
            } else {
                axis(&mut chart, a, scale, &values, dir, &ink, width)?;
            }
        }
        _ => return Err(format!("unknown native chart '{name}'")),
    }
    chart.finish()
}

fn axis(
    chart: &mut Chart<'_>,
    a: Args<'_>,
    scale: LinearScale,
    values: &[f64],
    dir: PlotAxis,
    ink: &Value,
    width: f64,
) -> Result<(), String> {
    let vertical = matches!(dir, PlotAxis::Vertical);
    let mut style = AxisStyle::read(a, ink, width, 22., true)?;
    style.tips = false;
    style.draw_baseline(chart, "baseline", None, dir, (scale.range, 0., 0.7))?;
    let length = a.positive_f64("tick_length", 5.)?;
    let gap = a.nonnegative_f64_unit("label_gap", Unit::Length, 8.)?;
    let labels = a.opt("labels").map(Value::list).transpose()?;
    if labels.is_some_and(|v| v.len() != values.len()) {
        return Err("Axis labels must have exactly one String per tick".into());
    }
    let format = a.str_or("format", "number")?;
    let mut intervals = vec![];
    let mut across_extent: f64 = 0.;
    for (index, &value) in values.iter().enumerate() {
        let along = scale.map(value)?;
        let key = value.to_string();
        style.draw_tick(
            chart,
            &format!("tick/{key}"),
            dir,
            (along, 0., length / 2., 1.),
        )?;
        if !style.show_labels {
            continue;
        }
        let label = labels
            .map(|v| v[index].string().map(str::to_owned))
            .transpose()?
            .map(Ok)
            .unwrap_or_else(|| match format {
                "number" | "percent" => Ok(number_label(value, format == "percent")),
                spec => math::format::value(&Value::approx(value, Unit::Number)?, spec, None),
            })?;
        let extent = chart.text_measured(
            &format!("label/{key}"),
            Value::String(label.into()),
            &style.font,
            style.size,
            ink,
            |ext| dir.point(along, length / 2. + gap + ext[usize::from(!vertical)] / 2.),
        )?;
        let half_along = extent[usize::from(vertical)] / 2.;
        intervals.push((along - half_along, along + half_along));
        across_extent = across_extent.max(extent[usize::from(!vertical)]);
    }
    intervals.sort_by(|x, y| x.0.total_cmp(&y.0));
    if intervals.windows(2).any(|v| v[0].1 + gap > v[1].0) {
        return Err(
            "Axis tick labels overlap; reduce tick_count/font_size or increase the scale range"
                .into(),
        );
    }
    if let Some(title) = a.opt("title") {
        let pos = dir.point(
            (scale.range[0] + scale.range[1]) / 2.,
            length / 2. + gap * 2. + across_extent + style.size / 2.,
        );
        chart.text("title", pos, title.clone(), &style.font, style.size, ink)?;
    }
    Ok(())
}
