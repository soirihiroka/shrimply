use super::{decimal, domain::NumericDomain, finite, functions::power, operations::scalar_unit};
use crate::{Fraction, Type, Unit, Value};
use num_traits::{CheckedMul, Zero};

#[derive(Clone, Copy)]
pub enum Cast {
    Int,
    Float,
    Bool,
}

impl Cast {
    pub const ALL: [Self; 3] = [Self::Int, Self::Float, Self::Bool];

    pub fn name(self) -> &'static str {
        match self {
            Self::Int => "int",
            Self::Float => "float",
            Self::Bool => "bool",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|cast| cast.name() == name)
    }

    pub fn input_type() -> Type {
        Type::Union(vec![
            Type::Numeric(Unit::Number),
            Type::Numeric(Unit::Duration),
            Type::Fraction,
            Type::String,
            Type::Bool,
        ])
    }

    pub fn result_type(self) -> Type {
        match self {
            Self::Int => Type::RefinedNumeric(NumericDomain::all(Unit::Number, true)),
            Self::Float => Type::Numeric(Unit::Number),
            Self::Bool => Type::Bool,
        }
    }

    pub fn evaluate(self, value: &Value) -> Result<Value, String> {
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
                let result = if matches!(self, Self::Int) {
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

/// The implicit conversion is one-way and only targets an unrestricted Number.
pub fn seconds_fallback(expected: &Type, actual: &Type) -> bool {
    seconds_overlap(expected, actual)
        && !expected.accepts(actual)
        && match actual {
            Type::Union(alternatives) => alternatives
                .iter()
                .all(|ty| scalar_unit(ty) == Some(Unit::Duration) || expected.accepts(ty)),
            _ => true,
        }
}

pub fn seconds_overlap(expected: &Type, actual: &Type) -> bool {
    match actual {
        Type::Union(types) => types.iter().any(|ty| seconds_overlap(expected, ty)),
        _ => {
            scalar_unit(actual) == Some(Unit::Duration)
                && expected.accepts(&Type::Numeric(Unit::Number))
        }
    }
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
