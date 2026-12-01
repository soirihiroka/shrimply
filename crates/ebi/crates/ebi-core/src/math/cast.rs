use super::{decimal, domain::NumericDomain, finite, functions::power, operations::scalar_unit};
use crate::{Fraction, Type, Unit, Value};
use num_traits::{CheckedMul, Zero};

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum CastContext {
    Argument,
    Units,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Cast {
    Float,
    Int,
    Duration,
    Bool,
    Text,
}

impl Cast {
    pub const EXPLICIT: [Self; 3] = [Self::Int, Self::Float, Self::Bool];
    const FALLBACKS: [Self; 5] = [
        Self::Float,
        Self::Int,
        Self::Duration,
        Self::Bool,
        Self::Text,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Int => "int",
            Self::Float => "float",
            Self::Duration => "Duration",
            Self::Bool => "bool",
            Self::Text => "str",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::EXPLICIT.into_iter().find(|cast| cast.name() == name)
    }

    fn sources(self) -> &'static [Type] {
        const PRIMITIVES: &[Type] = &[
            Type::Numeric(Unit::Number),
            Type::Numeric(Unit::Duration),
            Type::Fraction,
            Type::String,
            Type::Bool,
        ];
        match self {
            Self::Duration => &[Type::Numeric(Unit::Number), Type::Fraction],
            Self::Text => &[
                Type::Numeric(Unit::Number),
                Type::Numeric(Unit::Duration),
                Type::Numeric(Unit::Length),
                Type::Numeric(Unit::Angle),
                Type::Numeric(Unit::Rate),
                Type::Numeric(Unit::Percent),
                Type::Fraction,
                Type::String,
                Type::Bool,
            ],
            _ => PRIMITIVES,
        }
    }

    pub fn input_type(self) -> Type {
        Type::Union(self.sources().to_vec())
    }

    pub fn accepts(self, actual: &Type) -> bool {
        Type::accepts_union(self.sources(), actual)
    }

    pub fn result_type(self) -> Type {
        match self {
            Self::Int => Type::RefinedNumeric(NumericDomain::all(Unit::Number, true)),
            Self::Float => Type::Numeric(Unit::Number),
            Self::Duration => Type::Numeric(Unit::Duration),
            Self::Bool => Type::Bool,
            Self::Text => Type::String,
        }
    }

    fn applicable(
        expected: &Type,
        actual: &Type,
        context: CastContext,
    ) -> impl Iterator<Item = Self> {
        Self::FALLBACKS.into_iter().filter(move |cast| {
            let allowed = context == CastContext::Argument
                || *cast == Self::Duration
                || *cast == Self::Float && scalar_unit(actual) == Some(Unit::Duration);
            allowed
                && cast.accepts(actual)
                && expected.accepts(&cast.result_type())
                && match actual {
                    Type::StringLiteral(text) => {
                        cast.evaluate(&Value::String(text.clone())).is_ok()
                    }
                    _ => true,
                }
        })
    }

    pub fn cheapest(expected: &Type, actual: &Type) -> Option<Self> {
        if let Type::Union(types) = actual {
            return types
                .iter()
                .filter_map(|ty| Self::cheapest(expected, ty))
                .min();
        }
        Self::applicable(expected, actual, CastContext::Argument).next()
    }

    pub fn cost(self) -> (usize, usize) {
        (1, usize::from(self == Self::Text))
    }

    pub fn guaranteed(self, actual: &Type) -> bool {
        self == Self::Text
            || matches!(actual, Type::StringLiteral(_))
            || !actual.overlaps(&Type::String)
    }

    pub fn evaluate(self, value: &Value) -> Result<Value, String> {
        if self == Self::Text {
            return super::format::value(value, "", None).map(|text| Value::String(text.into()));
        }
        if self == Self::Duration {
            let mut number = value.number()?;
            if number.unit != Unit::Number || !finite(&number.value) {
                return Err("Duration expects finite seconds".into());
            }
            number.unit = Unit::Duration;
            return Ok(Value::Number(number));
        }
        let value = match value {
            Value::Bool(boolean) => Fraction::from(u64::from(*boolean)),
            Value::String(text) if matches!(self, Self::Bool) => {
                let text = text.trim();
                if text.eq_ignore_ascii_case("true") || text == "1" {
                    return Ok(Value::Bool(true));
                }
                if text.eq_ignore_ascii_case("false") || text == "0" {
                    return Ok(Value::Bool(false));
                }
                return Err("bool expects 'true', 'false', '1', or '0'".into());
            }
            Value::String(text) => {
                let text = text.trim();
                let result = if text.ends_with(['s', 'm']) {
                    let number = crate::Number::parse(text.strip_prefix('+').unwrap_or(text))?;
                    if number.unit != Unit::Duration {
                        return Err("expected a number or duration".into());
                    }
                    Ok(number.value)
                } else if matches!(self, Self::Int) {
                    text.parse::<Fraction>()
                        .ok()
                        .filter(|_| !text.contains(['.', '/']))
                        .ok_or_else(|| "int expects a base-10 integer in range".to_string())
                } else {
                    parse_number(text)
                };
                result?
            }
            value => {
                let number = value.number()?;
                if !matches!(number.unit, Unit::Number | Unit::Duration) {
                    return Err(format!(
                        "{} expects Number or Duration, found {}",
                        self.name(),
                        value.ty()
                    ));
                }
                number.value
            }
        };
        if !finite(&value) {
            return Err("cast requires a finite number".into());
        }
        Ok(match self {
            Self::Int => Value::Number(crate::Number {
                value: value.trunc(),
                unit: Unit::Number,
            }),
            Self::Float => Value::Number(crate::Number {
                value,
                unit: Unit::Number,
            }),
            Self::Bool => Value::Bool(!value.is_zero()),
            Self::Duration | Self::Text => unreachable!("handled before numeric casts"),
        })
    }
}

fn parse_number(text: &str) -> Result<Fraction, String> {
    if let Some((mantissa, exponent)) = text.split_once(['e', 'E']) {
        let exponent = exponent
            .parse::<i32>()
            .map_err(|_| "invalid decimal exponent")?;
        let scale = power(Fraction::from(10), Fraction::from(exponent))?;
        return decimal(mantissa.strip_prefix('+').unwrap_or(mantissa))?
            .checked_mul(&scale)
            .ok_or("decimal overflow".into());
    }
    if text.contains('/') {
        text.parse().map_err(|_| "invalid fraction".into())
    } else {
        decimal(text.strip_prefix('+').unwrap_or(text))
    }
}

pub fn coerce_type(
    expected: &Type,
    actual: &Type,
    context: CastContext,
) -> Option<(Type, Option<Cast>)> {
    if expected.accepts(actual) {
        return Some((actual.clone(), None));
    }
    if let Type::Union(alternatives) = actual {
        let mut strongest = None;
        let types = alternatives
            .iter()
            .map(|ty| {
                let (ty, conversion) = coerce_type(expected, ty, context)?;
                strongest = strongest.max(conversion);
                Some(ty)
            })
            .collect::<Option<Vec<_>>>()?;
        return Some((Type::union(types).ok()?, strongest));
    }
    let mut casts = Cast::applicable(expected, actual, context);
    let conversion = casts.next()?;
    let result = conversion.result_type();
    let ty = if expected.overlaps(actual) {
        expected.clone()
    } else if conversion.guaranteed(actual) {
        result
    } else {
        Type::union(std::iter::once(result).chain(casts.map(Cast::result_type))).ok()?
    };
    Some((ty, Some(conversion)))
}

pub fn scalar_type(value: &Value) -> Option<Type> {
    match value {
        Value::Number(number) if finite(&number.value) => Some(Type::Numeric(number.unit)),
        Value::Fraction(fraction) if finite(fraction) => Some(Type::Fraction),
        Value::Bool(_) => Some(Type::Bool),
        Value::String(_) => Some(Type::String),
        _ => None,
    }
}

/// Try the registered one-step casts for an argument that missed a direct match.
pub fn fallback_value(
    expected: &Type,
    value: &Value,
    context: CastContext,
) -> Result<Option<(Value, Cast)>, String> {
    let Some(actual) = scalar_type(value) else {
        return Ok(None);
    };
    let mut failure = None;
    for cast in Cast::applicable(expected, &actual, context) {
        match cast.evaluate(value) {
            Ok(value) => return Ok(Some((value, cast))),
            Err(message) => {
                failure.get_or_insert(message);
            }
        }
    }
    match failure {
        Some(message) => Err(format!("cannot cast {actual} to {expected}: {message}")),
        None => Ok(None),
    }
}

pub fn coerce_value(expected: &Type, value: Value, context: CastContext) -> Result<Value, String> {
    if scalar_type(&value).is_none() || crate::validate_value(expected, &value).is_ok() {
        return Ok(value);
    }
    Ok(fallback_value(expected, &value, context)?.map_or(value, |(converted, _)| converted))
}

pub fn seconds_type(actual: &Type) -> Type {
    if scalar_unit(actual) == Some(Unit::Duration) {
        Type::Numeric(Unit::Number)
    } else if let Type::Union(alternatives) = actual {
        Type::union(alternatives.iter().map(seconds_type))
            .expect("converting scalar units preserves the union")
    } else {
        actual.clone()
    }
}

pub fn seconds(value: Value) -> Value {
    match value {
        Value::Number(mut number) if number.unit == Unit::Duration => {
            number.unit = Unit::Number;
            Value::Number(number)
        }
        value => value,
    }
}
