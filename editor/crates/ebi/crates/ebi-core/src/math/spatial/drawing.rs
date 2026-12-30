//! Editable flat stroke lists. Layer names group strokes without copying their points.
use super::*;
use crate::Fraction;

pub(super) fn signature(op: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    let points = points_type(3, Unit::Length);
    let style = [
        ("layer", Type::String),
        ("width", LEN),
        ("pressure", Type::list(NUM)),
        ("color", Type::Color),
        ("opacity", NUM),
        ("softness", NUM),
        ("depth", LEN),
        ("visible", Type::Bool),
        ("draw_time", Type::duration()),
        ("fill_id", NUM),
    ];
    let strokes = Type::list(Type::record(
        std::iter::once(("points", points.clone())).chain(style.clone()),
    ));
    let mut params = vec![("strokes", strokes.clone(), op != Op::Pencil)];
    let mask = Type::list(Type::Bool);
    if op == Op::PencilLayer {
        params.push(("layer", Type::String, true));
        return (params, mask);
    }
    if op == Op::Pencil {
        params.push(("curves", Type::list(points.clone()), true));
    } else {
        params.push(("selection", mask, false));
    }
    match op {
        Op::PencilFills => {
            params.push(("palette", Type::list(Type::Color), true));
            (params, Type::list(Series::ty()))
        }
        Op::PencilPaths => {
            params.push(("time", Type::duration(), false));
            (params, Type::list(Series::ty()))
        }
        Op::PencilCurves => (params, Type::list(points)),
        _ => {
            params.extend(style.map(|(k, t)| (k, t, false)));
            (params, strokes)
        }
    }
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let input = a.opt_list("strokes")?;
    let count = input.map_or(0, |v| v.len());
    let curves = a.opt_list("curves")?;
    let n = count + curves.map_or(0, |v| v.len());
    if n > MAX_POINTS {
        return Err("drawing exceeds stroke limit".into());
    }
    reserve(point_cost(n * 4))?;
    let mask = topology::mask(a, count)?;
    let mut result = Vec::new();
    if op == Op::PencilFills {
        let palette = a.list("palette")?;
        let mut groups = std::collections::HashMap::new();
        let mut fills = Vec::new();
        for (item, selected) in a.list("strokes")?.iter().zip(mask) {
            let stroke = Args::new(item.fields()?);
            if !selected || !stroke.req("visible")?.boolean()? {
                continue;
            }
            let id = stroke.usize("fill_id")?;
            if id == 0 {
                continue;
            }
            let paint = palette.get(id - 1).ok_or("missing color for fill ID")?;
            let key = (stroke.str("layer")?, id);
            let index = *groups.entry(key).or_insert_with(|| {
                fills.push((Vec::new(), paint, 0));
                fills.len() - 1
            });
            let (contours, _, total) = &mut fills[index];
            *total += stroke.list("points")?.len();
            if *total > MAX_POINTS {
                return Err("drawing fill exceeds the contour point limit".into());
            }
            reserve(point_cost(stroke.list("points")?.len()))?;
            let mut points = read_points::<3>(stroke.req("points")?, Unit::Length)?;
            if points.len() > 1 && points.first() == points.last() {
                points.pop();
            }
            let depth = stroke.f64("depth")?;
            for p in &mut points {
                p[2] += depth
            }
            contours.push(points);
        }
        for (contours, paint, total) in fills {
            reserve(modeling::fill_cost(total))?;
            let mesh = modeling::fill(&contours)?;
            let mut style = OrdMap::new();
            style.insert("lit".into(), Value::Bool(false));
            style.insert("fill".into(), paint.clone());
            result.push(mesh.finish(&style)?);
        }
        return Ok(Value::List(result.into()));
    }
    let mut time = a
        .get("time")
        .map(|_| a.fraction("time", Unit::Duration))
        .transpose()?;
    let zero = Fraction::from(0);
    if time.is_some_and(|t| t < zero) {
        return Err("drawing time must be nonnegative".into());
    }
    if let Some(pressure) = a.opt_list("pressure")? {
        if pressure.len() > MAX_POINTS {
            return Err("too many pressure samples".into());
        }
        for x in pressure {
            if !(0. ..=1.).contains(&super::super::to_f64(x.number()?.value)?) {
                return Err("pressure must be in [0,1]".into());
            }
        }
    }
    let defaults = Value::record([
        ("layer", Value::String("Layer".into())),
        ("width", Value::length(2)),
        ("pressure", Value::List(Vec::new().into())),
        ("color", Value::Color(crate::Color::parse("black")?)),
        ("visible", Value::Bool(true)),
        ("opacity", Value::scalar(1)),
        ("softness", Value::scalar(0)),
        ("depth", Value::length(0)),
        ("draw_time", Value::duration(0)),
        ("fill_id", Value::scalar(0)),
    ]);
    for (i, item) in input
        .into_iter()
        .flatten()
        .chain(curves.into_iter().flatten())
        .enumerate()
    {
        if op == Op::Pencil && i < count || op == Op::EditPencil && !mask[i] {
            result.push(item.clone());
            continue;
        }
        if op == Op::Pencil || op == Op::EditPencil {
            let mut fields = if op == Op::Pencil {
                let mut fields = defaults.fields()?.clone();
                if !(2..=MAX_POINTS).contains(&item.list()?.len()) {
                    return Err("invalid stroke point count".into());
                }
                fields.insert("points".into(), item.clone());
                fields
            } else {
                item.fields()?.clone()
            };
            for key in defaults.fields()?.keys() {
                if let Some(v) = a.get(key) {
                    fields.insert(key.clone(), v.clone());
                }
            }
            let s = Args::new(&fields);
            s.positive_f64("width", 0.)?;
            s.f64_in("opacity", 0., 1., 1.)?;
            s.f64_in("softness", 0., 1., 0.)?;
            s.req("fill_id")?.number()?.usize()?;
            if s.fraction("draw_time", Unit::Duration)? < zero || s.str("layer")?.is_empty() {
                return Err("expected nonempty layer and nonnegative drawing duration".into());
            }
            result.push(Value::Record(fields));
            continue;
        }
        let s = Args::new(item.fields()?);
        if op == Op::PencilLayer {
            result.push(Value::Bool(s.str("layer")? == a.str("layer")?));
            continue;
        }
        if !mask[i] {
            continue;
        }
        let mut points = s.req("points")?.clone();
        if op == Op::PencilCurves {
            result.push(points);
            continue;
        }
        if !s.req("visible")?.boolean()? {
            continue;
        }
        let mut progress = 1.;
        let duration = s.fraction("draw_time", Unit::Duration)?;
        if let Some(t) = time
            && duration > zero
        {
            if t <= zero {
                break;
            }
            if t < duration {
                progress = super::super::to_f64(t / duration)?;
            }
            time = Some(t - t.min(duration));
        }
        let depth = s.f64("depth")?;
        let soft = s.f64_in("softness", 0., 1., 0.)?;
        let passes = if soft == 0. { 1 } else { 5 };
        let pressure = s.list("pressure")?;
        let mut style = OrdMap::new();
        let count = pressure.len() + points.list()?.len();
        reserve(point_cost(passes * (count + 8)))?;
        let mut widths = Vec::new();
        if progress < 1. || !pressure.is_empty() {
            let profile = attributes::scalars(s.req("pressure")?)?;
            let (path, lengths, dirs) = curves::polyline(s)?;
            let total = lengths[path.len() - 1];
            let end = progress * total;
            let intervals = profile.len().saturating_sub(1);
            // Keep the original bends, pressure knots and exact reveal endpoint.
            let mut samples: Vec<_> = lengths.iter().copied().take_while(|&s| s < end).collect();
            samples.extend(
                (1..intervals)
                    .map(|i| total * i as f64 / intervals as f64)
                    .take_while(|&s| s < end),
            );
            samples.push(end);
            samples.sort_unstable_by(f64::total_cmp);
            samples.dedup_by(|a, b| (*a - *b).abs() <= total * 1e-12);
            if samples.len() > MAX_POINTS {
                return Err("too many stroke samples".into());
            }
            if samples.len() < 2 {
                break;
            }
            let mut coords = Vec::with_capacity(samples.len());
            for d in samples {
                let mut pos = curves::sample_at(&path, &lengths, &dirs, d);
                pos[2] += depth;
                coords.push(pos);
                if !profile.is_empty() {
                    let t = d / total * intervals as f64;
                    let i = (t as usize).min(intervals);
                    let j = (i + 1).min(intervals);
                    widths.push(profile[i] + (profile[j] - profile[i]) * t.fract());
                }
            }
            points = vector_list(&coords, Unit::Length)?;
        } else if depth != 0. {
            let mut coords = read_points::<3>(&points, Unit::Length)?;
            for p in &mut coords {
                p[2] += depth;
            }
            points = vector_list(&coords, Unit::Length)?;
        }
        let mut attributes = Vec::new();
        let mut attribute = |domain: &str, name: &str, values: Value| {
            attributes.push(Value::record([
                ("domain", Value::String(domain.into())),
                ("name", Value::String(name.into())),
                ("values", values),
            ]));
        };
        if !widths.is_empty() {
            attribute("point", "pressure", numbers(widths, Unit::Number)?);
        }
        if s.usize("fill_id")? > 0 {
            attribute(
                "stroke",
                "fill_id",
                Value::List(vec![s.req("fill_id")?.clone()].into()),
            );
        }
        if !attributes.is_empty() {
            style.insert("attributes".to_owned(), Value::List(attributes.into()));
        }
        let mut rgba = s.color("color")?.srgba()?;
        let alpha = f64::from(rgba[3]) * s.f64_in("opacity", 0., 1., 1.)?;
        let mut previous = 0.;
        for k in 1..=passes {
            let t = k as f64 / passes as f64;
            let cumulative = alpha * t;
            rgba[3] = ((cumulative - previous) / (1. - previous)) as f32;
            previous = cumulative;
            let width = s.positive_f64("width", 0.)? * (1. + soft * (1. - 2. * t));
            style.insert(
                "stroke_width".into(),
                Value::length(super::super::from_visual_f64(width.max(1e-6))?),
            );
            style.insert(
                "fill".into(),
                Value::Color(super::super::color::from_rgba(rgba)?),
            );
            result.push(series_value("streamline", points.clone(), 0, &style)?);
        }
        if progress < 1. {
            break;
        }
    }
    Ok(Value::List(result.into()))
}
