//! Keep row identity attached across edits and point/placement conversions.
use super::*;
use std::collections::BTreeMap;

pub(super) fn requires_object(op: Op) -> bool {
    matches!(
        op,
        Op::InstanceInfo
            | Op::InstancePoints
            | Op::EditInstances
            | Op::TranslateInstances
            | Op::ScaleInstances
            | Op::RotateInstances
            | Op::RandomInstances
            | Op::SetInstances
    )
}

pub(super) fn supports(op: Op) -> bool {
    requires_object(op)
        || matches!(
            op,
            Op::SetPosition | Op::LandscapeSample | Op::PickInfo | Op::PickStrandInfo
        )
}

const COLUMNS: [(&str, Type); 3] = [
    ("ids", NUM),
    ("radii", LEN),
    ("tilts", Type::Numeric(Unit::Angle)),
];

fn placement(key: &str) -> bool {
    matches!(key, "instances" | "strands" | "batches")
}

pub(super) fn check_position_options(
    args: &BTreeMap<String, Type>,
    key: &str,
) -> Result<(), String> {
    if args.contains_key("offsets") && args.contains_key("offset") {
        return Err("choose offset or offsets".into());
    }
    if key != "mesh"
        && args.keys().any(|k| {
            k != key
                && !matches!(
                    k.as_str(),
                    "geometry" | "selection" | "positions" | "offsets" | "offset"
                )
        })
    {
        return Err("material arguments require a mesh".into());
    }
    Ok(())
}

pub(super) fn checked_result(
    op: Op,
    args: &BTreeMap<String, Type>,
    result: Type,
) -> Result<Type, String> {
    let mut g = elements::carrier_types(args)?;
    let key = elements::source(|k| g.contains_key(k))?;
    if ["object", "sites", "points", "curves", "mesh", "network"]
        .iter()
        .any(|k| args.contains_key(*k))
    {
        return Err("geometry already provides the source".into());
    }
    if key == "elements" && !points_type(3, Unit::Length).accepts(&g[key]) {
        return Err("expected 3D positions in geometry.elements".into());
    }
    if op == Op::SetPosition {
        check_position_options(args, key)?;
        return Ok(Type::Record(g));
    }
    if requires_object(op) {
        if !placement(key) {
            return Err("expected instance geometry".into());
        }
        if !matches!(op, Op::InstanceInfo | Op::InstancePoints) {
            return Ok(Type::Record(g));
        }
    } else if !matches!(key, "points" | "elements") {
        return Err("expected point geometry".into());
    }
    let Type::Record(mut output) = result else {
        unreachable!()
    };
    g.remove(key);
    if op == Op::LandscapeSample {
        output.extend(g);
    } else {
        if let Some(new) = args.get("fields") {
            let fields = if let Some(old) = g.get("fields") {
                elements::merge_column_types("fields", old, new)?
            } else {
                new.clone()
            };
            g.insert("fields".into(), fields);
        }
        if let Some(fields) = g.get("fields") {
            output.insert(
                "fields".into(),
                Type::Record(elements::field_record("fields", fields)?),
            );
        }
        for (name, ty) in COLUMNS {
            if g.contains_key(name) {
                output.insert(name.into(), Type::list(ty));
            }
        }
    }
    Ok(Type::Record(output))
}

pub(super) fn gather(
    output: &mut Vec<(&'static str, Value)>,
    a: Args<'_>,
    count: usize,
    rows: Vec<usize>,
    reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<(), String> {
    if let Some(fields) = a.opt("fields") {
        output.push((
            "fields",
            elements::gather_fields(fields, count, &rows, reserve)?,
        ));
    }
    for (name, _) in COLUMNS {
        // InstancesToPoints also supplies a radius when there is no input column.
        if let Some(values) = a.opt(name)
            && !output.iter().any(|(key, _)| *key == name)
        {
            reserve(point_cost(rows.len()))?;
            output.push((name, elements::gather(values, count, rows.iter().copied())?));
        }
    }
    output.push(("indices", topology::indices(rows)));
    Ok(())
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let mut carrier = elements::carrier(a)?;
    let g = Args::new(&carrier);
    let key = elements::source(|k| carrier.contains_key(k))?;
    let counts = context::validate(g, &mut reserve)?;
    let mut map = a.map.clone();
    map.remove("geometry");
    if placement(key) {
        let object = g.opt(key).cloned().unwrap_or_else(|| {
            Value::List(crate::List::typed(
                if key == "strands" {
                    StrandInstances::ty(true)
                } else {
                    Series::ty()
                },
                Vec::new(),
            ))
        });
        map.insert("object".into(), object);
        if op == Op::SetInstances && a.get("selection").is_none() {
            map.insert("selection".into(), Value::Bool(true));
        }
    } else if let Some(input) = g.opt(key) {
        if !matches!(op, Op::PickInfo | Op::PickStrandInfo) || a.opt("matrices").is_none() {
            map.insert(
                if key == "elements" { "points" } else { key }.into(),
                input.clone(),
            );
        }
    } else {
        let _ = topology::position_edits(a, 0, &topology::mask(a, 0)?)?;
        return Ok(Value::Record(carrier));
    }
    if matches!(op, Op::PickInfo | Op::PickStrandInfo | Op::InstancePoints) {
        for (name, _) in COLUMNS {
            if name == "radii" && (a.get("radius").is_some() || a.get(name).is_some()) {
                continue;
            }
            if let Some(values) = g.opt(name) {
                map.insert(name.into(), values.clone());
            }
        }
        if let Some(fields) = g.opt("fields") {
            let value = if let Some(new) = a.opt("fields") {
                elements::merge_columns("fields", fields, new)?
            } else {
                fields.clone()
            };
            map.insert("fields".into(), value);
        }
        if op == Op::InstancePoints {
            return placements::to_points(Args::new(&map), reserve);
        }
        if a.list("indices")?.len() != counts[0] {
            return Err("expected one prototype index per point".into());
        }
        if let Some(colors) = g.opt("colors")
            && a.get("colors").is_none()
        {
            map.insert("colors".into(), colors.clone());
        }
        return instances::pick(op, Args::new(&map), reserve);
    }
    let args = Args::new(&map);
    let output = match op {
        Op::SetPosition if !placement(key) => topology::evaluate(op, args, reserve)?,
        Op::LandscapeSample => scatter::landscape(args, reserve)?,
        _ => instances::edit(op, args, reserve)?,
    };
    if matches!(op, Op::LandscapeSample | Op::InstanceInfo) {
        carrier.remove(key);
        for (k, v) in output.fields()? {
            carrier.insert(k.clone(), v.clone());
        }
    } else {
        let value = match g.req(key)? {
            Value::None => Value::None,
            Value::Some(_) => Value::some(output),
            _ => output,
        };
        carrier.insert(key.into(), value);
    }
    Ok(Value::Record(carrier))
}
