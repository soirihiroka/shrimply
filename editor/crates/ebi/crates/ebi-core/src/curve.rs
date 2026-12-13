//! Shared typed spatial paths and editable, immutable keyframed value curves.
mod keyframes;
pub mod native;
mod path;
pub mod values;
use crate::{Fraction, List, ListLength, Number, Type, Unit, Value, math};
pub use keyframes::{
    Handle, Interpolation as KeyInterpolation, Keyframe, MAX_CHANNELS, MAX_KEYS, Tangents,
};
pub use path::Interpolation;
use path::{Coordinate, Path, Sample};
use serde::{Deserialize, Deserializer, Serialize};
use std::sync::{Arc, atomic::AtomicU64};

fn next_revision() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    crate::next_revision(&NEXT)
}

#[derive(Clone, Debug, PartialEq, Serialize)]
struct Geometric {
    path: Arc<Path>,
    dimension: usize,
    units: [Unit; 3],
}

impl<'de> Deserialize<'de> for Geometric {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Wire {
            path: Arc<Path>,
            dimension: usize,
            units: [Unit; 3],
        }
        let Wire {
            path,
            dimension,
            units,
        } = Wire::deserialize(deserializer)?;
        if !(2..=3).contains(&dimension) || units.iter().any(|u| !supported(*u)) {
            return Err(serde::de::Error::custom(
                "Curve requires a fixed numeric List of length 2 or 3",
            ));
        }
        Ok(Self {
            path,
            dimension,
            units,
        })
    }
}

fn supported(unit: Unit) -> bool {
    matches!(
        unit,
        Unit::Number | Unit::Length | Unit::Percent | Unit::Angle
    )
}

impl Geometric {
    pub fn new(points: &Value, interpolation: Interpolation, closed: bool) -> Result<Self, String> {
        let points = points.list()?;
        if !(2..=path::MAX_POINTS).contains(&points.len()) {
            return Err(format!(
                "Curve requires between 2 and {} control points",
                path::MAX_POINTS
            ));
        }
        let dimension = points.get(0).expect("checked control point").list()?.len();
        if !(2..=3).contains(&dimension) {
            return Err("Curve control points must be fixed numeric Lists of length 2 or 3".into());
        }
        let mut units = [Unit::Number; 3];
        let mut coordinates = Vec::with_capacity(points.len());
        for (index, point) in points.iter().enumerate() {
            let point = point.list()?;
            if point.len() != dimension {
                return Err(format!(
                    "Curve control point {index} has {} coordinates; expected {dimension}",
                    point.len()
                ));
            }
            let mut coordinate = [Coordinate::Absolute(0.into()); 3];
            for (axis, value) in point.iter().enumerate() {
                let n = value.number()?;
                if !supported(n.unit) {
                    return Err(
                        "Curve coordinates require numbers, lengths, percentages, or angles".into(),
                    );
                }
                if index == 0 {
                    units[axis] = n.unit;
                } else if units[axis] != n.unit {
                    return Err(format!(
                        "Curve axis {axis} changes units at control point {index}; use the same unit along each axis"
                    ));
                }
                coordinate[axis] = if n.unit == Unit::Percent {
                    Coordinate::Percent(n.value * Fraction::from(100))
                } else {
                    Coordinate::Absolute(n.value)
                };
            }
            coordinates.push(coordinate);
        }
        Ok(Self {
            path: Arc::new(Path::new(coordinates.into(), interpolation, closed)?),
            dimension,
            units,
        })
    }

    pub fn revision(&self) -> u64 {
        self.path.revision()
    }
    pub fn resident_bytes(&self) -> usize {
        std::mem::size_of::<Self>() + self.path.resident_bytes()
    }
    pub fn dimension(&self) -> usize {
        self.dimension
    }

    pub fn value_type(&self) -> Type {
        Type::List(
            Box::new(
                Type::union(
                    self.units[..self.dimension]
                        .iter()
                        .copied()
                        .map(Type::Numeric),
                )
                .expect("curve units"),
            ),
            ListLength::Exact(self.dimension),
        )
    }

    fn sample_axis(
        &self,
        progress: f64,
        kind: Sample,
        unit: impl Fn(usize) -> Unit,
    ) -> Result<Value, String> {
        let out = self.path.sample(progress, kind)?;
        let values = (0..self.dimension)
            .map(|axis| {
                Ok(Value::Number(Number {
                    value: math::functions::approximate(out[axis])?,
                    unit: unit(axis),
                }))
            })
            .collect::<Result<Vec<_>, String>>()?;
        Ok(Value::List(List::from(values)))
    }

    pub fn sample(&self, progress: f64) -> Result<Value, String> {
        self.sample_axis(progress, Sample::Position, |a| self.units[a])
    }
    pub fn direction(&self, progress: f64) -> Result<Value, String> {
        self.sample_axis(progress, Sample::Direction, |_| Unit::Number)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "Definition", into = "Definition")]
pub struct Curve {
    kind: Kind,
}

#[derive(Clone, Debug, PartialEq)]
enum Kind {
    Path(Geometric),
    Keys(Arc<keyframes::Keyframed>),
}

#[derive(Serialize, Deserialize)]
enum Definition {
    Path(Geometric),
    Keys(#[serde(deserialize_with = "bounded_keys")] Arc<[Keyframe]>),
}

fn bounded_keys<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Arc<[Keyframe]>, D::Error> {
    crate::bounded_arc_seq(deserializer, MAX_KEYS, "keyframes")
}

impl From<Curve> for Definition {
    fn from(curve: Curve) -> Self {
        match curve.kind {
            Kind::Path(path) => Self::Path(path),
            Kind::Keys(keys) => Self::Keys(keys.keys.clone()),
        }
    }
}

impl TryFrom<Definition> for Curve {
    type Error = String;
    fn try_from(value: Definition) -> Result<Self, String> {
        match value {
            Definition::Path(path) => Ok(Self {
                kind: Kind::Path(path),
            }),
            Definition::Keys(keys) => Self::keyed(keys),
        }
    }
}

impl Curve {
    pub fn new(points: &Value, interpolation: Interpolation, closed: bool) -> Result<Self, String> {
        Ok(Self {
            kind: Kind::Path(Geometric::new(points, interpolation, closed)?),
        })
    }

    pub fn keyed(keys: Arc<[Keyframe]>) -> Result<Self, String> {
        Ok(Self {
            kind: Kind::Keys(Arc::new(keyframes::Keyframed::new(keys)?)),
        })
    }

    /// Earliest normalized progress whose sampled result may differ.
    pub fn changed_progress(&self, next: &Self) -> Option<Fraction> {
        match (&self.kind, &next.kind) {
            (Kind::Keys(a), Kind::Keys(b)) => a.changed_progress(b),
            (Kind::Path(a), Kind::Path(b)) if a == b => None,
            _ => Some(0.into()),
        }
    }

    pub fn is_constant(&self) -> bool {
        matches!(&self.kind, Kind::Keys(k) if k.is_constant())
    }
    pub fn duration(&self) -> Option<Fraction> {
        match &self.kind {
            Kind::Path(_) => None,
            Kind::Keys(k) => Some(k.duration()),
        }
    }
    pub fn revision(&self) -> u64 {
        match &self.kind {
            Kind::Path(p) => p.revision(),
            Kind::Keys(k) => k.revision(),
        }
    }
    pub fn value_type(&self) -> Type {
        match &self.kind {
            Kind::Path(p) => p.value_type(),
            Kind::Keys(k) => k.value_type(),
        }
    }

    pub fn resident_bytes(&self) -> usize {
        std::mem::size_of::<Self>()
            + match &self.kind {
                Kind::Path(p) => p.resident_bytes(),
                Kind::Keys(k) => k.resident_bytes(),
            }
    }

    pub fn dimension(&self) -> usize {
        match &self.kind {
            Kind::Path(p) => p.dimension(),
            Kind::Keys(k) => match k.value_type() {
                Type::List(_, ListLength::Exact(n)) => n,
                _ => 1,
            },
        }
    }

    pub fn sample(&self, progress: f64) -> Result<Value, String> {
        if !progress.is_finite() {
            return Err("Curve progress must be finite".into());
        }
        match &self.kind {
            Kind::Path(p) => p.sample(progress),
            Kind::Keys(k) => k.sample(math::visual_product(
                k.duration(),
                math::functions::approximate(progress.clamp(0.0, 1.0))?,
            )?),
        }
    }

    pub fn at(&self, progress: Fraction) -> Result<Value, String> {
        if !math::finite(&progress) {
            return Err("Curve progress must be finite".into());
        }
        match &self.kind {
            Kind::Path(p) => p.sample(math::to_f64(progress)?),
            Kind::Keys(k) => k.sample(math::arithmetic(
                "*",
                k.duration(),
                progress.max(0.into()).min(1.into()),
            )?),
        }
    }

    pub fn sample_time(&self, time: Fraction) -> Result<Value, String> {
        match &self.kind {
            Kind::Keys(k) => k.sample(time),
            Kind::Path(_) => Err("Curve.sample(time) requires keyframes with timestamps; use .at(progress) for a geometric points curve".into()),
        }
    }

    pub fn direction(&self, progress: f64) -> Result<Value, String> {
        match &self.kind {
            Kind::Path(p) => p.direction(progress),
            Kind::Keys(_) => Err("Curve.direction requires a geometric points curve; keyframed curves return ordinary typed values with .at(progress) or .sample(time)".into()),
        }
    }
}
