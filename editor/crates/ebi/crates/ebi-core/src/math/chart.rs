//! Checked chart mathematics, independent of language and rendering.
pub mod coordinates;
use super::float_arithmetic as calc;
pub use panko_interpolation::plot::{self, summary};

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct LinearScale {
    pub domain: [f64; 2],
    pub range: [f64; 2],
    pub clamp: bool,
}
impl LinearScale {
    pub fn validate(self) -> Result<Self, String> {
        if self
            .domain
            .iter()
            .chain(&self.range)
            .any(|n| !n.is_finite())
        {
            return Err("LinearScale domain and range must be finite".into());
        }
        if self.domain[0] >= self.domain[1] {
            return Err("LinearScale domain must increase: domain.x < domain.y".into());
        }
        if self.range[0] == self.range[1] {
            return Err(
                "LinearScale range must have nonzero length; reverse it for an inverted axis"
                    .into(),
            );
        }
        calc("-", self.domain[1], self.domain[0])?;
        calc("-", self.range[1], self.range[0])?;
        Ok(self)
    }
    pub fn map(self, value: f64) -> Result<f64, String> {
        if !value.is_finite() {
            return Err("chart values must be finite".into());
        }
        let value = if self.clamp {
            value.clamp(self.domain[0], self.domain[1])
        } else {
            value
        };
        if value < self.domain[0] || value > self.domain[1] {
            return Err(format!(
                "chart value {value} lies outside domain {}..{}; widen the domain or explicitly set clamp=true",
                self.domain[0], self.domain[1]
            ));
        }
        let progress = calc(
            "/",
            calc("-", value, self.domain[0])?,
            calc("-", self.domain[1], self.domain[0])?,
        )?;
        calc(
            "+",
            self.range[0],
            calc("*", progress, calc("-", self.range[1], self.range[0])?)?,
        )
    }
    pub fn ticks(self, count: usize) -> Result<Vec<f64>, String> {
        if !(2..=100).contains(&count) {
            return Err("tick_count must be an integer from 2 to 100".into());
        }
        let raw = calc(
            "/",
            calc("-", self.domain[1], self.domain[0])?,
            (count - 1) as f64,
        )?;
        let step = panko::math::graph::tick_step(raw, &[1., 2., 2.5, 5., 10.]).ok_or(
            "chart domain is too small or too large for automatic ticks; provide ticks explicitly",
        )?;
        let first = (self.domain[0] / step).ceil();
        let last = (self.domain[1] / step).floor();
        if !first.is_finite() || !last.is_finite() || last - first > 100. {
            return Err("automatic tick calculation overflow; provide ticks explicitly".into());
        }
        Ok((0..=((last - first).max(-1.) as i64))
            .map(|i| (first + i as f64) * step)
            .filter(|v| *v >= self.domain[0] && *v <= self.domain[1])
            .collect())
    }
}
