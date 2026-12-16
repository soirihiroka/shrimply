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
    ErrorBars => "ErrorBarPlot","interval geometry processing",       "Draw capped low to high intervals at each x coordinate.";
    Stem      => "StemPlot",    "marker geometry processing",         "Draw discrete samples as markers with lines from a baseline.";
    Violin    => "ViolinPlot",  "Gaussian kernel density estimation", "Mirror a kernel density around a single data axis.";
    Stack     => "StackedAreaPlot", "stacked area geometry processing", "Fill cumulative bands for series with shared x coordinates.";
    Pie       => "PieChart",    "sector geometry processing",        "Draw proportional circular sectors, optionally with an inner hole.";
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
    let axes = || params!["x_scale": scale_type(), "y_scale": scale_type()];
    let scales = || params![..axes(), ?"width": len.clone()];
    let intervals = || {
        Type::list(Type::record([
            ("x", num.clone()),
            ("low", num.clone()),
            ("high", num.clone()),
        ]))
    };
    let colors = || Type::list(Type::Color);
    let density =
        || params!["values": nums.clone(), ?"bandwidth": num.clone(), ?"points": num.clone()];
    let curve = || params![..scales(), "data": point_rows(), ?"interpolation": Type::string_choices(plot::INTERPOLATIONS), ?"subdivisions": num.clone()];
    PLOTS
        .iter()
        .map(|&(name, documentation, kind, _)| {
            let extra = match kind {
                Kind::Range => params!["values": nums.clone(), ?"padding": num.clone(), ?"include_zero": Type::Bool],
                Kind::Legend => params![
                    "labels": Type::list(Type::String), ?"colors": colors(),
                    ?"font": Type::Font, ?"font_size": len.clone(), ?"gap": len.clone(),
                    ?"swatch_width": len.clone(), ?"vertical": Type::Bool,
                ],
                Kind::Line => curve(),
                Kind::Area => params![..curve(), ?"baseline": num.clone(), ?"fill_opacity": num.clone()],
                Kind::Band => params![..scales(), "data": intervals(), ?"fill_opacity": num.clone()],
                Kind::ErrorBars => params![..scales(), "data": intervals(), ?"cap_size": len.clone()],
                Kind::Stem => params![..scales(), "data": point_rows(), ?"baseline": num.clone(), ?"radius": len.clone()],
                Kind::Violin => params!["scale": scale_type(), ..density(), ?"width": len.clone(), ?"vertical": Type::Bool],
                Kind::Stack => params![..axes(), "x": nums.clone(), "values": Type::list(nums.clone()), ?"colors": colors(), ?"baseline": num.clone(), ?"fill_opacity": num.clone()],
                Kind::Pie => params!["values": nums.clone(), ?"radius": len.clone(), ?"inner_radius": len.clone(), ?"colors": colors()],
                Kind::Histogram => params![..scales(), "values": nums.clone(), ?"bins": num.clone(), ?"edges": nums.clone(), ?"normalization": Type::string_choices(Normalization::names()), ?"gap": num.clone()],
                Kind::Density => params![..scales(), ..density(), ?"shade": Type::Bool, ?"fill_opacity": num.clone()],
                Kind::Normal => params![..scales(), ?"mean": num.clone(), ?"std_dev": num.clone(), ?"points": num.clone(), ?"shade": Type::Bool, ?"fill_opacity": num.clone()],
                Kind::Ecdf => params![..scales(), "values": nums.clone()],
            };
            let (parameters, result) = if matches!(kind, Kind::Range) {
                (extra, Type::vec(num.clone(), 2))
            } else {
                let mut parameters = chart_params(common, extra);
                if matches!(kind, Kind::Stack | Kind::Pie) {
                    parameters.retain(|p| p.name != "fill");
                }
                (parameters, Type::Element)
            };
            Builtin::pure(name, documentation, parameters, result, evaluate)
        })
        .collect()
}

pub(super) fn row((i, row): (usize, &Value)) -> Result<[f64; 2], String> {
    let r = Args::new(row.fields()?);
    Ok([
        r.f64("x").map_err(|e| format!("row {} x: {e}", i + 1))?,
        r.f64("y").map_err(|e| format!("row {} y: {e}", i + 1))?,
    ])
}

pub(super) fn rows(a: Args<'_>) -> Result<Vec<[f64; 2]>, String> {
    a.list("data")?.iter().enumerate().map(row).collect()
}

pub(super) fn map_point(
    i: usize,
    [x, y]: [f64; 2],
    xs: LinearScale,
    ys: LinearScale,
) -> Result<[f64; 2], String> {
    Ok([
        xs.map(x)
            .map_err(|e| format!("plot point {} x: {e}", i + 1))?,
        ys.map(y)
            .map_err(|e| format!("plot point {} y: {e}", i + 1))?,
    ])
}

fn map_points(
    points: &[[f64; 2]],
    xs: LinearScale,
    ys: LinearScale,
) -> Result<Vec<[f64; 2]>, String> {
    points
        .iter()
        .enumerate()
        .map(|(i, &p)| map_point(i, p, xs, ys))
        .collect()
}

fn work_units(kind: Kind, a: Args<'_>) -> Result<usize, String> {
    let count = match kind {
        Kind::Range | Kind::Histogram | Kind::Density | Kind::Ecdf | Kind::Violin | Kind::Pie => {
            a.req("values")?.list()?.len()
        }
        Kind::Line | Kind::Area | Kind::Band | Kind::ErrorBars | Kind::Stem => {
            a.list("data")?.len()
        }
        Kind::Stack => a.list("x")?.len(),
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
        Kind::Range | Kind::Band | Kind::Stem | Kind::ErrorBars | Kind::Stack => 4,
        Kind::Pie => 18,
        Kind::Line | Kind::Area => match a.str_or("interpolation", "linear")? {
            "monotone" => a.usize_in("subdivisions", 1, 64, 8)?.saturating_add(4),
            "step_mid" => 4,
            "linear" => 2,
            _ => 3,
        },
        Kind::Histogram => {
            let bins = match a.opt("edges") {
                Some(edges) => edges.list()?.len().saturating_sub(1),
                None => a.usize_in("bins", 1, plot::MAX_BINS, 20)?,
            };
            bins.max(1).ilog2() as usize + 3
        }
        Kind::Ecdf => sorting.saturating_add(3),
        Kind::Density | Kind::Violin => a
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
    let checked_values = |limit: usize, label: &str| -> Result<Vec<f64>, String> {
        let values = f64_list(a.req("values")?)?;
        if values.len() > limit {
            return Err(format!(
                "{label} exceeds the configured sample/operation budget"
            ));
        }
        Ok(values)
    };
    if matches!(kind, Kind::Pie) {
        let values = checked_values(chart.max_elements, "PieChart")?;
        let colors = series_colors(a, values.len())?;
        series::sectors(
            &values,
            a.positive_f64("radius", 80.)?,
            a.f64_or("inner_radius", 0.)?,
            |i, geometry, [x, y]| {
                chart.shape(
                    "Path",
                    &format!("slice/{i}"),
                    [("position", vec2(x, y)?), ("fill", colors[i].clone())],
                    Some(geometry),
                )
            },
        )?;
        return chart.finish();
    }
    let ink = paint_or(a, "fill", "blue3")?;
    let density_options = |scale: LinearScale, max| {
        Ok::<_, String>(DensityOptions {
            domain: scale.domain,
            points: a.usize_in("points", 2, max, 128)?,
            bandwidth: a.opt_f64("bandwidth")?,
            max_work,
        })
    };
    if matches!(kind, Kind::Violin) {
        let axis = parse_scale(a.req("scale")?)?;
        let samples = plot::density(
            &checked_values(max_values, name)?,
            density_options(axis, plot::MAX_POINTS / 2)?,
        )?;
        let polygon = series::violin(
            &samples,
            axis,
            a.positive_f64("width", 48.)?,
            a.bool_or("vertical", true)?,
        )?;
        chart.path("violin", &polygon, &ink, None, 1.)?;
        return chart.finish();
    }
    let xs = parse_scale(a.req("x_scale")?)?;
    let ys = parse_scale(a.req("y_scale")?)?;
    let width = || a.positive_f64("width", 2.5);
    let shade = |chart: &mut Chart<'_>, key, pts, upper, base, default_opacity| {
        chart.filled_area(
            key,
            pts,
            upper,
            base,
            &ink,
            a.f64_in("fill_opacity", 0., 1., default_opacity)?,
        )
    };
    match kind {
        Kind::Line | Kind::Area => {
            let points = plot::curve(
                &rows(a)?,
                a.str_or("interpolation", "linear")?,
                a.usize_in("subdivisions", 1, 64, 8)?,
            )?;
            let mapped = map_points(&points, xs, ys)?;
            if matches!(kind, Kind::Area) {
                shade(
                    &mut chart,
                    "area",
                    &mapped,
                    None,
                    ys.map(a.f64_or("baseline", 0.)?)?,
                    0.22,
                )?;
            } else {
                chart.path("curve", &mapped, &ink, Some(width()?), 1.)?;
            }
        }
        Kind::Band | Kind::ErrorBars => {
            let data = a.list("data")?;
            let width = width()?;
            let band = matches!(kind, Kind::Band);
            if band && data.len().saturating_mul(2) > plot::MAX_POINTS {
                return Err("BandPlot has too many rows; reduce data before plotting".into());
            }
            let mut lower = Vec::new();
            let mut upper = Vec::new();
            let mut previous = None;
            let half = a.nonnegative_f64_unit("cap_size", Unit::Length, 8.)? * 0.5;
            for (index, row) in data.iter().enumerate() {
                let r = Args::new(row.fields()?);
                let (x, low, high) = (r.f64("x")?, r.f64("low")?, r.f64("high")?);
                if low > high {
                    return Err(format!("{name} row {} requires low <= high", index + 1));
                }
                let (px, lo, hi) = (xs.map(x)?, ys.map(low)?, ys.map(high)?);
                if band {
                    if previous.is_some_and(|p| x <= p) {
                        return Err(format!("BandPlot row {} requires increasing x", index + 1));
                    }
                    previous = Some(x);
                    lower.push([px, lo]);
                    upper.push([px, hi]);
                } else {
                    if lo != hi {
                        chart.line(&format!("bar/{index}"), [px, lo], [px, hi], &ink, width, 1.)?;
                    }
                    if half > 0. {
                        for (end, y) in [("low", lo), ("high", hi)] {
                            chart.line(
                                &format!("{end}/{index}"),
                                [px - half, y],
                                [px + half, y],
                                &ink,
                                width,
                                1.,
                            )?;
                            if lo == hi {
                                break;
                            }
                        }
                    }
                }
            }
            if band {
                shade(&mut chart, "band", &lower, Some(&upper), 0., 0.20)?;
            }
        }
        Kind::Stem => {
            let width = width()?;
            let baseline = ys.map(a.f64_or("baseline", 0.)?)?;
            let radius = math::from_f64(a.positive_f64("radius", 3.)?)?;
            let opacity = Value::scalar(1);
            for (i, item) in a.list("data")?.iter().enumerate() {
                let [x, y] = map_point(i, row((i, item))?, xs, ys)?;
                if baseline != y {
                    chart.line(&format!("stem/{i}"), [x, baseline], [x, y], &ink, width, 1.)?;
                }
                chart.dot(&format!("point/{i}"), [x, y], &ink, radius, &opacity)?;
            }
        }
        Kind::Stack => {
            let mut x = f64_list(a.req("x")?)?;
            if !(2..=plot::MAX_POINTS / 2).contains(&x.len()) || x.windows(2).any(|w| w[0] >= w[1])
            {
                return Err(format!(
                    "StackedAreaPlot requires 2 to {} strictly increasing x values",
                    plot::MAX_POINTS / 2
                ));
            }
            for value in &mut x {
                *value = xs.map(*value)?;
            }
            let bands = intervals(
                a.list("values")?,
                a.f64_or("baseline", 0.)?,
                true,
                &mut context,
            )?;
            if bands[0].len() != x.len() {
                return Err("StackedAreaPlot requires one value per x in each series".into());
            }
            let colors = series_colors(a, bands.len())?;
            let opacity = a.f64_in("fill_opacity", 0., 1., 1.)?;
            let mut lower = Vec::with_capacity(x.len());
            let mut upper = Vec::with_capacity(x.len());
            for (i, band) in bands.iter().enumerate() {
                lower.clear();
                upper.clear();
                for (&x, &[lo, hi]) in x.iter().zip(band) {
                    if hi < lo {
                        return Err("StackedAreaPlot values must be nonnegative".into());
                    }
                    lower.push([x, ys.map(lo)?]);
                    upper.push([x, ys.map(hi)?]);
                }
                chart.filled_area(
                    &format!("band/{i}"),
                    &upper,
                    Some(&lower),
                    0.,
                    &colors[i],
                    opacity,
                )?;
            }
        }
        Kind::Histogram => {
            let values = checked_values(max_values.min(max_work), "Histogram input")?;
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
            let options = density_options(xs, plot::MAX_POINTS)?;
            let points = if matches!(kind, Kind::Density) {
                plot::density(&checked_values(max_values, "DensityPlot")?, options)?
            } else {
                plot::normal_density(a.f64_or("mean", 0.)?, a.f64_or("std_dev", 1.)?, options)?
            };
            let mapped = map_points(&points, xs, ys)?;
            if a.bool_or("shade", true)? {
                shade(&mut chart, "area", &mapped, None, ys.map(0.)?, 0.18)?;
            }
            chart.path("curve", &mapped, &ink, Some(width()?), 1.)?;
        }
        Kind::Ecdf => {
            let values = checked_values(max_values.min(max_work), "ECDFPlot")?;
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
                Some(width()?),
                1.,
            )?;
        }
        Kind::Range | Kind::Legend | Kind::Pie | Kind::Violin => unreachable!(),
    }
    chart.finish()
}

fn legend(chart: &mut Chart<'_>, a: Args<'_>) -> Result<(), String> {
    let labels = a.list("labels")?;
    if labels.len() > 100 {
        return Err("Legend supports at most 100 entries".into());
    }
    let size = a.positive_f64("font_size", 14.)?;
    let gap = a.positive_f64("gap", 16.)?;
    let colors = series_colors(a, labels.len())?;
    let swatch = a.positive_f64("swatch_width", 20.)?;
    let vertical = a.bool_or("vertical", false)?;
    let font = a.req("font")?;
    let label_ink = paint_or(a, "fill", "light2")?;
    let mut cursor = 0.;
    for (index, label) in labels.iter().enumerate() {
        let ink = &colors[index];
        let (x, y) = if vertical {
            (0., index as f64 * (size + gap))
        } else {
            (cursor, 0.)
        };
        chart.line(
            &format!("swatch/{index}"),
            [x - swatch / 2., y],
            [x + swatch / 2., y],
            ink,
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
