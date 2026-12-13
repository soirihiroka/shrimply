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
                && !Type::number().accepts(&curve.value_type())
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
        let origin = List::typed(
            Type::Fraction,
            self.origin.into_iter().map(Value::Fraction).collect(),
        );
        let Value::Record(fields) = Value::record([
            ("tint", Value::Color(self.tint.clone())),
            ("origin", Value::List(origin)),
            ("grain", Value::Fraction(self.grain)),
            ("phase", Value::Fraction(self.phase)),
            ("elapsed", Value::Fraction(self.elapsed)),
        ]) else {
            unreachable!()
        };
        fields
    }

    pub(crate) fn from_value(value: &Value) -> Result<Self, String> {
        Self::read(
            value
                .fields()
                .map_err(|_| "ripple effect requires its settings")?,
        )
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
        let norm_or = |key, default| fields.get(key).map_or(Ok(default), |v| normalized(v, key));
        Ok(Self {
            tint,
            origin,
            grain: norm_or("grain", 1.into())?,
            phase: norm_or("phase", 0.into())?,
            elapsed: fields
                .get("elapsed")
                .map_or(Ok::<_, String>(0.into()), |v| Ok(v.number()?.value))?,
        })
    }
}

fn normalized(value: &Value, field: &str) -> Result<Fraction, String> {
    let n = value.number()?;
    if n.unit != Unit::Number
        || !math::finite(&n.value)
        || !(0.into()..=1.into()).contains(&n.value)
    {
        return Err(format!("ripple {field} requires Numbers in [0, 1]"));
    }
    Ok(n.value)
}

pub(crate) fn sample(track: &Track, time: Fraction) -> Result<Value, String> {
    let local_time = track.cycle.map_or(Ok(time), |cycle| cycle.time(time))?;
    if local_time < track.start || local_time >= track.end {
        return Ok(Value::None);
    }
    let mut fields = track
        .from
        .fields()
        .map_err(|_| "missing ripple settings for the active track")?
        .clone();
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
    fields.insert("phase".into(), Value::Fraction(phase));
    fields.insert(
        "elapsed".into(),
        Value::Fraction(math::arithmetic("-", local_time, start)?),
    );
    Ok(Value::Record(fields))
}
