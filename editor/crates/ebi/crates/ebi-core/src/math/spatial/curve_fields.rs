//! Carry captured fields through the same permutation and sampling spans as positions.
use super::*;
use std::collections::BTreeMap;

const SORTED: [(&str, &str, Type); 3] = [
    ("ids", "point_ids", NUM),
    ("radii", "radii", LEN),
    ("tilts", "tilts", Type::Numeric(Unit::Angle)),
];

fn as_points(op: Op) -> bool {
    matches!(op, Op::CurveToPoints | Op::SampleCurves)
}

pub(super) fn checked_result(
    op: Op,
    args: &BTreeMap<String, Type>,
    result: Type,
) -> Result<Type, String> {
    let sort = op == Op::PointsToCurvesInfo;
    let input = if sort { "points" } else { "curves" };
    if args.contains_key(input) == args.contains_key("geometry") {
        return Err(format!("supply exactly one of {input} or geometry"));
    }
    let Type::Record(mut out) = result else {
        unreachable!()
    };
    if !args.contains_key("geometry") {
        if op != Op::ReverseCurves {
            return guides::checked_result(args, Type::Record(out));
        }
        for key in ["point_fields", "curve_fields"] {
            if let Some(ty) = args.get(key) {
                let columns = match ty {
                    Type::Record(_) => Type::Record(elements::field_record(key, ty)?),
                    _ => guides::field_type(key, ty)?,
                };
                out.insert(key.into(), columns);
            }
        }
        return Ok(Type::Record(out));
    }

    // Capture's merge checks each domain for duplicate field names.
    let mut args = args.clone();
    if let Some(fields) = args.remove("curve_fields") {
        args.insert("fields".into(), fields);
    }
    let merged = elements::inherited_types(Op::CaptureAttribute, &args)?;
    let fields = |name: &str| {
        let Some(ty) = merged.get(name) else {
            return Ok(BTreeMap::new());
        };
        elements::field_record(name, ty)
    };
    let mut curves = fields("fields")?;
    if sort {
        let Some(points) = merged.get("points").or_else(|| merged.get("elements")) else {
            return Err("expected a geometry record containing points or elements".into());
        };
        if !points_type(3, Unit::Length).accepts(points) {
            return Err("expected 3D positions in point geometry".into());
        }
        for (src, dst, ty) in SORTED {
            if merged.contains_key(src) {
                out.insert(dst.into(), Type::list(ty));
            }
        }
        if merged.contains_key("colors")
            && curves
                .insert("color".into(), Type::list(Type::Color))
                .is_some()
        {
            return Err("geometry.colors conflicts with geometry.fields.color".into());
        }
        out.insert("cyclic".into(), Type::list(Type::Bool));
        out.insert("point_fields".into(), Type::Record(curves));
        return Ok(Type::Record(out));
    }
    if !merged.contains_key("curves") {
        return Err("expected a geometry record containing curves".into());
    }
    out.remove("curve_fields");
    let mut points = Type::Record(fields("point_fields")?);
    if op != Op::ReverseCurves {
        points = guides::field_type("point_fields", &points)?;
    }
    let curve_ids = merged.contains_key("ids");
    let point_ids = merged.contains_key("point_ids");
    if as_points(op) {
        out.remove("point_fields");
        if curve_ids && point_ids && curves.insert("curve_id".into(), Type::list(NUM)).is_some() {
            return Err("curve_id conflicts with curve IDs".into());
        }
        let Type::Record(points) = points else {
            unreachable!()
        };
        for (name, ty) in points {
            if curves.insert(name.clone(), ty).is_some() {
                return Err(format!("point and curve fields both define {name}"));
            }
        }
        out.insert("fields".into(), Type::Record(curves).widen_literals());
    } else {
        out.insert("point_fields".into(), points);
        out.insert("fields".into(), Type::Record(curves));
        if point_ids {
            out.insert("point_ids".into(), Type::list(NUM));
        }
    }
    if curve_ids || (as_points(op) && point_ids) {
        out.insert("ids".into(), Type::list(NUM));
    }
    Ok(Type::Record(out))
}

fn source_rows(out: &ArgMap, key: &str) -> Result<Vec<usize>, String> {
    let rows = Args::new(out);
    let valid = rows.opt_list("valid")?;
    rows.list(key)?
        .iter()
        .enumerate()
        .map(|(i, v)| {
            if let Some(mask) = valid
                && !mask[i].boolean()?
            {
                return Ok(usize::MAX);
            }
            v.number()?.usize()
        })
        .collect()
}

// Reversal only permutes controls. A single source-index lane follows the
// native selection and cyclic-seam rules, even for non-interpolable fields.
fn evaluate_curves(
    op: Op,
    captured: bool,
    a: Args<'_>,
    reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    if op != Op::ReverseCurves {
        return guides::evaluate(op, a, captured, reserve);
    }
    let mut args = a.map.clone();
    let curves = a.list("curves")?;
    let named = |key| a.get(key).filter(|v| matches!(v, Value::Record(_)));
    let curve_fields = named("curve_fields");
    if let Some(fields) = curve_fields {
        elements::validate_columns(fields, "curve_fields", curves.len(), reserve)?;
        args.remove("curve_fields");
    }
    let point_fields = if let Some(fields) = named("point_fields") {
        let count = topology::curve_point_count(curves)?;
        reserve(point_cost(count))?;
        args.insert(
            "point_fields".into(),
            Value::record([("source", topology::indices(0..count))]),
        );
        Some((fields, count))
    } else {
        None
    };
    let Value::Record(mut out) = guides::evaluate(op, Args::new(&args), captured, &mut *reserve)?
    else {
        unreachable!()
    };
    if let Some(fields) = curve_fields {
        out.insert("curve_fields".into(), fields.clone());
    }
    if let Some((fields, count)) = point_fields {
        let rows = source_rows(out["point_fields"].fields()?, "source")?;
        out.insert(
            "point_fields".into(),
            elements::gather_fields(fields, count, &rows, reserve)?,
        );
    }
    Ok(Value::Record(out))
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    if a.get("geometry").is_none() {
        return evaluate_curves(op, false, a, &mut reserve);
    }
    let mut args = a.map.clone();
    if let Some(fields) = args.remove("curve_fields") {
        args.insert("fields".into(), fields);
    }
    let mut merged = elements::inherited_values(Args::new(&args))?;
    context::validate(Args::new(&merged), &mut reserve)?;
    let domain = |name: &str| -> Result<ArgMap, String> {
        match merged.get(name) {
            Some(value) => value.fields().cloned(),
            None => Ok(ArgMap::new()),
        }
    };
    let mut curves = domain("fields")?;
    if op == Op::PointsToCurvesInfo {
        if let Some(points) = merged.remove("elements") {
            merged.insert("points".into(), points);
        }
        if let Some(colors) = merged.remove("colors") {
            curves.insert("color".into(), colors);
        }
        let a = Args::new(&merged);
        let Value::Record(mut out) = guides::evaluate(op, a, true, &mut reserve)? else {
            unreachable!()
        };
        let n = a.list("points")?.len();
        let lanes = SORTED
            .iter()
            .filter(|(key, _, _)| a.get(key).is_some())
            .count();
        reserve(point_cost(n * (2 + lanes)))?;
        let rows = source_rows(&out, "indices")?;
        for (src, dst, _) in SORTED {
            if let Some(column) = a.get(src) {
                out.insert(
                    dst.into(),
                    elements::gather(column, n, rows.iter().copied())?,
                );
            }
        }
        let flags = topology::flags(std::iter::repeat_n(false, out["curves"].list()?.len()));
        out.insert("cyclic".into(), flags);
        out.insert(
            "point_fields".into(),
            elements::gather_fields(&Value::Record(curves), n, &rows, &mut reserve)?,
        );
        return Ok(Value::Record(out));
    }

    // The sampler handles interpolation and invalid queries for ID lanes too.
    // A NUL prefix keeps the lane outside the Ebi identifier space.
    const ID: &str = "\0id";
    let mut points = domain("point_fields")?;
    let interpolate_ids = op != Op::ReverseCurves && merged.contains_key("point_ids");
    if let Some(ids) = merged.remove("point_ids") {
        points.insert(ID.into(), ids);
    }
    let curve_ids = merged.remove("ids");
    if as_points(op)
        && let Some(ids) = &curve_ids
    {
        let key = if points.contains_key(ID) {
            "curve_id"
        } else {
            ID
        };
        curves.insert(key.into(), ids.clone());
    }
    merged.insert("point_fields".into(), Value::Record(points));
    let Value::Record(mut out) = evaluate_curves(op, true, Args::new(&merged), &mut reserve)?
    else {
        unreachable!()
    };
    out.remove("curve_fields");
    let Value::Record(mut fields) = out.remove("point_fields").unwrap() else {
        unreachable!()
    };
    if as_points(op) {
        // Curve attributes are constant on a whole curve. Gather them directly
        // so strings, matrices and unit-bearing values retain their types.
        if !curves.is_empty() {
            let count = out["curve_indices"].list()?.len();
            reserve(point_cost(count.saturating_mul(1 + curves.len())))?;
            let rows = source_rows(&out, "curve_indices")?;
            for (name, values) in &curves {
                let Value::List(list) = values else {
                    unreachable!()
                };
                fields.insert(name.clone(), lookup::lookup(list, &rows, None)?);
            }
        }
    } else {
        out.insert("fields".into(), Value::Record(curves));
        if let Some(ids) = curve_ids {
            out.insert("ids".into(), ids);
        }
    }
    if let Some(mut ids) = fields.remove(ID) {
        if interpolate_ids {
            let values = ids.list()?;
            reserve(point_cost(values.len()))?;
            let rounded = values
                .iter()
                .map(|v| Ok(Value::scalar(guides::scalar(v)?.round() as i64)))
                .collect::<Result<Vec<_>, String>>()?;
            ids = Value::List(crate::List::typed(NUM, rounded));
        }
        let key = if as_points(op) { "ids" } else { "point_ids" };
        out.insert(key.into(), ids);
    }
    let key = if as_points(op) {
        "fields"
    } else {
        "point_fields"
    };
    out.insert(key.into(), Value::Record(fields));
    Ok(Value::Record(out))
}
