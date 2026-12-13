//! Editable typed keys compile once into shared, seekable F-curve segments.
use crate::{
    Fraction, List, ListLength, Number, Type, Unit, Value, math, math::arithmetic as calc,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub const MAX_KEYS: usize = 4096;
pub const MAX_CHANNELS: usize = 256;
const MAX_COMPONENTS: usize = 65_536;
const VALUE_DEPTH: usize = 2;
const ARC_HEADER_BYTES: usize = 2 * std::mem::size_of::<usize>();

define_string_enum! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum Interpolation ("keyframe interpolation") { Bezier => "bezier", Linear => "linear", Hold => "hold" }
}
define_string_enum! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum Tangents ("keyframe tangents") { Auto => "auto", AutoClamped => "auto_clamped", Manual => "manual" }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Handle {
    pub time: Fraction,
    pub value: Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Keyframe {
    pub time: Fraction,
    pub value: Value,
    pub handle_in: Option<Handle>,
    pub handle_out: Option<Handle>,
    pub interpolation: Interpolation,
    pub tangents: Tangents,
}

#[derive(Clone, Debug, PartialEq)]
struct Segment {
    outgoing: Fraction,
    incoming: Fraction,
    values: Arc<[[Fraction; 4]]>,
    interpolation: Interpolation,
}

#[derive(Clone, Debug)]
pub struct Keyframed {
    pub keys: Arc<[Keyframe]>,
    segments: Arc<[Segment]>,
    units: Arc<[Unit]>,
    ty: Type,
    revision: u64,
    constant: bool,
    value_bytes: usize,
}

fn components(value: &Value) -> Result<Vec<Number>, String> {
    let ty = value.ty();
    super::values::checked_value(&ty)?;
    crate::validate_value(&ty, value)?;
    let values = match value {
        Value::Number(n) => vec![*n],
        Value::List(items) if !items.is_empty() && items.len() <= MAX_CHANNELS => items
            .iter()
            .map(Value::number)
            .collect::<Result<Vec<_>, _>>()?,
        _ => {
            return Err(format!(
                "keyframe value must be a Number, Length, Angle, Percent, Duration, Rate, or a fixed numeric List of 1..={MAX_CHANNELS} values"
            ));
        }
    };
    if values.iter().any(|v| !math::finite(&v.value)) {
        return Err("keyframe values must be finite".into());
    }
    Ok(values)
}

fn check_shape(
    numbers: &[Number],
    units: &[Unit],
    scalar: bool,
    is_scalar: bool,
    err_shape: &str,
    err_units: &str,
) -> Result<Vec<Fraction>, String> {
    if scalar != is_scalar {
        return Err(err_shape.into());
    }
    if numbers.len() != units.len() || numbers.iter().zip(units).any(|(v, u)| v.unit != *u) {
        return Err(err_units.into());
    }
    Ok(numbers.iter().map(|n| n.value).collect())
}

fn offsets(handle: &Handle, units: &[Unit], scalar: bool) -> Result<Vec<Fraction>, String> {
    if !math::finite(&handle.time) {
        return Err("keyframe handle time offsets must be finite".into());
    }
    check_shape(
        &components(&handle.value)?,
        units,
        scalar,
        matches!(handle.value, Value::Number(_)),
        "keyframe handle value offset must have the same scalar/List shape as its key value",
        "keyframe handle value offset must preserve its key's List length and coordinate units",
    )
}

impl Keyframed {
    pub fn new(keys: Arc<[Keyframe]>) -> Result<Self, String> {
        if !(2..=MAX_KEYS).contains(&keys.len()) {
            return Err(format!("Curve(keys=...) requires 2..={MAX_KEYS} keyframes"));
        }
        if keys[0].time != 0.into() {
            return Err("the first Curve keyframe must start at 0s".into());
        }
        math::temporal::nonnegative("curve", keys[keys.len() - 1].time)?;
        let scalar = matches!(keys[0].value, Value::Number(_));
        let units: Vec<Unit> = components(&keys[0].value)?.iter().map(|n| n.unit).collect();
        if keys
            .len()
            .checked_mul(units.len())
            .is_none_or(|n| n > MAX_COMPONENTS)
        {
            return Err("Curve keyframes exceed the compiled component budget".into());
        }
        let mut values = Vec::with_capacity(keys.len());
        for (index, key) in keys.iter().enumerate() {
            if !math::finite(&key.time) || index > 0 && key.time <= keys[index - 1].time {
                return Err(format!(
                    "Curve keyframe {} must have a finite time strictly after its predecessor; duplicate times are not allowed",
                    index + 1
                ));
            }
            let nums = check_shape(
                &components(&key.value)?,
                &units,
                scalar,
                matches!(key.value, Value::Number(_)),
                "Curve keyframes must preserve scalar/List shape",
                &format!(
                    "Curve keyframe {} changes value units or List length",
                    index + 1
                ),
            )?;
            for handle in [&key.handle_in, &key.handle_out].into_iter().flatten() {
                offsets(handle, &units, scalar)?;
            }
            if key.handle_in.as_ref().is_some_and(|h| h.time > 0.into())
                || key.handle_out.as_ref().is_some_and(|h| h.time < 0.into())
            {
                return Err(
                    "incoming handle time offsets must be <=0s; outgoing offsets must be >=0s"
                        .into(),
                );
            }
            values.push(nums);
        }
        let slopes: Vec<Vec<Fraction>> = (0..keys.len() - 1)
            .map(|i| {
                let dt = calc("-", keys[i + 1].time, keys[i].time)?;
                values[i + 1]
                    .iter()
                    .zip(&values[i])
                    .map(|(b, a)| calc("/", calc("-", *b, *a)?, dt))
                    .collect()
            })
            .collect::<Result<_, String>>()?;
        let tangent = |index: usize, channel: usize| -> Result<Fraction, String> {
            if index == 0 {
                return Ok(slopes[0][channel]);
            }
            if index == keys.len() - 1 {
                return Ok(slopes[index - 1][channel]);
            }
            math::curve::tangent(
                [
                    (keys[index - 1].time, values[index - 1][channel]),
                    (keys[index].time, values[index][channel]),
                    (keys[index + 1].time, values[index + 1][channel]),
                ],
                keys[index].tangents == Tangents::AutoClamped,
            )
        };
        let mut segments = Vec::with_capacity(keys.len() - 1);
        for i in 0..keys.len() - 1 {
            let dt = calc("-", keys[i + 1].time, keys[i].time)?;
            let third = calc("/", dt, 3.into())?;
            let (out, incoming) = (keys[i].handle_out.as_ref(), keys[i + 1].handle_in.as_ref());
            if keys[i].interpolation == Interpolation::Bezier
                && ((keys[i].tangents == Tangents::Manual && out.is_none())
                    || (keys[i + 1].tangents == Tangents::Manual && incoming.is_none()))
            {
                return Err(format!(
                    "manual tangents require outgoing/incoming handles for Bézier segment {}",
                    i + 1
                ));
            }
            let ot = out.map_or(third, |h| h.time);
            let it = incoming.map_or(-third, |h| h.time);
            if ot > dt || it < -dt || ot > calc("+", dt, it)? {
                return Err(format!(
                    "Bézier segment {} time handles must remain ordered inside their keyframe interval",
                    i + 1
                ));
            }
            let out_values = out.map(|h| offsets(h, &units, scalar)).transpose()?;
            let in_values = incoming.map(|h| offsets(h, &units, scalar)).transpose()?;
            let control: Vec<[Fraction; 4]> = (0..units.len())
                .map(|c| {
                    let (a, b) = (values[i][c], values[i + 1][c]);
                    let od = match &out_values {
                        Some(v) => v[c],
                        None => calc("*", tangent(i, c)?, ot)?,
                    };
                    let id = match &in_values {
                        Some(v) => v[c],
                        None => calc("*", tangent(i + 1, c)?, it)?,
                    };
                    Ok([a, calc("+", a, od)?, calc("+", b, id)?, b])
                })
                .collect::<Result<_, String>>()?;
            segments.push(Segment {
                outgoing: calc("/", ot, dt)?,
                incoming: calc("/", calc("+", dt, it)?, dt)?,
                values: control.into(),
                interpolation: keys[i].interpolation,
            });
        }
        let ty = if scalar {
            Type::Numeric(units[0])
        } else {
            Type::List(
                Box::new(Type::union(units.iter().copied().map(Type::Numeric))?),
                ListLength::Exact(units.len()),
            )
        };
        let constant = keys.windows(2).all(|k| k[0].value == k[1].value)
            && segments.iter().all(|s| {
                s.interpolation != Interpolation::Bezier
                    || s.values.iter().all(|v| v.iter().all(|x| *x == v[0]))
            });
        // Reuse the canonical collection/type accounting, including lazy list metadata.
        // Numeric keys have at most one List level; the compiled Curve owns this charge once.
        let (mut remaining, mut items, mut resources) = (
            usize::MAX,
            usize::MAX,
            crate::value_budget::Budget::default(),
        );
        for key in keys.iter() {
            for value in std::iter::once(&key.value)
                .chain(key.handle_in.as_ref().map(|h| &h.value))
                .chain(key.handle_out.as_ref().map(|h| &h.value))
            {
                crate::value_budget::charge_with_budget(
                    value,
                    &mut remaining,
                    &mut items,
                    VALUE_DEPTH,
                    &mut resources,
                )?;
                if let Value::List(list) = value {
                    crate::type_budget::charge(&list.element_type, &mut remaining)?;
                    remaining = remaining
                        .checked_sub(ARC_HEADER_BYTES)
                        .ok_or("Curve key type accounting overflow")?;
                }
            }
        }
        crate::type_budget::charge(&ty, &mut remaining)?;
        Ok(Self {
            value_bytes: usize::MAX - remaining,
            keys,
            segments: segments.into(),
            units: units.into(),
            ty,
            revision: super::next_revision(),
            constant,
        })
    }

    /// Compare compiled values, so automatic tangents invalidate their affected neighbors.
    /// A source edit to an unused handle does not invalidate an identical sampled curve.
    pub fn changed_progress(&self, next: &Self) -> Option<Fraction> {
        if self.revision == next.revision {
            return None;
        }
        if self.ty != next.ty
            || self.units != next.units
            || self.keys[0].value != next.keys[0].value
        {
            return Some(0.into());
        }
        let norm = |t, d| calc("/", t, d).ok();
        let same_dur = self.duration() == next.duration();
        for i in 0..self.segments.len().max(next.segments.len()) {
            let start = || {
                [
                    self.keys.get(i).map(|k| (k.time, self.duration())),
                    next.keys.get(i).map(|k| (k.time, next.duration())),
                ]
                .into_iter()
                .flatten()
                .map(|(t, d)| norm(t, d).unwrap_or(0.into()))
                .min()
                .unwrap_or(0.into())
            };
            let Some((a, b)) = self.segments.get(i).zip(next.segments.get(i)) else {
                return Some(start());
            };
            let same_interval = [i, i + 1].into_iter().all(|j| {
                if same_dur {
                    self.keys[j].time == next.keys[j].time
                } else {
                    norm(self.keys[j].time, self.duration())
                        .zip(norm(next.keys[j].time, next.duration()))
                        .is_some_and(|(x, y)| x == y)
                }
            });
            let same_values = a.interpolation == b.interpolation
                && match a.interpolation {
                    Interpolation::Hold => a
                        .values
                        .iter()
                        .zip(b.values.iter())
                        .all(|(x, y)| x[0] == y[0]),
                    Interpolation::Linear => a
                        .values
                        .iter()
                        .zip(b.values.iter())
                        .all(|(x, y)| x[0] == y[0] && x[3] == y[3]),
                    Interpolation::Bezier => a == b,
                };
            if !same_interval || !same_values {
                return Some(start());
            }
        }
        (self.keys.last().expect("bounded keys").value
            != next.keys.last().expect("bounded keys").value)
            .then_some(1.into())
    }

    pub fn is_constant(&self) -> bool {
        self.constant
    }
    pub fn value_type(&self) -> Type {
        self.ty.clone()
    }
    pub fn duration(&self) -> Fraction {
        self.keys[self.keys.len() - 1].time
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn resident_bytes(&self) -> usize {
        std::mem::size_of::<Self>()
            + (4 + self.segments.len()) * ARC_HEADER_BYTES
            + self.keys.len() * std::mem::size_of::<Keyframe>()
            + self.segments.len() * std::mem::size_of::<Segment>()
            + self.segments.len() * self.units.len() * std::mem::size_of::<[Fraction; 4]>()
            + self.units.len() * std::mem::size_of::<Unit>()
            + self.value_bytes
    }

    pub fn sample(&self, time: Fraction) -> Result<Value, String> {
        math::temporal::viewport(time)?;
        if time <= 0.into() {
            return Ok(self.keys[0].value.clone());
        }
        if time >= self.duration() {
            return Ok(self.keys[self.keys.len() - 1].value.clone());
        }
        let i = self.keys.partition_point(|k| k.time <= time) - 1;
        if time == self.keys[i].time || self.segments[i].interpolation == Interpolation::Hold {
            return Ok(self.keys[i].value.clone());
        }
        let p = calc(
            "/",
            calc("-", time, self.keys[i].time)?,
            calc("-", self.keys[i + 1].time, self.keys[i].time)?,
        )?;
        let seg = &self.segments[i];
        let t = if seg.interpolation == Interpolation::Bezier {
            math::curve::parameter(p, seg.outgoing, seg.incoming)?
        } else {
            p
        };
        let values: Vec<Value> = seg
            .values
            .iter()
            .zip(self.units.iter())
            .map(|(v, u)| {
                Ok(Value::Number(Number {
                    value: if seg.interpolation == Interpolation::Linear {
                        math::visual_lerp(v[0], v[3], t)?
                    } else {
                        math::curve::bezier(*v, t)?
                    },
                    unit: *u,
                }))
            })
            .collect::<Result<_, String>>()?;
        if matches!(self.ty, Type::List(..)) {
            Ok(Value::List(List::from(values)))
        } else {
            Ok(values.into_iter().next().expect("scalar channel"))
        }
    }
}

impl PartialEq for Keyframed {
    fn eq(&self, other: &Self) -> bool {
        self.revision == other.revision || self.keys == other.keys
    }
}
