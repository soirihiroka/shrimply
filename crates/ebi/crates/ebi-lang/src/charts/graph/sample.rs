use super::*;
use crate::charts::plots::{integer, numbers, text};

type Callback<'a> = dyn FnMut(&Value, &[f64]) -> Result<Value, String> + 'a;

pub(super) fn check(builtin: &Builtin, actual: &[Type]) -> Result<Type, String> {
    let (arity, result) = op(builtin.name)
        .and_then(Op::callback)
        .or_else(|| spatial::callback(builtin.name))
        .expect("sampled graph");
    let has_parameter = builtin
        .parameters
        .iter()
        .zip(actual)
        .any(|(param, ty)| param.name == "parameter" && *ty != Type::Unit);
    let arity = arity + usize::from(has_parameter);
    for (parameter, actual) in builtin.parameters.iter().zip(actual) {
        if !matches!(parameter.name, "function" | "bounded_function") || *actual == Type::Unit {
            continue;
        }
        let signatures = actual.signatures();
        if signatures.is_empty()
            || !signatures.iter().all(|signature| {
                signature.capabilities.is_pure()
                    && signature.generics.is_empty()
                    && signature.parameters.len() == arity
                    && signature
                        .parameters
                        .iter()
                        .all(|p| p.kind == BindingKind::Let && p.ty.accepts(&NUMBER))
                    && result.accepts(&signature.result)
            })
        {
            return Err(format!(
                "{} requires a pure function taking {arity} Number argument(s) and returning {result}",
                parameter.name
            ));
        }
    }
    Ok(builtin.result.clone())
}

pub(crate) fn sample(
    name: &str,
    args: &Values,
    mut call: impl FnMut(&Value, &[f64]) -> Result<Value, String>,
) -> Result<Value, String> {
    if spatial::owns(name) {
        return spatial::sample(name, args, call);
    }
    let op = op(name).expect("sampled graph");
    let axes = Coordinates::read(args)?;
    let function = required(args, "function")?;
    let parameter = args
        .get("parameter")
        .map(|value| math::to_f64(value.number()?.value))
        .transpose()?;
    let mut evaluate = |input: &[f64]| match parameter {
        Some(parameter) => call(function, &[input[0], parameter]),
        None => call(function, input),
    };
    let numeric = |value: Value| math::to_f64(value.number()?.value);
    let fetch = |evaluate: &mut dyn FnMut(&[f64]) -> Result<Value, String>,
                 x|
     -> Result<[f64; 2], String> { Ok([x, numeric(evaluate(&[x])?)?]) };
    let samples = match op {
        Op::Labels
        | Op::GraphPoint
        | Op::GraphCoords
        | Op::VerticalToGraph
        | Op::HorizontalToGraph => {
            vec![fetch(&mut evaluate, num(args, "x", 0.)?)?.to_vec()]
        }
        Op::Secant | Op::Tangent | Op::Angle | Op::TangentLine => {
            let x = num(args, "x", 0.)?;
            let dx = positive(
                num(args, "dx", if op == Op::Secant { 0.5 } else { 0.0001 })?,
                "dx",
            )?;
            let left = if op == Op::Secant { x } else { x - dx / 2. };
            let right = if op == Op::Secant {
                x + dx
            } else {
                x + dx / 2.
            };
            if left >= right {
                return Err("dx is too small for x".into());
            }
            let mut points = vec![
                fetch(&mut evaluate, left)?.to_vec(),
                fetch(&mut evaluate, right)?.to_vec(),
            ];
            if op == Op::TangentLine {
                points.push(fetch(&mut evaluate, x)?.to_vec());
            }
            points
        }
        Op::VerticalLines => {
            let mut range = domain(args, "x_range", axes.x.domain.ends)?;
            if !args.contains_key("x_range") {
                range.step = None;
            }
            range
                .samples(integer(args, "samples", 11, 512)?)?
                .into_iter()
                .map(|x| Ok(fetch(&mut evaluate, x)?.to_vec()))
                .collect::<Result<Vec<_>, String>>()?
        }
        Op::Streamlines => {
            let mut x = domain(args, "x_range", axes.x.domain.ends)?;
            let mut y = domain(args, "y_range", axes.y.domain.ends)?;
            if !args.contains_key("x_range") {
                x.step = None;
            }
            if !args.contains_key("y_range") {
                y.step = None;
            }
            let xs = x.samples(integer(args, "samples", 8, 24)?)?;
            let ys = y.samples(integer(args, "y_samples", 6, 24)?)?;
            let steps = integer(args, "steps", 48, 256)?;
            if xs.len().saturating_mul(ys.len()).saturating_mul(steps) > 16_384 {
                return Err("streamline resolution exceeds 16384 integration steps".into());
            }
            let step = positive(num(args, "dt", 0.075)?, "dt")?;
            let seeds = ys
                .into_iter()
                .flat_map(|y| xs.iter().copied().map(move |x| [x, y]));
            coordinates::streamlines(seeds, [x.ends, y.ends], step, steps, |point| {
                Ok(evaluate(&point)?.vec2()?.values)
            })?
            .into_iter()
            .enumerate()
            .flat_map(|(i, path)| path.into_iter().map(move |[x, y]| vec![i as f64, x, y]))
            .collect()
        }
        Op::Implicit | Op::Field => {
            let default = if op == Op::Implicit { 36 } else { 10 };
            let xs = domain(args, "x_range", axes.x.domain.ends)?
                .samples(integer(args, "samples", default, 120)?)?;
            let ys = domain(args, "y_range", axes.y.domain.ends)?.samples(integer(
                args,
                "y_samples",
                default,
                120,
            )?)?;
            if xs.len().saturating_mul(ys.len()) > 16_384 {
                return Err("plot grid exceeds 16,384 samples; reduce its resolution".into());
            }
            let mut values = Vec::with_capacity(xs.len() * ys.len());
            for &y in &ys {
                for &x in &xs {
                    let value = evaluate(&[x, y])?;
                    if op == Op::Implicit {
                        values.push(vec![numeric(value)?]);
                    } else {
                        let [u, v] = value.vec2()?.values;
                        values.push(vec![x, y, u, v]);
                    }
                }
            }
            if op == Op::Implicit {
                let heights = values.into_iter().map(|v| v[0]).collect::<Vec<_>>();
                let level = num(args, "level", 0.)?;
                coordinates::contour(&xs, &ys, &heights, level)
                    .into_iter()
                    .map(|[a, b]| [a, b].concat())
                    .collect()
            } else {
                values
            }
        }
        Op::Area | Op::Riemann => {
            let mut range = domain(args, "x_range", axes.x.domain.ends)?;
            let mut upper = Vec::new();
            let lower = |call: &mut Callback<'_>, x| {
                if let Some(function) = args.get("bounded_function") {
                    numeric(call(function, &[x])?)
                } else {
                    num(args, "baseline", axes.y.baseline())
                }
            };
            if op == Op::Riemann {
                range.step = Some(positive(
                    num(args, "dx", range.step.unwrap_or(0.25))?,
                    "dx",
                )?);
            }
            let xs = range.samples(integer(args, "samples", 128, 4096)?)?;
            if op == Op::Riemann {
                let sample = text(args, "input_sample_type", "left")?;
                for edge in xs.windows(2) {
                    let x = match sample {
                        "right" => edge[1],
                        "center" => edge[0] / 2. + edge[1] / 2.,
                        _ => edge[0],
                    };
                    let y = numeric(call(function, &[x])?)?;
                    upper.push(vec![edge[0], edge[1], y, lower(&mut call, x)?]);
                }
            } else {
                for x in xs {
                    let y = numeric(call(function, &[x])?)?;
                    upper.push(vec![x, y, lower(&mut call, x)?]);
                }
            }
            upper
        }
        _ => {
            let domain = if matches!(op, Op::Parametric | Op::Polar) {
                domain(args, "t_range", [0., std::f64::consts::TAU])?
            } else {
                let mut domain = domain(args, "x_range", axes.x.domain.ends)?;
                // The axis step belongs to its ticks. An explicit plot range may set a sampling step.
                if !args.contains_key("x_range") {
                    domain.step = None;
                }
                domain
            };
            let breaks = if args.contains_key("discontinuities") {
                numbers(args, "discontinuities")?
                    .into_iter()
                    .map(coordinates::sample_fraction)
                    .collect::<Result<Vec<_>, _>>()?
            } else {
                vec![]
            };
            let mut points = Vec::new();
            for t in domain.samples(integer(args, "samples", 128, 4096)?)? {
                if !breaks.is_empty() && breaks.contains(&coordinates::sample_fraction(t)?) {
                    continue;
                }
                let value = evaluate(&[t])?;
                let point = match op {
                    Op::Parametric => value.vec2()?.values,
                    Op::Polar => coordinates::polar(numeric(value)?, t),
                    _ => [t, numeric(value)?],
                };
                points.push((t, point));
            }
            if op == Op::Derivative || op == Op::Integral {
                let mut values: Vec<_> = points.iter().map(|(_, point)| *point).collect();
                if op == Op::Derivative {
                    coordinates::derivative(&mut values)?;
                } else {
                    coordinates::integral(&mut values, num(args, "initial", 0.)?)?;
                }
                return pack(values.into_iter().map(Vec::from));
            }
            points
                .into_iter()
                .map(|(t, [x, y])| vec![x, y, t])
                .collect()
        }
    };
    pack(samples)
}

fn pack(rows: impl IntoIterator<Item = Vec<f64>>) -> Result<Value, String> {
    Ok(Value::List(
        rows.into_iter()
            .map(|row| {
                let values = row
                    .into_iter()
                    .map(|value| {
                        Ok(Value::Number(Number {
                            value: math::functions::approximate(value)?,
                            unit: Unit::Number,
                        }))
                    })
                    .collect::<Result<Vec<_>, String>>()?;
                Ok(Value::List(values.into()))
            })
            .collect::<Result<Vec<_>, String>>()?
            .into(),
    ))
}
