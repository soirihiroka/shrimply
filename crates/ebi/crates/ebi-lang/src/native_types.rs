//! Builtin type rules registered alongside their signatures and execution handlers.
use crate::prelude::Builtin;
use ebi_core::{Type, Unit};
fn expect(expected: &Type, actual: &Type) -> Result<(), String> {
    if expected.accepts(actual) {
        Ok(())
    } else {
        Err(format!("expected {expected}, found {actual}"))
    }
}
pub(crate) fn fixed(builtin: &Builtin, _actuals: &[Type]) -> Result<Type, String> {
    Ok(builtin.result.clone())
}
pub(crate) fn list_math(builtin: &Builtin, actuals: &[Type]) -> Result<Type, String> {
    ebi_core::math::linear::list_function(builtin.name)
        .expect("registered numeric List function")
        .result_type(actuals)
}
pub(crate) fn len(_builtin: &Builtin, actuals: &[Type]) -> Result<Type, String> {
    if matches!(&actuals[0],Type::DataFrame{groups,..} if !groups.is_empty()) {
        return Err("aggregate a grouped DataFrame before requesting its length".into());
    }
    if !matches!(
        &actuals[0],
        Type::Dict
            | Type::Data
            | Type::List(_, _)
            | Type::Array(_)
            | Type::DataFrame { .. }
            | Type::Series(_)
    ) {
        return Err("len requires Dict, Data, List, Array, DataFrame, or Series".into());
    }
    Ok(Type::Numeric(Unit::Number))
}
pub(crate) fn get(_builtin: &Builtin, actuals: &[Type]) -> Result<Type, String> {
    let inner = match &actuals[0] {
        Type::Dict => {
            expect(&Type::String, &actuals[1])?;
            Type::Data
        }
        Type::Data => Type::Data,
        Type::List(t, _) | Type::Array(t) => {
            expect(&Type::Numeric(Unit::Number), &actuals[1])?;
            *t.clone()
        }
        _ => return Err("get requires Dict, Data, List or Array".into()),
    };
    Ok(Type::Option(Box::new(inner)))
}
pub(crate) fn some(_builtin: &Builtin, actuals: &[Type]) -> Result<Type, String> {
    Ok(Type::Option(Box::new(actuals[0].clone())))
}
pub(crate) fn keys(builtin: &Builtin, actuals: &[Type]) -> Result<Type, String> {
    if !matches!(actuals[0], Type::Dict | Type::Data) {
        return Err("keys requires Dict or object Data".into());
    }
    Ok(builtin.result.clone())
}
pub(crate) fn unwrap(_builtin: &Builtin, actuals: &[Type]) -> Result<Type, String> {
    let Type::Option(inner) = &actuals[0] else {
        return Err("unwrap requires Option<T>".into());
    };
    expect(inner, &actuals[1])?;
    Ok(*inner.clone())
}
pub(crate) fn assertion(builtin: &Builtin, actuals: &[Type]) -> Result<Type, String> {
    if !ebi_core::TypeBound::Type(Box::new(Type::Union(vec![Type::Bool, Type::Predicate])))
        .accepts(&actuals[0])
    {
        return Err("assert/check requires Bool or a visual relationship".into());
    }
    if actuals.get(2).is_some_and(|ty| *ty != Type::Unit)
        && ebi_core::TypeBound::Type(Box::new(Type::Bool)).accepts(&actuals[0])
    {
        return Err(
            "at applies to visual relationships; boolean assertions validate immediately".into(),
        );
    }
    Ok(builtin.result.clone())
}
pub(crate) fn math(builtin: &Builtin, actuals: &[Type]) -> Result<Type, String> {
    let function =
        ebi_core::math::functions::function(builtin.name).expect("registered math function");
    let actuals = actuals.strip_suffix(&[Type::Unit]).unwrap_or(actuals);
    let result = function.result_type(actuals)?;
    if function.preserves_unit() {
        if actuals[0] == Type::Fraction {
            return Ok(Type::Fraction);
        }
        if result == Type::Numeric(Unit::Number)
            && function.name != "hypot"
            && actuals
                .iter()
                .all(|ty| ty.numeric_domain().is_some_and(|domain| domain.integer))
        {
            return Ok(ebi_core::math::cast::Cast::Int.result_type());
        }
    }
    Ok(result)
}

pub(crate) fn lerp(_builtin: &Builtin, actuals: &[Type]) -> Result<Type, String> {
    use ebi_core::math::operations::binary_type;
    let [a, b, progress] = actuals else {
        unreachable!("registered lerp arguments")
    };
    let delta = binary_type("-", b, a)?;
    binary_type("+", a, &binary_type("*", &delta, progress)?)
}
