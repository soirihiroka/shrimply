//! Statistical plots share native shapes, palettes, scales, and font shaping.
use super::*;
use ebi_core::math::chart::plot::{self, DensityOptions, Normalization};

macro_rules! plots {
    ($($kind:ident => $name:literal, $cost:literal, $doc:literal;)*) => {
        #[derive(Clone, Copy)]
        enum Kind { $($kind),* }
        const PLOTS: &[(&str, &str, Kind, &str)] = &[$(($name, $doc, Kind::$kind, $cost)),*];
    };
}

plots! {
    Range     => "DataRange",   "statistical data processing",        "Calculate a plotting domain covering the values, optionally padding it and including zero.";
    Line      => "LinePlot",    "curve/area geometry processing",     "Draw connected data points using quantitative scales.";
    Area      => "AreaPlot",    "curve/area geometry processing",     "Draw a filled area between a data series and a baseline.";
    Band      => "BandPlot",    "curve/area geometry processing",     "Draw the filled region between lower and upper series.";
    Histogram => "Histogram",   "statistical data processing",        "Group observations into numerical bins and draw their frequencies or densities.";
    Density   => "DensityPlot", "Gaussian kernel density estimation", "Draw a kernel density estimate of the supplied observations.";
    Normal    => "NormalCurve", "curve/area geometry processing",     "Draw a normal distribution from its mean and spread.";
    Ecdf      => "ECDFPlot",    "statistical data processing",        "Draw the empirical cumulative distribution of the supplied values.";
    Legend    => "Legend",      "legend text shaping",                "Draw labeled swatches for plotted series.";
}

pub(super) fn expensive(name: &str) -> Option<&'static str> {
    PLOTS
        .iter()
        .find_map(|&(candidate, _, _, cost)| (candidate == name).then_some(cost))
}

pub(super) fn builtins(common: &[Parameter]) -> Vec<Builtin> {
    let (num, len) = (Type::number(), Type::length());
    let nums = Type::list(num.clone());
    let scales = || {
        vec![
            req("x_scale", scale_type()),
            req("y_scale", scale_type()),
            opt("width", len.clone()),
        ]
    };
    PLOTS
        .iter()
        .map(|&(name, documentation, kind, _)| {
            let mut extra = match kind {
                Kind::Range => vec![
                    req("values", nums.clone()),
                    opt("padding", num.clone()),
                    opt("include_zero", Type::Bool),
                ],
                Kind::Legend => vec![
                    req("labels", Type::list(Type::String)),
                    opt("colors", Type::list(Type::Color)),
                    opt("font", Type::Font),
                    opt("font_size", len.clone()),
                    opt("gap", len.clone()),
                    opt("swatch_width", len.clone()),
                    opt("vertical", Type::Bool),
                ],
                _ => {
                    let mut p = scales();
                    match kind {
                        Kind::Line | Kind::Area => {
                            p.extend([
                                req(
                                    "data",
                                    Type::list(Type::record([
                                        ("x", num.clone()),
                                        ("y", num.clone()),
                                    ])),
                                ),
                                opt("interpolation", Type::string_choices(plot::INTERPOLATIONS)),
                                opt("subdivisions", num.clone()),
                            ]);
                            if matches!(kind, Kind::Area) {
                                p.extend([
                                    opt("baseline", num.clone()),
                                    opt("fill_opacity", num.clone()),
                                ]);
                            }
                        }
                        Kind::Band => p.extend([
                            req(
                                "data",
                                Type::list(Type::record([
                                    ("x", num.clone()),
                                    ("low", num.clone()),
                                    ("high", num.clone()),
                                ])),
                            ),
                            opt("fill_opacity", num.clone()),
                        ]),
                        Kind::Histogram => p.extend([
                            req("values", nums.clone()),
                            opt("bins", num.clone()),
                            opt("edges", nums.clone()),
                            opt(
                                "normalization",
                                Type::string_choices(Normalization::names()),
                            ),
                            opt("gap", num.clone()),
                        ]),
                        Kind::Density | Kind::Normal => {
                            if matches!(kind, Kind::Density) {
                                p.extend([
                                    req("values", nums.clone()),
                                    opt("bandwidth", num.clone()),
                                ]);
                            } else {
                                p.extend([opt("mean", num.clone()), opt("std_dev", num.clone())]);
                            }
                            p.extend([
                                opt("points", num.clone()),
                                opt("shade", Type::Bool),
                                opt("fill_opacity", num.clone()),
                            ]);
                        }
                        Kind::Ecdf => p.push(req("values", nums.clone())),
                        _ => unreachable!(),
                    }
                    p
                }
            };
            let (parameters, result) = if matches!(kind, Kind::Range) {
                (std::mem::take(&mut extra), Type::vec(num.clone(), 2))
            } else {
                (chart_params(common, extra), Type::Element)
            };
            Builtin::pure(name, documentation, parameters, result, evaluate)
        })
        .collect()
}

fn rows(a: Args<'_>) -> Result<Vec<[f64; 2]>, String> {
    a.req("data")?
        .list()?
        .iter()
        .enumerate()
        .map(|(i, row)| {
            let r = Args::new(row.fields()?);
            Ok([
                r.f64("x").map_err(|e| format!("row {} x: {e}", i + 1))?,
                r.f64("y").map_err(|e| format!("row {} y: {e}", i + 1))?,
            ])
        })
        .collect()
}

fn map_points(
    points: &[[f64; 2]],
    xs: LinearScale,
    ys: LinearScale,
) -> Result<Vec<[f64; 2]>, String> {
    points
        .iter()
        .enumerate()
        .map(|(i, &[x, y])| {
            Ok([
                xs.map(x)
                    .map_err(|e| format!("plot point {} x: {e}", i + 1))?,
                ys.map(y)
                    .map_err(|e| format!("plot point {} y: {e}", i + 1))?,
            ])
        })
        .collect()
}

fn work_units(kind: Kind, a: Args<'_>) -> Result<usize, String> {
    let count = match kind {
        Kind::Range | Kind::Histogram | Kind::Density | Kind::Ecdf => {
            a.req("values")?.list()?.len()
        }
        Kind::Line | Kind::Area | Kind::Band => a.req("data")?.list()?.len(),
        Kind::Normal => {
            return a
                .usize_in("points", 1, plot::MAX_POINTS, 128)?
                .checked_mul(4)
                .ok_or_else(|| "NormalCurve work count overflow".into());
        }
        Kind::Legend => {
            return a
                .req("labels")?
                .list()?
                .iter()
                .try_fold(0usize, |work, label| {
                    work.checked_add(label.string()?.len().saturating_add(1))
                        .ok_or_else(|| "Legend work count overflow".into())
                });
        }
    };
    let sorting = count.max(1).ilog2() as usize + 1;
    let multiplier = match kind {
        Kind::Range | Kind::Band => 4,
        Kind::Line | Kind::Area => {
            if a.str_or("interpolation", "linear")? == "monotone" {
                a.usize_in("subdivisions", 1, 64, 8)?.saturating_add(4)
            } else {
                2
            }
        }
        Kind::Histogram => {
            let bins = match a.opt("edges") {
                Some(edges) => edges.list()?.len().saturating_sub(1),
                None => a.usize_in("bins", 1, plot::MAX_BINS, 20)?,
            };
            bins.max(1).ilog2() as usize + 3
        }
        Kind::Ecdf => sorting.saturating_add(3),
        Kind::Density => a
            .usize_in("points", 1, plot::MAX_POINTS, 128)?
            .checked_add(if a.opt("bandwidth").is_some() {
                2
            } else {
                sorting.saturating_add(4)
            })
            .ok_or("DensityPlot work count overflow")?,
        Kind::Normal | Kind::Legend => unreachable!(),
    };
    count
        .checked_mul(multiplier)
        .ok_or_else(|| "plot work count overflow".into())
}

fn evaluate(
    name: &str,
    args: &OrdMap<String, Value>,
    mut context: Context<'_>,
) -> Result<Value, String> {
    let kind = PLOTS
        .iter()
        .find_map(|&(candidate, _, kind, _)| (candidate == name).then_some(kind))
        .ok_or("unknown plot constructor")?;
    let a = Args::new(args);
    let max_work = usize::try_from(context.remaining_work).unwrap_or(usize::MAX);
    context.charge_work(work_units(kind, a)?)?;
    if matches!(kind, Kind::Range) {
        let bounds = plot::extent(
            &f64_list(a.req("values")?)?,
            a.f64_or("padding", 0.05)?,
            a.bool_or("include_zero", false)?,
        )?;
        return Value::from_vector(bounds.to_vec(), Unit::Number);
    }
    let max_values = context.limits.data.max_values;
    let mut chart = Chart::new(name, args, &context)?;
    if matches!(kind, Kind::Legend) {
        legend(&mut chart, a)?;
        return chart.finish();
    }
    let (xs, ys) = (
        parse_scale(a.req("x_scale")?)?,
        parse_scale(a.req("y_scale")?)?,
    );
    let width = a.positive_f64("width", 2.5)?;
    let ink = paint_or(a, "fill", "blue3")?;
    match kind {
        Kind::Line | Kind::Area => {
            let points = plot::curve(
                &rows(a)?,
                a.str_or("interpolation", "linear")?,
                a.usize_in("subdivisions", 1, 64, 8)?,
            )?;
            let mapped = map_points(&points, xs, ys)?;
            if matches!(kind, Kind::Area) {
                let baseline = ys.map(a.f64_or("baseline", 0.)?)?;
                chart.filled_area(
                    "area",
                    &mapped,
                    None,
                    baseline,
                    &ink,
                    a.f64_in("fill_opacity", 0., 1., 0.22)?,
                )?;
            } else {
                chart.path("curve", &mapped, &ink, Some(width), 1.)?;
            }
        }
        Kind::Band => {
            let data = a.req("data")?.list()?;
            if data.len().saturating_mul(2) > plot::MAX_POINTS {
                return Err("BandPlot has too many rows; reduce data before plotting".into());
            }
            let (mut lower, mut upper) = (
                Vec::with_capacity(data.len()),
                Vec::with_capacity(data.len()),
            );
            let mut previous = None;
            for (index, row) in data.iter().enumerate() {
                let r = Args::new(row.fields()?);
                let (x, low, high) = (r.f64("x")?, r.f64("low")?, r.f64("high")?);
                if previous.is_some_and(|p| x <= p) || low > high {
                    return Err(format!(
                        "BandPlot row {} requires increasing x and low <= high",
                        index + 1
                    ));
                }
                previous = Some(x);
                lower.push([xs.map(x)?, ys.map(low)?]);
                upper.push([xs.map(x)?, ys.map(high)?]);
            }
            chart.filled_area(
                "band",
                &lower,
                Some(&upper),
                0.,
                &ink,
                a.f64_in("fill_opacity", 0., 1., 0.20)?,
            )?;
        }
        Kind::Histogram => {
            let values = f64_list(a.req("values")?)?;
            if values.len() > max_values || values.len() > max_work {
                return Err(
                    "Histogram input exceeds the configured sample/operation budget".into(),
                );
            }
            if a.opt("bins").is_some() && a.opt("edges").is_some() {
                return Err("Histogram accepts bins or explicit edges, not both".into());
            }
            let edges = match a.opt("edges") {
                Some(edges) => f64_list(edges)?,
                None => plot::bin_edges(xs.domain, a.usize_in("bins", 1, plot::MAX_BINS, 20)?)?,
            };
            for &edge in &edges {
                xs.map(edge)?;
            }
            let heights = plot::histogram(
                &values,
                &edges,
                Normalization::parse(a.str_or("normalization", "count")?)?,
            )?;
            let baseline = ys.map(0.)?;
            let gap = a.f64_in("gap", 0., 1., 0.08)?;
            if gap == 1. {
                return Err("Histogram gap must be less than 1".into());
            }
            for (index, height) in heights.into_iter().enumerate() {
                if height == 0. {
                    continue;
                }
                let (left, right) = (xs.map(edges[index])?, xs.map(edges[index + 1])?);
                let top = ys
                    .map(height)
                    .map_err(|e| format!("Histogram bin {}: {e}", index + 1))?;
                if top == baseline {
                    continue;
                }
                chart.shape(
                    "Box",
                    &format!("bin/{index}"),
                    [
                        (
                            "position",
                            vec2((left + right) / 2., (top + baseline) / 2.)?,
                        ),
                        (
                            "width",
                            Value::approx((right - left).abs() * (1. - gap), Unit::Length)?,
                        ),
                        (
                            "height",
                            Value::approx((top - baseline).abs(), Unit::Length)?,
                        ),
                        ("fill", ink.clone()),
                    ],
                    None,
                )?;
            }
        }
        Kind::Density | Kind::Normal => {
            let options = DensityOptions {
                domain: xs.domain,
                points: a.usize_in("points", 1, plot::MAX_POINTS, 128)?,
                bandwidth: a.opt_f64("bandwidth")?,
                max_work,
            };
            let points = if matches!(kind, Kind::Density) {
                let values = f64_list(a.req("values")?)?;
                if values.len() > max_values {
                    return Err("DensityPlot exceeds the configured sample budget".into());
                }
                plot::density(&values, options)?
            } else {
                plot::normal_density(a.f64_or("mean", 0.)?, a.f64_or("std_dev", 1.)?, options)?
            };
            let mapped = map_points(&points, xs, ys)?;
            if a.bool_or("shade", true)? {
                chart.filled_area(
                    "area",
                    &mapped,
                    None,
                    ys.map(0.)?,
                    &ink,
                    a.f64_in("fill_opacity", 0., 1., 0.18)?,
                )?;
            }
            chart.path("curve", &mapped, &ink, Some(width), 1.)?;
        }
        Kind::Ecdf => {
            let values = f64_list(a.req("values")?)?;
            if values.len() > max_values || values.len() > max_work {
                return Err("ECDFPlot exceeds the configured sample/operation budget".into());
            }
            let mut points = plot::ecdf(&values)?;
            if !points.is_empty() {
                if points[0][0] > xs.domain[0] {
                    points.insert(0, [xs.domain[0], 0.]);
                }
                if points.last().expect("ECDF points")[0] < xs.domain[1] {
                    points.push([xs.domain[1], 1.]);
                }
            }
            chart.path(
                "curve",
                &map_points(&points, xs, ys)?,
                &ink,
                Some(width),
                1.,
            )?;
        }
        Kind::Range | Kind::Legend => unreachable!(),
    }
    chart.finish()
}

fn legend(chart: &mut Chart<'_>, a: Args<'_>) -> Result<(), String> {
    const PALETTE: [&str; 6] = ["blue3", "orange3", "green3", "purple3", "red3", "yellow3"];
    let labels = a.req("labels")?.list()?;
    let colors = a.opt("colors").map(Value::list).transpose()?;
    if colors.is_some_and(|c| c.len() != labels.len()) {
        return Err("Legend colors must have exactly one Color per label".into());
    }
    if labels.len() > 100 {
        return Err("Legend supports at most 100 entries".into());
    }
    let size = a.positive_f64("font_size", 14.)?;
    let gap = a.positive_f64("gap", 16.)?;
    let swatch = a.positive_f64("swatch_width", 20.)?;
    let vertical = a.bool_or("vertical", false)?;
    let font = a.req("font")?;
    let label_ink = paint_or(a, "fill", "light2")?;
    let mut cursor = 0.;
    for (index, label) in labels.iter().enumerate() {
        let ink = colors
            .map(|c| Ok(c[index].clone()))
            .unwrap_or_else(|| Color::parse(PALETTE[index % PALETTE.len()]).map(Value::Color))?;
        let (x, y) = if vertical {
            (0., index as f64 * (size + gap))
        } else {
            (cursor, 0.)
        };
        chart.line(
            &format!("swatch/{index}"),
            [x - swatch / 2., y],
            [x + swatch / 2., y],
            &ink,
            2.5,
            1.,
        )?;
        let [text_width, _] = chart.text_measured(
            &format!("label/{index}"),
            label.clone(),
            font,
            size,
            &label_ink,
            |[w, _]| [x + swatch / 2. + gap / 2. + w / 2., y],
        )?;
        cursor += swatch + gap + text_width + gap;
    }
    Ok(())
}
