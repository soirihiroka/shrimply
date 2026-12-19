use crate::{
    Fraction, TimelineBool, TimelineEnum, TimelineFraction, fraction_from_integer,
    fraction_is_finite,
};
use ebi_core::{List, ListLength, Number, Type, Unit, Value};
use panko::{Color, Vec2, Vec3};

/// A timeline value owns the static schema and conversion for its Ebi expression.
pub trait TimelineExpressionValue: Sized {
    fn expression_type() -> Type;
    fn expression_input(&self) -> Result<Value, String>;
    fn expression_output(&self, output: Value) -> Option<Self>;
}

pub fn expression_number(value: f32) -> Result<Value, String> {
    let value = f64::from(value);
    let fraction = ebi_core::math::from_f64(value)
        .or_else(|_| ebi_core::math::functions::approximate(value))?;
    Ok(Value::Number(Number {
        value: fraction,
        unit: Unit::Number,
    }))
}

pub fn expression_f32(value: &Value) -> Option<f32> {
    let number = value.number().ok()?;
    if number.unit != Unit::Number {
        return None;
    }
    let value = ebi_core::math::to_f64(number.value).ok()? as f32;
    value.is_finite().then_some(value)
}

fn vector_expression_type(length: usize) -> Type {
    Type::List(
        Box::new(Type::Numeric(Unit::Number)),
        ListLength::Exact(length),
    )
}

fn vector_expression(values: &[f32]) -> Result<Value, String> {
    let values = values
        .iter()
        .copied()
        .map(expression_number)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Value::List(List::typed(
        Type::Numeric(Unit::Number),
        values,
    )))
}

impl<T: TimelineEnum> TimelineExpressionValue for T {
    fn expression_type() -> Type {
        Type::String
    }

    fn expression_input(&self) -> Result<Value, String> {
        let key = Self::variants()
            .iter()
            .find(|variant| variant.value == *self)
            .expect("timeline step value is missing from its variants")
            .key;
        Ok(Value::String(key.into()))
    }

    fn expression_output(&self, output: Value) -> Option<Self> {
        let key = output.string().ok()?;
        Self::variants()
            .iter()
            .find(|variant| variant.key == key)
            .map(|variant| variant.value)
    }
}

impl TimelineExpressionValue for String {
    fn expression_type() -> Type {
        Type::String
    }

    fn expression_input(&self) -> Result<Value, String> {
        Ok(Value::String(self.clone().into()))
    }

    fn expression_output(&self, output: Value) -> Option<Self> {
        output.string().ok().map(str::to_owned)
    }
}

impl TimelineExpressionValue for f32 {
    fn expression_type() -> Type {
        Type::Numeric(Unit::Number)
    }

    fn expression_input(&self) -> Result<Value, String> {
        expression_number(*self)
    }

    fn expression_output(&self, output: Value) -> Option<Self> {
        expression_f32(&output)
    }
}

impl TimelineExpressionValue for TimelineFraction {
    fn expression_type() -> Type {
        Type::Numeric(Unit::Number)
    }

    fn expression_input(&self) -> Result<Value, String> {
        Ok(Value::Number(Number {
            value: self.0,
            unit: Unit::Number,
        }))
    }

    fn expression_output(&self, output: Value) -> Option<Self> {
        let number = output.number().ok()?;
        (number.unit == Unit::Number && fraction_is_finite(number.value))
            .then_some(Self(number.value))
    }
}

impl TimelineExpressionValue for u32 {
    fn expression_type() -> Type {
        Type::Numeric(Unit::Number)
    }

    fn expression_input(&self) -> Result<Value, String> {
        Ok(Value::Number(Number::scalar(i64::from(*self))))
    }

    fn expression_output(&self, output: Value) -> Option<Self> {
        let value = output
            .number()
            .ok()?
            .value
            .round()
            .clamp(Fraction::from(0), Fraction::from(u32::MAX));
        u32::try_from(ebi_core::math::integer_i64(value)?).ok()
    }
}

impl TimelineExpressionValue for i64 {
    fn expression_type() -> Type {
        Type::Numeric(Unit::Number)
    }

    fn expression_input(&self) -> Result<Value, String> {
        Ok(Value::Number(Number {
            value: fraction_from_integer(*self),
            unit: Unit::Number,
        }))
    }

    fn expression_output(&self, output: Value) -> Option<Self> {
        let value = output.number().ok()?.value.round().clamp(
            fraction_from_integer(i64::MIN),
            fraction_from_integer(i64::MAX),
        );
        ebi_core::math::integer_i64(value)
    }
}

impl TimelineExpressionValue for Color<u8> {
    fn expression_type() -> Type {
        Type::Color
    }

    fn expression_input(&self) -> Result<Value, String> {
        Ok(Value::Color(ebi_core::Color::from(self.to_array().map(
            |channel| Fraction::new(u64::from(channel), u64::from(u8::MAX)),
        ))))
    }

    fn expression_output(&self, output: Value) -> Option<Self> {
        let Value::Color(color) = output else {
            return None;
        };
        color.srgba().ok().map(Self::from_srgba)
    }
}

impl TimelineExpressionValue for Vec2 {
    fn expression_type() -> Type {
        vector_expression_type(2)
    }

    fn expression_input(&self) -> Result<Value, String> {
        vector_expression(&self.to_array())
    }

    fn expression_output(&self, output: Value) -> Option<Self> {
        let list = output.list().ok()?;
        (list.len() == 2).then_some(())?;
        Some(Self::new(
            expression_f32(list.get(0)?)?,
            expression_f32(list.get(1)?)?,
        ))
    }
}

impl TimelineExpressionValue for Vec3 {
    fn expression_type() -> Type {
        vector_expression_type(3)
    }

    fn expression_input(&self) -> Result<Value, String> {
        vector_expression(&self.to_array())
    }

    fn expression_output(&self, output: Value) -> Option<Self> {
        let list = output.list().ok()?;
        (list.len() == 3).then_some(())?;
        Some(Self::new(
            expression_f32(list.get(0)?)?,
            expression_f32(list.get(1)?)?,
            expression_f32(list.get(2)?)?,
        ))
    }
}

impl TimelineExpressionValue for TimelineBool {
    fn expression_type() -> Type {
        Type::Bool
    }

    fn expression_input(&self) -> Result<Value, String> {
        Ok(Value::Bool(self.get()))
    }

    fn expression_output(&self, output: Value) -> Option<Self> {
        output.boolean().ok().map(Self::from)
    }
}
