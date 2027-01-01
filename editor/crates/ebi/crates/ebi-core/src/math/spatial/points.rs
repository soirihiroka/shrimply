//! World-space point cloud measurements and neighborhood operations.
use super::{geometry::Mesh, topology::indices, *};
use nalgebra::{Matrix3, Vector3};
use rstar::{RTree, RTreeNum, primitives::GeomWithData};
use std::collections::BTreeMap;

pub(super) fn bounds(points: &[[f64; 3]]) -> Result<(DVec3, DVec3), String> {
    if points.is_empty() {
        return Err("expected nonempty point set".into());
    }
    let mut lo = DVec3::from_array(points[0]);
    let mut hi = lo;
    for &p in &points[1..] {
        let p = DVec3::from_array(p);
        lo = lo.min(p);
        hi = hi.max(p);
    }
    Ok((lo, hi))
}

pub(super) fn bounds_value(lo: DVec3, hi: DVec3) -> Result<Value, String> {
    let v = |p: DVec3| numbers(p.to_array(), Unit::Length);
    Ok(Value::record([
        ("min", v(lo)?),
        ("max", v(hi)?),
        ("center", v((lo + hi) * 0.5)?),
        ("size", v(hi - lo)?),
    ]))
}

pub(super) type Neighbors = Vec<Option<(usize, f64)>>;

fn nearest(
    a: Args<'_>,
    points: &[[f64; 3]],
    reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Neighbors, String> {
    reserve(NativeCost {
        work: 64 * points.len(),
        bytes: points.len() * size_of::<[usize; 40]>(),
        ..point_cost(3 * points.len())
    })?;
    let groups = guides::groups(a, "groups", points.len())?;
    let queries = a
        .opt("queries")
        .map(|v| read_points::<3>(v, Unit::Length))
        .transpose()?;
    let samples = queries.as_deref().unwrap_or(points);
    let mut cost = point_cost(samples.len());
    cost.work = 32 * samples.len();
    cost.bytes = samples.len() * size_of::<[usize; 8]>();
    reserve(cost)?;
    let sample_groups = if queries.is_some() {
        Some(guides::groups(a, "sample_groups", samples.len())?)
    } else {
        if a.opt("sample_groups").is_some() {
            return Err("sample_groups requires queries".into());
        }
        None
    };
    let mut trees = BTreeMap::new();
    for rows in guides::group_indices(&groups, &[]) {
        let key = groups[rows[0]];
        // At coincident coordinates only the lowest two IDs can win,
        // even for a self query. Limit tie traversal in dense piles.
        let mut counts = std::collections::HashMap::new();
        let items = rows
            .into_iter()
            .filter_map(|i| {
                let p = points[i];
                let key = p.map(|v| if v == 0. { 0 } else { v.to_bits() });
                let count = counts.entry(key).or_insert(0);
                *count += 1;
                (*count <= 2).then_some(GeomWithData::new(p, i))
            })
            .collect();
        trees.insert(key, RTree::bulk_load(items));
    }
    let targets = sample_groups.as_ref().unwrap_or(&groups);
    let mut hits = Vec::with_capacity(samples.len());
    for (i, &p) in samples.iter().enumerate() {
        let mut best = None;
        let mut distance = f64::INFINITY;
        if let Some(tree) = trees.get(&targets[i]) {
            let mut ties = 0;
            for (item, d2) in tree.nearest_neighbor_iter_with_distance_2(p) {
                if d2 > distance {
                    break;
                }
                if queries.is_none() && item.data == i {
                    continue;
                }
                distance = d2;
                best = Some(best.map_or(item.data, |j: usize| j.min(item.data)));
                ties += 1;
            }
            if ties > 1 {
                reserve(NativeCost {
                    work: ties * 8,
                    ..point_cost(0)
                })?;
            }
        }
        hits.push(best.map(|id| (id, distance.sqrt())));
    }
    Ok(hits)
}

pub(super) fn nearest_result(
    hits: &[Option<(usize, f64)>],
    exclude_self: bool,
) -> Result<Value, String> {
    let absent = if exclude_self { -1 } else { 0 };
    let mut ids = Vec::with_capacity(hits.len());
    let mut distances = Vec::with_capacity(hits.len());
    let mut valid = Vec::with_capacity(hits.len());
    for hit in hits {
        valid.push(hit.is_some());
        ids.push(Value::scalar(hit.map_or(absent, |(i, _)| i as i64)));
        distances.push(hit.map_or(0., |(_, d)| d));
    }
    Ok(Value::record([
        ("indices", Value::List(crate::List::typed(NUM, ids))),
        ("distances", numbers(distances, Unit::Length)?),
        ("has_neighbor", topology::flags(valid)),
    ]))
}

// Claim remaining neighbors in source order. Connected mode also grows
// from each claimed neighbor, retaining the original transitive weld.
fn claim<T: RTreeNum>(
    points: &[[T; 3]],
    rows: Vec<usize>,
    radius: T,
    connected: bool,
    roots: &mut [usize],
) {
    if rows.len() < 2 {
        return;
    }
    let mut tree = RTree::bulk_load(
        rows.iter()
            .map(|&i| GeomWithData::new(points[i], i))
            .collect(),
    );
    let mut queue = Vec::new();
    for i in rows {
        if roots[i] != i {
            continue;
        }
        tree.remove(&GeomWithData::new(points[i], i));
        queue.push(i);
        while let Some(j) = queue.pop() {
            for hit in tree.drain_within_distance(points[j], radius * radius) {
                roots[hit.data] = i;
                if connected {
                    queue.push(hit.data);
                }
            }
        }
    }
}

fn partition(a: Args<'_>, op: Op, points: &[[f64; 3]]) -> Result<Vec<Vec<usize>>, String> {
    let n = points.len();
    let selected = topology::mask(a, n)?;
    if op == Op::MergePoints && a.opt("groups").is_none() {
        return Ok((0..n).map(|i| vec![i]).collect());
    }
    let groups = guides::groups(a, "groups", n)?;
    let buckets = guides::group_indices(&groups, &selected);
    if op == Op::MergePoints {
        let untouched = (0..n).filter(|&i| !selected[i]).map(|i| vec![i]);
        let mut groups: Vec<_> = untouched.chain(buckets).collect();
        if a.opt("points").is_none() {
            groups.sort_unstable_by_key(|g| g[0]);
        }
        return Ok(groups);
    }
    let threshold = a.nonnegative_f64_unit("distance", Unit::Length, 0.)?;
    let mut roots: Vec<_> = (0..n).collect();
    match a.str_or("mode", "connected")? {
        "connected" => {
            for indices in buckets {
                claim(points, indices, threshold, true, &mut roots);
            }
        }
        "representative" => {
            // Match the precision of Blender's spatial lookup at threshold ties.
            let single: Vec<_> = points.iter().map(|p| p.map(|v| v as f32)).collect();
            let radius = threshold as f32;
            if !radius.is_finite() || single.iter().flatten().any(|v| !v.is_finite()) {
                return Err(
                    "representative distance lookup requires finite float32 coordinates".into(),
                );
            }
            for indices in buckets {
                claim(&single, indices, radius, false, &mut roots);
            }
        }
        _ => return Err("mode must be connected or representative".into()),
    }
    let mut rows = vec![Vec::new(); n];
    for (i, root) in roots.into_iter().enumerate() {
        rows[root].push(i);
    }
    rows.retain(|v| !v.is_empty());
    Ok(rows)
}

fn merged_fields(
    a: Args<'_>,
    n: usize,
    groups: &[Vec<usize>],
    out: &mut ArgMap,
    reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<(), String> {
    let first = || groups.iter().map(|g| g[0]);
    out.insert("indices".into(), indices(first()));
    if let Some(ids) = a.opt("point_ids") {
        let input = guides::groups(a, "point_ids", n)?;
        let column = if a.opt("points").is_some() {
            elements::gather(ids, n, first())?
        } else {
            // Mesh vertex IDs follow integer attribute mixing. Point clouds
            // above retain the first member's ID even when the group grows.
            let ids = input
                .iter()
                .copied()
                .map(super::super::to_f64)
                .collect::<Result<Vec<_>, _>>()?;
            let items = groups
                .iter()
                .map(|group| {
                    if group.len() == 1 {
                        return Value::scalar(input[group[0]]);
                    }
                    let sum = group.iter().map(|&i| ids[i]).sum::<f64>();
                    let mean = sum * f64::from(1. / group.len() as f32);
                    Value::scalar(mean.round() as i64)
                })
                .collect();
            Value::List(crate::List::typed(NUM, items))
        };
        out.insert("point_ids".into(), column);
    }
    if let Some(fields) = a.opt("fields") {
        let mut result = OrdMap::new();
        for (name, field) in fields.fields()? {
            let kind = attributes::Kind::read(field)?;
            let values = field.list()?;
            if values.len() != n {
                return Err(format!("expected {n} entries in field '{name}'"));
            }
            let mut cost = point_cost(2 * groups.len());
            cost.work = n * (kind.width() + 1);
            reserve(cost)?;
            let mixed = groups
                .iter()
                .map(|g| kind.reduce(g.iter().map(|&i| &values[i]), false))
                .collect::<Result<Vec<_>, _>>()?;
            result.insert(
                name.clone(),
                Value::List(crate::List::typed(kind.ty(), mixed)),
            );
        }
        out.insert("fields".into(), Value::Record(result));
    }
    Ok(())
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let (mut mesh, graph) = if let Some(input) = a.opt("points") {
        (
            Mesh {
                points: read_points(input, Unit::Length)?,
                ..Default::default()
            },
            None,
        )
    } else {
        topology::mesh_or_network(a, &mut reserve)?
    };
    let points = &mesh.points;
    let n = points.len();
    if op == Op::Nearest {
        let hits = nearest(a, points, &mut reserve)?;
        return nearest_result(&hits, a.opt("queries").is_none());
    }
    if n == 0 && !matches!(op, Op::Cluster | Op::MergePoints) {
        return Err("point set is empty".into());
    }
    let mut cost = point_cost(3 * n + mesh.faces.len());
    cost.work = 64 * n;
    if matches!(op, Op::Cluster | Op::MergePoints | Op::MergeDistance) {
        cost.bytes = n * size_of::<[usize; 40]>();
    }
    reserve(cost)?;
    if op == Op::Bounds {
        let (lo, hi) = bounds(points)?;
        return bounds_value(lo, hi);
    }
    if op == Op::Principal {
        let mut mean = Vector3::zeros();
        let mut cov = Matrix3::zeros();
        for (i, p) in points.iter().enumerate() {
            let x = Vector3::from_row_slice(p);
            let delta = x - mean;
            mean += delta / ((i + 1) as f64);
            cov += delta * (x - mean).transpose();
        }
        let eig = (cov / (n as f64)).symmetric_eigen();
        let mut order = [0usize, 1, 2];
        order.sort_by(|&i, &j| eig.eigenvalues[j].total_cmp(&eig.eigenvalues[i]));
        let axes = order.map(|j| [0, 1, 2].map(|i| eig.eigenvectors[(i, j)]));
        return Ok(Value::record([
            ("center", numbers(mean.iter().copied(), Unit::Length)?),
            ("axes", vector_list(&axes, Unit::Number)?),
            (
                "variances",
                numbers(order.map(|j| eig.eigenvalues[j].max(0.)), Unit::Number)?,
            ),
        ]));
    }
    if op == Op::BoxSelection || op == Op::SphereSelection {
        let center = DVec3::from_array(read_vector(a.req("center")?, Unit::Length)?);
        let inside = if op == Op::BoxSelection {
            let half = read_vector::<3>(a.req("size")?, Unit::Length)?.map(|s| s * 0.5);
            if half.iter().any(|&x| x < 0.) {
                return Err("negative selection size".into());
            }
            points
                .iter()
                .map(|&p| {
                    Value::Bool(
                        (DVec3::from_array(p) - center)
                            .to_array()
                            .iter()
                            .zip(half)
                            .all(|(x, h)| x.abs() <= h),
                    )
                })
                .collect()
        } else {
            let r = a.positive_f64("radius", 0.)?;
            points
                .iter()
                .map(|&p| Value::Bool(DVec3::from_array(p).distance_squared(center) <= r * r))
                .collect()
        };
        return Ok(Value::List(inside));
    }
    let groups = partition(a, op, points)?;
    let mut clusters = vec![0; n];
    let mut centers = Vec::with_capacity(groups.len());
    let mut sizes = Vec::with_capacity(groups.len());
    for (id, group) in groups.iter().enumerate() {
        let mut sum = DVec3::ZERO;
        for &i in group {
            clusters[i] = id;
            sum += mesh.point(i);
        }
        centers.push((sum / group.len() as f64).to_array());
        sizes.push(group.len());
    }
    if op != Op::MergeDistance {
        let mut result = OrdMap::new();
        if op == Op::MergePoints {
            merged_fields(a, n, &groups, &mut result, &mut reserve)?;
        } else {
            result.insert(
                "cluster_ids".into(),
                indices(clusters.iter().map(|&k| groups[k][0])),
            );
        }
        let original = match a.opt("network") {
            Some(net) => Some(Args::new(net.fields()?).list("points")?),
            None => a.opt("points").map(Value::list).transpose()?,
        };
        let positions = centers
            .iter()
            .zip(&groups)
            .map(|(&center, group)| {
                if let Some(rows) = original
                    && group.len() == 1
                {
                    return Ok(rows[group[0]].clone());
                }
                numbers(center, Unit::Length)
            })
            .collect::<Result<Vec<_>, String>>()?;
        let positions = Value::List(crate::List::typed(Type::vec(LEN, 3), positions));
        if a.opt("points").is_none() {
            let edge_bound = graph
                .as_ref()
                .map_or(3 * mesh.faces.len(), |g| g.edges.len());
            let mut cost = point_cost(2 * centers.len() + 2 * edge_bound + mesh.faces.len());
            cost.work *= 32;
            cost.bytes = (n + edge_bound + mesh.faces.len()) * size_of::<[usize; 24]>();
            reserve(cost)?;
            let graph = graph.unwrap_or_else(|| topology::Topology::new(&mesh));
            result.insert(
                "network".into(),
                network::weld(&mesh, &graph, positions.clone(), &clusters, &sizes)?,
            );
        }
        result.insert("points".into(), positions);
        result.insert("ids".into(), indices(clusters));
        result.insert("sizes".into(), indices(sizes));
        return Ok(Value::Record(result));
    }
    if !mesh.uvs.is_empty() {
        let mut uvs = vec![[0.; 2]; centers.len()];
        for (uv, &i) in mesh.uvs.iter().zip(&clusters) {
            for j in 0..2 {
                uvs[i][j] += uv[j] / sizes[i] as f64;
            }
        }
        mesh.uvs = uvs;
    }
    mesh.points = centers;
    mesh.faces.retain_mut(network::weld_faces(&clusters));
    mesh.compact();
    mesh.finish(a.map)
}

pub(super) fn checked_nearest(args: &BTreeMap<String, Type>, result: Type) -> Result<Type, String> {
    if ["mesh", "points", "network"]
        .iter()
        .any(|&k| args.contains_key(k))
    {
        return Err("geometry already provides the nearest source".into());
    }
    if args.contains_key("sample_groups") && !args.contains_key("queries") {
        return Err("sample_groups requires queries".into());
    }
    let source = elements::carrier_types(args)?;
    let key = elements::source(|k| source.contains_key(k))?;
    if key == "elements" && !points_type(3, Unit::Length).accepts(&source[key]) {
        return Err("expected 3D positions in geometry.elements".into());
    }
    let Type::Record(mut out) = result else {
        unreachable!()
    };
    out.insert("ids".into(), Type::list(NUM));
    let mut merged = BTreeMap::new();
    for &(column, _) in named::domains(key) {
        let Some(Type::Record(fields)) = source.get(column) else {
            continue;
        };
        for (name, field) in fields {
            let item = geometry_domain::item_type(field)?;
            if merged.insert(name.clone(), Type::list(item)).is_some() {
                return Err(format!("duplicate nearest field {name}"));
            }
        }
    }
    if !merged.is_empty() {
        out.insert("fields".into(), Type::Record(merged));
    }
    Ok(Type::Record(out))
}

pub(super) fn nearest_geometry(
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let carrier = elements::carrier(a)?;
    let g = Args::new(&carrier);
    let key = elements::source(|k| carrier.contains_key(k))?;
    let domain = a.str_or("domain", context::default_domain(key))?;
    geometry_domain::validate_domain(key, domain)?;
    let surface = matches!(key, "mesh" | "network");
    let external = a.opt("queries").is_some();
    if !external && matches!(domain, "edge" | "face" | "corner") {
        return Err("edge, face and corner nearest require queries".into());
    }

    // Reuse one decoded mesh and one adjacency for both spatial queries and
    // attribute conversion, including networks with explicit loose edges.
    let (mesh, graph) = if surface && g.opt(key).is_some() {
        let (mesh, graph, _) = context::mesh(g, domain == "edge", &mut reserve)?;
        (mesh, graph)
    } else {
        if surface {
            context::validate(g, &mut reserve)?;
        }
        (Mesh::default(), None)
    };
    let topology =
        std::cell::LazyCell::new(|| graph.unwrap_or_else(|| topology::Topology::new(&mesh)));
    let hits = if !surface {
        let rows = read_geometry::evaluate(Op::InputPosition, a, &mut reserve)?;
        nearest(a, &read_points(&rows, Unit::Length)?, &mut reserve)?
    } else if domain == "point" {
        nearest(a, &mesh.points, &mut reserve)?
    } else {
        surface::nearest(a, &mesh, &topology, &mut reserve)?
    };
    let Value::Record(mut out) = nearest_result(&hits, !external)? else {
        unreachable!()
    };
    reserve(NativeCost {
        bytes: hits.len() * size_of::<usize>(),
        ..point_cost(hits.len())
    })?;
    // A miss in an external query has public index zero. Keep it distinct
    // from a real hit on row zero when transferring IDs and captured values.
    let rows = hits
        .iter()
        .map(|hit| hit.map_or(usize::MAX, |(i, _)| i))
        .collect::<Vec<_>>();
    let sample = |values: &Value| {
        let Value::List(list) = values else {
            return Err("expected a field list".into());
        };
        lookup::lookup(list, &rows, None)
    };
    let ids = if domain != context::default_domain(key) {
        None
    } else if let Some(input) = g.opt("mesh") {
        context::mesh_id(input, mesh.points.len(), &mut reserve)?
    } else if key == "mesh" {
        None
    } else {
        g.opt(context::id_column(key))
    };
    let sampled = if let Some(ids) = ids {
        sample(ids)?
    } else {
        indices(hits.iter().map(|hit| hit.map_or(0, |(i, _)| i)))
    };
    out.insert("ids".into(), sampled);
    let mut merged = ArgMap::new();
    for &(column, from) in named::domains(key) {
        let Some(fields) = g.opt(column) else {
            continue;
        };
        let fields = fields.fields()?;
        reserve(point_cost(fields.len().saturating_mul(1 + rows.len())))?;
        for (name, values) in fields {
            let adapted;
            let field = if from == domain {
                values
            } else {
                adapted = if surface {
                    let size = mesh.points.len()
                        + 3 * mesh.faces.len()
                        + if key == "network" {
                            topology.edges.len()
                        } else {
                            0
                        };
                    reserve(NativeCost {
                        work: size * 16,
                        bytes: size * size_of::<[f64; 10]>(),
                        ..point_cost(size)
                    })?;
                    attributes::adapt(&mesh, &topology, values, from, domain)?
                } else {
                    geometry_domain::adapt(g, values, from, domain, &mut reserve)?
                };
                &adapted
            };
            merged.insert(name.clone(), sample(field)?);
        }
    }
    if !merged.is_empty() {
        out.insert("fields".into(), Value::Record(merged));
    }
    Ok(Value::Record(out))
}
