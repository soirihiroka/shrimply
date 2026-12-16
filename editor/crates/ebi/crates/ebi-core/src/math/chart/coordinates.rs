//! Coordinate transforms and sampling for mathematical plots.
use super::{LinearScale, calc, plot::MAX_POINTS};
use crate::args::Args;

pub use panko::math::graph::{clip, contour, paths, polar, streamlines, to_polar};
pub use panko_interpolation::plot::{derivative, integral};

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

    /// Preserve the sample lattice when moving a window through the domain.
    /// Only the ends need additional samples to track the exact parameter.
    pub fn trace(self, intervals: usize, progress: f64, span: f64) -> Result<Vec<f64>, String> {
        let mut values = self.samples(intervals)?;
        if progress == 1. && span == 1. {
            return Ok(values);
        }
        let [a, b] = self.ends;
        let at = |t: f64| {
            if t == 1. {
                b
            } else {
                (a + (b - a) * t).clamp(a, b)
            }
        };
        let start = at((progress - span).max(0.));
        let end = at(progress);
        if start >= end {
            return Ok(Vec::new());
        }
        // Keep one slot on each side of the interior lattice points.
        let i = values.partition_point(|&x| x <= start) - 1;
        let j = values.partition_point(|&x| x < end);
        values[i] = start;
        values[j] = end;
        values.truncate(j + 1);
        values.drain(..i);
        Ok(values)
    }

    pub fn samples(self, intervals: usize) -> Result<Vec<f64>, String> {
        let span = self.ends[1] - self.ends[0];
        let count = self
            .step
            .map_or(intervals as f64, |s| (span / s).ceil().max(1.));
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
                        .map_or(span * (i as f64 / count as f64), |s| s * i as f64)
            })
            .take_while(|&s| s < self.ends[1])
            .chain([self.ends[1]])
            .collect();
        if samples.windows(2).any(|p| p[0] >= p[1]) {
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

pub const SPECS_2D: [(&str, [f64; 2], f64, f64); 2] =
    [("x", [-5., 5.], 320., 1.), ("y", [-3., 3.], 180., -1.)];

pub const SPECS_3D: [(&str, [f64; 2], f64, f64); 3] = [
    ("x", [-3., 3.], 220., 1.),
    ("y", [-3., 3.], 220., 1.),
    ("z", [-3., 3.], 180., 1.),
];

pub(super) fn map_linear(v: f64, [a, b]: [f64; 2], [c, d]: [f64; 2]) -> Result<f64, String> {
    calc(
        "+",
        c,
        calc(
            "*",
            calc("/", calc("-", v, a)?, calc("-", b, a)?)?,
            calc("-", d, c)?,
        )?,
    )
}

pub(super) fn stepped_ticks(
    [lo, hi]: [f64; 2],
    step: f64,
    max_span: f64,
    err: &str,
) -> Result<Vec<f64>, String> {
    let (first, last) = ((lo / step).ceil(), (hi / step).floor());
    if !first.is_finite() || !last.is_finite() || last - first > max_span {
        return Err(err.into());
    }
    Ok((0..=((last - first).max(-1.) as i64))
        .map(|i| (first + i as f64) * step)
        .filter(|t| (lo..=hi).contains(t))
        .collect())
}

impl Axis {
    pub fn new(domain: Domain, range: [f64; 2], base: Option<f64>) -> Result<Self, String> {
        let base = match base {
            None | Some(0.) => None,
            Some(b) if b.is_finite() && b > 1. && domain.ends[0] > 0. => Some(b),
            _ => {
                return Err(
                    "a logarithmic axis requires a base greater than 1 and positive endpoints"
                        .into(),
                );
            }
        };
        let scale = LinearScale {
            domain: domain.ends.map(|v| base.map_or(v, |b| v.log(b))),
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
        let value = self.base.map_or(value, |b| value.log(b));
        map_linear(value, self.scale.domain, self.scale.range)
    }

    pub fn value(self, point: f64) -> Result<f64, String> {
        let t = map_linear(point, self.scale.range, self.scale.domain)?;
        calc("+", 0., self.base.map_or(t, |b| b.powf(t)))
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
                Some(b) => ticks.into_iter().map(|v| b.powf(v)).collect(),
                None => ticks,
            });
        };
        let ticks = stepped_ticks(
            self.scale.domain,
            step,
            999.,
            "plot axes allow at most 1000 ticks; increase the range step",
        )?;
        Ok(match self.base {
            Some(b) => ticks.into_iter().map(|v| b.powf(v)).collect(),
            None => ticks,
        })
    }
}

/// Plot callbacks use a bounded approximation of an already sampled coordinate.
pub fn sample_fraction(value: f64) -> Result<crate::Fraction, String> {
    crate::math::functions::approximate_to(value, 1_000_000)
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
            "plane".into(),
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
    let a = Args::new(settings);
    let range = format!("{axis}_range");
    let domain = match settings.get(&range) {
        Some(r) => Domain::new(&r.vector()?.0),
        None => Domain::new(&ends),
    }
    .map_err(|e| format!("{range}: {e}"))?;
    let key = format!("{axis}_length");
    let half = a.f64_or(&key, length)? / 2.;
    if half <= 0. {
        return Err(format!("{key} must be positive"));
    }
    Axis::new(
        domain,
        [-half * direction, half * direction],
        Some(a.f64_or(&format!("{axis}_log_base"), 0.)?),
    )
}
