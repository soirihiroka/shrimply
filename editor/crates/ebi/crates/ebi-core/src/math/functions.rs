//! Common math operations. Transcendental results are explicit finite approximations;
//! integral powers and rounding retain exact scalar arithmetic.
use super::{finite, to_f64};
use crate::{Fraction, Number, Type, Unit};
use fraction::Sign;
use num_traits::{CheckedDiv, CheckedMul, Zero};
use std::f64::consts;

pub const CONSTANTS: &[(&str, f64, &str)] = &[
    (
        "PI",
        consts::PI,
        "The ratio of a circle's circumference to its diameter.",
    ),
    (
        "TAU",
        consts::TAU,
        "Two times pi, or one full turn in radians.",
    ),
    (
        "E",
        consts::E,
        "Euler's number, the base of natural logarithms.",
    ),
    ("SQRT_2", consts::SQRT_2, "The positive square root of two."),
    ("LN_2", consts::LN_2, "The natural logarithm of two."),
    ("LN_10", consts::LN_10, "The natural logarithm of ten."),
    (
        "LOG2_E",
        consts::LOG2_E,
        "The base-two logarithm of Euler's number.",
    ),
    (
        "LOG10_E",
        consts::LOG10_E,
        "The base-ten logarithm of Euler's number.",
    ),
    ("FRAC_PI_2", consts::FRAC_PI_2, "Pi divided by two."),
    ("FRAC_PI_4", consts::FRAC_PI_4, "Pi divided by four."),
    ("FRAC_1_PI", consts::FRAC_1_PI, "The reciprocal of pi."),
    (
        "FRAC_1_SQRT_2",
        consts::FRAC_1_SQRT_2,
        "The reciprocal of the square root of two.",
    ),
];

pub fn constant(name: &str) -> Option<f64> {
    CONSTANTS
        .iter()
        .find_map(|&(n, v, _)| (n == name).then_some(v))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Domain {
    Scalar,
    Trig,
    Numeric,
}

impl Domain {
    pub fn argument_type(self) -> Type {
        let mut alts = vec![Type::Fraction];
        alts.extend(
            super::UNIT_SPELLINGS
                .iter()
                .filter_map(|&(_, unit, _, _, canonical)| {
                    let allowed = unit == Unit::Number
                        || self == Domain::Numeric
                        || self == Domain::Trig && unit == Unit::Angle;
                    (canonical && allowed).then_some(Type::Numeric(unit))
                }),
        );
        Type::Union(alts)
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
            && let Some((i, Type::Union(types))) = args
                .iter()
                .enumerate()
                .find(|(_, t)| matches!(t, Type::Union(_)))
        {
            let units = types
                .iter()
                .map(unit)
                .collect::<Result<std::collections::BTreeSet<_>, _>>()?;
            let mut narrowed = args.to_vec();
            let results = units
                .into_iter()
                .map(|u| {
                    narrowed[i] = Type::Numeric(u);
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
        let required = self.parameters.iter().filter(|(_, req)| *req).count();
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
                    if self.name != "quantize"
                        && scalar
                        && matches!(result, Unit::Number | Unit::Duration)
                    {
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
    ($($name:literal => $domain:ident, $doc:literal),* $(,)?) => {
        &[$(Function { name: $name, documentation: $doc, parameters: &[("value", true)], domain: Domain::$domain }),*]
    };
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
    "fract" => Numeric, "Return the value minus its floor.",
    "sign" => Numeric, "Return -1 for negative input, 0 for zero, and 1 for positive input.",
];

macro_rules! multi {
    ($($name:literal => $domain:ident, [$($param:literal: $req:literal),+], $doc:literal),* $(,)?) => {
        &[$(Function { name: $name, documentation: $doc, parameters: &[$(($param, $req)),+], domain: Domain::$domain }),*]
    };
}
pub const MULTI: &[Function] = multi![
    "quantize" => Numeric, ["value": true, "step": true], "Round a numeric value to the nearest positive step in the same unit. Ties round away from zero.",
    "min" => Numeric, ["a": true, "b": true], "Return the lesser of two values.",
    "max" => Numeric, ["a": true, "b": true], "Return the greater of two values.",
    "clamp" => Numeric, ["value": true, "low": true, "high": true], "Constrain a value to the inclusive low and high bounds.",
    "smoothstep" => Scalar, ["low": true, "high": true, "value": true], "Interpolate from zero to one with a cubic transition between increasing edges.",
    "log" => Scalar, ["value": true, "base": false], "Return the logarithm of a positive value. The optional base defaults to Euler’s number.",
    "pow" => Scalar, ["base": true, "exponent": true], "Raise the base to the given exponent.",
    "atan2" => Scalar, ["y": true, "x": true], "Return the angle in radians of the vector with components x and y, preserving the quadrant.",
    "hypot" => Numeric, ["a": true, "b": true], "Return the hypotenuse given two perpendicular components.",
];

pub fn functions() -> impl Iterator<Item = &'static Function> {
    UNARY.iter().chain(MULTI)
}
pub fn function(name: &str) -> Option<&'static Function> {
    functions().find(|f| f.name == name)
}

/// Bound an already-approximate spatial/math result, never a timeline value.
pub use panko_interpolation::rational::approximate;
pub(crate) use panko_interpolation::rational::approximate_to;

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
    let (a, b) = (to_f64(base)?, to_f64(exponent)?);
    if a < 0. {
        return Err("negative base requires an integral exponent for a real result".into());
    }
    if a == 0. && b < 0. {
        return Err("zero cannot be raised to a negative exponent".into());
    }
    approximate(a.powf(b))
}

// Dividing first can overflow a 64-bit fraction even for a small final
// value (e.g. rasterized densities sampled at binary precision). Both cross
// products fit in u128. Reduce the tick count before restoring the step.
fn quantize(value: Fraction, step: Fraction) -> Result<Fraction, String> {
    let (Fraction::Rational(sign, x), Fraction::Rational(Sign::Plus, k)) = (value, step) else {
        return Err("quantize requires a finite value and a positive step".into());
    };
    if *k.numer() == 0 {
        return Err("quantize requires a positive step".into());
    }
    let a = u128::from(*x.numer()) * u128::from(*k.denom());
    let b = u128::from(*x.denom()) * u128::from(*k.numer());
    let ticks = a / b + u128::from(a % b >= b.div_ceil(2));
    if ticks == 0 {
        return Ok(Fraction::zero());
    }
    let reduced = fraction::Ratio::new(ticks, u128::from(*k.denom()));
    let num = u64::try_from(*reduced.numer())
        .ok()
        .and_then(|n| n.checked_mul(*k.numer()))
        .ok_or("quantize result exceeds numeric range")?;
    Ok(Fraction::new_raw_signed(sign, num, *reduced.denom() as u64))
}

pub fn evaluate(name: &str, values: &[Number]) -> Result<Number, String> {
    let function = function(name).ok_or_else(|| format!("unknown math function '{name}'"))?;
    let unit = function.result_unit(values.iter().map(|n| Ok(n.unit)))?;
    let first = values[0];
    let arg = |i: usize| {
        values
            .get(i)
            .map(|n| n.value)
            .ok_or_else(|| format!("{name} is missing numeric argument {i}"))
    };
    let exact = match name {
        "pow" => Some(power(first.value, values[1].value)?),
        "abs" => Some(if first.value < Fraction::zero() {
            -first.value
        } else {
            first.value
        }),
        "min" => Some(first.value.min(arg(1)?)),
        "max" => Some(first.value.max(arg(1)?)),
        "clamp" => {
            let (lo, hi) = (arg(1)?, arg(2)?);
            if lo > hi {
                return Err("clamp low must not exceed high".into());
            }
            Some(first.value.max(lo).min(hi))
        }
        "floor" => Some(first.value.floor()),
        "ceil" => Some(first.value.ceil()),
        "round" => Some(first.value.round()),
        "quantize" => Some(quantize(first.value, arg(1)?)?),
        "trunc" => Some(first.value.trunc()),
        "fract" => Some(
            first
                .binary(
                    "-",
                    Number {
                        value: first.value.floor(),
                        unit,
                    },
                )?
                .value,
        ),
        "sign" => Some(Fraction::from(if first.value.is_zero() {
            0
        } else if first.value < Fraction::zero() {
            -1
        } else {
            1
        })),
        _ => None,
    };
    if let Some(value) = exact {
        return Ok(Number { value, unit });
    }
    let raw = to_f64(first.value)?;
    let x = if first.unit == Unit::Angle && function.domain == Domain::Trig {
        raw.to_radians()
    } else {
        raw
    };
    let second = || values.get(1).map_or(Ok(consts::E), |n| to_f64(n.value));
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
        "smoothstep" => {
            let high = second()?;
            if high <= x {
                return Err("smoothstep edges must be increasing".into());
            }
            let t = ((to_f64(values[2].value)? - x) / (high - x)).clamp(0., 1.);
            t * t * (3. - 2. * t)
        }
        _ => return Err(format!("unknown math function '{name}'")),
    };
    approximate(value)
        .map(|value| Number { value, unit })
        .map_err(|e| format!("{name}({x}): {e}"))
}
