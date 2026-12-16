use super::*;

type Callback<'a> = dyn FnMut(&Value, &[f64]) -> Result<Value, String> + 'a;

pub(super) fn check(builtin: &Builtin, actual: &[Type]) -> Result<Type, String> {
    let (arity, result) = callback(builtin.name).expect("sampled graph");
    let has_parameter = builtin
        .parameters
        .iter()
        .zip(actual)
        .any(|(param, ty)| param.name == "parameter" && *ty != Type::Unit);
    let arity = arity + usize::from(has_parameter);
    let num = Type::number();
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
                        .all(|p| p.kind == BindingKind::Let && p.ty.accepts(&num))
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

fn sample_domain(args: &ArgMap, key: &str, ends: [f64; 2]) -> Result<Domain, String> {
    let mut range = domain(args, key, ends)?;
    // The axis step belongs to its ticks. An explicit plot range may set a sampling step.
    if !args.contains_key(key) {
        range.step = None;
    }
    Ok(range)
}

pub(crate) fn sample(
    name: &str,
    args: &ArgMap,
    mut call: impl FnMut(&Value, &[f64]) -> Result<Value, String>,
) -> Result<Value, String> {
    let parameter = Args::new(args).opt_f64("parameter")?;
    let mut call = |function: &Value, input: &[f64]| {
        if let Some(parameter) = parameter {
            let mut values = [0.; 4]; // At most x,y,z plus the animated parameter.
            values[..input.len()].copy_from_slice(input);
            values[input.len()] = parameter;
            call(function, &values[..=input.len()])
        } else {
            call(function, input)
        }
    };
    if spatial::owns(name) {
        return spatial::sample(name, args, call);
    }
    let a = Args::new(args);
    let op = op(name).expect("sampled graph");
    let axes = Axes::read_2d(args)?;
    let function = a.req("function")?;
    let mut evaluate = |input: &[f64]| call(function, input);
    let numeric = |value: Value| math::to_f64(value.number()?.value);
    let fetch = |evaluate: &mut dyn FnMut(&[f64]) -> Result<Value, String>,
                 x|
     -> Result<[f64; 2], String> { Ok([x, numeric(evaluate(&[x])?)?]) };
    let samples = match op {
        Op::Labels
        | Op::GraphPoint
        | Op::GraphCoords
        | Op::VerticalToGraph
        | Op::HorizontalToGraph => vec![fetch(&mut evaluate, a.f64_or("x", 0.)?)?.to_vec()],
        Op::Secant | Op::Tangent | Op::Angle | Op::TangentLine => {
            let x = a.f64_or("x", 0.)?;
            let dx = a.positive_f64("dx", if op == Op::Secant { 0.5 } else { 0.0001 })?;
            let (left, right) = if op == Op::Secant {
                (x, x + dx)
            } else {
                (x - dx / 2., x + dx / 2.)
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
        Op::VerticalLines => sample_domain(args, "x_range", axes.x().domain.ends)?
            .samples(a.usize_in("samples", 1, 512, 11)?)?
            .into_iter()
            .map(|x| Ok(fetch(&mut evaluate, x)?.to_vec()))
            .collect::<Result<Vec<_>, String>>()?,
        Op::DeformGrid | Op::DeformPath => {
            math::projection::Warp::sample(axes.0, a, |point| Ok(evaluate(&point)?.vec2()?.values))?
        }
        Op::Streamlines => {
            let x = sample_domain(args, "x_range", axes.x().domain.ends)?;
            let y = sample_domain(args, "y_range", axes.y().domain.ends)?;
            let xs = x.samples(a.usize_in("samples", 1, 24, 8)?)?;
            let ys = y.samples(a.usize_in("y_samples", 1, 24, 6)?)?;
            let steps = a.usize_in("steps", 1, 256, 48)?;
            if xs.len().saturating_mul(ys.len()).saturating_mul(steps) > 16_384 {
                return Err("streamline resolution exceeds 16384 integration steps".into());
            }
            let step = a.positive_f64("dt", 0.075)?;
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
            let xs = domain(args, "x_range", axes.x().domain.ends)?
                .samples(a.usize_in("samples", 1, 120, default)?)?;
            let ys = domain(args, "y_range", axes.y().domain.ends)?.samples(a.usize_in(
                "y_samples",
                1,
                120,
                default,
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
                coordinates::contour(&xs, &ys, &heights, a.f64_or("level", 0.)?)
                    .into_iter()
                    .map(|[p0, p1]| [p0, p1].concat())
                    .collect()
            } else {
                values
            }
        }
        Op::Area | Op::Riemann => {
            let mut range = domain(args, "x_range", axes.x().domain.ends)?;
            let mut upper = Vec::new();
            let lower = |call: &mut Callback<'_>, x| {
                if let Some(function) = args.get("bounded_function") {
                    numeric(call(function, &[x])?)
                } else {
                    a.f64_or("baseline", axes.y().baseline())
                }
            };
            if op == Op::Riemann {
                range.step = Some(a.positive_f64("dx", range.step.unwrap_or(0.25))?);
            }
            let xs = range.samples(a.usize_in("samples", 1, 4096, 128)?)?;
            if op == Op::Riemann {
                let sample = a.str_or("input_sample_type", "left")?;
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
                sample_domain(args, "x_range", axes.x().domain.ends)?
            };
            let breaks = match a.opt("discontinuities") {
                Some(list) => f64_list(list)?
                    .into_iter()
                    .map(coordinates::sample_fraction)
                    .collect::<Result<Vec<_>, _>>()?,
                None => vec![],
            };
            let mut points = Vec::new();
            let ts = domain.trace(
                a.usize_in("samples", 1, 4096, 128)?,
                a.f64_in("progress", 0., 1., 1.)?,
                a.f64_in("span", 0., 1., 1.)?,
            )?;
            for t in ts {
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
                    coordinates::integral(&mut values, a.f64_or("initial", 0.)?)?;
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
                    .map(|value| Value::approx(value, Unit::Number))
                    .collect::<Result<Vec<_>, String>>()?;
                Ok(Value::List(values.into()))
            })
            .collect::<Result<Vec<_>, String>>()?
            .into(),
    ))
}
