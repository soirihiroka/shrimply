//! Diffuse a field across adjacent rows of one captured or explicit component.
use super::{attributes::Kind, *};
use panko::DVec4;
use std::collections::BTreeMap;

pub(super) fn signature() -> (Vec<(&'static str, Type, bool)>, Type) {
    (
        vec![
            ("mesh", Series::ty(), false),
            ("selection", selection_type(), false),
            ("iterations", NUM, false),
            ("factor", NUM, false),
            ("values", Type::list(Type::Unknown), true),
            ("domain", Type::String, false),
            ("weight", NUM, false),
            ("weights", Type::list(NUM), false),
            ("curves", Type::list(points_type(3, Unit::Length)), false),
            ("cyclic", Type::list(Type::Bool), false),
            ("network", network::ty(), false),
            ("geometry", Type::Unknown, false),
        ],
        Type::list(Type::Unknown),
    )
}

pub(super) fn checked_result(args: &BTreeMap<String, Type>) -> Result<Type, String> {
    geometry_domain::check_source(args)?;
    let Type::List(item, _) = &args["values"] else {
        return Err("expected a homogeneous field list".into());
    };
    let (kind, unit) = Kind::domain(item)?;
    if kind == Kind::Bool {
        return Err("cannot blur Boolean values".into());
    }
    Ok(Type::list(kind.domain_ty(unit)))
}

fn apply(
    a: Args<'_>,
    n: usize,
    groups: &[impl AsRef<[usize]>],
    iterations: usize,
) -> Result<Value, String> {
    let Value::List(values) = a.req("values")? else {
        return Err("expected an attribute list".into());
    };
    if values.len() != n {
        return Err(format!("expected {n} values for the chosen domain"));
    }
    let (kind, unit) = Kind::domain(&values.element_type)?;
    let mut field = kind.decode_rows(values)?;
    let changed = topology::diffuse(a, &mut field, groups, iterations, Some(kind))?;
    // Keep exact fractions and source colors when untouched.
    Ok(Value::List(values.try_map_values(
        kind.domain_ty(unit),
        |i, v| {
            if changed[i] {
                kind.domain_value(field[i], unit)
            } else {
                Ok(v.clone())
            }
        },
    )?))
}

pub(super) fn evaluate(
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let carrier = geometry_domain::carrier(a)?;
    let g = Args::new(&carrier);
    let key = elements::source(|k| carrier.contains_key(k))?;
    let domain = a.str_or("domain", context::default_domain(key))?;
    geometry_domain::validate_domain(key, domain)?;
    let iterations = a.usize_in("iterations", 0, 1024, 1)?;
    if matches!(key, "mesh" | "network") && g.opt(key).is_some() {
        let (mesh, graph, [n, e, f, c, ..]) = context::mesh(g, domain != "corner", &mut reserve)?;
        let mut cost = point_cost(n.max(c).max(e) * 2);
        cost.work = (n + 2 * c) * (iterations + 8) + 4 * e.max(c) * iterations;
        cost.bytes = (n + e.max(c)) * size_of::<[DVec4; 8]>();
        reserve(cost)?;
        if domain == "corner" {
            // A corner receives contributions from the other corners of the
            // same triangle and all other corners touching its vertex.
            let mut rows = topology::vertex_corners(&mesh);
            rows.extend((0..f).map(|i| vec![3 * i, 3 * i + 1, 3 * i + 2]));
            return apply(a, c, &rows, iterations);
        }
        let graph = graph.unwrap();
        return match domain {
            "point" => apply(a, n, &graph.edges, iterations),
            "edge" => apply(a, e, &graph.vertex_edges(), iterations),
            "face" => {
                let mut by_edge = graph.corners;
                for corner in by_edge.iter_mut().flatten() {
                    *corner /= 3;
                }
                apply(a, f, &by_edge, iterations)
            }
            _ => unreachable!(),
        };
    }
    let counts = context::inspect(g, key, false, &mut reserve)?;
    let n = context::domain_size(domain, counts)?;
    let connected = key == "curves" && domain == "point";
    let mut cost = point_cost(2 * n);
    cost.work = n * 4 + if connected { n * iterations * 5 } else { 0 };
    cost.bytes = n * (size_of::<[usize; 2]>() + size_of::<[DVec4; 3]>());
    reserve(cost)?;
    let mut edges = Vec::new();
    if connected {
        let curves = g.list("curves")?;
        let cyclic = topology::bool_field(g, "cyclic", curves.len(), false)?;
        edges.reserve(n);
        let mut start = 0;
        for (curve, closed) in curves.iter().zip(cyclic) {
            let end = start + curve.list()?.len();
            topology::curve_edges(&mut edges, start, end, closed);
            start = end;
        }
    }
    // Points without edges, whole splines and instances have no adjacency.
    apply(a, n, &edges, iterations)
}
