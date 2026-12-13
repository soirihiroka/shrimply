//! One schema for editable key values and relative incoming/outgoing handles.
use crate::{
    Fraction, ListLength, Type, Unit, Value,
    curve::{Handle, KeyInterpolation, Keyframe, MAX_CHANNELS, Tangents},
};
use imbl::OrdMap;
use std::sync::OnceLock;
pub fn value_type() -> Type {
    let number = Type::union_of(
        [
            Unit::Number,
            Unit::Length,
            Unit::Percent,
            Unit::Angle,
            Unit::Duration,
            Unit::Rate,
        ]
        .map(Type::num),
    );
    Type::union_of([number.clone(), Type::list(number)])
}
pub fn handle_type(value: Type) -> Type {
    Type::record([("time", Type::duration()), ("value", value)])
}
/// Constructor arguments and materialized record fields use this same schema.
pub fn parameters(value: Type) -> Vec<(&'static str, Type, bool)> {
    vec![
        ("time", Type::duration(), true),
        ("value", value.clone(), true),
        ("handle_in", handle_type(value.clone()), false),
        ("handle_out", handle_type(value), false),
        (
            "interpolation",
            Type::string_choices(["bezier", "linear", "hold"]),
            false,
        ),
        (
            "tangents",
            Type::string_choices(["auto", "auto_clamped", "manual"]),
            false,
        ),
    ]
}
pub fn keyframe_type(value: Type) -> Type {
    Type::record(parameters(value).into_iter().map(|(name, ty, _)| {
        let ty = if matches!(name, "handle_in" | "handle_out") {
            Type::opt(ty)
        } else {
            ty
        };
        (name, ty)
    }))
}
pub fn checked_value(ty: &Type) -> Result<(), String> {
    if ty.numeric_unit().is_some()
        || matches!(ty,Type::List(inner,ListLength::Exact(n)) if *n>0&&*n<=MAX_CHANNELS&&numeric(inner))
    {
        Ok(())
    } else {
        Err(format!(
            "keyframe value requires a numeric scalar or a numeric List with a known length of 1..={MAX_CHANNELS}"
        ))
    }
}
fn numeric(ty: &Type) -> bool {
    ty.numeric_unit().is_some() || matches!(ty,Type::Union(values) if values.iter().all(numeric))
}
pub fn keyframe(args: &OrdMap<String, Value>) -> Result<Value, String> {
    let value = args["value"].clone();
    checked_value(&value.ty())?;
    let str_or = |key, default: &str| {
        args.get(key)
            .cloned()
            .unwrap_or_else(|| Value::String(default.into()))
    };
    let record = Value::record([
        ("time", args["time"].clone()),
        ("value", value),
        ("handle_in", Value::opt(args.get("handle_in").cloned())),
        ("handle_out", Value::opt(args.get("handle_out").cloned())),
        ("interpolation", str_or("interpolation", "bezier")),
        ("tangents", str_or("tangents", "auto_clamped")),
    ]);
    parse(&record)?;
    Ok(record)
}
pub fn parse(value: &Value) -> Result<Keyframe, String> {
    static SCHEMA: OnceLock<Type> = OnceLock::new();
    crate::validate_value(SCHEMA.get_or_init(|| keyframe_type(value_type())), value)?;
    let Value::Record(fields) = value else {
        return Err("Curve keys must be Keyframe(...) values".into());
    };
    let handle = |name: &str| -> Result<Option<Handle>, String> {
        match &fields[name] {
            Value::None => Ok(None),
            Value::Some(value) => {
                let Value::Record(record) = value.as_ref() else {
                    return Err("keyframe handle must be {time=...,value=...} offsets".into());
                };
                Ok(Some(Handle {
                    time: record["time"].number()?.value,
                    value: record["value"].clone(),
                }))
            }
            _ => Err("keyframe handle must be optional".into()),
        }
    };
    let time = fields["time"].number()?.value;
    if !crate::math::finite(&time) || time < Fraction::from(0) {
        return Err("keyframe time must be a finite nonnegative Duration".into());
    }
    Ok(Keyframe {
        time,
        value: fields["value"].clone(),
        handle_in: handle("handle_in")?,
        handle_out: handle("handle_out")?,
        interpolation: match fields["interpolation"].string()? {
            "linear" => KeyInterpolation::Linear,
            "hold" => KeyInterpolation::Hold,
            "bezier" => KeyInterpolation::Bezier,
            _ => return Err("keyframe interpolation must be bezier, linear, or hold".into()),
        },
        tangents: match fields["tangents"].string()? {
            "auto" => Tangents::Auto,
            "auto_clamped" => Tangents::AutoClamped,
            "manual" => Tangents::Manual,
            _ => return Err("keyframe tangents must be auto, auto_clamped, or manual".into()),
        },
    })
}
pub fn duration_value(time: Fraction) -> Value {
    Value::duration(time)
}
