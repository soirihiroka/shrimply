//! Finite, deterministic statistics and shape-preserving sampled curves.
use crate::rational::float_arithmetic as calc;

pub const MAX_POINTS: usize = 16_384;
pub const MAX_BINS: usize = 4_096;
pub const INTERPOLATIONS: [&str; 5] = ["linear", "monotone", "step", "step_before", "step_mid"];
const NORMAL_FACTOR: f64 = 0.398_942_280_401_432_7;
const SILVERMAN_FACTOR: f64 = 0.9;

fn add(a: f64, b: f64) -> Result<f64, String> {
    calc("+", a, b)
}
fn sub(a: f64, b: f64) -> Result<f64, String> {
    calc("-", a, b)
}
fn mul(a: f64, b: f64) -> Result<f64, String> {
    calc("*", a, b)
}
fn div(a: f64, b: f64) -> Result<f64, String> {
    calc("/", a, b)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Normalization {
    Count,
    Probability,
    Density,
}

impl Normalization {
    const MODES: [(&'static str, Self); 3] = [
        ("count", Self::Count),
        ("probability", Self::Probability),
        ("density", Self::Density),
    ];

    pub fn names() -> [&'static str; 3] {
        Self::MODES.map(|(name, _)| name)
    }

    pub fn parse(name: &str) -> Result<Self, String> {
        Self::MODES
            .into_iter()
            .find_map(|(mode, value)| (mode == name).then_some(value))
            .ok_or_else(|| "normalization must be count, probability, or density".into())
    }
}

pub fn finite_samples(values: &[f64]) -> Result<(), String> {
    if let Some(index) = values.iter().position(|value| !value.is_finite()) {
        return Err(format!(
            "sample {} is not finite; explicitly remove or replace missing/non-finite measurements",
            index + 1
        ));
    }
    Ok(())
}

fn linspace(domain: [f64; 2], intervals: usize, domain_error: &str) -> Result<Vec<f64>, String> {
    if domain.iter().any(|value| !value.is_finite()) || domain[0] >= domain[1] {
        return Err(domain_error.into());
    }
    let width = sub(domain[1], domain[0])?;
    (0..=intervals)
        .map(|i| add(domain[0], mul(width, i as f64 / intervals as f64)?))
        .collect()
}

pub fn extent(values: &[f64], padding: f64, include_zero: bool) -> Result<[f64; 2], String> {
    finite_samples(values)?;
    if values.is_empty() {
        return Err(
            "DataRange requires at least one value; use an explicit domain for an empty dataset"
                .into(),
        );
    }
    if !padding.is_finite() || padding < 0. {
        return Err("DataRange padding must be finite and nonnegative".into());
    }
    let (mut low, mut high) = (
        values
            .iter()
            .copied()
            .min_by(f64::total_cmp)
            .expect("nonempty values"),
        values
            .iter()
            .copied()
            .max_by(f64::total_cmp)
            .expect("nonempty values"),
    );
    if include_zero {
        (low, high) = (low.min(0.), high.max(0.));
    }
    let width = if low == high {
        low.abs().max(1.)
    } else {
        sub(high, low)?
    };
    let margin = mul(
        width,
        if low == high {
            padding.max(0.05)
        } else {
            padding
        },
    )?;
    let bounds = [sub(low, margin)?, add(high, margin)?];
    if bounds[0] >= bounds[1] {
        return Err("DataRange is too narrow to represent; provide a wider explicit domain".into());
    }
    Ok(bounds)
}

pub fn bin_edges(domain: [f64; 2], bins: usize) -> Result<Vec<f64>, String> {
    if !(1..=MAX_BINS).contains(&bins) {
        return Err(format!("bins must be an integer from 1 to {MAX_BINS}"));
    }
    let mut edges = linspace(
        domain,
        bins,
        "histogram domain must have finite increasing endpoints",
    )?;
    edges[bins] = domain[1];
    validate_edges(&edges)?;
    Ok(edges)
}

fn validate_edges(edges: &[f64]) -> Result<(), String> {
    if !(2..=MAX_BINS + 1).contains(&edges.len()) {
        return Err(format!(
            "histogram edges must contain 2 to {} values",
            MAX_BINS + 1
        ));
    }
    if edges.iter().any(|e| !e.is_finite()) || edges.windows(2).any(|p| p[0] >= p[1]) {
        return Err("histogram edges must be finite and strictly increasing".into());
    }
    Ok(())
}

/// Bins are [left,right), with the final right edge included. Every sample is
/// accounted for; out-of-range values fail rather than silently disappearing.
pub fn histogram(
    values: &[f64],
    edges: &[f64],
    normalization: Normalization,
) -> Result<Vec<f64>, String> {
    finite_samples(values)?;
    validate_edges(edges)?;
    let mut heights = vec![0.; edges.len() - 1];
    for (index, &value) in values.iter().enumerate() {
        if value < edges[0] || value > edges[edges.len() - 1] {
            return Err(format!(
                "histogram sample {} ({value}) lies outside the bin edges; widen the histogram domain",
                index + 1
            ));
        }
        let bin = edges
            .partition_point(|edge| *edge <= value)
            .saturating_sub(1)
            .min(heights.len() - 1);
        heights[bin] += 1.;
    }
    if !values.is_empty() && normalization != Normalization::Count {
        for (index, height) in heights.iter_mut().enumerate() {
            *height /= values.len() as f64;
            if normalization == Normalization::Density {
                *height = div(*height, sub(edges[index + 1], edges[index])?)?;
            }
        }
    }
    Ok(heights)
}

/// ECDF duplicates are collapsed into one right-continuous step at their value.
pub fn ecdf(values: &[f64]) -> Result<Vec<[f64; 2]>, String> {
    finite_samples(values)?;
    if values.is_empty() {
        return Ok(Vec::new());
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let (mut points, mut at) = (Vec::new(), 0);
    while at < sorted.len() {
        let (x, start) = (sorted[at], at);
        while at < sorted.len() && sorted[at] == x {
            at += 1;
        }
        if points.len() > MAX_POINTS - 2 {
            return Err(format!(
                "ECDFPlot exceeds {MAX_POINTS} vertices; aggregate or reduce distinct samples before plotting"
            ));
        }
        points.push([x, start as f64 / sorted.len() as f64]);
        points.push([x, at as f64 / sorted.len() as f64]);
    }
    Ok(points)
}

#[derive(Clone, Copy, Debug)]
pub struct DensityOptions {
    pub domain: [f64; 2],
    pub points: usize,
    pub bandwidth: Option<f64>,
    pub max_work: usize,
}

impl DensityOptions {
    fn grid(self) -> Result<Vec<f64>, String> {
        if !(2..=MAX_POINTS).contains(&self.points) {
            return Err(format!("points must be an integer from 2 to {MAX_POINTS}"));
        }
        linspace(
            self.domain,
            self.points - 1,
            "density domain must have finite increasing endpoints",
        )
    }
}

pub fn normal_density(
    mean: f64,
    deviation: f64,
    options: DensityOptions,
) -> Result<Vec<[f64; 2]>, String> {
    if !mean.is_finite() || !deviation.is_finite() || deviation <= 0. {
        return Err("NormalCurve requires finite mean and positive finite std_dev".into());
    }
    let grid = options.grid()?;
    if grid.len() > options.max_work {
        return Err(
            "NormalCurve sampling exceeds the configured operation budget; reduce points".into(),
        );
    }
    grid.into_iter()
        .map(|x| {
            let z = div(sub(x, mean)?, deviation)?;
            Ok([x, div(NORMAL_FACTOR * (-0.5 * z * z).exp(), deviation)?])
        })
        .collect()
}

/// Exact Gaussian KDE, normalized over the whole real line. Cropping the visible
/// domain never renormalizes the curve or changes its statistical meaning.
pub fn density(values: &[f64], options: DensityOptions) -> Result<Vec<[f64; 2]>, String> {
    finite_samples(values)?;
    if values.is_empty() {
        return Err("DensityPlot requires at least one sample".into());
    }
    let grid = options.grid()?;
    let work = values
        .len()
        .checked_mul(grid.len())
        .ok_or("DensityPlot work count overflow")?;
    if work > options.max_work {
        return Err(format!(
            "DensityPlot needs {work} kernel evaluations, exceeding the {}-operation budget; reduce points or samples, provide a Histogram, or increase the host operation limit",
            options.max_work
        ));
    }
    let bandwidth = match options.bandwidth {
        Some(value) if value.is_finite() && value > 0. => value,
        Some(_) => return Err("bandwidth must be positive and finite".into()),
        None => {
            if values.len() < 2 {
                return Err("automatic bandwidth requires at least two samples; provide bandwidth explicitly".into());
            }
            let center = values[0];
            let mean = values.iter().try_fold(0., |sum, &v| {
                add(sum, div(sub(v, center)?, values.len() as f64)?)
            })?;
            let variance = values.iter().try_fold(0., |sum, &v| {
                let r = sub(sub(v, center)?, mean)?;
                add(sum, div(mul(r, r)?, (values.len() - 1) as f64)?)
            })?;
            let stats = summary(values)?;
            let iqr = div(sub(stats[3], stats[1])?, 1.34)?;
            let sigma = variance.sqrt();
            let scale = if iqr > 0. { sigma.min(iqr) } else { sigma };
            let bandwidth = SILVERMAN_FACTOR * scale * (values.len() as f64).powf(-0.2);
            if !bandwidth.is_finite() || bandwidth <= 0. {
                return Err("automatic bandwidth is undefined for a constant dataset; provide a positive bandwidth".into());
            }
            bandwidth
        }
    };
    let factor = div(div(NORMAL_FACTOR, bandwidth)?, values.len() as f64)?;
    grid.into_iter()
        .map(|x| {
            let sum = values.iter().try_fold(0., |sum, &v| {
                let z = div(sub(x, v)?, bandwidth)?;
                add(sum, (-0.5 * z * z).exp())
            })?;
            Ok([x, mul(factor, sum)?])
        })
        .collect()
}

/// Piecewise cubic Hermite interpolation with monotone-limited slopes. It never
/// introduces extrema between adjacent measurements. Linear mode preserves the
/// supplied order and can draw parametric paths with repeated/decreasing x.
pub fn curve(
    points: &[[f64; 2]],
    interpolation: &str,
    subdivisions: usize,
) -> Result<Vec<[f64; 2]>, String> {
    if points.iter().flatten().any(|value| !value.is_finite()) {
        return Err("LinePlot coordinates must be finite".into());
    }
    if points.len() > MAX_POINTS {
        return Err(format!(
            "LinePlot supports at most {MAX_POINTS} input points"
        ));
    }
    if interpolation == "linear" {
        return Ok(points.to_vec());
    }
    if !INTERPOLATIONS.contains(&interpolation) {
        return Err(format!(
            "interpolation choices are {}",
            INTERPOLATIONS.join(", ")
        ));
    }
    if !(1..=64).contains(&subdivisions) {
        return Err("subdivisions must be an integer from 1 to 64".into());
    }
    if points.windows(2).any(|pair| pair[0][0] >= pair[1][0]) {
        return Err(format!(
            "{interpolation} interpolation requires strictly increasing x coordinates; use linear for paths with repeated or decreasing x"
        ));
    }
    if points.len() < 2 {
        return Ok(points.to_vec());
    }
    let segments = match interpolation {
        "step_mid" => 3,
        "step" | "step_before" => 2,
        _ => subdivisions,
    };
    let length = (points.len() - 1)
        .checked_mul(segments)
        .and_then(|n| n.checked_add(1))
        .filter(|&n| n <= MAX_POINTS)
        .ok_or_else(|| {
            format!("interpolated curve exceeds {MAX_POINTS} points; reduce subdivisions or input samples")
        })?;
    if interpolation != "monotone" {
        let mut out = Vec::with_capacity(length);
        out.push(points[0]);
        for pair in points.windows(2) {
            let ([x0, y0], [x1, y1]) = (pair[0], pair[1]);
            match interpolation {
                "step" => out.push([x1, y0]),
                "step_before" => out.push([x0, y1]),
                _ => {
                    let mid = x0.midpoint(x1);
                    out.extend([[mid, y0], [mid, y1]]);
                }
            }
            out.push(pair[1]);
        }
        return Ok(out);
    }
    let secants: Vec<_> = points
        .windows(2)
        .map(|p| div(sub(p[1][1], p[0][1])?, sub(p[1][0], p[0][0])?))
        .collect::<Result<_, _>>()?;
    let mut slopes = Vec::with_capacity(points.len());
    slopes.push(secants[0]);
    for pair in secants.windows(2) {
        slopes.push(
            if pair[0] == 0. || pair[1] == 0. || pair[0].signum() != pair[1].signum() {
                0.
            } else {
                // Harmonic mean avoids overflow in products of very large slopes.
                let scale = pair[0].abs().max(pair[1].abs());
                let (a, b) = (pair[0] / scale, pair[1] / scale);
                scale * (2. * a * b / (a + b))
            },
        );
    }
    slopes.push(*secants.last().expect("nonempty secants"));
    let mut out = Vec::with_capacity(length);
    for (index, pair) in points.windows(2).enumerate() {
        let (width, delta) = (sub(pair[1][0], pair[0][0])?, sub(pair[1][1], pair[0][1])?);
        let (mut a, mut b) = (width * slopes[index], width * slopes[index + 1]);
        // Fritsch-Carlson circle limiter preserves each segment's value envelope.
        if delta == 0. {
            (a, b) = (0., 0.);
        } else {
            let radius = (a / delta).hypot(b / delta);
            if radius > 3. {
                let factor = 3. / radius;
                (a, b) = (a * factor, b * factor);
            }
        }
        let (low_y, high_y) = (pair[0][1].min(pair[1][1]), pair[0][1].max(pair[1][1]));
        for step in 0..subdivisions {
            let t = step as f64 / subdivisions as f64;
            let (t2, t3) = (t * t, t * t * t);
            let y = (2. * t3 - 3. * t2 + 1.) * pair[0][1]
                + (t3 - 2. * t2 + t) * a
                + (-2. * t3 + 3. * t2) * pair[1][1]
                + (t3 - t2) * b;
            if !y.is_finite() {
                return Err("monotone interpolation overflow; rescale the data".into());
            }
            out.push([add(pair[0][0], mul(width, t)?)?, y.clamp(low_y, high_y)]);
        }
    }
    out.push(*points.last().expect("nonempty points"));
    Ok(out)
}

pub fn summary(values: &[f64]) -> Result<[f64; 5], String> {
    if values.is_empty() {
        return Err("BoxSummary requires at least one sample".into());
    }
    if values.iter().any(|v| !v.is_finite()) {
        return Err("BoxSummary samples must be finite".into());
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let quantile = |numerator: usize| -> Result<f64, String> {
        let rank = (sorted.len() - 1)
            .checked_mul(numerator)
            .ok_or("quantile sample count overflow")?;
        let (index, fraction) = (rank / 4, (rank % 4) as f64 / 4.);
        let (a, b) = (sorted[index], sorted[(index + 1).min(sorted.len() - 1)]);
        add(mul(a, 1. - fraction)?, mul(b, fraction)?)
    };
    Ok([
        sorted[0],
        quantile(1)?,
        quantile(2)?,
        quantile(3)?,
        *sorted.last().expect("nonempty samples"),
    ])
}

pub fn derivative(points: &mut [[f64; 2]]) -> Result<(), String> {
    let mut left = points[0];
    for i in 0..points.len() {
        let right = points[(i + 1).min(points.len() - 1)];
        let slope = div(right[1] - left[1], right[0] - left[0])?;
        left = points[i];
        points[i][1] = slope;
    }
    Ok(())
}

pub fn integral(points: &mut [[f64; 2]], value: f64) -> Result<(), String> {
    let mut previous = points[0];
    points[0][1] = value;
    for i in 1..points.len() {
        let next = points[i];
        let area = (previous[1] / 2. + next[1] / 2.) * (next[0] - previous[0]);
        points[i][1] = add(points[i - 1][1], area)?;
        previous = next;
    }
    Ok(())
}
