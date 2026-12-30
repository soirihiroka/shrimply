//! Piecewise splines retain editable controls alongside a sampled polyline.
use super::*;

pub(super) fn signature(op: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    let points = points_type(3, Unit::Length);
    let radii = Type::list(LEN);
    let tilts = Type::list(Type::angle());
    let controls = [
        ("controls", points.clone()),
        ("left", points.clone()),
        ("right", points.clone()),
        ("left_types", Type::list(Type::String)),
        ("right_types", Type::list(Type::String)),
        ("radii", radii.clone()),
        ("order", NUM),
        ("knot_mode", Type::String),
        ("knots", Type::list(NUM)),
        ("weights", Type::list(NUM)),
        ("tilts", tilts.clone()),
        ("kind", Type::String),
        ("cyclic", Type::Bool),
        ("resolution", NUM),
    ];
    let spline = Type::record(controls.clone().into_iter().chain([
        ("points", points),
        ("sample_radii", radii),
        ("sample_tilts", tilts),
    ]));
    let mut params = Vec::new();
    if op != Op::Spline {
        params.push(("spline", spline.clone(), true));
        if op == Op::HandleSelection {
            params.extend([("kind", Type::String, true), ("side", Type::String, false)]);
            return (params, Type::list(Type::Bool));
        }
        params.push(("selection", Type::list(Type::Bool), false));
    }
    params.extend(controls.map(|(key, ty)| (key, ty, key == "controls" && op == Op::Spline)));
    (params, spline)
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let source = if op == Op::Spline {
        a
    } else {
        Args::new(a.fields("spline")?)
    };
    let controls = read_points::<3>(source.req("controls")?, Unit::Length)?;
    let n = controls.len();
    let cyclic = a.bool_or("cyclic", source.bool_or("cyclic", false)?)?;
    let kind = a.str_or("kind", source.str_or("kind", "bezier")?)?;
    if n == 0 {
        return Err("expected at least one spline control".into());
    }
    let valid_handle = |s: &str| matches!(s, "vector" | "auto" | "aligned" | "free");
    if op == Op::HandleSelection {
        let side = a.str_or("side", "either")?;
        if !valid_handle(kind) || !matches!(side, "left" | "right" | "either" | "both") {
            return Err("invalid handle type or side".into());
        }
        let (left, right) = (source.list("left_types")?, source.list("right_types")?);
        if left.len() != n || right.len() != n {
            return Err("handle types must match controls".into());
        }
        reserve(point_cost(n))?;
        let mut result = Vec::with_capacity(n);
        for i in 0..n {
            let l = left[i].string()? == kind;
            let r = right[i].string()? == kind;
            result.push(Value::Bool(match side {
                "left" => l,
                "right" => r,
                "both" => l && r,
                _ => l || r,
            }));
        }
        return Ok(Value::List(result.into()));
    }
    if !matches!(kind, "poly" | "bezier" | "catmull_rom" | "nurbs") {
        return Err("expected poly, bezier, catmull_rom or nurbs".into());
    }
    let resolution = a.usize_in(
        "resolution",
        1,
        MAX_RESOLUTION,
        source.usize_in("resolution", 1, MAX_RESOLUTION, 12)?,
    )?;
    let order = a.usize_in("order", 2, 127, source.usize_in("order", 2, 127, 4)?)?;
    let input = a.opt_list("knots")?;
    let mode = a.str_or(
        "knot_mode",
        if input.is_some() {
            "custom"
        } else {
            source.str_or("knot_mode", "normal")?
        },
    )?;
    let custom =
        if mode == "custom" && input.is_none() && source.opt_str("knot_mode")? == Some("custom") {
            source.opt_list("knots")?
        } else {
            input
        };
    let basis = if kind == "nurbs" || custom.is_some() || mode != "normal" {
        nurbs::Basis::new(n, order, cyclic, mode, custom)?
    } else {
        None
    };
    let knots = basis.as_ref().map_or(&[][..], nurbs::Basis::knots);
    reserve(point_cost(n * 6 + knots.len()))?;
    let mask = topology::mask(a, n)?;
    let list = |args: Args<'_>, key: &str| -> Result<(), String> {
        if args.opt_list(key)?.is_some_and(|v| v.len() != n) {
            return Err(format!("{key} must have one value per spline control"));
        }
        Ok(())
    };
    for key in [
        "controls",
        "left",
        "right",
        "left_types",
        "right_types",
        "radii",
        "weights",
        "tilts",
    ] {
        list(a, key)?;
        list(source, key)?;
    }
    let field = |key: &str, i: usize| -> Result<Option<&Value>, String> {
        Ok(if mask[i] { a.opt_list(key)? } else { None }
            .or(source.opt_list(key)?)
            .map(|v| &v[i]))
    };
    let mut p = Vec::with_capacity(n);
    let mut radii = Vec::with_capacity(n);
    let mut tilts = Vec::with_capacity(n);
    let mut weights = Vec::with_capacity(n);
    for i in 0..n {
        p.push(DVec3::from_array(read_vector(
            field("controls", i)?.ok_or("missing control")?,
            Unit::Length,
        )?));
        let scalar = |key, default| {
            field(key, i)?.map_or(Ok(default), |v| super::super::to_f64(v.number()?.value))
        };
        let r = scalar("radii", 1.)?;
        if r < 0. {
            return Err("curve radii must be nonnegative".into());
        }
        weights.push(nurbs::weight(field("weights", i)?)?);
        radii.push(r);
        tilts.push(scalar("tilts", 0.)?);
    }
    let mut left = Vec::with_capacity(n);
    let mut right = Vec::with_capacity(n);
    let mut lt = Vec::with_capacity(n);
    let mut rt = Vec::with_capacity(n);
    for i in 0..n {
        let c = p[i];
        let prev = if !cyclic && i == 0 && n > 1 {
            2. * c - p[1]
        } else {
            p[(i + n - 1) % n]
        };
        let next = if !cyclic && i == n - 1 && n > 1 {
            2. * c - p[n - 2]
        } else {
            p[(i + 1) % n]
        };
        // Auto handles bisect the two unit directions. Limit the longer arm
        // near highly uneven spacing to avoid loops around short segments.
        let edge = [c - prev, next - c];
        let widths = edge.map(|e| if e == DVec3::ZERO { 1. } else { e.length() });
        let tangent = (edge[0] / widths[0] + edge[1] / widths[1]).try_normalize();
        let shift = c - DVec3::from_array(controls[i]);
        let handle = |key: &str, types: &str, neighbor: DVec3, side: usize| -> Result<_, String> {
            let edited = a.get(key).is_some() && mask[i];
            let mode = field(types, i)?
                .map(Value::string)
                .transpose()?
                .unwrap_or("auto");
            let mode = if edited && a.get(types).is_none() && mode != "aligned" {
                "free"
            } else {
                mode
            };
            if !valid_handle(mode) {
                return Err("invalid spline handle type".into());
            }
            let vector = if n == 1 {
                DVec3::ZERO
            } else {
                c.lerp(neighbor, 1. / 3.)
            };
            let h = match (mode, tangent) {
                ("auto", Some(axis)) if n > 1 => {
                    let arm = widths[side].min(5. * widths[1 - side]) / 2.5614;
                    c + axis * if side == 0 { -arm } else { arm }
                }
                ("vector", _) if n > 1 => vector,
                _ => match field(key, i)? {
                    Some(value) => {
                        DVec3::from_array(read_vector(value, Unit::Length)?)
                            + if edited { DVec3::ZERO } else { shift }
                    }
                    None if mode == "auto" || mode == "vector" => vector,
                    None => return Err("free and aligned handles require positions".into()),
                },
            };
            Ok((h, mode, edited))
        };
        let (mut l, lm, cl) = handle("left", "left_types", prev, 0)?;
        let (mut r, rm, cr) = handle("right", "right_types", next, 1)?;
        if rm == "aligned" && (cl || lm != "aligned" || !cr) {
            r = c + (c - l).try_normalize().ok_or("zero alignment direction")? * r.distance(c);
        } else if lm == "aligned" {
            l = c + (c - r).try_normalize().ok_or("zero alignment direction")? * l.distance(c);
        }
        left.push(l.to_array());
        right.push(r.to_array());
        lt.push(lm);
        rt.push(rm);
    }
    let rational = basis.as_ref().filter(|_| kind == "nurbs");
    let segments = n - usize::from(!cyclic || n == 1);
    let steps = |i: usize| {
        if kind == "poly"
            || kind == "nurbs"
            || (kind == "bezier" && rt[i] == "vector" && lt[(i + 1) % n] == "vector")
        {
            1
        } else {
            resolution
        }
    };
    let count = rational.map_or_else(
        || 1 + (0..segments).map(steps).sum::<usize>(),
        |b| b.count(resolution),
    );
    if count > MAX_POINTS {
        return Err("sampled spline exceeds point limit".into());
    }
    let mut cost = point_cost(count * 2);
    if let Some(b) = rational {
        b.charge(&mut cost, count);
    }
    reserve(cost)?;
    let mut samples = Vec::with_capacity(count);
    let mut sr = Vec::with_capacity(count);
    let mut st = Vec::with_capacity(count);
    if let Some(b) = rational {
        b.evaluate(
            count,
            Some(resolution),
            &weights,
            |i| [p[i].x, p[i].y, p[i].z, radii[i], tilts[i]],
            |[x, y, z, r, t]| {
                samples.push([x, y, z]);
                sr.push(r);
                st.push(t);
            },
        );
    } else {
        for i in 0..=segments {
            let end = i == segments;
            let i = i % n;
            let j = (i + 1) % n;
            let divisions = if end { 1 } else { steps(i) };
            for k in 0..divisions {
                let t = k as f64 / divisions as f64;
                if t == 0. {
                    samples.push(p[i].to_array());
                    sr.push(radii[i]);
                    st.push(tilts[i]);
                } else if kind == "catmull_rom" {
                    // Open splines repeat their end controls. Two-point cyclic
                    // splines evaluate the same segment in both directions.
                    let wrap = cyclic && n > 2;
                    let a = if !wrap && (i == 0 || n == 2) {
                        i
                    } else {
                        (i + n - 1) % n
                    };
                    let d = if !wrap && (j == n - 1 || n == 2) {
                        j
                    } else {
                        (j + 1) % n
                    };
                    let u = 1. - t;
                    let w0 = -0.5 * t * u * u;
                    let w3 = -0.5 * u * t * t;
                    let w1 = u * u * (1. + 2. * t) - w3;
                    let w2 = t * t * (1. + 2. * u) - w0;
                    let scalar = |v: &[f64]| w0 * v[a] + w1 * v[i] + w2 * v[j] + w3 * v[d];
                    samples.push((w0 * p[a] + w1 * p[i] + w2 * p[j] + w3 * p[d]).to_array());
                    sr.push(scalar(&radii));
                    st.push(scalar(&tilts));
                } else {
                    samples.push(
                        cubic(
                            p[i],
                            DVec3::from_array(right[i]),
                            DVec3::from_array(left[j]),
                            p[j],
                            t,
                        )
                        .to_array(),
                    );
                    sr.push(radii[i] + (radii[j] - radii[i]) * t);
                    st.push(tilts[i] + (tilts[j] - tilts[i]) * t);
                }
            }
        }
    }
    let types = |modes: Vec<&str>| {
        Value::List(
            modes
                .into_iter()
                .map(|mode| Value::String(mode.into()))
                .collect(),
        )
    };
    Ok(Value::record([
        ("order", Value::scalar(order as u64)),
        ("knot_mode", Value::String(mode.into())),
        ("knots", numbers(knots.iter().copied(), Unit::Number)?),
        ("weights", numbers(weights, Unit::Number)?),
        ("kind", Value::String(kind.into())),
        ("resolution", Value::scalar(resolution as u64)),
        ("cyclic", Value::Bool(cyclic)),
        (
            "controls",
            vector_list(
                &p.iter().map(|v| v.to_array()).collect::<Vec<_>>(),
                Unit::Length,
            )?,
        ),
        ("left", vector_list(&left, Unit::Length)?),
        ("right", vector_list(&right, Unit::Length)?),
        ("left_types", types(lt)),
        ("right_types", types(rt)),
        ("radii", numbers(radii, Unit::Length)?),
        ("tilts", numbers(tilts, Unit::Angle)?),
        ("points", vector_list(&samples, Unit::Length)?),
        ("sample_radii", numbers(sr, Unit::Length)?),
        ("sample_tilts", numbers(st, Unit::Angle)?),
    ]))
}
