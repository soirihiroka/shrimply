//! Built-in point and spline fields retain their units across geometry edits.
use super::*;
use std::collections::BTreeMap;

fn property(op: Op) -> (&'static str, &'static str, Type) {
    match op {
        Op::InputRadius | Op::SetCurveRadius | Op::CloudRadius => ("radii", "radius", LEN),
        Op::InputTilt | Op::SetCurveTilt => ("tilts", "tilt", Type::angle()),
        Op::InputCyclic | Op::SetCyclic => ("cyclic", "cyclic", Type::Bool),
        _ => unreachable!(),
    }
}

fn input(op: Op) -> bool {
    matches!(op, Op::InputRadius | Op::InputTilt | Op::InputCyclic)
}

pub(super) fn signature(op: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    if op == Op::CloudRadius {
        let (mut params, result) = cloud::signature(op);
        params[0].2 = false;
        params.push(("geometry", Type::Unknown, false));
        return (params, result);
    }
    let mut params = vec![("geometry", Type::Unknown, true)];
    let (key, scalar, ty) = property(op);
    if input(op) {
        params.push((
            "domain",
            Type::string_choices(["point", "curve", "edge", "face", "corner"]),
            false,
        ));
        return (params, Type::list(ty));
    }
    params.push(("selection", selection_type(), false));
    if op == Op::SetCyclic {
        params.push((key, selection_type(), false));
    } else {
        params.push((scalar, ty.clone(), false));
        params.push((key, Type::list(ty), false));
    }
    (params, Type::Unknown)
}

pub(super) fn checked_result(
    op: Op,
    args: &BTreeMap<String, Type>,
    result: Type,
) -> Result<Type, String> {
    if op == Op::CloudRadius {
        if args.contains_key("geometry") == args.contains_key("cloud") {
            return Err("supply exactly one of geometry or cloud".into());
        }
        if args.contains_key("cloud") {
            return Ok(result);
        }
    }
    let mut out = elements::carrier_types(args)?;
    let source = elements::source(|k| out.contains_key(k))?;
    if source == "elements" && !points_type(3, Unit::Length).accepts(&out[source]) {
        return Err("expected 3D positions in geometry.elements".into());
    }
    let points = matches!(source, "points" | "elements");
    if input(op) {
        if !points && !matches!(source, "curves" | "mesh" | "network") {
            return Err("expected points, curves, a mesh or a network".into());
        }
        return Ok(result);
    }
    if op == Op::CloudRadius {
        if !points {
            return Err("expected point geometry".into());
        }
        cloud::extend_schema(&args["geometry"], &mut out)?;
    } else if source != "curves" {
        return Err("expected curve geometry".into());
    }
    let (key, scalar, ty) = property(op);
    if scalar != key && args.contains_key(scalar) && args.contains_key(key) {
        return Err(format!("supply either {scalar} or {key}"));
    }
    out.insert(key.into(), Type::list(ty));
    Ok(Type::Record(out))
}

// Mesh fields use the singular attribute names. Captures may carry Ebi
// lengths or angles directly, while untyped GN tilt values are radians.
fn mesh_input(
    op: Op,
    g: Args<'_>,
    domain: &str,
    reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let (_, name, ty) = property(op);
    if !matches!(domain, "point" | "edge" | "face" | "corner") {
        return Err("expected a mesh domain".into());
    }
    let mut source = None;
    let mut add = |field| {
        if source.replace(field).is_some() {
            Err(format!("multiple geometry fields named {name}"))
        } else {
            Ok(())
        }
    };
    if let Some(mesh) = g.opt("mesh") {
        if let Some(attrs) = Args::new(mesh.fields()?).opt_list("attributes")? {
            reserve(point_cost(attrs.len()))?;
            for attr in attrs {
                let row = Args::new(attr.fields()?);
                if row.str("name")? == name {
                    add((row.str("domain")?, row.req("values")?))?;
                }
            }
        }
    } else if g.opt("network").is_none() {
        context::validate(g, reserve)?;
        return Ok(Value::List(crate::List::typed(ty, Vec::new())));
    }
    let source_key = if g.get("mesh").is_some() {
        "mesh"
    } else {
        "network"
    };
    for &(key, from) in named::domains(source_key) {
        if let Some(cols) = g.opt(key)
            && let Some(v) = cols.fields()?.get(name)
        {
            add((from, v))?;
        }
    }
    let edge = domain == "edge" || matches!(source, Some(("edge", _)));
    let (mesh, graph, sizes) = context::mesh(g, edge, reserve)?;
    let count = context::domain_size(domain, sizes)?;
    let cost = sizes[0] + sizes[1] + sizes[3] + count;
    reserve(NativeCost {
        work: cost * 12,
        bytes: cost * size_of::<DVec3>() * 3,
        ..point_cost(count)
    })?;
    let Some((from, field)) = source else {
        let zero = lookup::default_value(&ty)?;
        return Ok(Value::List(crate::List::typed(ty, vec![zero; count])));
    };
    let Value::List(list) = field else {
        return Err(format!("expected a list for attribute {name}"));
    };
    let empty;
    let untyped = list.is_empty() && *list.element_type == Type::Unknown;
    let field = if untyped {
        empty = Value::List(crate::List::typed(ty.clone(), Vec::new()));
        &empty
    } else {
        field
    };
    let native = untyped || ty.accepts(&list.element_type);
    if !native && (ty == Type::Bool || !NUM.accepts(&list.element_type)) {
        return Err(format!("incompatible {name} attribute"));
    }
    let topology =
        std::cell::LazyCell::new(|| graph.unwrap_or_else(|| topology::Topology::new(&mesh)));
    let result = attributes::adapt(&mesh, &topology, field, from, domain)?;
    named::convert(&result, &ty, reserve)
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    if op == Op::CloudRadius && a.get("cloud").is_some() {
        return cloud::evaluate(op, a, reserve);
    }
    let mut out = elements::carrier(a)?;
    let g = Args::new(&out);
    if input(op) && (g.get("mesh").is_some() || g.get("network").is_some()) {
        return mesh_input(op, g, a.str_or("domain", "point")?, &mut reserve);
    }
    let [points, instances] = context::validate(g, &mut reserve)?;
    // Named edits also address the radius and tilt columns on placements.
    let total = points + instances;
    let curves = g.opt_list("curves")?;
    let (key, scalar, ty) = property(op);
    let spline = key == "cyclic";
    let zero = lookup::default_value(&ty)?;
    let previous = g.get(key);
    let count = if spline {
        curves.map_or(0, |rows| rows.len())
    } else {
        total
    };
    if input(op) {
        let default = if spline && curves.is_some() {
            "curve"
        } else {
            "point"
        };
        let on_curve = match a.str_or("domain", default)? {
            "curve" => true,
            "point" => false,
            _ => return Err("expected point or curve domain".into()),
        };
        let size = if on_curve {
            curves.ok_or("curve domain requires curves")?.len()
        } else {
            total
        };
        let Some(field) = previous.filter(|_| size != 0) else {
            reserve(point_cost(size))?;
            return Ok(Value::List(crate::List::typed(ty, vec![zero; size])));
        };
        if spline == on_curve {
            return Ok(field.clone());
        }
        let curves = curves.ok_or("expected curves")?;
        if spline {
            reserve(point_cost(size))?;
            return attributes::broadcast_curves(curves, field, size);
        }
        return geometry_domain::reduce_curves(curves, field, total, &mut reserve);
    }

    let default = match op {
        Op::CloudRadius => Value::length(network::default_radius()),
        Op::SetCurveRadius => Value::length(crate::Fraction::new(1u64, 200u64)),
        _ => zero.clone(),
    };
    if op == Op::CloudRadius && a.fields("geometry")?.contains_key("kind") {
        let mut args = a.map.clone();
        let cloud = args.remove("geometry").unwrap();
        args.insert("cloud".into(), cloud);
        if a.get("radius").is_none() && a.get("radii").is_none() {
            args.insert("radius".into(), default);
        }
        let Value::Record(updated) = cloud::evaluate(op, Args::new(&args), reserve)? else {
            unreachable!()
        };
        out.extend(updated);
        return Ok(Value::Record(out));
    }
    reserve(point_cost(count))?;
    let mask = topology::mask(a, count)?;
    let old = previous.map(Value::list).transpose()?;
    let new = a.get(key).or_else(|| a.get(scalar)).unwrap_or(&default);
    let column = if matches!(new, Value::List(_)) {
        guides::column(a, key, count)?
    } else {
        None
    };
    let values = mask
        .into_iter()
        .enumerate()
        .map(|(i, selected)| {
            if selected {
                column.map_or(new, |v| &v[i]).clone()
            } else {
                old.map_or(&zero, |v| &v[i]).clone()
            }
        })
        .collect();
    out.insert(key.into(), Value::List(crate::List::typed(ty, values)));
    Ok(Value::Record(out))
}
