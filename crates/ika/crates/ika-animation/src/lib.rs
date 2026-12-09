//! Playback curves, time windows and exact rational sampling for Ika scenes.

pub mod cycle;
pub mod math;
pub mod schedule;
pub mod temporal;

use fraction::Fraction;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Easing {
    Linear,
    #[default]
    Spring,
    SpringBouncy,
    CubicIn,
    CubicOut,
    Smooth,
    Smootherstep,
    Overshoot,
    FastOutSlowIn,
}
impl Easing {
    const OPTIONS: &'static [(&'static str, Self)] = &[
        ("spring", Easing::Spring),
        ("spring_bouncy", Easing::SpringBouncy),
        ("linear", Easing::Linear),
        ("cubic_in", Easing::CubicIn),
        ("cubic_out", Easing::CubicOut),
        ("smooth", Easing::Smooth),
        ("smootherstep", Easing::Smootherstep),
        ("overshoot", Easing::Overshoot),
        ("fast_out_slow_in", Easing::FastOutSlowIn),
    ];

    pub fn names() -> impl Iterator<Item = &'static str> {
        Self::OPTIONS.iter().map(|(name, _)| *name)
    }

    pub fn parse(name: &str) -> Result<Self, String> {
        Self::OPTIONS
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| *value)
            .ok_or_else(|| {
                format!(
                    "unknown easing '{name}'; use {}",
                    Self::names().collect::<Vec<_>>().join(", ")
                )
            })
    }
}

impl Easing {
    pub fn apply(self, p: Fraction) -> Result<Fraction, String> {
        Ok(match self {
            Easing::Linear => p,
            Easing::Spring => math::spring(p)?,
            Easing::SpringBouncy => math::spring_bouncy(p)?,
            Easing::CubicIn => math::visual_polynomial(p, &[0, 0, 0, 1])?,
            Easing::CubicOut => math::visual_polynomial(p, &[0, 3, -3, 1])?,
            Easing::Smooth => math::visual_polynomial(p, &[0, 0, 3, -2])?,
            Easing::Smootherstep => math::smootherstep(p)?,
            Easing::Overshoot => math::overshoot(p)?,
            Easing::FastOutSlowIn => math::approximate(
                panko_interpolation::Interpolation::FastOutSlowIn.value(math::to_f64(p)?),
            )?,
        })
    }
}

/// A track can keep its natural interpolation interval across host crops.
pub struct Timing {
    pub start: Fraction,
    pub end: Fraction,
    pub interpolation: Option<(Fraction, Fraction)>,
    pub cycle: Option<cycle::Cycle>,
}

impl Timing {
    pub fn progress(&self, time: Fraction) -> Result<Fraction, String> {
        let time = self.cycle.map_or(Ok(time), |cycle| cycle.time(time))?;
        let (start, end) = self.interpolation.unwrap_or((self.start, self.end));
        let time = if self.interpolation.is_some() {
            time.max(self.start).min(self.end)
        } else {
            time
        };
        if time >= end {
            Ok(Fraction::from(1))
        } else {
            math::progress(time, start, end)
        }
    }
}
