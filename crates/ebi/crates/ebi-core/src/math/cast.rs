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
    pub const EXPLICIT: [(Self, &'static str, &'static str, &'static str, &'static str); 4] = [
        (
            Self::Int,
            Self::Int.name(),
            "try_int",
            "Convert to an integer. Numeric and Duration inputs truncate toward zero, with Duration measured in seconds.",
            "Convert as `int`. Return `Some` on success and `None` when the input cannot be parsed.",
        ),
        (
            Self::Float,
            Self::Float.name(),
            "try_float",
            "Convert to a unitless Number. Duration inputs use seconds. Text can contain a number, fraction, or duration.",
            "Convert as `float`. Return `Some` on success and `None` when the input cannot be parsed.",
        ),
        (
            Self::Bool,
            Self::Bool.name(),
            "try_bool",
            "Convert a number or Duration by testing for nonzero, or parse `true`, `false`, `1`, or `0` from text.",
            "Convert as `bool`. Return `Some` on success and `None` when the input cannot be parsed.",
        ),
        (
            Self::Duration,
            Self::Duration.name(),
            "try_duration",
            "An exact length of time. Convert Number or Fraction as seconds, or parse text such as `\"1s500ms\"`, `\"250ms\"`, or `\"1/3s\"`.",
            "Convert as `Duration`. Return `Some` on success and `None` when the input cannot be parsed.",
        ),
    ];
    const FALLBACKS: [Self; 5] = [
        Self::Float,
        Self::Int,
        Self::Duration,
        Self::Bool,
        Self::Text,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Int => "int",
            Self::Float => "float",
            Self::Duration => "Duration",
            Self::Bool => "bool",
            Self::Text => "str",
        }
    }

    pub fn function(name: &str) -> Option<(Self, bool)> {
        Self::EXPLICIT
            .into_iter()
            .find_map(|(cast, ordinary, fallible, _, _)| {
                if name == ordinary {
                    Some((cast, false))
                } else {
                    (name == fallible).then_some((cast, true))
                }
            })
    }

    pub fn function_result(self, fallible: bool) -> Type {
        let result = self.result_type();
        if fallible {
            Type::Option(Box::new(result))
        } else {
            result
        }
    }

    pub fn call(self, value: &Value, fallible: bool) -> Result<Value, String> {
        let result = self.evaluate(value);
        if fallible {
            Ok(result.map_or(Value::None, |value| Value::Some(value.into())))
        } else {
            result
        }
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
            Self::Duration => &[
                Type::Numeric(Unit::Number),
                Type::Numeric(Unit::Duration),
                Type::Fraction,
                Type::String,
            ],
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
                || *cast == Self::Duration && scalar_unit(actual) == Some(Unit::Number)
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
        let value = match value {
            Value::Bool(boolean) if self != Self::Duration => Fraction::from(u64::from(*boolean)),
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
                if self == Self::Int && !text.ends_with(['s', 'm']) {
                    text.parse::<Fraction>()
                        .ok()
                        .filter(|_| !text.contains(['.', '/']))
                        .ok_or("int expects a base-10 integer in range")?
                } else {
                    parse_number(text)?
                }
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
        Ok(if self == Self::Bool {
            Value::Bool(!value.is_zero())
        } else {
            Value::Number(crate::Number {
                value: if self == Self::Int {
                    value.trunc()
                } else {
                    value
                },
                unit: if self == Self::Duration {
                    Unit::Duration
                } else {
                    Unit::Number
                },
            })
        })
    }
}

fn parse_number(text: &str) -> Result<Fraction, String> {
    let text = text.strip_prefix('+').unwrap_or(text);
    if text.ends_with(['s', 'm']) {
        let number = crate::Number::parse(text)?;
        return if number.unit == Unit::Duration {
            Ok(number.value)
        } else {
            Err("expected a number or duration".into())
        };
    }
    if let Some((mantissa, exponent)) = text.split_once(['e', 'E']) {
        let exponent = exponent
            .parse::<i32>()
            .map_err(|_| "invalid decimal exponent")?;
        let scale = power(Fraction::from(10), Fraction::from(exponent))?;
        return decimal(mantissa)?
            .checked_mul(&scale)
            .ok_or("decimal overflow".into());
    }
    if text.contains('/') {
        text.parse().map_err(|_| "invalid fraction".into())
    } else {
        decimal(text)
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

fn scalar_type(value: &Value) -> Option<Type> {
    match value {
        Value::Number(number) if finite(&number.value) => Some(Type::Numeric(number.unit)),
        Value::Fraction(fraction) if finite(fraction) => Some(Type::Fraction),
        Value::Bool(_) => Some(Type::Bool),
        Value::String(_) => Some(Type::String),
        _ => None,
    }
}

pub fn is_scalar(value: &Value) -> bool {
    scalar_type(value).is_some()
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
    convert(expected, value, &actual, context)
}

fn convert(
    expected: &Type,
    value: &Value,
    actual: &Type,
    context: CastContext,
) -> Result<Option<(Value, Cast)>, String> {
    let mut failure = None;
    for cast in Cast::applicable(expected, actual, context) {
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
    let Some(actual) = scalar_type(&value) else {
        return Ok(value);
    };
    if expected.accepts(&actual) || crate::validate_value(expected, &value).is_ok() {
        return Ok(value);
    }
    Ok(convert(expected, &value, &actual, context)?.map_or(value, |(converted, _)| converted))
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

pub fn seconds(value: Value) -> Result<Value, String> {
    if matches!(&value, Value::Number(number) if number.unit == Unit::Duration) {
        Cast::Float.evaluate(&value)
    } else {
        Ok(value)
    }
}
