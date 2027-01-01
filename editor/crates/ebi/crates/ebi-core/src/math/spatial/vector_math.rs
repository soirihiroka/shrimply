//! Numeric XYZ fields. The operation literal fixes the output socket's type.
use super::{numeric::Mode, *};
use panko::Vec3;
use std::collections::BTreeMap;

#[derive(Clone, Copy)]
enum Operation {
    Channels(Mode),
    Cross,
    Project,
    Reflect,
    Refract,
    FaceForward,
    Dot,
    Distance,
    Length,
    Scale,
    Normalize,
}

impl Operation {
    const fn channels(mode: Mode) -> (&'static str, Self) {
        (mode.name(), Self::Channels(mode))
    }

    const MODES: &[(&'static str, Self)] = &[
        Self::channels(Mode::Add),
        Self::channels(Mode::Subtract),
        Self::channels(Mode::Multiply),
        Self::channels(Mode::Divide),
        Self::channels(Mode::MultiplyAdd),
        ("cross_product", Self::Cross),
        ("project", Self::Project),
        ("reflect", Self::Reflect),
        ("refract", Self::Refract),
        ("faceforward", Self::FaceForward),
        ("dot_product", Self::Dot),
        ("distance", Self::Distance),
        ("length", Self::Length),
        ("scale", Self::Scale),
        ("normalize", Self::Normalize),
        Self::channels(Mode::Absolute),
        Self::channels(Mode::Power),
        Self::channels(Mode::Sign),
        Self::channels(Mode::Minimum),
        Self::channels(Mode::Maximum),
        Self::channels(Mode::Round),
        Self::channels(Mode::Floor),
        Self::channels(Mode::Ceil),
        ("fraction", Self::Channels(Mode::Fract)),
        Self::channels(Mode::Modulo),
        Self::channels(Mode::Wrap),
        Self::channels(Mode::Snap),
        Self::channels(Mode::Sine),
        Self::channels(Mode::Cosine),
        Self::channels(Mode::Tangent),
    ];

    fn parse(name: &str) -> Result<Self, String> {
        Self::MODES
            .iter()
            .find_map(|&(key, mode)| (key == name).then_some(mode))
            .ok_or_else(|| format!("unknown vector math operation {name:?}"))
    }

    fn item(self) -> Type {
        match self {
            Self::Dot | Self::Distance | Self::Length => NUM,
            _ => Type::vec(NUM, 3),
        }
    }

    fn apply(self, a: Vec3, b: Vec3, c: Vec3, scale: f32) -> Result<Value, String> {
        // Geometry Nodes treats subnormal squared lengths as zero.
        let normal = |v: Vec3| {
            let len2 = v.length_squared();
            if len2 < f32::MIN_POSITIVE {
                Vec3::ZERO
            } else {
                v / len2.sqrt()
            }
        };
        let v = match self {
            Self::Dot => return numeric::number(a.dot(b)),
            Self::Distance => return numeric::number(a.distance(b)),
            Self::Length => return numeric::number(a.length()),
            Self::Channels(mode) => {
                Vec3::from_array(std::array::from_fn(|i| mode.apply(a[i], b[i], c[i])))
            }
            Self::Cross => a.cross(b),
            Self::Project => {
                let denom = b.length_squared();
                if denom == 0. {
                    Vec3::ZERO
                } else {
                    b * (a.dot(b) / denom)
                }
            }
            Self::Reflect => {
                let n = normal(b);
                a - n * (2. * a.dot(n))
            }
            Self::Refract => {
                let n = normal(b);
                let dot = a.dot(n);
                let d = 1. - scale * scale * (1. - dot * dot);
                if d < 0. {
                    Vec3::ZERO
                } else {
                    a * scale - n * (scale * dot + d.sqrt())
                }
            }
            Self::FaceForward => {
                if b.dot(c) < 0. {
                    a
                } else {
                    -a
                }
            }
            Self::Scale => a * scale,
            Self::Normalize => normal(a),
        };
        numbers(v.to_array().map(f64::from), Unit::Number)
    }
}

const AXES: [&str; 3] = ["x", "y", "z"];
const OPERANDS: [&str; 3] = ["a", "b", "c"];

pub(super) fn signature(op: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    let vector = strands::field_type(Type::vec(NUM, 3));
    let scalar = strands::field_type(NUM);
    match op {
        Op::VectorMath => {
            let mut inputs = Vec::from(OPERANDS.map(|key| (key, vector.clone(), false)));
            inputs.push(("scale", scalar, false));
            inputs.push((
                "operation",
                Type::string_choices(Operation::MODES.iter().map(|(k, _)| *k)),
                false,
            ));
            (inputs, Type::Unknown)
        }
        Op::GetVectorComponent | Op::SeparateXYZ | Op::CombineXYZ => {
            let units = [NUM, LEN, Type::angle()];
            let mut args = vec![("unit", Type::union_of(units.clone()), false)];
            if op == Op::CombineXYZ {
                args.extend(AXES.map(|k| (k, scalar.clone(), false)));
                return (args, Type::Unknown);
            }
            let fields = Type::union_of(units.map(|ty| strands::field_type(Type::vec(ty, 3))));
            args.push(("vectors", fields, true));
            let result = if op == Op::GetVectorComponent {
                args.push(("index", scalar, false));
                Type::list(NUM)
            } else {
                Type::record(AXES.map(|k| (k, Type::list(NUM))))
            };
            (args, result)
        }
        _ => unreachable!(),
    }
}

pub(super) fn checked_result(
    op: Op,
    args: &BTreeMap<String, Type>,
    result: Type,
) -> Result<Type, String> {
    if op != Op::VectorMath {
        let unit = args
            .get("unit")
            .and_then(Type::numeric_unit)
            .unwrap_or(Unit::Number);
        if op == Op::CombineXYZ {
            return Ok(points_type(3, unit));
        }
        if !strands::field_type(Type::vec(Type::num(unit), 3)).accepts(&args["vectors"]) {
            return Err("vector components must match the supplied unit".into());
        }
        return Ok(result);
    }
    let mode = match args.get("operation") {
        Some(Type::StringLiteral(key)) => Operation::parse(key)?,
        None => Operation::parse("add")?,
        _ => return Err("vector math operation must be a literal".into()),
    };
    Ok(Type::list(mode.item()))
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let n = match op {
        Op::VectorMath => sockets::count(a, &["scale"], &OPERANDS)?,
        Op::CombineXYZ => sockets::count(a, &AXES, &[])?,
        Op::GetVectorComponent | Op::SeparateXYZ => sockets::count(a, &["index"], &["vectors"])?,
        _ => unreachable!(),
    };
    reserve(NativeCost {
        work: n * 64,
        bytes: n * (3 * size_of::<Vec3>() + size_of::<f32>()),
        ..point_cost(n)
    })?;
    let (unit, scale) = match a.opt_number("unit")? {
        None => (Unit::Number, 1.),
        Some(v) => {
            let scale = super::super::to_f64(v.value)?;
            if scale <= 0. || !scale.is_finite() {
                return Err("expected a positive, finite component unit".into());
            }
            (v.unit, scale)
        }
    };
    let vector = |key: &str| sockets::xyz(a, key, n, [0.; 3], unit, scale);
    match op {
        Op::VectorMath => {
            let mode = Operation::parse(a.str_or("operation", "add")?)?;
            let [x, y, z] = OPERANDS.map(vector);
            let (x, y, z) = (x?, y?, z?);
            let scale = texture::field(&a, "scale", n, 1.)?;
            let values = (0..n)
                .map(|i| mode.apply(x[i].into(), y[i].into(), z[i].into(), scale[i]))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(Value::List(crate::List::typed(mode.item(), values)))
        }
        Op::CombineXYZ => {
            let [x, y, z] = AXES.map(|key| texture::field(&a, key, n, 0.));
            let (x, y, z) = (x?, y?, z?);
            sockets::vectors(
                (0..n).map(|i| [x[i], y[i], z[i]].map(|v| f64::from(v) * scale)),
                unit,
            )
        }
        Op::SeparateXYZ => {
            let rows = vector("vectors")?;
            sockets::components(&AXES, rows.iter().map(|row| row.map(f64::from)))
        }
        Op::GetVectorComponent => {
            let rows = vector("vectors")?;
            let index = strands::profile_field(a, (n, n), "index", 0, elements::signed)?;
            numbers(
                rows.iter()
                    .enumerate()
                    .map(|(i, row)| f64::from(*row.get(index(i, i) as usize).unwrap_or(&0.))),
                Unit::Number,
            )
        }
        _ => unreachable!(),
    }
}
