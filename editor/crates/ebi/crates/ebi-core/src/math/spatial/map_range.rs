//! Map each component independently, allowing either interval to run backwards.
use super::*;

define_string_enum! {
    #[derive(Clone, Copy, PartialEq, Eq)]
    pub enum Mode ("map range interpolation") {
        Linear => "linear", Stepped => "stepped", Smooth => "smoothstep", Smoother => "smootherstep",
    }
}

pub(super) fn signature(op: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    let (input, item) = if op == Op::VectorMapRange {
        ("vectors", Type::vec(NUM, 3))
    } else {
        ("values", NUM)
    };
    let values = Type::list(item.clone());
    let pair = Type::vec(item.clone(), 2);
    let mut args = vec![
        (input, values.clone(), true),
        ("source", pair.clone(), false),
        ("target", pair, false),
        ("clamp", Type::Bool, false),
        ("interpolation", Mode::ty(), false),
    ];
    let socket = strands::field_type(item);
    args.extend(
        ["from_min", "from_max", "to_min", "to_max", "steps"].map(|k| (k, socket.clone(), false)),
    );
    (args, values)
}

fn factor(mode: Mode, value: f64, lo: f64, hi: f64, steps: f64) -> f64 {
    if lo == hi {
        return 0.;
    }
    if mode == Mode::Stepped {
        // Preserve single-precision bin boundaries, including on reversed
        // intervals. The unclamped final bin may extend beyond the target.
        let (lo, hi, n) = (lo as f32, hi as f32, steps as f32);
        if n == 0. || lo == hi {
            return 0.;
        }
        let t = (value as f32 - lo) / (hi - lo);
        return f64::from((t * (n + 1.)).floor() / n);
    }
    let t = (value - lo) / (hi - lo);
    match mode {
        Mode::Linear => t,
        Mode::Smooth => f64::from(texture::smooth(t as f32)),
        Mode::Smoother => {
            let t = t.clamp(0., 1.);
            t * t * t * (t * (6. * t - 15.) + 10.)
        }
        Mode::Stepped => unreachable!(),
    }
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let vector = op == Op::VectorMapRange;
    let input = a.list(if vector { "vectors" } else { "values" })?;
    let n = input.len();
    if n > MAX_POINTS {
        return Err("map range exceeds point limit".into());
    }
    let mode = Mode::parse(a.str_or("interpolation", "linear")?)?;
    let clamp = a.bool_or("clamp", true)?;
    if mode != Mode::Stepped && a.opt("steps").is_some() {
        return Err("steps requires stepped interpolation".into());
    }
    reserve(NativeCost {
        work: n * if vector { 96 } else { 32 },
        ..point_cost(n)
    })?;
    let read = move |v: &Value| {
        if vector {
            read_vector::<3>(v, Unit::Number)
        } else {
            Ok([guides::scalar(v)?; 3])
        }
    };
    // A numeric triple is one vector socket. Nested triples are a field.
    // Borrow field columns so constant bounds need no per-row allocation.
    let socket = |name: &str, default: [f64; 3]| -> Result<_, String> {
        let (constant, rows) = match a.opt(name) {
            Some(Value::List(list))
                if !vector || list.values.front().is_none_or(|v| v.number().is_err()) =>
            {
                (default, guides::column(a, name, n)?)
            }
            Some(v) => (read(v)?, None),
            None => (default, None),
        };
        Ok(move |i: usize| rows.map_or(Ok(constant), |values| read(&values[i])))
    };
    let range = |key: &str, low: &str, high: &str| -> Result<_, String> {
        let (lo, hi) = if let Some(pair) = a.opt_list(key)? {
            if a.opt(low).is_some() || a.opt(high).is_some() {
                return Err(format!("choose {key} or its separate bounds"));
            }
            if pair.len() != 2 {
                return Err(format!("expected two {key} bounds"));
            }
            (read(&pair[0])?, read(&pair[1])?)
        } else {
            ([0.; 3], [1.; 3])
        };
        Ok((socket(low, lo)?, socket(high, hi)?))
    };
    let (from_min, from_max) = range("source", "from_min", "from_max")?;
    let (to_min, to_max) = range("target", "to_min", "to_max")?;
    let steps = socket("steps", [4.; 3])?;
    let mut output = Vec::with_capacity(n);
    for (i, row) in input.iter().enumerate() {
        let values = read(row)?;
        let (lo, hi, steps) = (from_min(i)?, from_max(i)?, steps(i)?);
        let (start, end) = (to_min(i)?, to_max(i)?);
        let channel = |k: usize| {
            let t = factor(mode, values[k], lo[k], hi[k], steps[k]);
            let t = if clamp { t.clamp(0., 1.) } else { t };
            start[k] + (end[k] - start[k]) * t
        };
        output.push(if vector {
            numbers((0..3).map(channel), Unit::Number)?
        } else {
            Value::scalar(super::super::from_visual_f64(channel(0))?)
        });
    }
    Ok(Value::List(crate::List::typed(
        if vector { Type::vec(NUM, 3) } else { NUM },
        output,
    )))
}
