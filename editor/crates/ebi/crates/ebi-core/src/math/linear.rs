//! Numeric algebra over canonical persistent Lists. Matrices are row-major.
pub mod matrix;
use crate::{Fraction, List, ListLength, Number, Type, Unit, Value};

/// Exact arithmetic over the canonical persistent List representation.
pub fn list_dot(a: &List, b: &List) -> Result<Number, String> {
    if a.len() != b.len() {
        return Err(format!(
            "dot requires equal List lengths, found {} and {}",
            a.len(),
            b.len()
        ));
    }
    a.values
        .iter()
        .zip(&b.values)
        .try_fold(Number::scalar(0), |sum, (a, b)| {
            let (a, b) = (a.number()?, b.number()?);
            if a.unit != Unit::Number || b.unit != Unit::Number {
                return Err("dot requires dimensionless numeric Lists".into());
            }
            sum.binary("+", a.binary("*", b)?)
        })
}
pub fn list_cross(a: &List, b: &List) -> Result<List, String> {
    if a.len() != 3 || b.len() != 3 {
        return Err("cross requires numeric Lists of length 3".into());
    }
    let component = |index: usize| -> Result<Number, String> {
        let (j, k) = ((index + 1) % 3, (index + 2) % 3);
        let (a1, b1, a2, b2) = (
            a[j].number()?,
            b[k].number()?,
            a[k].number()?,
            b[j].number()?,
        );
        if [a1, b1, a2, b2].iter().any(|n| n.unit != Unit::Number) {
            return Err("cross requires dimensionless numeric Lists".into());
        }
        a1.binary("*", b1)?.binary("-", a2.binary("*", b2)?)
    };
    Ok(List::typed(
        Type::number(),
        (0..3)
            .map(|index| component(index).map(Value::Number))
            .collect::<Result<Vec<_>, _>>()?,
    ))
}

#[derive(Clone, Copy)]
pub enum ListFunction {
    Dot,
    Norm,
    Normalize,
    PerlinNoise,
    SimplexNoise,
    Cross,
    Concat,
    Transpose,
    Inverse,
}
pub const LIST_FUNCTIONS: &[(&str, ListFunction, &str)] = &[
    (
        "dot",
        ListFunction::Dot,
        "Calculate the dot product of compatible vectors.",
    ),
    (
        "norm",
        ListFunction::Norm,
        "Calculate the Euclidean length of a numeric vector.",
    ),
    (
        "normalize",
        ListFunction::Normalize,
        "Scale a numeric vector to unit length, leaving a zero vector at zero.",
    ),
    (
        "perlin_noise",
        ListFunction::PerlinNoise,
        "Return the value and two analytic derivatives of improved 2D Perlin noise.",
    ),
    (
        "simplex_noise",
        ListFunction::SimplexNoise,
        "Return the value and two analytic derivatives of 2D simplex noise.",
    ),
    (
        "cross",
        ListFunction::Cross,
        "Calculate the cross product of two three-dimensional vectors.",
    ),
    (
        "concat",
        ListFunction::Concat,
        "Concatenate compatible numeric arrays.",
    ),
    (
        "transpose",
        ListFunction::Transpose,
        "Swap the axes of a matrix.",
    ),
    (
        "inverse",
        ListFunction::Inverse,
        "Invert a square numeric matrix.",
    ),
];
pub fn list_function(name: &str) -> Option<ListFunction> {
    LIST_FUNCTIONS
        .iter()
        .find(|(registered, _, _)| *registered == name)
        .map(|(_, function, _)| *function)
}
impl ListFunction {
    pub fn arity(self) -> usize {
        if matches!(self, Self::Dot | Self::Cross | Self::Concat) {
            2
        } else {
            1
        }
    }
    pub fn argument_type(self) -> Type {
        if matches!(self, Self::PerlinNoise | Self::SimplexNoise) {
            return Type::vec(Type::number(), 2);
        }
        let scalar = || Type::union_of([Type::number(), Type::Fraction]);
        if matches!(self, Self::Transpose | Self::Inverse) {
            return Type::list(Type::list(scalar()));
        }
        Type::list(if matches!(self, Self::Concat) {
            Type::Unknown
        } else {
            scalar()
        })
    }
    pub fn result_type(self, actuals: &[Type]) -> Result<Type, String> {
        if actuals.len() != self.arity() {
            return Err(format!(
                "numeric List function requires {} arguments",
                self.arity()
            ));
        }
        if matches!(self, Self::Concat) {
            return actuals[0].concatenate(&actuals[1]);
        }
        if matches!(self, Self::Transpose | Self::Inverse) {
            return matrix::function_type(self, &actuals[0]);
        }
        if matches!(self, Self::PerlinNoise | Self::SimplexNoise) {
            if !self.argument_type().accepts(&actuals[0]) {
                return Err("gradient noise requires a two-dimensional Number vector".into());
            }
            return Ok(Type::vec(Type::number(), 3));
        }
        let mut length = None;
        for ty in actuals {
            let Type::List(_, current) = ty else {
                return Err("numeric List function requires Lists".into());
            };
            if !self.argument_type().accepts(ty) {
                return Err(
                    "numeric List function requires dimensionless Number or Fraction elements"
                        .into(),
                );
            }
            if let ListLength::Exact(current) = current {
                if length.is_some_and(|previous| previous != *current) {
                    return Err("numeric List function requires matching List lengths".into());
                }
                length = Some(*current);
            }
        }
        if matches!(self, Self::Cross) {
            if length.is_some_and(|length| length != 3) {
                return Err("cross requires Lists of length 3".into());
            }
            Ok(Type::vec(Type::number(), 3))
        } else if matches!(self, Self::Normalize) {
            Ok(Type::List(
                Box::new(Type::number()),
                length.map_or(ListLength::Unknown, ListLength::Exact),
            ))
        } else {
            Ok(Type::number())
        }
    }
    pub fn evaluate(self, values: &[Value]) -> Result<Value, String> {
        self.result_type(&values.iter().map(Value::ty).collect::<Vec<_>>())?;
        if matches!(self, Self::Concat) {
            return super::operations::binary("concat", values[0].clone(), values[1].clone());
        }
        let Value::List(a) = &values[0] else {
            return Err("numeric List required".into());
        };
        if matches!(self, Self::Transpose | Self::Inverse) {
            return matrix::evaluate(self, a);
        }
        if matches!(self, Self::PerlinNoise | Self::SimplexNoise) {
            let point = super::projection::read_vector(&values[0], Unit::Number)?;
            let point = panko::DVec2::from_array(point).as_vec2();
            let sample = match self {
                Self::PerlinNoise => super::noise::perlin(point),
                _ => super::noise::simplex(point),
            };
            return super::projection::output_vector(sample.map(f64::from), Unit::Number);
        }
        if matches!(self, Self::Norm | Self::Normalize) {
            let length = super::functions::evaluate("sqrt", &[list_dot(a, a)?])?;
            if matches!(self, Self::Norm) {
                return Ok(Value::Number(length));
            }
            let zero = length.value == Fraction::from(0);
            let values = a
                .iter()
                .map(|component| {
                    if zero {
                        Ok(Value::scalar(0))
                    } else {
                        component.number()?.binary("/", length).map(Value::Number)
                    }
                })
                .collect::<Result<Vec<_>, String>>()?;
            return Ok(Value::List(List::typed(Type::number(), values)));
        }
        let Value::List(b) = &values[1] else {
            return Err("numeric List required".into());
        };
        match self {
            Self::Dot => list_dot(a, b).map(Value::Number),
            Self::Cross => list_cross(a, b).map(Value::List),
            _ => unreachable!("handled before numeric binary operations"),
        }
    }
}
