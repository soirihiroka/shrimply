//! Direct components share one box. Instance references each get their own
//! local box, with the placement transforms and instance fields left intact.
use super::*;
use std::collections::BTreeMap;

type Bounds = (DVec3, DVec3);

fn merge(bounds: &mut Option<Bounds>, (lo, hi): Bounds) {
    *bounds = Some(bounds.map_or((lo, hi), |(a, b)| (a.min(lo), b.max(hi))));
}

pub(super) fn checked_result(args: &BTreeMap<String, Type>, result: Type) -> Result<Type, String> {
    if args.contains_key("points") {
        return Err("choose points or geometry".into());
    }
    let mut direct = false;
    let mut batches = None;
    for (_, mut part) in join::parts(&args["geometry"])? {
        let key = part.source;
        if matches!(key, "instances" | "strands" | "batches") {
            part.columns.remove(key);
            part.columns
                .insert("batches".into(), Type::list(Series::ty()));
            let boxes = Type::Record(part.columns);
            batches = Some(if let Some(previous) = batches {
                let args = BTreeMap::from([("geometry".into(), previous), ("other".into(), boxes)]);
                join::checked_result(Op::Join, &args, Type::Unknown)?
            } else {
                boxes
            });
        } else {
            if key == "elements" && !points_type(3, Unit::Length).accepts(&part.columns[key]) {
                return Err("expected 3D positions in geometry.elements".into());
            }
            direct = true;
        }
    }
    let mesh = Type::record([("mesh", Type::opt(Series::ty()))]);
    let geometry = match batches {
        None => mesh,
        Some(instances) if !direct => instances,
        Some(instances) => Type::record([(
            "components",
            Type::record([("mesh", mesh), ("instances", instances)]),
        )]),
    };
    let Type::Record(mut out) = result else {
        unreachable!()
    };
    out.insert("geometry".into(), geometry);
    Ok(Type::Record(out))
}

fn point_bounds(
    g: Args<'_>,
    key: &str,
    count: usize,
    use_radius: bool,
    reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Option<Bounds>, String> {
    let rows = g.list(key)?;
    reserve(NativeCost {
        work: count * 8,
        ..point_cost(0)
    })?;
    let radii = guides::column(g, "radii", count)?;
    let mut bounds = None;
    let mut i = 0;
    let mut first = None;
    let mut uniform = true;
    let mut add = |p: &Value| -> Result<(), String> {
        let p = DVec3::from_array(read_vector(p, Unit::Length)?);
        let r = if !use_radius {
            0.
        } else if let Some(rs) = radii {
            guides::scalar(&rs[i])?
        } else {
            0.01
        };
        if let Some((_, original)) = first {
            uniform &= r == original;
        } else {
            first = Some((p, r));
        }
        merge(&mut bounds, (p - DVec3::splat(r), p + DVec3::splat(r)));
        i += 1;
        Ok(())
    };
    for row in rows {
        if key == "curves" {
            for p in row.list()? {
                add(p)?;
            }
        } else {
            add(row)?;
        }
    }
    // A varying radius field starts its reduction at the first control.
    // The distinction is observable for signed radii on that control.
    if !uniform && let Some((p, _)) = first {
        merge(&mut bounds, (p, p));
    }
    Ok(bounds)
}

fn placement_boxes(
    mut fields: ArgMap,
    key: &str,
    use_radius: bool,
    reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let g = Args::new(&fields);
    let (batches, n) = match g.opt(key) {
        Some(source) => instances::batches(source, reserve)?,
        None => (Vec::new(), 0),
    };
    context::validate_columns(g, n, [0, 0, 0, 0, 0, n], reserve)?;
    reserve(point_cost(batches.len() * 20))?;
    let mut boxes = Vec::with_capacity(batches.len());
    for batch in batches {
        if batch.len() == 0 {
            continue;
        }
        let source = Args::new(batch.object.fields()?);
        let (lo, hi) = if batch.is_strands() {
            let profiles = source.list("profiles")?;
            reserve(point_cost(profiles.len()))?;
            let mut bounds = None;
            for profile in profiles {
                let profile = Args::new(profile.fields()?);
                let count = topology::curve_point_count(profile.list("curves")?)?;
                if let Some(b) = point_bounds(profile, "curves", count, use_radius, reserve)? {
                    merge(&mut bounds, b);
                }
            }
            bounds.ok_or("cannot bound an empty strand prototype")?
        } else {
            instances::prototype_bounds(batch.object, reserve)?
        };
        let mut object = box_object(lo, hi, &ArgMap::new())?;
        if batch.is_strands() {
            object = instances::Batch::read(&object)?.replace(
                source.req("matrices")?.clone(),
                source.opt("colors").cloned(),
            )?;
        } else {
            let Value::Record(ref mut cube) = object else {
                unreachable!()
            };
            for key in ["model", "instance_models", "instance_colors"] {
                cube.insert(key.into(), source.req(key)?.clone());
            }
        }
        boxes.push(object);
    }
    fields.remove(key);
    fields.insert(
        "batches".into(),
        Value::List(crate::List::typed(Series::ty(), boxes)),
    );
    Ok(Value::Record(fields))
}

pub(super) fn evaluate(
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let use_radius = a.bool_or("use_radius", true)?;
    let input = a.req("geometry")?;
    let children = input
        .fields()?
        .get("components")
        .map(Value::fields)
        .transpose()?;
    let parts = children
        .into_iter()
        .flat_map(|parts| parts.values())
        .chain(children.is_none().then_some(input));
    let mut bounds = None;
    let mut direct = false;
    let mut instances = None;
    for raw in parts {
        let part = elements::persistent_columns(raw.fields()?);
        let g = Args::new(&part);
        let key = elements::source(|k| part.contains_key(k))?;
        if matches!(key, "instances" | "strands" | "batches") {
            let boxes = placement_boxes(part, key, use_radius, &mut reserve)?;
            instances = Some(if let Some(previous) = instances {
                let args = ArgMap::from_iter([
                    ("geometry".to_owned(), previous),
                    ("other".to_owned(), boxes),
                ]);
                join::evaluate(Op::Join, Args::new(&args), &mut reserve)?
            } else {
                boxes
            });
            continue;
        }
        direct = true;
        if matches!(key, "mesh" | "network") && g.opt(key).is_some() {
            let (mesh, _, _) = context::mesh(g, false, &mut reserve)?;
            if !mesh.points.is_empty() {
                merge(&mut bounds, points::bounds(&mesh.points)?);
            }
        } else {
            let [n, _] = context::validate(g, &mut reserve)?;
            if n > 0
                && let Some(b) = point_bounds(g, key, n, use_radius, &mut reserve)?
            {
                merge(&mut bounds, b);
            }
        }
    }
    let (lo, hi) = bounds.unwrap_or_default();
    let Value::Record(mut out) = points::bounds_value(lo, hi)? else {
        unreachable!()
    };
    let mesh = if bounds.is_some() {
        reserve(point_cost(20))?;
        Value::some(box_object(lo, hi, &ArgMap::new())?)
    } else {
        Value::None
    };
    let mesh = Value::record([("mesh", mesh)]);
    let geometry = match instances {
        None => mesh,
        Some(instances) if !direct => instances,
        Some(instances) => Value::record([(
            "components",
            Value::record([("mesh", mesh), ("instances", instances)]),
        )]),
    };
    out.insert("geometry".into(), geometry);
    Ok(Value::Record(out))
}
