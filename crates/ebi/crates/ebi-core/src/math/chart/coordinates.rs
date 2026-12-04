//! Coordinate transforms and sampling for mathematical plots.
use super::{LinearScale, calc, plot::MAX_POINTS};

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

/// Plot callbacks use a bounded approximation of an already sampled coordinate.
/// Keep headroom for products in polynomial functions.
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
