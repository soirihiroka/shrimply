//! Coordinate transforms and sampling for mathematical plots.
use super::{LinearScale, calc, plot::MAX_POINTS};

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Domain {
    pub ends: [f64; 2],
    pub step: Option<f64>,
}

impl Domain {
    pub fn new(range: &[f64]) -> Result<Self, String> {
        let (ends, step) = match *range {
            [low, high] => ([low, high], None),
            [low, high, step] if step.is_finite() && step > 0. => ([low, high], Some(step)),
            _ => return Err("expected [min, max] or [min, max, positive step]".into()),
        };
        if ends[0] >= ends[1] {
            return Err("range endpoints must increase".into());
        }
        calc("-", ends[1], ends[0])?;
        Ok(Self { ends, step })
    }

    pub fn samples(self, intervals: usize) -> Result<Vec<f64>, String> {
        let span = self.ends[1] - self.ends[0];
        let count = self
            .step
            .map_or(intervals as f64, |step| (span / step).ceil().max(1.));
        if !(1. ..(MAX_POINTS as f64)).contains(&count) {
            return Err(format!(
                "range sampling requires between 2 and {MAX_POINTS} points"
            ));
        }
        let count = count as usize;
        let samples: Vec<_> = (0..count)
            .map(|i| {
                self.ends[0]
                    + self
                        .step
                        .map_or(span * (i as f64 / count as f64), |step| step * i as f64)
            })
            .take_while(|&sample| sample < self.ends[1])
            .chain([self.ends[1]])
            .collect();
        if samples.windows(2).any(|pair| pair[0] >= pair[1]) {
            return Err("range sampling step is too small for its endpoints".into());
        }
        Ok(samples)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Axis {
    pub domain: Domain,
    scale: LinearScale,
    base: Option<f64>,
}

impl Axis {
    pub fn new(domain: Domain, range: [f64; 2], base: Option<f64>) -> Result<Self, String> {
        let base = match base {
            None | Some(0.) => None,
            Some(base) if base.is_finite() && base > 1. && domain.ends[0] > 0. => Some(base),
            _ => {
                return Err(
                    "a logarithmic axis requires a base greater than 1 and positive endpoints"
                        .into(),
                );
            }
        };
        let scale = LinearScale {
            domain: domain
                .ends
                .map(|value| base.map_or(value, |base| value.log(base))),
            range,
            clamp: false,
        }
        .validate()?;
        Ok(Self {
            domain,
            scale,
            base,
        })
    }

    pub fn coordinate(self, value: f64) -> Result<f64, String> {
        let value = self.base.map_or(value, |base| value.log(base));
        let [a, b] = self.scale.domain;
        let [c, d] = self.scale.range;
        calc(
            "+",
            c,
            calc("*", calc("/", calc("-", value, a)?, b - a)?, d - c)?,
        )
    }

    pub fn value(self, point: f64) -> Result<f64, String> {
        let [a, b] = self.scale.domain;
        let [c, d] = self.scale.range;
        let transformed = calc(
            "+",
            a,
            calc("*", calc("/", calc("-", point, c)?, d - c)?, b - a)?,
        )?;
        calc(
            "+",
            0.,
            self.base.map_or(transformed, |base| base.powf(transformed)),
        )
    }

    pub fn baseline(self) -> f64 {
        0f64.clamp(self.domain.ends[0], self.domain.ends[1])
    }

    pub fn span(self) -> [f64; 2] {
        self.scale.range
    }

    pub fn ticks(self) -> Result<Vec<f64>, String> {
        let Some(step) = self.domain.step else {
            let ticks = self.scale.ticks(8)?;
            return Ok(match self.base {
                Some(base) => ticks.into_iter().map(|value| base.powf(value)).collect(),
                None => ticks,
            });
        };
        let [low, high] = self.scale.domain;
        let first = (low / step).ceil();
        let last = (high / step).floor();
        if !first.is_finite() || !last.is_finite() || last - first >= 1000. {
            return Err("plot axes allow at most 1000 ticks; increase the range step".into());
        }
        Ok((0..(last - first + 1.).max(0.) as usize)
            .map(|i| (first + i as f64) * step)
            .filter(|&tick| tick >= low && tick <= high)
            .map(|value| self.base.map_or(value, |base| base.powf(value)))
            .collect())
    }
}

pub fn polar(radius: f64, theta: f64) -> [f64; 2] {
    [radius * theta.cos(), radius * theta.sin()]
}

pub fn to_polar([x, y]: [f64; 2]) -> [f64; 2] {
    [x.hypot(y), y.atan2(x).rem_euclid(std::f64::consts::TAU)]
}

/// Clip a segment to an axis-aligned viewport. This keeps excursions outside
/// the plotting window separate from the visible portions of a sampled path.
pub fn clip(a: [f64; 2], b: [f64; 2], bounds: [[f64; 2]; 2]) -> Option<[[f64; 2]; 2]> {
    let mut begin: f64 = 0.;
    let mut end: f64 = 1.;
    for (axis, [low, high]) in bounds.into_iter().enumerate() {
        let delta = b[axis] - a[axis];
        if delta == 0. {
            if !(low..=high).contains(&a[axis]) {
                return None;
            }
            continue;
        }
        let first = (low - a[axis]) / delta;
        let last = (high - a[axis]) / delta;
        begin = begin.max(first.min(last));
        end = end.min(first.max(last));
        if begin >= end {
            return None;
        }
    }
    let interpolate = |t| match t {
        0. => a,
        1. => b,
        _ => std::array::from_fn(|i| (1. - t) * a[i] + t * b[i]),
    };
    Some([interpolate(begin), interpolate(end)])
}

pub fn contour(xs: &[f64], ys: &[f64], heights: &[f64], level: f64) -> Vec<[[f64; 2]; 2]> {
    let mut lines = vec![];
    for (y, y_pair) in ys.windows(2).enumerate() {
        for (x, x_pair) in xs.windows(2).enumerate() {
            let corner = y * xs.len() + x;
            let indices = [corner, corner + 1, corner + 1 + xs.len(), corner + xs.len()];
            let values = indices.map(|i| heights[i] - level);
            let [x0, x1] = *x_pair else { unreachable!() };
            let [y0, y1] = *y_pair else { unreachable!() };
            let corners = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
            let mut crossings = [[0.; 2]; 4];
            let mut count = 0;
            for i in 0..4 {
                let j = (i + 1) % 4;
                if (values[i] >= 0.) != (values[j] >= 0.) {
                    let t = values[i] / (values[i] - values[j]);
                    crossings[count] = std::array::from_fn(|axis| {
                        corners[i][axis] + (corners[j][axis] - corners[i][axis]) * t
                    });
                    count += 1;
                }
            }
            match count {
                2 => lines.push([crossings[0], crossings[1]]),
                4 if values[0] * values[2] >= values[1] * values[3] => {
                    lines.extend([[crossings[0], crossings[1]], [crossings[2], crossings[3]]]);
                }
                4 => lines.extend([[crossings[0], crossings[3]], [crossings[1], crossings[2]]]),
                _ => {}
            }
        }
    }
    lines.retain(|[a, b]| a != b);
    lines
}

pub fn derivative(points: &mut [[f64; 2]]) -> Result<(), String> {
    let mut left = points[0];
    for i in 0..points.len() {
        let right = points[(i + 1).min(points.len() - 1)];
        let slope = calc("/", right[1] - left[1], right[0] - left[0])?;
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
        points[i][1] = calc("+", points[i - 1][1], area)?;
        previous = next;
    }
    Ok(())
}

/// Plot callbacks use a bounded approximation of an already sampled coordinate.
/// Keep headroom for products in polynomial functions.
pub fn sample_fraction(value: f64) -> Result<crate::Fraction, String> {
    crate::math::functions::approximate_to(value, 1_000_000)
}

/// Combine clipped segments without joining disjoint or explicitly split paths.
pub fn paths(segments: impl IntoIterator<Item = Option<[[f64; 2]; 2]>>) -> Vec<Vec<[f64; 2]>> {
    let mut paths = Vec::new();
    let mut path = Vec::new();
    for segment in segments {
        if segment.is_none_or(|[start, _]| path.last().is_some_and(|&end| end != start))
            && !path.is_empty()
        {
            paths.push(std::mem::take(&mut path));
        }
        if let Some([start, end]) = segment {
            if path.is_empty() {
                path.push(start);
            }
            path.push(end);
        }
    }
    if !path.is_empty() {
        paths.push(path);
    }
    paths
}

pub fn range_type() -> crate::Type {
    use crate::{ListLength, Type, Unit};
    Type::union([2, 3].map(|len| {
        Type::List(
            Box::new(Type::Numeric(Unit::Number)),
            ListLength::Exact(len),
        )
    }))
    .expect("valid plot range")
}

pub fn axes_type(spatial: bool) -> crate::Type {
    use crate::{Type, Unit};
    let mut fields = std::collections::BTreeMap::new();
    for axis in ["x", "y", "z"]
        .into_iter()
        .take(if spatial { 3 } else { 2 })
    {
        fields.insert(format!("{axis}_range"), range_type());
        fields.insert(format!("{axis}_length"), Type::Numeric(Unit::Length));
        if !spatial {
            fields.insert(format!("{axis}_log_base"), Type::Numeric(Unit::Number));
        }
    }
    if !spatial {
        fields.insert(
            "plane".to_owned(),
            Type::string_choices(["cartesian", "grid", "complex", "polar"]),
        );
    }
    Type::Record(fields)
}

pub fn axis(
    settings: &imbl::OrdMap<String, crate::Value>,
    axis: &str,
    ends: [f64; 2],
    length: f64,
    direction: f64,
) -> Result<Axis, String> {
    let range = format!("{axis}_range");
    let domain = match settings.get(&range) {
        Some(range) => Domain::new(&range.vector()?.0),
        None => Domain::new(&ends),
    }
    .map_err(|error| format!("{range}: {error}"))?;
    let number = |key: &str, default| {
        settings
            .get(key)
            .map(|v| crate::math::to_f64(v.number()?.value))
            .transpose()
            .map(|value| value.unwrap_or(default))
    };
    let key = format!("{axis}_length");
    let half = number(&key, length)? / 2.;
    if half <= 0. {
        return Err(format!("{key} must be positive"));
    }
    Axis::new(
        domain,
        [-half * direction, half * direction],
        Some(number(&format!("{axis}_log_base"), 0.)?),
    )
}

/// Integrate trajectories by the midpoint method, stopping at the boundary of the field.
pub fn streamlines(
    seeds: impl IntoIterator<Item = [f64; 2]>,
    bounds: [[f64; 2]; 2],
    step: f64,
    steps: usize,
    mut field: impl FnMut([f64; 2]) -> Result<[f64; 2], String>,
) -> Result<Vec<Vec<[f64; 2]>>, String> {
    let inside = |point: [f64; 2]| {
        point
            .iter()
            .zip(bounds)
            .all(|(&value, [low, high])| (low..=high).contains(&value))
    };
    let advance = |point: [f64; 2], velocity: [f64; 2], step| {
        std::array::from_fn(|axis| point[axis] + step * velocity[axis])
    };
    let mut paths = Vec::new();
    for seed in seeds {
        let mut point = seed;
        let mut path = vec![point];
        for _ in 0..steps {
            let midpoint = advance(point, field(point)?, step / 2.);
            if !inside(midpoint) {
                if let Some([_, edge]) = clip(point, midpoint, bounds) {
                    path.push(edge);
                }
                break;
            }
            let next = advance(point, field(midpoint)?, step);
            if point == next {
                break;
            }
            if !inside(next) {
                if let Some([_, edge]) = clip(point, next, bounds) {
                    path.push(edge);
                }
                break;
            }
            point = next;
            path.push(point);
        }
        if path.len() > 1 {
            paths.push(path);
        }
    }
    Ok(paths)
}
