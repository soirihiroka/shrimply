//! Row-wise logic and signed 32-bit arithmetic with constant input broadcasting.
use super::*;
use crate::List;

define_string_enum! {
    #[derive(Clone, Copy)]
    pub enum Boolean ("Boolean operation") {
        And => "and", Or => "or", Not => "not", Nand => "nand", Nor => "nor",
        Xnor => "xnor", Xor => "xor", Imply => "imply", Nimply => "nimply",
    }
}

define_string_enum! {
    #[derive(Clone, Copy, PartialEq, Eq)]
    pub enum Bit ("bit operation") {
        And => "and", Or => "or", Xor => "xor", Not => "not", Shift => "shift", Rotate => "rotate",
    }
}

define_string_enum! {
    #[derive(Clone, Copy, PartialEq, Eq)]
    pub enum Integer ("integer operation") {
        Add => "add", Subtract => "subtract", Multiply => "multiply", Divide => "divide",
        MultiplyAdd => "multiply_add", Absolute => "absolute", Negate => "negate",
        Power => "power", Minimum => "minimum", Maximum => "maximum", Sign => "sign",
        DivideRound => "divide_round", DivideFloor => "divide_floor", DivideCeil => "divide_ceil",
        FlooredModulo => "floored_modulo", Modulo => "modulo", Gcd => "gcd", Lcm => "lcm",
    }
}

pub(super) fn signature(op: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    let (mode, item) = match op {
        Op::BooleanMath => (Boolean::ty(), Type::Bool),
        Op::BitMathField => (Bit::ty(), NUM),
        Op::IntegerMath => (Integer::ty(), NUM),
        _ => unreachable!(),
    };
    let input = strands::field_type(item.clone());
    let mut args = vec![
        ("operation", mode, false),
        ("a", input.clone(), false),
        ("b", input.clone(), false),
    ];
    if op == Op::IntegerMath {
        args.push(("c", input, false));
    }
    (args, Type::list(item))
}

impl Bit {
    fn apply(self, x: i32, y: i32) -> i32 {
        match self {
            Self::And => x & y,
            Self::Or => x | y,
            Self::Xor => x ^ y,
            Self::Not => !x,
            Self::Rotate => x.rotate_left(y as u32),
            Self::Shift if y < 0 => (x as u32).checked_shr(y.unsigned_abs()).unwrap_or(0) as i32,
            Self::Shift => x.checked_shl(y as u32).unwrap_or(0),
        }
    }
}

pub(super) fn scalar_bit(a: Args<'_>) -> Result<Value, String> {
    let mode = Bit::parse(a.str("operation")?)?;
    let x = elements::signed(a.req("a")?)?;
    let shifted = matches!(mode, Bit::Rotate | Bit::Shift);
    if a.get("b").is_some() != matches!(mode, Bit::And | Bit::Or | Bit::Xor)
        || a.get("shift").is_some() != shifted
    {
        return Err("expected b for and/or/xor, shift for rotate/shift, or neither for not".into());
    }
    let y = a
        .get(if shifted { "shift" } else { "b" })
        .map(elements::signed)
        .transpose()?
        .unwrap_or(0);
    // The original scalar bit_math uses arithmetic right shift. Geometry
    // fields use logical right shift, filling high bits with zero.
    let result = if mode == Bit::Shift && y < 0 {
        x >> y.unsigned_abs().min(31)
    } else {
        mode.apply(x, y)
    };
    Ok(Value::scalar(i64::from(result)))
}

impl Integer {
    fn apply(self, x: i32, y: i32, z: i32) -> i32 {
        match self {
            Self::Add => x.wrapping_add(y),
            Self::Subtract => x.wrapping_sub(y),
            Self::Multiply => x.wrapping_mul(y),
            Self::MultiplyAdd => x.wrapping_mul(y).wrapping_add(z),
            Self::Absolute => x.wrapping_abs(),
            Self::Negate => x.wrapping_neg(),
            Self::Power if y < 0 && x.unsigned_abs() != 1 => 0,
            Self::Power => x.wrapping_pow(y as u32),
            Self::Minimum => x.min(y),
            Self::Maximum => x.max(y),
            Self::Sign => x.signum(),
            Self::Gcd | Self::Lcm => {
                let (a, b) = (x.unsigned_abs(), y.unsigned_abs());
                let (mut gcd, mut rem) = (a, b);
                while rem != 0 {
                    (gcd, rem) = (rem, gcd % rem);
                }
                if self == Self::Gcd || gcd == 0 {
                    gcd as i32
                } else {
                    (a / gcd).wrapping_mul(b) as i32
                }
            }
            _ if y == 0 => 0,
            Self::Divide => x.wrapping_div(y),
            // Doubling in the socket's width matters near the 32-bit limits.
            // Halfway values round away from zero for either divisor sign.
            Self::DivideRound => {
                let bias = if (x ^ y) < 0 { y.wrapping_neg() } else { y };
                x.wrapping_mul(2)
                    .wrapping_add(bias)
                    .checked_div(y.wrapping_mul(2))
                    .unwrap_or(0)
            }
            Self::DivideFloor | Self::DivideCeil => {
                let q = x.wrapping_div(y);
                let down = (x ^ y) < 0;
                if x.wrapping_rem(y) != 0 && down == (self == Self::DivideFloor) {
                    if down { q - 1 } else { q + 1 }
                } else {
                    q
                }
            }
            Self::Modulo => x.wrapping_rem(y),
            Self::FlooredModulo => x.wrapping_rem(y).wrapping_add(y).wrapping_rem(y),
        }
    }
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let name = a.str_or(
        "operation",
        if op == Op::IntegerMath { "add" } else { "and" },
    )?;
    if matches!(name, "not" | "absolute" | "negate" | "sign") && a.get("b").is_some() {
        return Err(format!("{name} takes only a"));
    }
    if name != "multiply_add" && a.get("c").is_some() {
        return Err("c requires multiply_add".into());
    }
    let n = sockets::count(a, &["a", "b", "c"], &[])?;
    reserve(NativeCost {
        work: n * 64,
        bytes: n * 3 * size_of::<i32>(),
        ..point_cost(n)
    })?;
    if op == Op::BooleanMath {
        let mode = Boolean::parse(name)?;
        let left = topology::bool_field(a, "a", n, false)?;
        let right = topology::bool_field(a, "b", n, false)?;
        return Ok(topology::flags(left.into_iter().zip(right).map(
            |(x, y)| match mode {
                Boolean::And => x && y,
                Boolean::Or => x || y,
                Boolean::Not => !x,
                Boolean::Nand => !(x && y),
                Boolean::Nor => !(x || y),
                Boolean::Xnor => x == y,
                Boolean::Xor => x != y,
                Boolean::Imply => !x || y,
                Boolean::Nimply => x && !y,
            },
        )));
    }
    let field = |key: &'static str| strands::profile_field(a, (n, n), key, 0, elements::signed);
    let x = field("a")?;
    let y = field("b")?;
    let scalar = |v: i32| Value::scalar(i64::from(v));
    let values = if op == Op::BitMathField {
        let mode = Bit::parse(name)?;
        (0..n)
            .map(|i| scalar(mode.apply(x(i, i), y(i, i))))
            .collect()
    } else {
        let mode = Integer::parse(name)?;
        let z = field("c")?;
        (0..n)
            .map(|i| scalar(mode.apply(x(i, i), y(i, i), z(i, i))))
            .collect()
    };
    Ok(Value::List(List::typed(NUM, values)))
}
