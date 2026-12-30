//! Geometry selection on typed scalar and tuple fields.
use super::*;
use panko::Vec3;
use std::cmp::Ordering;

define_string_enum! {
    #[derive(Clone, Copy, PartialEq, Eq)]
    pub enum Operation ("comparison") {
        Less => "less_than", LessEqual => "less_equal", Greater => "greater_than",
        GreaterEqual => "greater_equal", Equal => "equal", NotEqual => "not_equal",
        Brighter => "brighter", Darker => "darker",
    }
}
define_string_enum! {
    #[derive(Clone, Copy, PartialEq, Eq)]
    pub enum Mode ("vector comparison") {
        Element => "element", Length => "length", Average => "average",
        Dot => "dot_product", Direction => "direction",
    }
}

pub(super) fn signature() -> (Vec<(&'static str, Type, bool)>, Type) {
    let input = Type::union_of([
        strands::field_type(NUM),
        strands::field_type(Type::String),
        texture::color_type(),
    ]);
    let scalar = strands::field_type(NUM);
    (
        vec![
            (
                "data_type",
                Type::string_choices(["float", "int", "string", "vector", "rgba"]),
                false,
            ),
            ("operation", Operation::ty(), false),
            ("mode", Mode::ty(), false),
            ("a", input.clone(), false),
            ("b", input, false),
            ("epsilon", scalar.clone(), false),
            ("c", scalar.clone(), false),
            (
                "angle",
                Type::union_of([scalar, strands::field_type(Type::angle())]),
                false,
            ),
        ],
        Type::list(Type::Bool),
    )
}

impl Operation {
    fn ordered(self, order: Option<Ordering>) -> bool {
        use Ordering::*;
        match self {
            Self::Less | Self::Darker => order == Some(Less),
            Self::Greater | Self::Brighter => order == Some(Greater),
            Self::LessEqual => matches!(order, Some(Less | Equal)),
            Self::GreaterEqual => matches!(order, Some(Greater | Equal)),
            Self::Equal => order == Some(Equal),
            Self::NotEqual => order != Some(Equal),
        }
    }
    fn scalar(self, a: f32, b: f32, epsilon: f32) -> bool {
        match self {
            Self::Equal => (a - b).abs() <= epsilon,
            Self::NotEqual => (a - b).abs() > epsilon,
            _ => self.ordered(a.partial_cmp(&b)),
        }
    }
    fn channels(self, a: [f32; 3], b: [f32; 3], epsilon: f32) -> bool {
        let mut pairs = a.into_iter().zip(b);
        if self == Self::NotEqual {
            pairs.any(|(x, y)| self.scalar(x, y, epsilon))
        } else {
            pairs.all(|(x, y)| self.scalar(x, y, epsilon))
        }
    }
}

pub(super) fn evaluate(
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let kind = a.str_or("data_type", "float")?;
    let default = if matches!(kind, "string" | "rgba") {
        "equal"
    } else {
        "greater_than"
    };
    let op = Operation::parse(a.str_or("operation", default)?)?;
    let mode = Mode::parse(a.str_or("mode", "element")?)?;
    let equality = matches!(op, Operation::Equal | Operation::NotEqual);
    let brightness = matches!(op, Operation::Brighter | Operation::Darker);
    if (brightness && kind != "rgba")
        || (!equality && (kind == "string" || (kind == "rgba" && !brightness)))
    {
        return Err("unsupported operation for comparison type".into());
    }
    if (kind != "vector" && a.get("mode").is_some())
        || (mode != Mode::Direction && a.get("angle").is_some())
        || (mode != Mode::Dot && a.get("c").is_some())
        || ((!equality || matches!(kind, "string" | "int")) && a.get("epsilon").is_some())
    {
        return Err("comparison input is inactive for this type, mode or operation".into());
    }
    let n = if matches!(kind, "vector" | "rgba") {
        sockets::count(a, &["epsilon", "c", "angle"], &["a", "b"])?
    } else {
        sockets::count(a, &["a", "b", "epsilon"], &[])?
    };
    reserve(NativeCost {
        work: n * 64,
        bytes: n * 48,
        ..point_cost(n)
    })?;
    let column = |name| strands::profile_field(a, (n, n), name, 0, elements::signed);
    if kind == "int" {
        let (x, y) = (column("a")?, column("b")?);
        return Ok(topology::flags(
            (0..n).map(|i| op.ordered(Some(x(i, i).cmp(&y(i, i))))),
        ));
    }
    if kind == "string" {
        let read = |name: &str, i: usize| match a.get(name) {
            Some(Value::List(list)) => list[i].string(),
            Some(v) => v.string(),
            None => Ok(""),
        };
        let mut result = Vec::with_capacity(n);
        for i in 0..n {
            let (x, y) = (read("a", i)?, read("b", i)?);
            reserve(NativeCost {
                work: x.len().min(y.len()),
                bytes: 0,
                output_bytes: 0,
            })?;
            result.push((x == y) == (op == Operation::Equal));
        }
        return Ok(topology::flags(result));
    }
    let eps = texture::field(&a, "epsilon", n, 0.001)?;
    match kind {
        "float" => {
            let x = texture::field(&a, "a", n, 0.)?;
            let y = texture::field(&a, "b", n, 0.)?;
            Ok(topology::flags(
                (0..n).map(|i| op.scalar(x[i], y[i], eps[i])),
            ))
        }
        "rgba" => {
            let gray = [0.8, 0.8, 0.8, 1.];
            let x = texture::color_field(a, "a", n, gray)?;
            let y = texture::color_field(a, "b", n, gray)?;
            let luma = |[r, g, b, a]: [f32; 4]| panko::Color::new(r, g, b, a).rec709_luma();
            Ok(topology::flags((0..n).map(|i| {
                if brightness {
                    op.scalar(luma(x[i]), luma(y[i]), 0.)
                } else {
                    op.channels(
                        x[i][..3].try_into().unwrap(),
                        y[i][..3].try_into().unwrap(),
                        eps[i],
                    )
                }
            })))
        }
        "vector" => {
            let x = texture::vectors(a, "a", n, [0.; 3])?;
            let y = texture::vectors(a, "b", n, [0.; 3])?;
            let threshold = if mode == Mode::Direction {
                sockets::read(a, "angle", n, 0.0872665, sockets::Shape::Scalar, |v| {
                    let value = v.number()?;
                    let f = super::super::to_f64(value.value)? as f32;
                    Ok(if value.unit == Unit::Angle {
                        f.to_radians()
                    } else {
                        f
                    })
                })?
            } else {
                texture::field(&a, "c", n, 0.9)?
            };
            Ok(topology::flags((0..n).map(|i| {
                let (u, v) = (Vec3::from_array(x[i]), Vec3::from_array(y[i]));
                let avg = |p: Vec3| (p.x + p.y + p.z) / 3.;
                let (left, right) = match mode {
                    Mode::Element => return op.channels(x[i], y[i], eps[i]),
                    Mode::Average => (avg(u), avg(v)),
                    Mode::Length => (u.length(), v.length()),
                    Mode::Dot => (u.dot(v), threshold[i]),
                    Mode::Direction => (orientation::angle(u, v), threshold[i]),
                };
                op.scalar(left, right, eps[i])
            })))
        }
        _ => Err("expected a float, int, string, vector or rgba field".into()),
    }
}
