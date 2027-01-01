//! Scalar field operations share their component rules with vector math.
use super::*;

define_string_enum! {
    #[derive(Clone, Copy)]
    pub enum Mode ("math operation") {
        Add => "add", Subtract => "subtract", Multiply => "multiply", Divide => "divide",
        MultiplyAdd => "multiply_add", Power => "power", Logarithm => "logarithm",
        Sqrt => "sqrt", InverseSqrt => "inverse_sqrt", Absolute => "absolute",
        Exponent => "exponent", Minimum => "minimum", Maximum => "maximum",
        LessThan => "less_than", GreaterThan => "greater_than", Sign => "sign",
        Compare => "compare", SmoothMin => "smooth_min", SmoothMax => "smooth_max",
        Round => "round", Floor => "floor", Ceil => "ceil", Trunc => "trunc",
        Fract => "fract", Modulo => "modulo", FlooredModulo => "floored_modulo",
        Wrap => "wrap", Snap => "snap", PingPong => "pingpong",
        Sine => "sine", Cosine => "cosine", Tangent => "tangent", ArcSine => "arcsine",
        ArcCosine => "arccosine", ArcTangent => "arctangent", ArcTan2 => "arctan2",
        Sinh => "sinh", Cosh => "cosh", Tanh => "tanh", Radians => "radians", Degrees => "degrees",
    }
}

define_string_enum! {
    #[derive(Clone, Copy)]
    pub enum Rounding ("rounding mode") {
        Round => "round", Floor => "floor", Ceiling => "ceiling", Truncate => "truncate",
    }
}

define_string_enum! {
    #[derive(Clone, Copy)]
    pub enum Bounds ("clamp mode") {
        MinMax => "minmax", Range => "range",
    }
}

pub(super) fn signature(op: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    let mode = match op {
        Op::Math => Mode::ty(),
        Op::Clamp => Bounds::ty(),
        Op::FloatToInt => Rounding::ty(),
        _ => unreachable!(),
    };
    let mut args = vec![
        ("operation", mode, false),
        ("a", strands::field_type(NUM), false),
    ];
    if op != Op::FloatToInt {
        args.extend(["b", "c"].map(|name| (name, strands::field_type(NUM), false)));
    }
    if op == Op::Math {
        args.push(("clamp", Type::Bool, false));
    }
    (args, Type::list(NUM))
}

impl Mode {
    pub(super) fn apply(self, a: f32, b: f32, c: f32) -> f32 {
        use Mode::*;
        match self {
            Add => a + b,
            Subtract => a - b,
            Multiply => a * b,
            Divide | Modulo | FlooredModulo | Snap | PingPong if b == 0. => 0.,
            Divide => a / b,
            MultiplyAdd => a * b + c,
            Power if a < 0. && b.fract() != 0. => 0.,
            Power => a.powf(b),
            Logarithm if a <= 0. || b <= 0. || b == 1. => 0.,
            Logarithm => a.log(b),
            Sqrt => a.max(0.).sqrt(),
            InverseSqrt if a <= 0. => 0.,
            InverseSqrt => a.sqrt().recip(),
            Absolute => a.abs(),
            Exponent => a.exp(),
            Minimum => a.min(b),
            Maximum => a.max(b),
            LessThan => f32::from(a < b),
            GreaterThan => f32::from(a > b),
            Sign if a == 0. => 0.,
            Sign => a.signum(),
            Compare => f32::from((a - b).abs() <= c.max(f32::EPSILON)),
            SmoothMin | SmoothMax => {
                // A cubic correction vanishes with two continuous derivatives
                // at the edge of the smoothing interval.
                let delta = (a - b).abs();
                let bias = if c > delta {
                    let t = (c - delta) / c;
                    t * t * t * c / 6.
                } else {
                    0.
                };
                if matches!(self, SmoothMin) {
                    a.min(b) - bias
                } else {
                    a.max(b) + bias
                }
            }
            // Math ties go toward positive infinity. Float to Integer
            // uses a different rounding rule for negative halves.
            Round => (a + 0.5).floor(),
            Floor => a.floor(),
            Ceil => a.ceil(),
            Trunc => a.trunc(),
            Fract => a - a.floor(),
            Modulo => a % b,
            FlooredModulo => a - (a / b).floor() * b,
            Wrap if b == c => c,
            Wrap => a - ((a - c) / (b - c)).floor() * (b - c),
            Snap => (a / b).floor() * b,
            PingPong => {
                let phase = (a - b) / (2. * b);
                ((phase - phase.floor()) * (2. * b) - b).abs()
            }
            Sine => a.sin(),
            Cosine => a.cos(),
            Tangent => a.tan(),
            ArcSine => a.clamp(-1., 1.).asin(),
            ArcCosine => a.clamp(-1., 1.).acos(),
            ArcTangent => a.atan(),
            ArcTan2 => a.atan2(b),
            Sinh => a.sinh(),
            Cosh => a.cosh(),
            Tanh => a.tanh(),
            Radians => a.to_radians(),
            Degrees => a.to_degrees(),
        }
    }
}

pub(super) fn number(v: f32) -> Result<Value, String> {
    super::super::from_visual_f64(v.into()).map(Value::scalar)
}

pub(super) fn evaluate(
    op: Op,
    args: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let n = sockets::count(args, &["a", "b", "c"], &[])?;
    reserve(NativeCost {
        work: 32 * n,
        bytes: 4 * size_of::<f32>() * n,
        ..point_cost(n)
    })?;
    let field = |name, default| texture::field(&args, name, n, default);
    let inputs =
        |a, b, c| -> Result<_, String> { Ok([field("a", a)?, field("b", b)?, field("c", c)?]) };
    let mut output = Vec::with_capacity(n);
    match op {
        Op::FloatToInt => {
            let mode = Rounding::parse(args.str_or("operation", "round")?)?;
            for a in field("a", 0.)? {
                let x = match mode {
                    Rounding::Round => a.round(),
                    Rounding::Floor => a.floor(),
                    Rounding::Ceiling => a.ceil(),
                    Rounding::Truncate => a.trunc(),
                };
                // Blender 5.3 returns the signed minimum for out-of-range conversions.
                output.push(Value::scalar(i64::from(
                    i32::try_from(x as i64).unwrap_or(i32::MIN),
                )));
            }
        }
        Op::Math => {
            let mode = Mode::parse(args.str_or("operation", "add")?)?;
            let clamp = args.bool_or("clamp", false)?;
            let [a, b, c] = inputs(0.5, 0.5, 0.5)?;
            for i in 0..n {
                let v = mode.apply(a[i], b[i], c[i]);
                output.push(number(if clamp { v.clamp(0., 1.) } else { v })?);
            }
        }
        Op::Clamp => {
            let mode = Bounds::parse(args.str_or("operation", "minmax")?)?;
            let [a, b, c] = inputs(1., 0., 1.)?;
            for i in 0..n {
                let (min, max) = (b[i], c[i]);
                output.push(number(match mode {
                    Bounds::MinMax => a[i].max(min).min(max),
                    Bounds::Range => a[i].clamp(min.min(max), min.max(max)),
                })?);
            }
        }
        _ => unreachable!(),
    }
    Ok(Value::List(crate::List::typed(NUM, output)))
}
