//! Region operations use the same edge and corner ordering as MeshTopology3D.
use super::{
    geometry::Mesh,
    topology::{Topology, components, indices},
    *,
};
use rstar::{
    AABB, RTree,
    primitives::{GeomWithData, Rectangle},
};

fn barycentric<T: num_traits::Float>([a, b, c]: [[T; 2]; 3], uv: [T; 2]) -> Option<[T; 3]> {
    let area = |p: [T; 2], q: [T; 2]| (p[0] - a[0]) * (q[1] - a[1]) - (p[1] - a[1]) * (q[0] - a[0]);
    let det = area(b, c);
    if det.is_zero() || !det.is_finite() {
        return None;
    }
    let u = area(uv, c) / det;
    let v = area(b, uv) / det;
    Some([T::one() - u - v, u, v])
}

pub(super) fn sample(
    mesh: &Mesh,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Vec<Option<surface::Hit>>, String> {
    let captured = a.get("geometry").is_some();
    let dense = captured || a.bool_or("keep_misses", false)?;
    let reject = match a.str_or("overlap", if dense { "reject" } else { "first" })? {
        "reject" => true,
        "first" => false,
        _ => return Err("expected overlap reject or first".into()),
    };
    let source = a.opt_list("source_uvs")?;
    let (expected, domain) = match a.str_or("uv_domain", "corner")? {
        "corner" if source.is_some() => (mesh.faces.len() * 3, "corner"),
        "point" | "corner" => (mesh.points.len(), "point"),
        _ => return Err("expected uv_domain corner or point".into()),
    };
    let queries = read_points::<2>(a.req("uvs")?, Unit::Number)?;
    let count = mesh.faces.len();
    let mut cost = point_cost(queries.len() * 4);
    cost.work = count * (32 + count.max(1).ilog2() as usize) + expected + 16 * queries.len();
    cost.bytes = (queries.len() + expected) * size_of::<[f64; 2]>()
        + queries.len() * size_of::<Option<surface::Hit>>()
        + count * size_of::<[usize; 40]>();
    reserve(cost)?;
    // An unconnected UV socket gives every corner the same coordinate.
    // All UV triangles are then degenerate, including on a faceless network.
    if captured && source.is_none() && mesh.uvs.is_empty() {
        return Ok((0..queries.len()).map(|_| None).collect());
    }
    if source.map_or(mesh.uvs.len(), |v| v.len()) != expected {
        return Err(format!("expected one UV per {domain}"));
    }
    let coords = source
        .map(|values| {
            values
                .iter()
                .map(|v| read_vector(v, Unit::Number))
                .collect::<Result<Vec<_>, _>>()
        })
        .transpose()?;
    let uvs = coords.as_deref().unwrap_or(&mesh.uvs);
    let triangle = |i: usize| {
        if domain == "corner" {
            [0, 1, 2].map(|j| uvs[3 * i + j])
        } else {
            mesh.faces[i].map(|j| uvs[j])
        }
    };
    // Tolerance is in barycentric coordinates. Expand the bounds too, since
    // a point just outside a side can have two slightly negative weights.
    const EDGE: f64 = 1e-5;
    let padding = if reject { 2. * EDGE } else { 0. };
    let min_depth = if reject { -EDGE } else { -1e-10 };
    let as_float = |v: [f64; 2]| v.map(|x| x as f32);
    let coordinate = |v| {
        if captured {
            as_float(v).map(f64::from)
        } else {
            v
        }
    };
    let index = RTree::bulk_load(
        (0..mesh.faces.len())
            .map(|i| {
                let [a, b, c] = triangle(i).map(coordinate);
                let lo = [0, 1].map(|j| a[j].min(b[j]).min(c[j]));
                let hi = [0, 1].map(|j| a[j].max(b[j]).max(c[j]));
                let pad = [0, 1].map(|j| (hi[j] - lo[j]) * padding);
                GeomWithData::new(
                    Rectangle::from_corners(
                        [0, 1].map(|j| lo[j] - pad[j]),
                        [0, 1].map(|j| hi[j] + pad[j]),
                    ),
                    i,
                )
            })
            .collect(),
    );
    let mut hits = Vec::with_capacity(queries.len());
    let mut charge = |count: usize| {
        reserve(NativeCost {
            work: count * 16,
            bytes: 0,
            output_bytes: 0,
        })
    };
    let mut work = 0;
    for uv in queries.into_iter().map(coordinate) {
        let mut best = None;
        for row in index.locate_in_envelope_intersecting(AABB::from_point(uv)) {
            work += 1;
            if work == 1024 {
                charge(work)?;
                work = 0;
            }
            let i = row.data;
            let tri = triangle(i);
            let (depth, w) = if captured {
                // Socket precision and the order of the residual weight both
                // affect whether a query on a shared boundary is accepted.
                let [a, b, c] = tri.map(as_float);
                let Some([z, x, y]) = barycentric([c, a, b], as_float(uv)) else {
                    continue;
                };
                let depth = x.min(y).min(z).min(1. - x.max(y).max(z));
                if !depth.is_finite() || depth <= min_depth as f32 {
                    continue;
                }
                // Clamp each coordinate independently after testing overlap.
                (
                    f64::from(depth),
                    [x, y, z].map(|t| f64::from(t.clamp(0., 1.))),
                )
            } else {
                let Some(w) = barycentric(tri, uv) else {
                    continue;
                };
                let depth = w[0].min(w[1]).min(w[2]);
                if !depth.is_finite() || depth < min_depth {
                    continue;
                }
                (depth, w)
            };
            if let Some((face, _, prev)) = best {
                // Adjacent islands may share an edge or vertex. Only two
                // strictly interior matches make a sample ambiguous.
                if reject && depth > EDGE && prev > EDGE {
                    best = None;
                    break;
                }
                if (reject && (depth, i) < (prev, face)) || (!reject && i > face) {
                    continue;
                }
            }
            best = Some((i, w, depth));
        }
        hits.push(best.map(|(i, w, _)| {
            let p = mesh.faces[i]
                .iter()
                .zip(w)
                .map(|(&j, x)| mesh.point(j) * x)
                .sum::<DVec3>();
            surface::Hit::uv(p.to_array(), i, w)
        }));
    }
    if work > 0 {
        charge(work)?;
    }
    Ok(hits)
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let mut mesh = Mesh::read(a.req("mesh")?)?;
    let n = mesh.points.len();
    let f = mesh.faces.len();
    let mut cost = point_cost(n * 2 + f * 7);
    cost.work = (n + f) * 64;
    reserve(cost)?;
    if matches!(op, Op::Tangents | Op::Pack) && mesh.uvs.is_empty() {
        return Err("expected mesh UV coordinates".into());
    }
    if op == Op::Tangents {
        let mut us = Vec::new();
        let mut vs = Vec::new();
        for face in &mesh.faces {
            let [p, q, r] = face.map(|i| mesh.point(i));
            let [a, b, c] = face.map(|i| mesh.uvs[i]);
            let [x, y] = [0, 1].map(|j| b[j] - a[j]);
            let [u, v] = [0, 1].map(|j| c[j] - a[j]);
            let d = x * v - y * u;
            if d == 0. {
                return Err("degenerate UV triangle".into());
            }
            for (dst, vec) in [
                (&mut us, (q - p) * v - (r - p) * y),
                (&mut vs, (r - p) * x - (q - p) * u),
            ] {
                dst.push((vec / d).try_normalize().ok_or("zero tangent")?.to_array());
            }
        }
        return Ok(Value::record([
            ("u", vector_list(&us, Unit::Number)?),
            ("v", vector_list(&vs, Unit::Number)?),
        ]));
    }
    let graph = std::cell::LazyCell::new(|| Topology::new(&mesh));
    if op == Op::Regions {
        let boundaries = a.list("boundaries")?;
        if boundaries.len() != graph.edges.len() {
            return Err("expected one boundary flag per edge".into());
        }
        let mut adj = vec![vec![]; f];
        for (corners, flag) in graph.corners.iter().zip(boundaries) {
            if flag.boolean()? {
                continue;
            }
            for pair in corners.windows(2) {
                let (u, v) = (pair[0] / 3, pair[1] / 3);
                adj[u].push(v);
                adj[v].push(u);
            }
        }
        return Ok(indices(components(&adj).0));
    }
    if op == Op::Borders {
        let groups = a.list("groups")?;
        if groups.len() != f {
            return Err("expected one group per triangle".into());
        }
        return Ok(Value::List(
            graph
                .corners
                .iter()
                .map(|row| {
                    Value::Bool(row.windows(2).any(|w| groups[w[0] / 3] != groups[w[1] / 3]))
                })
                .collect(),
        ));
    }
    let mut style = a.map.clone();
    if op == Op::Pack {
        let margin = a.f64_in("margin", 0., 0.49, 0.02)?;
        let (groups, count) = components(&graph.neighbors);
        let side = (count as f64).sqrt().ceil() as usize;
        let mut lo = vec![[f64::INFINITY; 2]; count];
        let mut hi = vec![[f64::NEG_INFINITY; 2]; count];
        for (uv, &k) in mesh.uvs.iter().zip(&groups) {
            for j in 0..2 {
                lo[k][j] = lo[k][j].min(uv[j]);
                hi[k][j] = hi[k][j].max(uv[j]);
            }
        }
        for (uv, &k) in mesh.uvs.iter_mut().zip(&groups) {
            let extent = (hi[k][0] - lo[k][0])
                .max(hi[k][1] - lo[k][1])
                .max(f64::EPSILON);
            for (j, cell) in [k % side, k / side].into_iter().enumerate() {
                uv[j] = (cell as f64
                    + 0.5
                    + (uv[j] - (hi[k][j] + lo[k][j]) * 0.5) * (1. - 2. * margin) / extent)
                    / side as f64;
            }
        }
        if let Some(v) = a.req("mesh")?.fields()?.get("attributes") {
            style.insert("attributes".into(), v.clone());
        }
        return mesh.finish(&style);
    }
    let angle = a.f64("angle")?;
    if !(0. ..=180.).contains(&angle) {
        return Err("angle must be between 0 and 180 degrees".into());
    }
    let limit = angle.to_radians().cos();
    let normals = mesh.face_normals()?;
    if op == Op::NormalSelect {
        let axis = DVec3::from_array(read_vector(a.req("direction")?, Unit::Number)?)
            .try_normalize()
            .ok_or("expected nonzero direction")?;
        return Ok(Value::List(
            normals
                .iter()
                .map(|n| Value::Bool(n.dot(axis) >= limit - 1e-12))
                .collect(),
        ));
    }
    let mut adj = vec![Vec::new(); f * 3];
    for row in &graph.corners {
        let &[i, j] = row.as_slice() else {
            continue;
        };
        if normals[i / 3].dot(normals[j / 3]) < limit - 1e-12 {
            continue;
        }
        let next = |c: usize| 3 * (c / 3) + (c + 1) % 3;
        for x in [i, next(i)] {
            let y = if mesh.faces[x / 3][x % 3] == mesh.faces[j / 3][j % 3] {
                j
            } else {
                next(j)
            };
            adj[x].push(y);
            adj[y].push(x);
        }
    }
    let (ids, count) = components(&adj);
    if count > MAX_POINTS {
        return Err("too many shading vertices".into());
    }
    let mut output = Mesh {
        points: vec![[0.; 3]; count],
        ..Default::default()
    };
    if !mesh.uvs.is_empty() {
        output.uvs.resize(count, [0.; 2]);
    }
    let corners: Vec<_> = (0..f).map(|i| [3 * i, 3 * i + 1, 3 * i + 2]).collect();
    for c in &corners {
        output.faces.push(c.map(|k| {
            let original = mesh.faces[k / 3][k % 3];
            let i = ids[k];
            output.points[i] = mesh.points[original];
            if !output.uvs.is_empty() {
                output.uvs[i] = mesh.uvs[original];
            }
            i
        }));
    }
    attributes::remap(
        a,
        &output,
        &attributes::Sources::new(&mesh.faces),
        &corners,
        &mut style,
        reserve,
    )?;
    modeling::smooth_normals(&output, &mut style)?;
    output.finish(&style)
}
