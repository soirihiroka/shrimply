//! Evaluate a field against the current component's topology and row order.
use super::{attributes::Kind, *};
use std::collections::BTreeMap;

pub(super) fn signature() -> (Vec<(&'static str, Type, bool)>, Type) {
    (
        vec![
            ("mesh", Series::ty(), false),
            ("values", Type::list(Type::Unknown), true),
            ("domain", Type::String, false),
            ("target", Type::String, true),
            ("network", network::ty(), false),
            ("curves", Type::list(points_type(3, Unit::Length)), false),
            ("geometry", Type::Unknown, false),
        ],
        Type::list(Type::Unknown),
    )
}

pub(super) fn check_source(args: &BTreeMap<String, Type>) -> Result<(), String> {
    if ["mesh", "network", "curves", "geometry"]
        .into_iter()
        .filter(|key| args.contains_key(*key))
        .count()
        != 1
    {
        return Err("choose exactly one of mesh, network, curves or geometry".into());
    }
    if args.contains_key("geometry") {
        let carrier = elements::carrier_types(args)?;
        if args.contains_key("cyclic") && carrier.contains_key("cyclic") {
            return Err("geometry already provides cyclic".into());
        }
    }
    Ok(())
}

pub(super) fn checked_result(args: &BTreeMap<String, Type>) -> Result<Type, String> {
    check_source(args)?;
    Ok(Type::list(item_type(&args["values"])?))
}

pub(super) fn carrier(a: Args<'_>) -> Result<ArgMap, String> {
    if a.get("geometry").is_some() {
        let mut out = elements::carrier(a)?;
        if let Some(cyclic) = a.get("cyclic") {
            out.insert("cyclic".into(), cyclic.clone());
        }
        Ok(out)
    } else {
        Ok(elements::persistent_columns(a.map))
    }
}

pub(super) fn item_type(ty: &Type) -> Result<Type, String> {
    let Type::List(item, _) = ty else {
        return Err("expected a homogeneous field list".into());
    };
    // Averages need not satisfy refinements such as integer-only input.
    Ok(if let Ok((kind, unit)) = Kind::domain(item) {
        kind.domain_ty(unit)
    } else {
        item.as_ref().clone().widen_literals()
    })
}

pub(super) fn validate_domain(key: &str, d: &str) -> Result<(), String> {
    let (valid, expected) = match key {
        "mesh" | "network" => (
            matches!(d, "point" | "edge" | "face" | "corner"),
            "point, edge, face or corner",
        ),
        "curves" => (matches!(d, "point" | "curve"), "point or curve"),
        _ => {
            let domain = context::default_domain(key);
            (d == domain, domain)
        }
    };
    if valid {
        Ok(())
    } else {
        Err(format!("expected {expected} domain"))
    }
}

pub(super) fn reduce_curves(
    curves: &crate::Values,
    field: &Value,
    total: usize,
    reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let Value::List(values) = field else {
        return Err("expected a list of control values".into());
    };
    let (kind, unit) = Kind::domain(&values.element_type)?;
    let mut cost = point_cost(curves.len() * 2);
    cost.work = total * (kind.width() + 1);
    reserve(cost)?;
    let mut output = Vec::with_capacity(curves.len());
    let mut rows = values.iter();
    for curve in curves {
        let len = curve.list()?.len();
        output.push(kind.reduce_domain(rows.by_ref().take(len), true, unit)?);
    }
    Ok(Value::List(crate::List::typed(
        kind.domain_ty(unit),
        output,
    )))
}

pub(super) fn adapt(
    g: Args<'_>,
    values: &Value,
    domain: &str,
    target: &str,
    reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let key = elements::source(|k| g.get(k).is_some())?;
    validate_domain(key, domain)?;
    validate_domain(key, target)?;
    if matches!(key, "mesh" | "network") && g.opt(key).is_some() {
        let edge = domain == "edge" || target == "edge";
        let (mesh, graph, sizes) = context::mesh(g, edge, reserve)?;
        let topology =
            std::cell::LazyCell::new(|| graph.unwrap_or_else(|| topology::Topology::new(&mesh)));
        let mut budget = point_cost(sizes[0] + sizes[1] + sizes[3]);
        budget.work *= 16;
        reserve(budget)?;
        return attributes::adapt(&mesh, &topology, values, domain, target);
    }
    let sizes = context::inspect(g, key, false, reserve)?;
    if values.list()?.len() != context::domain_size(domain, sizes)? {
        return Err(format!("expected one value per {domain}"));
    }
    if domain == target || key != "curves" {
        // Non-curve conversions here only involve absent optional meshes.
        return Ok(values.clone());
    }
    let curves = g.list("curves")?;
    if target == "point" {
        reserve(point_cost(sizes[0]))?;
        attributes::broadcast_curves(curves, values, sizes[0])
    } else {
        reduce_curves(curves, values, sizes[0], reserve)
    }
}

pub(super) fn evaluate(
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let carrier = carrier(a)?;
    let key = elements::source(|k| carrier.contains_key(k))?;
    adapt(
        Args::new(&carrier),
        a.req("values")?,
        a.str_or("domain", context::default_domain(key))?,
        a.str("target")?,
        &mut reserve,
    )
}
