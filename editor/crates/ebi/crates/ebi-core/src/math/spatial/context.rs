//! Resolve geometry-dependent index and ID fields in the carrier's current order.
use super::*;
use std::collections::BTreeMap;

pub(super) const DOMAINS: [&str; 6] = ["point", "edge", "face", "corner", "curve", "instance"];
const COUNTS: [&str; 6] = [
    "point_count",
    "edge_count",
    "face_count",
    "corner_count",
    "curve_count",
    "instance_count",
];

pub(super) fn signature(op: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    let mut params = vec![("geometry", Type::Unknown, true)];
    let result = match op {
        Op::DomainSize => Type::record(COUNTS.map(|name| (name, NUM))),
        Op::SetId => {
            params.extend([
                ("ids", strands::field_type(NUM), false),
                ("selection", selection_type(), false),
            ]);
            Type::Unknown
        }
        Op::InputIndex | Op::InputId => {
            params.push(("domain", Type::string_choices(DOMAINS), false));
            Type::list(NUM)
        }
        _ => unreachable!(),
    };
    (params, result)
}

pub(super) fn id_column(key: &str) -> &'static str {
    match key {
        "curves" | "network" => "point_ids",
        _ => "ids",
    }
}

pub(super) fn checked_result(
    op: Op,
    args: &BTreeMap<String, Type>,
    result: Type,
) -> Result<Type, String> {
    let mut fields = elements::carrier_types(args)?;
    if op != Op::SetId {
        return Ok(result);
    }
    let key = elements::source(|k| fields.contains_key(k))?;
    if key != "mesh" {
        fields.insert(id_column(key).into(), Type::list(NUM));
    }
    Ok(Type::Record(fields))
}

pub(super) fn validate(
    g: Args<'_>,
    reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<[usize; 2], String> {
    let key = elements::source(|k| g.get(k).is_some())?;
    let [points, _, _, _, _, instances] = inspect(g, key, false, reserve)?;
    Ok([points, instances])
}

// Only Domain Size and explicit edge queries need triangle adjacency. A network
// carries its edges explicitly and always validates them against its triangles.
pub(super) fn inspect(
    g: Args<'_>,
    key: &str,
    mesh_edges: bool,
    reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<[usize; 6], String> {
    let mut counts = [0; 6];
    let [points, _, _, _, curves, instances] = &mut counts;
    let rows = match (key, g.opt(key)) {
        (_, None) => 0,
        ("instances" | "strands" | "batches", Some(input)) => {
            *instances = instances::batches(input, reserve)?.1;
            *instances
        }
        ("mesh" | "network", Some(_)) => {
            return mesh(g, mesh_edges, reserve).map(|(_, _, sizes)| sizes);
        }
        ("curves", Some(input)) => {
            let lines = input.list()?;
            *curves = lines.len();
            reserve(point_cost(*curves))?;
            *points = topology::curve_point_count(lines)?;
            *curves
        }
        (_, Some(input)) => {
            *points = input.list()?.len();
            *points
        }
    };
    validate_columns(g, rows, counts, reserve)?;
    Ok(counts)
}

type MeshContext = (geometry::Mesh, Option<topology::Topology>, [usize; 6]);
pub(super) fn mesh(
    g: Args<'_>,
    mesh_edges: bool,
    reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<MeshContext, String> {
    let (mesh, mut graph) = topology::mesh_or_network(g, reserve)?;
    let points = mesh.points.len();
    let faces = mesh.faces.len();
    if graph.is_none() && mesh_edges {
        let n = points + 3 * faces;
        reserve(NativeCost {
            work: n * (1 + n.max(1).ilog2() as usize),
            bytes: n * size_of::<topology::Topology>(),
            output_bytes: 0,
        })?;
        graph = Some(topology::Topology::new(&mesh));
    }
    let edges = graph.as_ref().map_or(0, |g| g.edges.len());
    let counts = [points, edges, faces, 3 * faces, 0, 0];
    validate_columns(g, faces, counts, reserve)?;
    Ok((mesh, graph, counts))
}

pub(super) fn validate_columns(
    g: Args<'_>,
    rows: usize,
    [points, edges, faces, corners, curves, instances]: [usize; 6],
    reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<(), String> {
    if rows > MAX_POINTS || points > MAX_POINTS {
        return Err("geometry exceeds the element limit".into());
    }
    for (name, n) in [
        ("fields", rows),
        ("point_fields", points),
        ("edge_fields", edges),
        ("face_fields", faces),
        ("corner_fields", corners),
    ] {
        if let Some(value) = g.opt(name) {
            elements::validate_columns(value, name, n, reserve)?;
        }
    }
    guides::column(g, "cyclic", curves)?;
    guides::column(g, "colors", points)?;
    // A carrier has a single source, either points or placements.
    for name in ["radii", "tilts"] {
        guides::column(g, name, points + instances)?;
    }
    for (name, n) in [("ids", rows), ("point_ids", points)] {
        if let Some(ids) = guides::column(g, name, n)? {
            reserve(point_cost(n))?;
            for id in ids {
                elements::signed(id)?;
            }
        }
    }
    Ok(())
}

// On triangle meshes the carrier's "ids" belong to faces. Use the mesh's named
// point attribute so IDs participate in vertex remapping and attribute reads.
pub(super) fn mesh_id<'a>(
    mesh: &'a Value,
    n: usize,
    reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Option<&'a Value>, String> {
    let Some(attrs) = Args::new(mesh.fields()?).opt_list("attributes")? else {
        return Ok(None);
    };
    reserve(point_cost(attrs.len()))?;
    for attr in attrs {
        let item = Args::new(attr.fields()?);
        if item.str("name")? == "id" && item.str("domain")? == "point" {
            let values = item.req("values")?;
            if values.list()?.len() != n || attributes::Kind::read(values)?.ty() != NUM {
                return Err("expected one numeric id per mesh point".into());
            }
            for id in values.list()? {
                elements::signed(id)?;
            }
            return Ok(Some(values));
        }
    }
    Ok(None)
}

pub(super) fn default_domain(key: &str) -> &'static str {
    match key {
        "instances" | "strands" | "batches" => "instance",
        _ => "point",
    }
}

pub(super) fn checked_field_context(args: &BTreeMap<String, Type>) -> Result<bool, String> {
    if args.contains_key("geometry") {
        elements::carrier_types(args)?;
        Ok(true)
    } else if args.contains_key("domain") {
        Err("domain requires geometry".into())
    } else {
        Ok(false)
    }
}

pub(super) fn field_count(
    a: Args<'_>,
    reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<usize, String> {
    let g = Args::new(a.fields("geometry")?);
    let key = elements::source(|k| g.get(k).is_some())?;
    let domain = a.str_or("domain", default_domain(key))?;
    geometry_domain::validate_domain(key, domain)?;
    domain_size(domain, inspect(g, key, domain == "edge", reserve)?)
}

pub(super) fn domain_size(domain: &str, counts: [usize; 6]) -> Result<usize, String> {
    let row = DOMAINS
        .iter()
        .position(|&d| d == domain)
        .ok_or("invalid geometry domain")?;
    let n = counts[row];
    if n > MAX_POINTS {
        return Err("domain exceeds the field size limit".into());
    }
    Ok(n)
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let mut out = elements::carrier(a)?;
    let g = Args::new(&out);
    let key = elements::source(|k| g.get(k).is_some())?;
    let target = default_domain(key);
    let domain = a.str_or("domain", target)?;
    let counts = inspect(
        g,
        key,
        op == Op::DomainSize || domain == "edge",
        &mut reserve,
    )?;
    if op == Op::DomainSize {
        return Ok(Value::record(
            COUNTS
                .into_iter()
                .zip(counts.map(|n| Value::scalar(n as u64))),
        ));
    }
    let n = domain_size(domain, counts)?;
    reserve(point_cost(n))?;
    if op == Op::InputIndex || domain != target {
        return Ok(topology::indices(0..n));
    }
    let mesh = g.opt("mesh");
    let previous = match (key, mesh) {
        ("mesh", Some(value)) => mesh_id(value, n, &mut reserve)?,
        ("mesh", None) => None,
        _ => g.opt(id_column(key)),
    };
    if op == Op::InputId {
        return Ok(previous.cloned().unwrap_or_else(|| topology::indices(0..n)));
    }
    let selection = topology::mask(a, n)?;
    let old = previous.map(Value::list).transpose()?;
    let ids = if a.opt("ids").is_some() {
        sockets::read(a, "ids", n, 0, sockets::Shape::Scalar, elements::signed)?
    } else {
        (0..n as i32).collect()
    };
    // The first write allocates a zero-filled column, even for an empty mask.
    let rows = ids
        .into_iter()
        .enumerate()
        .map(|(i, id)| {
            if selection[i] {
                Value::scalar(i64::from(id))
            } else {
                old.map_or_else(|| Value::scalar(0), |values| values[i].clone())
            }
        })
        .collect();
    let values = Value::List(crate::List::typed(NUM, rows));
    if let Some(mesh) = mesh {
        let args = ArgMap::from_iter([
            ("mesh".to_owned(), mesh.clone()),
            ("name".to_owned(), Value::String("id".into())),
            ("values".to_owned(), values),
        ]);
        let updated = attributes::evaluate(Op::Store, Args::new(&args), reserve)?;
        let optional = matches!(g.get("mesh"), Some(Value::Some(_)));
        out.insert(
            "mesh".into(),
            if optional {
                Value::some(updated)
            } else {
                updated
            },
        );
    } else if key != "mesh" {
        out.insert(id_column(key).into(), values);
    }
    Ok(Value::Record(out))
}
