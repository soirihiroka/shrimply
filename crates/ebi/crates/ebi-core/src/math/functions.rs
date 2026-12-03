//! Common math operations. Transcendental results are explicit finite approximations;
//! integral powers and rounding retain exact scalar arithmetic.
use super::{finite, from_f64, to_f64};
use crate::{Fraction, Number, Type, Unit};
use fraction::Sign;
use num_traits::{CheckedDiv, CheckedMul, Zero};

pub const CONSTANTS: &[(&str, f64, &str)] = &[
    (
        "PI",
        std::f64::consts::PI,
        "The ratio of a circle's circumference to its diameter.",
    ),
    (
        "TAU",
        std::f64::consts::TAU,
        "Two times pi, or one full turn in radians.",
    ),
    (
        "E",
        std::f64::consts::E,
        "Euler's number, the base of natural logarithms.",
    ),
    (
        "SQRT_2",
        std::f64::consts::SQRT_2,
        "The positive square root of two.",
    ),
    (
        "LN_2",
        std::f64::consts::LN_2,
        "The natural logarithm of two.",
    ),
    (
        "LN_10",
        std::f64::consts::LN_10,
        "The natural logarithm of ten.",
    ),
    (
        "LOG2_E",
        std::f64::consts::LOG2_E,
        "The base-two logarithm of Euler's number.",
    ),
    (
        "LOG10_E",
        std::f64::consts::LOG10_E,
        "The base-ten logarithm of Euler's number.",
    ),
    (
        "FRAC_PI_2",
        std::f64::consts::FRAC_PI_2,
        "Pi divided by two.",
    ),
    (
        "FRAC_PI_4",
        std::f64::consts::FRAC_PI_4,
        "Pi divided by four.",
    ),
    (
        "FRAC_1_PI",
        std::f64::consts::FRAC_1_PI,
        "The reciprocal of pi.",
    ),
    (
        "FRAC_1_SQRT_2",
        std::f64::consts::FRAC_1_SQRT_2,
        "The reciprocal of the square root of two.",
    ),
];
pub fn constant(name: &str) -> Option<f64> {
    CONSTANTS
        .iter()
        .find(|(n, _, _)| *n == name)
        .map(|(_, v, _)| *v)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Domain {
    Scalar,
    Trig,
    Numeric,
}
impl Domain {
    pub fn argument_type(self) -> Type {
        let mut alternatives = vec![Type::Fraction];
        alternatives.extend(super::UNIT_SPELLINGS.iter().filter_map(
            |&(_, unit, _, _, canonical)| {
                let allowed = unit == Unit::Number
                    || self == Domain::Numeric
                    || self == Domain::Trig && unit == Unit::Angle;
                (canonical && allowed).then_some(Type::Numeric(unit))
            },
        ));
        Type::Union(alternatives)
    }
}

pub struct Function {
    pub name: &'static str,
    pub documentation: &'static str,
    pub parameters: &'static [(&'static str, bool)],
    pub domain: Domain,
}
impl Function {
    pub fn argument_type(&self) -> Type {
        self.domain.argument_type()
    }

    pub fn result_type(&self, args: &[Type]) -> Result<Type, String> {
        let unit = |ty: &Type| {
            super::operations::scalar_unit(ty)
                .ok_or_else(|| format!("expected a numeric argument, found {ty}"))
        };
        if args.len() <= self.parameters.len()
            && let Some((index, Type::Union(types))) = args
                .iter()
                .enumerate()
                .find(|(_, ty)| matches!(ty, Type::Union(_)))
        {
            // Unit alternatives are bounded by the units supported by Number.
            let units = types
                .iter()
                .map(unit)
                .collect::<Result<std::collections::BTreeSet<_>, _>>()?;
            let mut narrowed = args.to_vec();
            let results = units
                .into_iter()
                .map(|unit| {
                    narrowed[index] = Type::Numeric(unit);
                    self.result_type(&narrowed)
                })
                .collect::<Result<Vec<_>, _>>()?;
            return Type::union(results);
        }
        self.result_unit(args.iter().map(unit)).map(Type::Numeric)
    }

    fn result_unit(
        &self,
        mut units: impl ExactSizeIterator<Item = Result<Unit, String>>,
    ) -> Result<Unit, String> {
        let required = self
            .parameters
            .iter()
            .filter(|(_, required)| *required)
            .count();
        if !(required..=self.parameters.len()).contains(&units.len()) {
            return Err(format!(
                "{} expects {required}..={} arguments",
                self.name,
                self.parameters.len()
            ));
        }
        let first = units
            .next()
            .expect("registered math function requires an argument")?;
        let mut result = first;
        for unit in std::iter::once(Ok(first)).chain(units) {
            let unit = unit?;
            let scalar = matches!(unit, Unit::Number | Unit::Duration);
            match self.domain {
                Domain::Scalar if !scalar => return Err("expected Number or Duration".into()),
                Domain::Trig if !scalar && unit != Unit::Angle => {
                    return Err("expected Number (radians), Duration (seconds), or Angle".into());
                }
                Domain::Numeric if unit != result => {
                    if scalar && matches!(result, Unit::Number | Unit::Duration) {
                        result = Unit::Number;
                    } else {
                        return Err("math arguments must have matching numeric units".into());
                    }
                }
                _ => {}
            }
        }
        Ok(if self.preserves_unit() {
            result
        } else {
            Unit::Number
        })
    }

    pub fn preserves_unit(&self) -> bool {
        self.domain == Domain::Numeric && self.name != "sign"
    }
}
macro_rules! unary {
    ($($name:literal => $domain:ident, $documentation:literal),* $(,)?) => { &[$(Function { name:$name, documentation:$documentation, parameters:&[("value",true)], domain:Domain::$domain }),*] };
}
pub const UNARY: &[Function] = unary![
    "sin" => Trig, "Return sine for an angle or unitless radians. Duration inputs use seconds.",
    "cos" => Trig, "Return cosine for an angle or unitless radians. Duration inputs use seconds.",
    "tan" => Trig, "Return tangent for an angle or unitless radians. Duration inputs use seconds.",
    "asin" => Scalar, "Return the inverse sine in radians.",
    "acos" => Scalar, "Return the inverse cosine in radians.",
    "atan" => Scalar, "Return the inverse tangent in radians.",
    "sqrt" => Scalar, "Return the nonnegative square root.",
    "cbrt" => Scalar, "Return the real cube root.",
    "exp" => Scalar, "Raise Euler's number to the given power.",
    "exp2" => Scalar, "Raise two to the given power.",
    "ln" => Scalar, "Return the natural logarithm of a positive value.",
    "log2" => Scalar, "Return the base-two logarithm of a positive value.",
    "log10" => Scalar, "Return the base-ten logarithm of a positive value.",
    "abs" => Numeric, "Return the absolute magnitude, preserving the input unit.",
    "floor" => Numeric, "Round toward negative infinity.",
    "ceil" => Numeric, "Round toward positive infinity.",
    "round" => Numeric, "Round to the nearest integer.",
    "trunc" => Numeric, "Discard the fractional part by rounding toward zero.",
    "sign" => Numeric, "Return -1 for negative input, 0 for zero, and 1 for positive input.",
];
pub const MULTI: &[Function] = &[
    Function {
        name: "min",
        documentation: "Return the lesser of two values.",
        parameters: &[("a", true), ("b", true)],
        domain: Domain::Numeric,
    },
    Function {
        name: "max",
        documentation: "Return the greater of two values.",
        parameters: &[("a", true), ("b", true)],
        domain: Domain::Numeric,
    },
    Function {
        name: "clamp",
        documentation: "Constrain a value to the inclusive low and high bounds.",
        parameters: &[("value", true), ("low", true), ("high", true)],
        domain: Domain::Numeric,
    },
    Function {
        name: "log",
        documentation: "Return the logarithm of a positive value. The optional base defaults to Euler’s number.",
        parameters: &[("value", true), ("base", false)],
        domain: Domain::Scalar,
    },
    Function {
        name: "pow",
        documentation: "Raise the base to the given exponent.",
        parameters: &[("base", true), ("exponent", true)],
        domain: Domain::Scalar,
    },
    Function {
        name: "atan2",
        documentation: "Return the angle in radians of the vector with components x and y, preserving the quadrant.",
        parameters: &[("y", true), ("x", true)],
        domain: Domain::Scalar,
    },
    Function {
        name: "hypot",
        documentation: "Return the hypotenuse given two perpendicular components.",
        parameters: &[("a", true), ("b", true)],
        domain: Domain::Numeric,
    },
];
pub fn functions() -> impl Iterator<Item = &'static Function> {
    UNARY.iter().chain(MULTI)
}
pub fn function(name: &str) -> Option<&'static Function> {
    functions().find(|f| f.name == name)
}

/// Bound an already-approximate spatial/math result, never a timeline value.
pub fn approximate(value: f64) -> Result<Fraction, String> {
    approximate_to(value, 1_000_000_000)
}

pub(super) fn approximate_to(value: f64, max_denominator: u64) -> Result<Fraction, String> {
    if !value.is_finite() {
        return Err("math result is not finite (domain error or overflow)".into());
    }
    // Transcendental output is approximate already. Bound its denominator so
    // ordinary follow-up operations retain arithmetic headroom (sin(x)*0.25+1).
    // This does not quantize source literals, explicit fractions, or timeline time.
    if let Ok(exact) = from_f64(value)
        && let Fraction::Rational(_, ratio) = exact
        && *ratio.denom() <= max_denominator
    {
        return Ok(exact);
    }
    // Quantize only explicit approximate math results. Time and ordinary scalar
    // arithmetic never use this conversion. Leave headroom for float rounding.
    let denominator =
        ((u64::MAX as f64 / (value.abs().max(1.) * 2.)).floor() as u64).min(max_denominator);
    if denominator == 0 {
        return Err("math result exceeds scalar numeric range".into());
    }
    let numerator = (value.abs() * denominator as f64).round() as u64;
    Ok(Fraction::new_generic(
        if value < 0. { Sign::Minus } else { Sign::Plus },
        numerator,
        denominator,
    )
    .ok_or("math result overflow")?)
}
pub fn power(base: Fraction, exponent: Fraction) -> Result<Fraction, String> {
    if !finite(&base) || !finite(&exponent) {
        return Err("power requires finite operands".into());
    }
    if exponent.fract().is_zero() {
        let Fraction::Rational(sign, ratio) = exponent else {
            unreachable!()
        };
        let mut count = *ratio.numer();
        let mut factor = if sign == Sign::Minus {
            if base.is_zero() {
                return Err("zero cannot be raised to a negative exponent".into());
            }
            Fraction::from(1)
                .checked_div(&base)
                .ok_or("power overflow")?
        } else {
            base
        };
        let mut result = Fraction::from(1);
        while count != 0 {
            if count & 1 != 0 {
                result = result.checked_mul(&factor).ok_or("power overflow")?;
            }
            count >>= 1;
            if count != 0 {
                factor = factor.checked_mul(&factor).ok_or("power overflow")?;
            }
        }
        return Ok(result);
    }
    let a = to_f64(base)?;
    let b = to_f64(exponent)?;
    if a < 0. {
        return Err("negative base requires an integral exponent for a real result".into());
    }
    if a == 0. && b < 0. {
        return Err("zero cannot be raised to a negative exponent".into());
    }
    approximate(a.powf(b))
}
pub fn evaluate(name: &str, values: &[Number]) -> Result<Number, String> {
    let function = function(name).ok_or_else(|| format!("unknown math function '{name}'"))?;
    let unit = function.result_unit(values.iter().map(|number| Ok(number.unit)))?;
    let first = values[0];
    if name == "pow" {
        return Ok(Number {
            value: power(first.value, values[1].value)?,
            unit: Unit::Number,
        });
    }
    if matches!(
        name,
        "abs" | "min" | "max" | "clamp" | "floor" | "ceil" | "round" | "trunc" | "sign"
    ) {
        let argument = |index: usize| {
            values
                .get(index)
                .map(|number| number.value)
                .ok_or_else(|| format!("{name} is missing numeric argument {index}"))
        };
        let value = match name {
            "abs" => {
                if first.value < Fraction::zero() {
                    -first.value
                } else {
                    first.value
                }
            }
            "min" => first.value.min(argument(1)?),
            "max" => first.value.max(argument(1)?),
            "clamp" => {
                let (low, high) = (argument(1)?, argument(2)?);
                if low > high {
                    return Err("clamp low must not exceed high".into());
                }
                first.value.max(low).min(high)
            }
            "floor" => first.value.floor(),
            "ceil" => first.value.ceil(),
            "round" => first.value.round(),
            "trunc" => first.value.trunc(),
            _ => Fraction::from(if first.value.is_zero() {
                0
            } else if first.value < Fraction::zero() {
                -1
            } else {
                1
            }),
        };
        return Ok(Number { value, unit });
    }
    let raw = to_f64(first.value)?;
    let x = if first.unit == Unit::Angle && function.domain == Domain::Trig {
        raw.to_radians()
    } else {
        raw
    };
    let second = || {
        values
            .get(1)
            .map(|n| to_f64(n.value))
            .unwrap_or(Ok(std::f64::consts::E))
    };
    let value = match name {
        "sin" => x.sin(),
        "cos" => x.cos(),
        "tan" => x.tan(),
        "asin" => x.asin(),
        "acos" => x.acos(),
        "atan" => x.atan(),
        "atan2" => x.atan2(second()?),
        "sqrt" => x.sqrt(),
        "cbrt" => x.cbrt(),
        "exp" => x.exp(),
        "exp2" => x.exp2(),
        "ln" => x.ln(),
        "log2" => x.log2(),
        "log10" => x.log10(),
        "log" => {
            let base = second()?;
            if x <= 0. || base <= 0. || base == 1. {
                return Err("log requires value > 0 and base > 0, base != 1".into());
            }
            x.log(base)
        }
        "hypot" => x.hypot(second()?),
        _ => return Err(format!("unknown math function '{name}'")),
    };
    approximate(value)
        .map(|value| Number { value, unit })
        .map_err(|e| format!("{name}({x}): {e}"))
}
