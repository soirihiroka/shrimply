//! Playback curves, time windows and exact rational sampling for Ika scenes.

pub mod cycle;
pub mod math;
pub mod schedule;
pub mod temporal;

use fraction::Fraction;
use panko_interpolation::Interpolation;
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
    Interpolation(Interpolation),
}
impl Easing {
    const OPTIONS: &'static [(&'static str, Self)] = &[
        ("spring_bouncy", Self::SpringBouncy),
        ("smooth", Self::Smooth),
        ("smootherstep", Self::Smootherstep),
        ("overshoot", Self::Overshoot),
    ];

    pub fn names() -> impl Iterator<Item = &'static str> {
        Self::OPTIONS.iter().map(|(name, _)| *name).chain(
            Interpolation::NAMES
                .iter()
                .copied()
                .filter(|name| Self::OPTIONS.iter().all(|(existing, _)| existing != name)),
        )
    }

    pub fn parse(name: &str) -> Result<Self, String> {
        if let Some((_, easing)) = Self::OPTIONS.iter().find(|(key, _)| *key == name) {
            return Ok(*easing);
        }
        Ok(match Interpolation::from_name(name) {
            Some(Interpolation::Linear) => Self::Linear,
            Some(Interpolation::Spring) => Self::Spring,
            Some(Interpolation::CubicIn) => Self::CubicIn,
            Some(Interpolation::CubicOut) => Self::CubicOut,
            Some(curve) => Self::Interpolation(curve),
            None => {
                return Err(format!(
                    "unknown easing '{name}'; use {}",
                    Self::names().collect::<Vec<_>>().join(", ")
                ));
            }
        })
    }

    pub fn apply(self, p: Fraction) -> Result<Fraction, String> {
        Ok(match self {
            Self::Linear => p,
            Self::Spring => Interpolation::Spring.fraction_value(p)?,
            Self::CubicIn => Interpolation::CubicIn.fraction_value(p)?,
            Self::CubicOut => Interpolation::CubicOut.fraction_value(p)?,
            Self::SpringBouncy => math::spring_bouncy(p)?,
            Self::Smooth => math::visual_polynomial(p, &[0, 0, 3, -2])?,
            Self::Smootherstep => math::smootherstep(p)?,
            Self::Overshoot => math::overshoot(p)?,
            Self::Interpolation(curve) => curve.fraction_value(p)?,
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
