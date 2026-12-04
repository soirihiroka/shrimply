//! Immutable geometric curves with a bounded arc-length lookup.
mod math;
use crate::Fraction;
use panko::DVec3;
use serde::{Deserialize, Deserializer, Serialize};
use std::sync::{Arc, OnceLock};

pub(super) const MAX_POINTS: usize = 256;
const SAMPLES_PER_SEGMENT: usize = 32;
const ARC_HEADER_BYTES: usize = 2 * std::mem::size_of::<usize>();
const MAX_COORDINATE: f64 = (1 << 20) as f64;
const MAX_RELATIVE_COORDINATE: f64 = 1024.0;
pub(super) type Position = [Coordinate; 3];

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(super) enum Coordinate {
    #[serde(rename = "Cells")]
    Absolute(Fraction),
    Percent(Fraction),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Interpolation {
    Linear,
    #[default]
    Centripetal,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Definition {
    #[serde(deserialize_with = "bounded_points")]
    points: Arc<[Position]>,
    interpolation: Interpolation,
    closed: bool,
}

fn bounded_points<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Arc<[Position]>, D::Error> {
    struct Points;
    impl<'de> serde::de::Visitor<'de> for Points {
        type Value = Arc<[Position]>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "at most {MAX_POINTS} curve control points")
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut sequence: A,
        ) -> Result<Self::Value, A::Error> {
            if sequence
                .size_hint()
                .is_some_and(|length| length > MAX_POINTS)
            {
                return Err(serde::de::Error::custom(
                    "Curve exceeds its control point budget",
                ));
            }
            let mut points = Vec::new();
            while let Some(point) = sequence.next_element()? {
                if points.len() == MAX_POINTS {
                    return Err(serde::de::Error::custom(
                        "Curve exceeds its control point budget",
                    ));
                }
                points.push(point);
            }
            Ok(points.into())
        }
    }
    deserializer.deserialize_seq(Points)
}

#[derive(Debug, Serialize)]
pub struct Path {
    definition: Definition,
    #[serde(skip)]
    revision: u64,
    #[serde(skip)]
    compiled: OnceLock<Result<Compiled, String>>,
}
impl PartialEq for Path {
    fn eq(&self, other: &Self) -> bool {
        self.revision == other.revision || self.definition == other.definition
    }
}
impl<'de> Deserialize<'de> for Path {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Encoded {
            definition: Definition,
        }
        let Encoded { definition } = Encoded::deserialize(deserializer)?;
        Self::new(
            definition.points,
            definition.interpolation,
            definition.closed,
        )
        .map_err(serde::de::Error::custom)
    }
}

#[derive(Debug)]
struct Entry {
    distance: f64,
    parameter: f64,
}
#[derive(Debug)]
struct Compiled {
    points: Vec<DVec3>,
    entries: Vec<Entry>,
    interpolation: Interpolation,
    closed: bool,
}

pub(super) enum Sample {
    Position,
    Direction,
}

impl Path {
    pub fn new(
        points: Arc<[Position]>,
        interpolation: Interpolation,
        closed: bool,
    ) -> Result<Self, String> {
        if !(2..=MAX_POINTS).contains(&points.len()) {
            return Err(format!("Curve requires 2..={MAX_POINTS} control points"));
        }
        for point in points.iter() {
            math::position(*point)?;
        }
        Ok(Self {
            definition: Definition {
                points,
                interpolation,
                closed,
            },
            revision: super::next_revision(),
            compiled: OnceLock::new(),
        })
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    /// Includes the maximum lazy lookup so memoization cannot grow outside its memory charge.
    pub fn resident_bytes(&self) -> usize {
        std::mem::size_of::<Self>()
            + ARC_HEADER_BYTES
            + self.definition.points.len()
                * (std::mem::size_of::<Position>() + std::mem::size_of::<DVec3>())
            + (self.definition.points.len() * SAMPLES_PER_SEGMENT + 1)
                * std::mem::size_of::<Entry>()
    }
    pub(super) fn sample(&self, progress: f64, sample: Sample) -> Result<[f64; 3], String> {
        if !progress.is_finite() {
            return Err("Curve progress must be finite".into());
        }
        let compiled = self
            .compiled
            .get_or_init(|| math::compile(&self.definition))
            .as_ref()
            .map_err(Clone::clone)?;
        Ok(math::sample(compiled, progress, sample))
    }
}
