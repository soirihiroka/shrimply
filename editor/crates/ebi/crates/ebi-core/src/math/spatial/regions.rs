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

fn sample(
    mesh: &Mesh,
    uvs: &[[f64; 2]],
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let index = RTree::bulk_load(
        mesh.faces
            .iter()
            .enumerate()
            .map(|(i, face)| {
                let [a, b, c] = face.map(|j| mesh.uvs[j]);
                let lo = [0, 1].map(|j| a[j].min(b[j]).min(c[j]));
                let hi = [0, 1].map(|j| a[j].max(b[j]).max(c[j]));
                GeomWithData::new(Rectangle::from_corners(lo, hi), i)
            })
            .collect(),
    );
    let mut points = Vec::new();
    let mut faces = Vec::new();
    let mut ids = Vec::new();
    let mut bary = Vec::new();
    let mut work = 0;
    for (id, &uv) in uvs.iter().enumerate() {
        let mut best = None;
        for row in index.locate_in_envelope_intersecting(AABB::from_point(uv)) {
            work += 1;
            if work == 1024 {
                reserve(NativeCost {
                    work: work * 16,
                    bytes: 0,
                    output_bytes: 0,
                })?;
                work = 0;
            }
            let i = row.data;
            let [a, b, c] = mesh.faces[i].map(|j| mesh.uvs[j]);
            let area = |p: [f64; 2], q: [f64; 2]| {
                (p[0] - a[0]) * (q[1] - a[1]) - (p[1] - a[1]) * (q[0] - a[0])
            };
            let det = area(b, c);
            if det == 0. {
                continue;
            }
            let u = area(uv, c) / det;
            let v = area(b, uv) / det;
            if u.min(v).min(1. - u - v) >= -1e-10 && best.is_none_or(|(k, _)| i < k) {
                best = Some((i, [1. - u - v, u, v]));
            }
        }
        if let Some((i, w)) = best {
            let p = mesh.faces[i]
                .iter()
                .zip(w)
                .map(|(&j, x)| mesh.point(j) * x)
                .sum::<DVec3>();
            points.push(p.to_array());
            faces.push(i);
            ids.push(id);
            bary.push(w);
        }
    }
    Ok(Value::record([
        ("points", vector_list(&points, Unit::Length)?),
        ("faces", indices(faces)),
        ("ids", indices(ids)),
        ("barycentric", vector_list(&bary, Unit::Number)?),
    ]))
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
    if op == Op::Follow {
        let next = a.list("next")?;
        if next.len() != n {
            return Err("expected one successor per vertex".into());
        }
        let mut seen = vec![usize::MAX; n];
        let mut paths = Vec::new();
        let mut total = 0;
        for (k, v) in a.list("starts")?.iter().enumerate() {
            let mut i = v.number()?.usize()?;
            let mut points = Vec::new();
            loop {
                if i >= n {
                    return Err("path vertex out of range".into());
                }
                total += 1;
                if total > MAX_POINTS {
                    return Err("edge paths exceed point budget".into());
                }
                points.push(mesh.points[i]);
                if seen[i] == k {
                    break;
                }
                seen[i] = k;
                let j = next[i].number()?.usize()?;
                if i == j {
                    break;
                }
                i = j;
            }
            if points.len() > 1 {
                paths.push(vector_list(&points, Unit::Length)?);
            }
        }
        reserve(point_cost(total))?;
        return Ok(Value::List(paths.into()));
    }
    if matches!(op, Op::Tangents | Op::UvSample | Op::Pack) && mesh.uvs.is_empty() {
        return Err("expected mesh UV coordinates".into());
    }
    if op == Op::UvSample {
        let queries = read_points(a.req("uvs")?, Unit::Number)?;
        reserve(point_cost(queries.len() * 4))?;
        return sample(&mesh, &queries, reserve);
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
