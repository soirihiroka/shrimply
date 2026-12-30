//! Resolve adjacency in the current mesh's index space, before any domain conversion.
use super::{
    guides::{query_count, query_field},
    topology::indices,
    *,
};
use crate::Fraction;
use std::collections::BTreeMap;

pub(super) fn signature(op: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    let mut params = vec![
        ("geometry", Type::Unknown, false),
        ("indices", strands::field_type(NUM), false),
    ];
    let result = match op {
        Op::EdgesOfCorner => {
            Type::record([("next", Type::list(NUM)), ("previous", Type::list(NUM))])
        }
        Op::FaceOfCorner => {
            Type::record([("faces", Type::list(NUM)), ("offsets", Type::list(NUM))])
        }
        Op::VertexOfCorner => Type::list(NUM),
        Op::OffsetCornerInFace => {
            params.push(("offsets", strands::field_type(NUM), false));
            Type::list(NUM)
        }
        _ => {
            params.extend([
                ("sort_indices", strands::field_type(NUM), false),
                ("weights", strands::field_type(NUM), false),
            ]);
            Type::record([("indices", Type::list(NUM)), ("totals", Type::list(NUM))])
        }
    };
    params.extend([
        ("mesh", Series::ty(), false),
        ("network", network::ty(), false),
    ]);
    (params, result)
}

pub(super) fn checked_result(
    op: Op,
    args: &BTreeMap<String, Type>,
    result: Type,
) -> Result<Type, String> {
    if ["mesh", "network", "geometry"]
        .into_iter()
        .filter(|k| args.contains_key(*k))
        .count()
        != 1
    {
        return Err("choose exactly one of mesh, network or geometry".into());
    }
    if args.contains_key("geometry") {
        let fields = elements::carrier_types(args)?;
        if !fields.contains_key("mesh") && !fields.contains_key("network") {
            return Err("expected mesh or network geometry".into());
        }
        if op == Op::ScaleElements {
            return Ok(Type::Record(fields));
        }
    }
    Ok(result)
}

// Sort once per source group even when a field requests many ranks in the same group.
pub(super) fn ranked(
    a: Args<'_>,
    n: usize,
    item_count: usize,
    mut buckets: Vec<Vec<usize>>,
) -> Result<Value, String> {
    let ids = query_field(a, "indices", n, |i| i as i128)?;
    let ranks = query_field(a, "sort_indices", n, |_| 0)?;
    guides::sort_buckets(a, item_count, &mut buckets)?;
    let mut selected = Vec::with_capacity(n);
    let mut totals = Vec::with_capacity(n);
    for i in 0..n {
        let row = usize::try_from(ids(i)).ok().and_then(|id| buckets.get(id));
        if let Some(items) = row.filter(|v| !v.is_empty()) {
            selected.push(items[ranks(i).rem_euclid(items.len() as i128) as usize]);
            totals.push(items.len());
        } else {
            selected.push(0);
            totals.push(0);
        }
    }
    Ok(Value::record([
        ("indices", indices(selected)),
        ("totals", indices(totals)),
    ]))
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let needs_edges = matches!(
        op,
        Op::CornersOfEdge | Op::EdgesOfVertex | Op::EdgesOfCorner
    );
    let (mesh, graph, _) = topology::mesh_graph(a, needs_edges, &mut reserve)?;
    let corners = mesh.faces.len() * 3;
    let (groups, items) = match op {
        Op::CornersOfVertex => (mesh.points.len(), corners),
        Op::CornersOfEdge => (graph.edges.len(), corners),
        Op::CornersOfFace => (mesh.faces.len(), corners),
        Op::EdgesOfVertex => (mesh.points.len(), graph.edges.len()),
        _ => (corners, 0),
    };
    let n = query_count(a, groups)?;
    let entries = if op == Op::EdgesOfVertex {
        2 * items
    } else {
        items
    };
    let mut cost = point_cost(n);
    cost.work += entries;
    cost.bytes = n * size_of::<[i128; 3]>() + entries * size_of::<usize>();
    if matches!(
        op,
        Op::CornersOfVertex | Op::EdgesOfVertex | Op::CornersOfFace
    ) {
        cost.bytes += groups * size_of::<Vec<usize>>();
    }
    if matches!(a.opt("weights"), Some(Value::List(_))) {
        cost.work += entries * items.max(1).ilog2() as usize;
        cost.bytes += items * size_of::<Fraction>();
    }
    reserve(cost)?;
    let buckets = match op {
        Op::CornersOfVertex => topology::vertex_corners(&mesh),
        Op::CornersOfEdge => graph.corners,
        Op::CornersOfFace => (0..groups).map(|i| (3 * i..3 * i + 3).collect()).collect(),
        Op::EdgesOfVertex => graph.vertex_edges(),
        _ => return corner_field(op, a, n, &mesh, &graph),
    };
    ranked(a, n, items, buckets)
}

fn corner_field(
    op: Op,
    a: Args<'_>,
    n: usize,
    mesh: &geometry::Mesh,
    graph: &topology::Topology,
) -> Result<Value, String> {
    let ids = query_field(a, "indices", n, |i| i as i128)?;
    let offsets = query_field(a, "offsets", n, |_| 0)?;
    let rows = (0..n).map(|i| {
        let id = usize::try_from(ids(i)).unwrap_or(usize::MAX);
        let (face, local) = (id / 3, id % 3);
        if face >= mesh.faces.len() {
            return (0, 0);
        }
        match op {
            Op::EdgesOfCorner => {
                let edges = graph.face_edges[face];
                (edges[local], edges[(local + 2) % 3])
            }
            Op::FaceOfCorner => (face, local),
            Op::VertexOfCorner => (mesh.faces[face][local], 0),
            Op::OffsetCornerInFace => {
                let j = (local as i128 + offsets(i)).rem_euclid(3);
                (3 * face + j as usize, 0)
            }
            _ => unreachable!(),
        }
    });
    let names = match op {
        Op::EdgesOfCorner => ["next", "previous"],
        Op::FaceOfCorner => ["faces", "offsets"],
        _ => return Ok(indices(rows.map(|(x, _)| x))),
    };
    let (first, second): (Vec<_>, Vec<_>) = rows.unzip();
    Ok(Value::record([
        (names[0], indices(first)),
        (names[1], indices(second)),
    ]))
}
