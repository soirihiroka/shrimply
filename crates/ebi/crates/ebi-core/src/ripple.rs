//! Transient, timeline-driven Box ripple effects.

use imbl::OrdMap;
use serde::{Deserialize, Serialize};

use crate::{Color, Fraction, List, Track, Type, Unit, Value, math};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ripple {
    pub tint: Color,
    pub origin: [Fraction; 2],
    pub grain: Fraction,
    pub phase: Fraction,
    pub elapsed: Fraction,
}

impl Ripple {
    pub fn configuration(arguments: &OrdMap<String, Value>) -> Result<Value, String> {
        let mut fields = Self::read(arguments)?.fields();
        if let Some(ease) = arguments.get("ease") {
            if let Value::Curve(curve) = ease
                && !Type::Numeric(Unit::Number).accepts(&curve.value_type())
            {
                return Err("ripple ease requires a Curve of Numbers".into());
            }
            fields.insert("ease".into(), ease.clone());
        }
        Ok(Value::Record(fields))
    }

    pub(crate) fn value(&self) -> Value {
        Value::Record(self.fields())
    }

    fn fields(&self) -> OrdMap<String, Value> {
        [
            ("tint".to_owned(), Value::Color(self.tint.clone())),
            (
                "origin".into(),
                Value::List(List::typed(
                    Type::Fraction,
                    self.origin.into_iter().map(Value::Fraction).collect(),
                )),
            ),
            ("grain".into(), Value::Fraction(self.grain)),
            ("phase".into(), Value::Fraction(self.phase)),
            ("elapsed".into(), Value::Fraction(self.elapsed)),
        ]
        .into_iter()
        .collect()
    }

    pub(crate) fn from_value(value: &Value) -> Result<Self, String> {
        let Value::Record(fields) = value else {
            return Err("ripple effect requires its settings".into());
        };
        Self::read(fields)
    }

    fn read(fields: &OrdMap<String, Value>) -> Result<Self, String> {
        let tint = match fields.get("tint") {
            Some(Value::Color(color)) if color.has_valid_channels() => color.clone(),
            Some(_) => return Err("ripple tint requires a valid Color".into()),
            None => Color(
                Color::parse("blue2")?
                    .0
                    .with_alpha(Fraction::new(176u64, 255u64)),
            ),
        };
        let origin = match fields.get("origin") {
            Some(value) => {
                let values = value.list()?;
                if values.len() != 2 {
                    return Err("ripple origin requires two Numbers in [0, 1]".into());
                }
                [
                    normalized(&values[0], "origin")?,
                    normalized(&values[1], "origin")?,
                ]
            }
            None => [Fraction::new(1u64, 2u64); 2],
        };
        Ok(Self {
            tint,
            origin,
            grain: fields
                .get("grain")
                .map_or(Ok(1.into()), |v| normalized(v, "grain"))?,
            phase: fields
                .get("phase")
                .map_or(Ok(0.into()), |v| normalized(v, "phase"))?,
            elapsed: fields
                .get("elapsed")
                .map_or(Ok(0.into()), |v| v.number().map(|n| n.value))?,
        })
    }
}

fn normalized(value: &Value, field: &str) -> Result<Fraction, String> {
    let number = value.number()?;
    if number.unit != Unit::Number
        || !math::finite(&number.value)
        || number.value < 0.into()
        || number.value > 1.into()
    {
        return Err(format!("ripple {field} requires Numbers in [0, 1]"));
    }
    Ok(number.value)
}

pub(crate) fn sample(track: &Track, time: Fraction) -> Result<Value, String> {
    let local_time = track.cycle.map_or(Ok(time), |cycle| cycle.time(time))?;
    if local_time < track.start || local_time >= track.end {
        return Ok(Value::None);
    }
    let Value::Record(mut fields) = track.from.clone() else {
        return Err("missing ripple settings for the active track".into());
    };
    let (start, end) = track.interpolation.unwrap_or((track.start, track.end));
    let progress = math::progress(local_time, start, end)?;
    let phase = match fields.remove("ease") {
        Some(Value::Curve(curve)) => curve.at(progress)?.number()?.value,
        Some(_) => track.easing.apply(progress)?,
        None => math::ripple_phase(progress)?,
    };
    if phase <= 0.into() || phase >= 1.into() {
        return Ok(Value::None);
    }
    let elapsed = math::arithmetic("-", local_time, start)?;
    fields.insert("phase".into(), Value::Fraction(phase));
    fields.insert("elapsed".into(), Value::Fraction(elapsed));
    Ok(Value::Record(fields))
}
