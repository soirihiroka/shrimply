//! Native constructors and sampling operations for typed curves.
use crate::{
    ListLength, Type, Unit, Value,
    args::Args,
    curve::{Curve, MAX_KEYS, values},
    math,
};
use imbl::OrdMap;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

define_native_ops! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
    pub enum Op {
        Curve => ("Curve", "Construct a sampled path or an interpolated timeline of typed keyframes."),
        Keyframe => ("Keyframe", "Define a curve sample at a time, with optional interpolation and tangent handles."),
        CurveSample => ("Curve.sample", "Evaluate the timed curve at an elapsed duration."),
        CurveDuration => ("Curve.duration", "Return the duration of a timed curve from its keyframes."),
        CurveAt => ("Curve.at", "Sample a path at normalized progress along the curve."),
        CurveDirection => ("Curve.direction", "Return the path's direction at normalized progress."),
    }
}

impl Op {
    pub fn all() -> impl Iterator<Item = Self> {
        Self::ALL.into_iter()
    }
    pub fn is_method(self) -> bool {
        self.name().contains('.')
    }
}

pub fn curve_type() -> Type {
    Type::curve(values::value_type())
}

pub fn signature(op: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    let val = values::value_type();
    match op {
        Op::Curve => (
            vec![
                (
                    "points",
                    Type::list(Type::list(Type::union_of(
                        [Unit::Number, Unit::Length, Unit::Percent, Unit::Angle].map(Type::num),
                    ))),
                    false,
                ),
                ("keys", Type::list(values::keyframe_type(val)), false),
                ("interpolation", super::Interpolation::ty(), false),
                ("closed", Type::Bool, false),
            ],
            curve_type(),
        ),
        Op::Keyframe => (values::parameters(val.clone()), values::keyframe_type(val)),
        Op::CurveSample => (
            vec![
                ("curve", curve_type(), true),
                ("time", Type::duration(), true),
            ],
            val,
        ),
        Op::CurveDuration => (vec![("curve", curve_type(), true)], Type::duration()),
        Op::CurveAt | Op::CurveDirection => (
            vec![
                ("curve", curve_type(), true),
                ("progress", Type::number(), true),
            ],
            val,
        ),
    }
}

pub fn checked_result(
    op: Op,
    actuals: &std::collections::BTreeMap<String, Type>,
    result: Type,
) -> Result<Type, String> {
    match op {
        Op::Keyframe => {
            let value = actuals.get("value").ok_or("Keyframe requires value")?;
            values::checked_value(value)?;
            for name in ["handle_in", "handle_out"] {
                if let Some(actual) = actuals.get(name) {
                    let wanted = values::handle_type(value.clone());
                    if !wanted.accepts(actual) {
                        return Err(format!(
                            "Keyframe {name} must preserve the key value's units and List shape: expected {wanted}, found {actual}"
                        ));
                    }
                }
            }
            Ok(values::keyframe_type(value.clone()))
        }
        Op::Curve => match (actuals.get("points"), actuals.get("keys")) {
            (Some(_), Some(_)) | (None, None) => {
                Err("Curve requires exactly one of points=... or keys=[Keyframe(...), ...]".into())
            }
            (None, Some(Type::List(key, _))) => {
                if actuals.contains_key("closed") || actuals.contains_key("interpolation") {
                    return Err("keyframed Curve uses each Keyframe's interpolation; closed/interpolation belong only to geometric points curves".into());
                }
                let Type::Record(fields) = key.as_ref() else {
                    return Err("Curve keys must be Keyframe(...) values".into());
                };
                let value = fields
                    .get("value")
                    .ok_or("Curve keys require Keyframe values")?;
                values::checked_value(value)?;
                Ok(Type::Curve(Box::new(value.clone())))
            }
            (Some(Type::List(point, _)), None) => {
                if !matches!(point.as_ref(), Type::List(_, ListLength::Exact(2 | 3))) {
                    return Err(
                        "Curve control points must have a known List length of 2 or 3".into(),
                    );
                }
                Ok(Type::Curve(point.clone()))
            }
            _ => Err("Curve requires a List of control points or Keyframe values".into()),
        },
        Op::CurveAt | Op::CurveDirection | Op::CurveSample => {
            let Some(Type::Curve(point)) = actuals.get("curve") else {
                return Err("curve method requires Curve(...)".into());
            };
            if op == Op::CurveDirection {
                match point.as_ref() {
                    Type::List(_, length) => {
                        Ok(Type::List(Box::new(Type::Numeric(Unit::Number)), *length))
                    }
                    _ => Err("Curve direction requires numeric Lists".into()),
                }
            } else {
                Ok(*point.clone())
            }
        }
        Op::CurveDuration => Ok(result),
    }
}

pub fn execute(op: Op, args: &OrdMap<String, Value>) -> Result<Value, String> {
    match op {
        Op::Keyframe => values::keyframe(args),
        Op::Curve if args.contains_key("keys") => {
            if ["points", "closed", "interpolation"]
                .iter()
                .any(|k| args.contains_key(*k))
            {
                return Err(
                    "Curve(keys=...) cannot also specify points, closed, or interpolation".into(),
                );
            }
            let keys = args["keys"].list()?;
            if keys.len() > MAX_KEYS {
                return Err("Curve exceeds its keyframe budget".into());
            }
            Ok(Value::Curve(Arc::new(Curve::keyed(
                keys.iter()
                    .map(values::parse)
                    .collect::<Result<Vec<_>, _>>()?
                    .into(),
            )?)))
        }
        Op::Curve => {
            let a = Args::new(args);
            let interpolation = a.parsed(
                "interpolation",
                Default::default(),
                super::Interpolation::parse,
            )?;
            let closed = matches!(args.get("closed"), Some(Value::Bool(true)));
            Ok(Value::Curve(Arc::new(Curve::new(
                args.get("points").ok_or("Curve requires points or keys")?,
                interpolation,
                closed,
            )?)))
        }
        Op::CurveDuration | Op::CurveAt | Op::CurveSample | Op::CurveDirection => {
            let Value::Curve(curve) = &args["curve"] else {
                return Err("curve operation requires Curve(...)".into());
            };
            match op {
                Op::CurveDuration => Ok(Value::duration(curve.duration().ok_or(
                    "geometric points curves have no clock; use Keyframe timestamps to define duration",
                )?)),
                Op::CurveAt => curve.at(args["progress"].number()?.value),
                Op::CurveSample => curve.sample_time(args["time"].number()?.value),
                Op::CurveDirection => curve.direction(math::to_f64(args["progress"].number()?.value)?),
                _ => unreachable!(),
            }
        }
    }
}

/// Reserve native preparation work before compiling a curve's immutable segments.
pub fn work(op: Op, args: &OrdMap<String, Value>) -> Result<usize, String> {
    const COMPILE_WORK_PER_COMPONENT: usize = 96;
    const SAMPLE_WORK_PER_CHANNEL: usize = 16;
    const SAMPLE_TIME_SOLVE_WORK: usize = 64;
    if op == Op::Curve
        && let Some(keys) = args.get("keys")
    {
        let keys = keys.list()?;
        if keys.len() > MAX_KEYS {
            return Err("Curve exceeds its keyframe budget".into());
        }
        let channels = keys
            .get(0)
            .and_then(|v| v.fields().ok()?.get("value"))
            .map_or(1, |v| {
                if let Value::List(list) = v {
                    list.len()
                } else {
                    1
                }
            });
        return keys
            .len()
            .checked_mul(channels)
            .and_then(|n| n.checked_mul(COMPILE_WORK_PER_COMPONENT))
            .ok_or("Curve compilation work overflow".into());
    }
    if matches!(op, Op::CurveAt | Op::CurveSample | Op::CurveDirection)
        && let Some(Value::Curve(curve)) = args.get("curve")
    {
        return curve
            .dimension()
            .checked_mul(SAMPLE_WORK_PER_CHANNEL)
            .and_then(|n| n.checked_add(SAMPLE_TIME_SOLVE_WORK))
            .ok_or("Curve sampling work overflow".into());
    }
    Ok(0)
}
