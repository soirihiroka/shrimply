//! Native constructors and sampling operations for typed curves.
use crate::{ListLength, Type, Unit, Value, math};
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
    Type::curve(crate::curve::values::value_type())
}

pub fn signature(op: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    let val = crate::curve::values::value_type();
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
                (
                    "keys",
                    Type::list(crate::curve::values::keyframe_type(val)),
                    false,
                ),
                (
                    "interpolation",
                    Type::string_choices(["linear", "centripetal"]),
                    false,
                ),
                ("closed", Type::Bool, false),
            ],
            curve_type(),
        ),
        Op::Keyframe => (
            crate::curve::values::parameters(val.clone()),
            crate::curve::values::keyframe_type(val),
        ),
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
    if op == Op::Keyframe {
        let value = actuals.get("value").ok_or("Keyframe requires value")?;
        crate::curve::values::checked_value(value)?;
        for name in ["handle_in", "handle_out"] {
            if let Some(actual) = actuals.get(name) {
                let wanted = crate::curve::values::handle_type(value.clone());
                if !wanted.accepts(actual) {
                    return Err(format!(
                        "Keyframe {name} must preserve the key value's units and List shape: expected {wanted}, found {actual}"
                    ));
                }
            }
        }
        return Ok(crate::curve::values::keyframe_type(value.clone()));
    }
    if op == Op::Curve {
        match (actuals.get("points"), actuals.get("keys")) {
            (Some(_), Some(_)) | (None, None) => {
                return Err(
                    "Curve requires exactly one of points=... or keys=[Keyframe(...), ...]".into(),
                );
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
                crate::curve::values::checked_value(value)?;
                return Ok(Type::Curve(Box::new(value.clone())));
            }
            (Some(Type::List(point, _)), None) => {
                if !matches!(point.as_ref(), Type::List(_, ListLength::Exact(2 | 3))) {
                    return Err(
                        "Curve control points must have a known List length of 2 or 3".into(),
                    );
                }
                return Ok(Type::Curve(point.clone()));
            }
            _ => return Err("Curve requires a List of control points or Keyframe values".into()),
        }
    }
    if matches!(op, Op::CurveAt | Op::CurveDirection | Op::CurveSample) {
        let Some(Type::Curve(point)) = actuals.get("curve") else {
            return Err("curve method requires Curve(...)".into());
        };
        return if matches!(op, Op::CurveAt | Op::CurveSample) {
            Ok(*point.clone())
        } else {
            match point.as_ref() {
                Type::List(_, length) => {
                    Ok(Type::List(Box::new(Type::Numeric(Unit::Number)), *length))
                }
                _ => Err("Curve direction requires numeric Lists".into()),
            }
        };
    }
    Ok(result)
}

pub fn execute(op: Op, args: &OrdMap<String, Value>) -> Result<Value, String> {
    if op == Op::Keyframe {
        return crate::curve::values::keyframe(args);
    }
    if op == Op::Curve && args.contains_key("keys") {
        if args.contains_key("points")
            || args.contains_key("closed")
            || args.contains_key("interpolation")
        {
            return Err(
                "Curve(keys=...) cannot also specify points, closed, or interpolation".into(),
            );
        }
        let keys = args["keys"].list()?;
        if keys.len() > crate::curve::MAX_KEYS {
            return Err("Curve exceeds its keyframe budget".into());
        }
        return Ok(Value::Curve(Arc::new(crate::curve::Curve::keyed(
            keys.iter()
                .map(crate::curve::values::parse)
                .collect::<Result<Vec<_>, _>>()?
                .into(),
        )?)));
    }
    if op == Op::CurveDuration {
        let Value::Curve(curve) = &args["curve"] else {
            return Err("Curve.duration requires Curve(...)".into());
        };
        return Ok(crate::curve::values::duration_value(
            curve.duration().ok_or(
                "geometric points curves have no clock; use Keyframe timestamps to define duration",
            )?,
        ));
    }
    if op == Op::Curve {
        let a = crate::args::Args::new(args);
        let interpolation = match a.str_or("interpolation", "centripetal")? {
            "linear" => super::Interpolation::Linear,
            "centripetal" => Default::default(),
            _ => return Err("Curve interpolation must be linear or centripetal".into()),
        };
        let closed = matches!(args.get("closed"), Some(Value::Bool(true)));
        return Ok(Value::Curve(Arc::new(crate::curve::Curve::new(
            args.get("points").ok_or("Curve requires points or keys")?,
            interpolation,
            closed,
        )?)));
    }
    let Value::Curve(curve) = &args["curve"] else {
        return Err("curve operation requires Curve(...)".into());
    };
    match op {
        Op::CurveAt => curve.at(args["progress"].number()?.value),
        Op::CurveSample => curve.sample_time(args["time"].number()?.value),
        Op::CurveDirection => curve.direction(math::to_f64(args["progress"].number()?.value)?),
        Op::Curve | Op::Keyframe | Op::CurveDuration => unreachable!(),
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
        if keys.len() > crate::curve::MAX_KEYS {
            return Err("Curve exceeds its keyframe budget".into());
        }
        let channels = keys
            .get(0)
            .and_then(|value| {
                if let Value::Record(fields) = value {
                    fields.get("value")
                } else {
                    None
                }
            })
            .map_or(1, |value| {
                if let Value::List(values) = value {
                    values.len()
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
