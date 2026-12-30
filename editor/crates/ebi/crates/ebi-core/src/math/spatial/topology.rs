//! Triangle corners are numbered 3 * face + local corner. Each owns the outgoing edge.
use super::{geometry::Mesh, *};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

pub(super) fn angle(x: DVec3, y: DVec3) -> f64 {
    x.cross(y).length().atan2(x.dot(y))
}

pub(super) fn flags(values: impl IntoIterator<Item = bool>) -> Value {
    Value::List(values.into_iter().map(Value::Bool).collect())
}

pub(super) fn indices(values: impl IntoIterator<Item = usize>) -> Value {
    Value::List(
        values
            .into_iter()
            .map(|i| Value::scalar(i as u64))
            .collect(),
    )
}

fn groups(rows: Vec<Vec<usize>>) -> Value {
    Value::List(rows.into_iter().map(indices).collect())
}

pub(super) fn topology_type() -> Type {
    let array = || Type::list(NUM);
    let table = || Type::list(array());
    Type::record([
        ("edges", points_type(2, Unit::Number)),
        ("lengths", Type::list(LEN)),
        ("angles", Type::list(Type::angle())),
        ("edge_corners", table()),
        ("boundary", Type::list(Type::Bool)),
        ("manifold", Type::list(Type::Bool)),
        ("face_edges", points_type(3, Unit::Number)),
        ("face_neighbors", table()),
        ("centers", points_type(3, Unit::Length)),
        ("areas", array()),
        ("face_normals", points_type(3, Unit::Number)),
        ("normals", points_type(3, Unit::Number)),
        ("vertex_edges", table()),
        ("vertex_corners", table()),
        ("neighbors", table()),
        ("corner_angles", Type::list(Type::angle())),
        ("islands", array()),
        ("island_count", NUM),
    ])
}

pub(super) fn components(neighbors: &[Vec<usize>]) -> (Vec<usize>, usize) {
    let mut islands = vec![usize::MAX; neighbors.len()];
    let mut count = 0;
    for start in 0..islands.len() {
        if islands[start] != usize::MAX {
            continue;
        }
        islands[start] = count;
        let mut stack = vec![start];
        while let Some(i) = stack.pop() {
            for &j in &neighbors[i] {
                if islands[j] == usize::MAX {
                    islands[j] = count;
                    stack.push(j);
                }
            }
        }
        count += 1;
    }
    (islands, count)
}

pub(super) struct Topology {
    pub edges: Vec<[usize; 2]>,
    pub corners: Vec<Vec<usize>>,
    pub neighbors: Vec<Vec<usize>>,
    pub face_edges: Vec<[usize; 3]>,
}

impl Topology {
    pub fn new(mesh: &Mesh) -> Self {
        let mut ids = BTreeMap::new();
        let mut edges = Vec::new();
        let mut corners = Vec::<Vec<usize>>::new();
        let mut neighbors = vec![vec![]; mesh.points.len()];
        let face_edges = mesh
            .faces
            .iter()
            .enumerate()
            .map(|(f, v)| {
                [0, 1, 2].map(|i| {
                    let (a, b) = (v[i], v[(i + 1) % 3]);
                    let key = [a.min(b), a.max(b)];
                    let id = *ids.entry(key).or_insert_with(|| {
                        neighbors[a].push(b);
                        neighbors[b].push(a);
                        edges.push(key);
                        corners.push(Vec::new());
                        edges.len() - 1
                    });
                    corners[id].push(f * 3 + i);
                    id
                })
            })
            .collect();
        Self {
            edges,
            corners,
            neighbors,
            face_edges,
        }
    }

    fn info(self, mesh: &Mesh) -> Result<Value, String> {
        let mut vertex_edges = vec![Vec::new(); mesh.points.len()];
        let mut vertex_corners = vertex_edges.clone();
        let mut face_neighbors = vec![Vec::new(); mesh.faces.len()];
        let mut normals = vec![DVec3::ZERO; mesh.points.len()];
        let mut face_normals = Vec::new();
        let mut areas = Vec::new();
        let mut centers = Vec::new();
        let mut corner_angles = Vec::new();
        let angle_between = |x, y| angle(x, y).to_degrees();
        for (f, face) in mesh.faces.iter().enumerate() {
            let p = face.map(|v| mesh.point(v));
            let n = (p[1] - p[0]).cross(p[2] - p[0]);
            areas.push(n.length() * 0.5);
            centers.push(((p[0] + p[1] + p[2]) / 3.).to_array());
            face_normals.push(n.try_normalize().ok_or("degenerate mesh face")?);
            for i in 0..3 {
                normals[face[i]] += n;
                vertex_corners[face[i]].push(f * 3 + i);
                corner_angles.push(angle_between(p[(i + 1) % 3] - p[i], p[(i + 2) % 3] - p[i]));
            }
        }
        let mut lengths = Vec::new();
        let mut angles = Vec::new();
        for (i, &[u, v]) in self.edges.iter().enumerate() {
            vertex_edges[u].push(i);
            vertex_edges[v].push(i);
            lengths.push(mesh.point(u).distance(mesh.point(v)));
            let cs = &self.corners[i];
            let angle = if let &[a, b] = cs.as_slice() {
                angle_between(face_normals[a / 3], face_normals[b / 3])
            } else {
                0.
            };
            angles.push(angle);
            if cs.len().saturating_mul(cs.len()) > MAX_POINTS * 4 {
                return Err("edge has too many incident faces".into());
            }
            for &c in cs {
                face_neighbors[c / 3].extend(cs.iter().filter(|&&k| k != c).map(|k| k / 3));
            }
        }
        for row in &mut face_neighbors {
            row.sort_unstable();
            row.dedup();
        }
        let (islands, count) = components(&self.neighbors);
        let by_degree = |n| {
            Value::List(
                self.corners
                    .iter()
                    .map(|v| Value::Bool(v.len() == n))
                    .collect(),
            )
        };
        Ok(Value::record([
            (
                "edges",
                Value::List(self.edges.into_iter().map(indices).collect()),
            ),
            ("lengths", numbers(lengths, Unit::Length)?),
            ("angles", numbers(angles, Unit::Angle)?),
            ("boundary", by_degree(1)),
            ("manifold", by_degree(2)),
            ("edge_corners", groups(self.corners)),
            ("face_edges", triangle_list(&self.face_edges)),
            ("face_neighbors", groups(face_neighbors)),
            ("areas", numbers(areas, Unit::Number)?),
            ("centers", vector_list(&centers, Unit::Length)?),
            (
                "face_normals",
                vector_list(
                    &face_normals
                        .iter()
                        .map(|n| n.to_array())
                        .collect::<Vec<_>>(),
                    Unit::Number,
                )?,
            ),
            (
                "normals",
                vector_list(
                    &normals
                        .iter()
                        .map(|n| n.normalize_or_zero().to_array())
                        .collect::<Vec<_>>(),
                    Unit::Number,
                )?,
            ),
            ("vertex_edges", groups(vertex_edges)),
            ("vertex_corners", groups(vertex_corners)),
            ("neighbors", groups(self.neighbors)),
            ("corner_angles", numbers(corner_angles, Unit::Angle)?),
            ("islands", indices(islands)),
            ("island_count", Value::scalar(count)),
        ]))
    }

    fn paths(&self, mesh: &Mesh, a: Args<'_>) -> Result<Value, String> {
        let mut graph = vec![vec![]; mesh.points.len()];
        let costs = a.opt_list("costs")?;
        if costs.is_some_and(|c| c.len() != self.edges.len()) {
            return Err("one cost required per edge".into());
        }
        for (i, &[u, v]) in self.edges.iter().enumerate() {
            let cost = if let Some(cs) = costs {
                super::super::to_f64(cs[i].number()?.value)?
            } else {
                mesh.point(u).distance(mesh.point(v))
            };
            if cost < 0. {
                return Err("edge costs cannot be negative".into());
            }
            graph[u].push((v, cost));
            graph[v].push((u, cost));
        }
        let mut next: Vec<_> = (0..graph.len()).collect();
        let mut dist = vec![f64::INFINITY; graph.len()];
        let mut heap = BinaryHeap::new();
        for end in a.list("ends")? {
            let index = end.number()?.usize()?;
            if index >= dist.len() {
                return Err("path endpoint out of range".into());
            }
            if dist[index] != 0. {
                dist[index] = 0.;
                heap.push(Reverse((0u64, index)));
            }
        }
        // Nonnegative finite f64 bit patterns have the same order as their values.
        while let Some(Reverse((bits, i))) = heap.pop() {
            if bits != dist[i].to_bits() {
                continue;
            }
            for &(j, w) in &graph[i] {
                let d = dist[i] + w;
                if d < dist[j] {
                    dist[j] = d;
                    next[j] = i;
                    heap.push(Reverse((d.to_bits(), j)));
                }
            }
        }
        Ok(Value::record([
            ("next", indices(next)),
            (
                "costs",
                numbers(
                    dist.into_iter()
                        .map(|v| if v.is_infinite() { -1. } else { v }),
                    Unit::Number,
                )?,
            ),
        ]))
    }
}

pub(super) fn mask(a: Args<'_>, n: usize) -> Result<Vec<bool>, String> {
    let Some(selection) = a.opt_list("selection")? else {
        return Ok(vec![true; n]);
    };
    if selection.len() != n {
        return Err(format!("expected {n} selection flags"));
    }
    selection.iter().map(Value::boolean).collect()
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let mut mesh = Mesh::read(a.req("mesh")?)?;
    let n = mesh.points.len();
    let f = mesh.faces.len();
    let iterations = a.usize_in("iterations", 1, 1024, 1)?;
    let mut cost = point_cost(if op == Op::Topology {
        n * 6 + f * 20
    } else {
        n * 2 + f
    });
    cost.work = (n + 6 * f) * (iterations + 8);
    reserve(cost)?;
    let mut style = a.map.clone();
    match op {
        Op::Topology => return Topology::new(&mesh).info(&mesh),
        Op::Paths => return Topology::new(&mesh).paths(&mesh, a),
        Op::Flip | Op::Delete | Op::Split | Op::SortFaces => {
            let selection = mask(a, f)?;
            let mut order: Vec<_> = (0..f).collect();
            if op == Op::SortFaces {
                let keys = a.list("weights")?;
                if keys.len() != f {
                    return Err("expected one weight per face".into());
                }
                let keys = keys
                    .iter()
                    .map(|v| super::super::to_f64(v.number()?.value))
                    .collect::<Result<Vec<_>, String>>()?;
                let reverse = a.bool_or("reverse", false)?;
                let mut sorted: Vec<_> = order.iter().copied().filter(|&i| selection[i]).collect();
                sorted.sort_by(|&i, &j| {
                    let cmp = keys[i].total_cmp(&keys[j]);
                    if reverse { cmp.reverse() } else { cmp }
                });
                let mut it = sorted.into_iter();
                for i in &mut order {
                    if selection[*i] {
                        *i = it.next().unwrap();
                    }
                }
            }
            let input = std::mem::take(&mut mesh.faces);
            let mut corners = Vec::with_capacity(f);
            for i in order {
                let mut face = input[i];
                let mut src = [3 * i, 3 * i + 1, 3 * i + 2];
                if selection[i] {
                    match op {
                        Op::Flip => {
                            face.swap(1, 2);
                            src.swap(1, 2);
                        }
                        Op::Delete => continue,
                        Op::Split => face = face.map(|v| mesh.duplicate(v)),
                        _ => {}
                    }
                }
                mesh.faces.push(face);
                corners.push(src);
            }
            if matches!(op, Op::Delete | Op::Split) {
                mesh.compact();
            }
            attributes::remap(
                a,
                &mesh,
                &attributes::Sources::new(&input),
                &corners,
                &mut style,
                reserve,
            )?;
        }
        Op::SetPosition => {
            let selection = mask(a, n)?;
            let field = |key| {
                a.get(key)
                    .map(|v| read_points::<3>(v, Unit::Length))
                    .transpose()
            };
            let positions = field("positions")?;
            let offsets = field("offsets")?;
            if positions.is_none() && offsets.is_none() {
                return Err("set positions or offsets".into());
            }
            if [positions.as_ref(), offsets.as_ref()]
                .into_iter()
                .flatten()
                .any(|f| f.len() != n)
            {
                return Err("expected one field value per vertex".into());
            }
            for (i, p) in mesh.points.iter_mut().enumerate() {
                if selection[i] {
                    if let Some(field) = &positions {
                        *p = field[i];
                    }
                    if let Some(field) = &offsets {
                        *p = (DVec3::from_array(*p) + DVec3::from_array(field[i])).to_array();
                    }
                }
            }
        }
        Op::Smooth | Op::Blur => {
            let topology = Topology::new(&mesh);
            let selection = mask(a, n)?;
            let factor = a.f64_in("factor", 0., 1., 0.5)?;
            let mut field = if op == Op::Blur {
                let input = a.list("values")?;
                if input.len() != n {
                    return Err("expected one value per vertex".into());
                }
                input
                    .iter()
                    .map(|v| Ok(DVec3::splat(super::super::to_f64(v.number()?.value)?)))
                    .collect::<Result<Vec<_>, String>>()?
            } else {
                mesh.points.iter().copied().map(DVec3::from_array).collect()
            };
            let mut next = field.clone();
            for _ in 0..iterations {
                for (i, adj) in topology.neighbors.iter().enumerate() {
                    if selection[i] && !adj.is_empty() {
                        let avg = adj.iter().map(|&j| field[j]).sum::<DVec3>() / adj.len() as f64;
                        next[i] = field[i].lerp(avg, factor);
                    }
                }
                std::mem::swap(&mut field, &mut next);
            }
            if op == Op::Blur {
                return numbers(field.into_iter().map(|v| v.x), Unit::Number);
            }
            mesh.points = field.iter().map(|v| v.to_array()).collect();
        }
        _ => unreachable!(),
    }
    if matches!(op, Op::SetPosition | Op::Smooth)
        && let Some(values) = a.req("mesh")?.fields()?.get("attributes")
    {
        style.insert("attributes".into(), values.clone());
    }
    mesh.finish(&style)
}
