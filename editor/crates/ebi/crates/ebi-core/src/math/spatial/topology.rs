//! Triangle corners are numbered 3 * face + local corner. Each owns the outgoing edge.
use super::{geometry::Mesh, *};
use panko::DVec4;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

pub(super) fn angle(x: DVec3, y: DVec3) -> f64 {
    x.cross(y).length().atan2(x.dot(y))
}

pub(super) fn flags(values: impl IntoIterator<Item = bool>) -> Value {
    Value::List(crate::List::typed(
        Type::Bool,
        values.into_iter().map(Value::Bool).collect(),
    ))
}

pub(super) fn indices(values: impl IntoIterator<Item = usize>) -> Value {
    Value::List(crate::List::typed(
        NUM,
        values
            .into_iter()
            .map(|i| Value::scalar(i as u64))
            .collect(),
    ))
}

fn groups(rows: Vec<Vec<usize>>) -> Value {
    Value::List(rows.into_iter().map(indices).collect())
}

pub(super) fn signature(op: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    let mut params = vec![("mesh", Series::ty(), false)];
    let vertices = || Type::union_of([Type::list(NUM), selection_type()]);
    let output = match op {
        Op::Topology => topology_type(),
        Op::Paths => {
            params.push(("ends", vertices(), false));
            params.push(("costs", strands::field_type(NUM), false));
            Type::record([("next", Type::list(NUM)), ("costs", Type::list(NUM))])
        }
        Op::Follow | Op::PathSelection => {
            params.push(("next", strands::field_type(NUM), false));
            params.push(("starts", vertices(), false));
            if op == Op::PathSelection {
                Type::list(Type::Bool)
            } else {
                Type::list(points_type(3, Unit::Length))
            }
        }
        _ => unreachable!(),
    };
    params.push(("network", network::ty(), false));
    params.push(("geometry", Type::Unknown, false));
    (params, output)
}

fn topology_type() -> Type {
    let array = || Type::list(NUM);
    let table = || Type::list(array());
    Type::record([
        ("edges", points_type(2, Unit::Number)),
        ("lengths", Type::list(LEN)),
        ("angles", Type::list(Type::angle())),
        ("signed_angles", Type::list(Type::angle())),
        ("loose_points", Type::list(Type::Bool)),
        ("loose_edges", Type::list(Type::Bool)),
        ("vertex_edge_count", array()),
        ("vertex_face_count", array()),
        ("edge_face_count", array()),
        ("face_neighbor_count", array()),
        ("vertex_normals", points_type(3, Unit::Number)),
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

pub(super) fn components(neighbors: &[impl AsRef<[usize]>]) -> (Vec<usize>, usize) {
    let mut islands = vec![usize::MAX; neighbors.len()];
    let mut count = 0;
    let mut stack = Vec::new();
    for start in 0..islands.len() {
        if islands[start] != usize::MAX {
            continue;
        }
        islands[start] = count;
        stack.push(start);
        while let Some(i) = stack.pop() {
            for &j in neighbors[i].as_ref() {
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

#[derive(Default)]
pub(super) struct Topology {
    pub edges: Vec<[usize; 2]>,
    pub corners: Vec<Vec<usize>>,
    pub neighbors: Vec<Vec<usize>>,
    pub face_edges: Vec<[usize; 3]>,
}

impl Topology {
    pub fn new(mesh: &Mesh) -> Self {
        Self::build(mesh, Vec::new(), BTreeMap::new(), true)
    }

    pub(super) fn with_edges(mesh: &Mesh, edges: Vec<[usize; 2]>) -> Result<Self, String> {
        let mut ids = BTreeMap::new();
        for (i, &[u, v]) in edges.iter().enumerate() {
            if ids.insert([u.min(v), u.max(v)], i).is_some() {
                return Err("duplicate network edge".into());
            }
        }
        Ok(Self::build(mesh, edges, ids, false))
    }

    fn build(
        mesh: &Mesh,
        mut edges: Vec<[usize; 2]>,
        mut ids: BTreeMap<[usize; 2], usize>,
        sorted_endpoints: bool,
    ) -> Self {
        let mut corners = vec![Vec::new(); edges.len()];
        let face_edges = mesh
            .faces
            .iter()
            .enumerate()
            .map(|(f, v)| {
                [0, 1, 2].map(|i| {
                    let (a, b) = (v[i], v[(i + 1) % 3]);
                    let key = [a.min(b), a.max(b)];
                    let id = *ids.entry(key).or_insert_with(|| {
                        edges.push(if sorted_endpoints { key } else { [a, b] });
                        corners.push(Vec::new());
                        edges.len() - 1
                    });
                    corners[id].push(f * 3 + i);
                    id
                })
            })
            .collect();
        let mut neighbors = vec![vec![]; mesh.points.len()];
        for &[a, b] in &edges {
            neighbors[a].push(b);
            neighbors[b].push(a);
        }
        Self {
            edges,
            corners,
            neighbors,
            face_edges,
        }
    }

    pub(super) fn vertex_edges(&self) -> Vec<Vec<usize>> {
        let mut rows = vec![Vec::new(); self.neighbors.len()];
        for (i, &[u, v]) in self.edges.iter().enumerate() {
            rows[u].push(i);
            rows[v].push(i);
        }
        rows
    }

    fn info(
        self,
        mesh: &Mesh,
        network: bool,
        reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
    ) -> Result<Value, String> {
        // Face adjacency can grow quadratically around a non-manifold edge.
        let mut links = 0;
        for row in &self.corners {
            let k = row.len();
            if k.saturating_mul(k) > MAX_POINTS * 4 {
                return Err("edge has too many incident faces".into());
            }
            links += k * k.saturating_sub(1);
        }
        let mut cost = point_cost(links.div_ceil(4));
        cost.work = links * (1 + mesh.faces.len().max(1).ilog2() as usize);
        cost.bytes = links * size_of::<usize>();
        reserve(cost)?;
        let vertex_edges = self.vertex_edges();
        let vertex_corners = vertex_corners(mesh);
        let mut face_neighbors = vec![Vec::new(); mesh.faces.len()];
        let mut normals = vec![DVec3::ZERO; mesh.points.len()];
        let mut areas = Vec::new();
        let mut centers = Vec::new();
        let mut corner_angles = Vec::new();
        let (vertex_normals, face_normals) =
            surface_normals(mesh, network, angle, |face, n, angles| {
                let [a, b, c] = face.map(|i| mesh.point(i));
                areas.push(n.length() * 0.5);
                centers.push(((a + b + c) / 3.).to_array());
                for i in face {
                    normals[i] += n;
                }
                corner_angles.extend(angles.map(f64::to_degrees));
            })?;
        let mut lengths = Vec::new();
        let mut signed_angles = Vec::with_capacity(self.edges.len());
        for (i, &[u, v]) in self.edges.iter().enumerate() {
            lengths.push(mesh.point(u).distance(mesh.point(v)));
            let cs = &self.corners[i];
            signed_angles.push(if let &[a, b] = cs.as_slice() {
                // Test the opposite vertex against the first face plane so that
                // reversing an explicit edge never changes convexity.
                let n = face_normals[a / 3];
                let degrees = angle(n, face_normals[b / 3]).to_degrees();
                let opposite = mesh.faces[b / 3][(b + 2) % 3];
                if n.dot(mesh.point(opposite) - mesh.point(u)) < 0. {
                    degrees
                } else {
                    -degrees
                }
            } else {
                0.
            });
            for &c in cs {
                face_neighbors[c / 3].extend(cs.iter().filter(|&&k| k != c).map(|k| k / 3));
            }
        }
        for row in &mut face_neighbors {
            row.sort_unstable();
            row.dedup();
        }
        let (islands, count) = components(&self.neighbors);
        let by_degree = |n| flags(self.corners.iter().map(|row| row.len() == n));
        let vectors = |rows: Vec<DVec3>| {
            rows.into_iter()
                .map(|n| numbers(n.normalize_or_zero().to_array(), Unit::Number))
                .collect::<Result<crate::List, String>>()
                .map(Value::List)
        };
        Ok(Value::record([
            (
                "edges",
                Value::List(self.edges.into_iter().map(indices).collect()),
            ),
            ("lengths", numbers(lengths, Unit::Length)?),
            (
                "angles",
                numbers(signed_angles.iter().map(|n| n.abs()), Unit::Angle)?,
            ),
            ("signed_angles", numbers(signed_angles, Unit::Angle)?),
            ("loose_edges", by_degree(0)),
            (
                "loose_points",
                flags(self.neighbors.iter().map(Vec::is_empty)),
            ),
            (
                "edge_face_count",
                indices(self.corners.iter().map(Vec::len)),
            ),
            (
                "vertex_edge_count",
                indices(vertex_edges.iter().map(Vec::len)),
            ),
            (
                "vertex_face_count",
                indices(vertex_corners.iter().map(Vec::len)),
            ),
            (
                "face_neighbor_count",
                indices(face_neighbors.iter().map(Vec::len)),
            ),
            ("boundary", by_degree(1)),
            ("manifold", by_degree(2)),
            ("edge_corners", groups(self.corners)),
            ("face_edges", triangle_list(&self.face_edges)),
            ("face_neighbors", groups(face_neighbors)),
            ("areas", numbers(areas, Unit::Number)?),
            ("centers", vector_list(&centers, Unit::Length)?),
            ("face_normals", vectors(face_normals)?),
            ("normals", vectors(normals)?),
            (
                "vertex_normals",
                sockets::vectors(
                    vertex_normals.into_iter().map(DVec3::to_array),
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

    fn paths(&self, mesh: &Mesh, a: Args<'_>, ends: Vec<usize>) -> Result<Value, String> {
        let captured = a.get("geometry").is_some();
        let costs = if !captured && a.get("costs").is_none() {
            self.edges
                .iter()
                .map(|&[u, v]| mesh.point(u).distance(mesh.point(v)))
                .collect()
        } else {
            sockets::read(
                a,
                "costs",
                self.edges.len(),
                1.,
                sockets::Shape::Scalar,
                |v| {
                    let cost = guides::scalar(v)?;
                    if captured {
                        Ok(cost.max(0.))
                    } else if cost < 0. {
                        Err("edge costs cannot be negative".into())
                    } else {
                        Ok(cost)
                    }
                },
            )?
        };
        let incident = self.vertex_edges();
        let mut next: Vec<_> = (0..mesh.points.len()).collect();
        let mut dist = vec![f64::INFINITY; mesh.points.len()];
        let mut heap = BinaryHeap::new();
        for index in ends {
            if dist[index] != 0. {
                dist[index] = 0.;
                heap.push(Reverse((0u64, index)));
            }
        }
        // Nonnegative finite f64 bit patterns sort in cost order. Lower
        // vertex indices break ties, including chains of zero-cost edges.
        while let Some(Reverse((bits, i))) = heap.pop() {
            if bits != dist[i].to_bits() {
                continue;
            }
            for (&j, &edge) in self.neighbors[i].iter().zip(&incident[i]) {
                // Blender stores both the edge field and each relaxed distance as float.
                let d = if captured {
                    f64::from(dist[i] as f32 + costs[edge] as f32)
                } else {
                    dist[i] + costs[edge]
                };
                if d < dist[j] {
                    dist[j] = d;
                    next[j] = i;
                    heap.push(Reverse((d.to_bits(), j)));
                }
            }
        }
        let unreachable = if captured { 0. } else { -1. };
        Ok(Value::record([
            ("next", indices(next)),
            (
                "costs",
                numbers(
                    dist.into_iter()
                        .map(|v| if v.is_infinite() { unreachable } else { v }),
                    Unit::Number,
                )?,
            ),
        ]))
    }

    fn follow(
        &self,
        mesh: &Mesh,
        a: Args<'_>,
        starts: Vec<usize>,
        selection: bool,
        reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
    ) -> Result<Value, String> {
        let n = mesh.points.len();
        let next = sockets::read(a, "next", n, usize::MAX, sockets::Shape::Scalar, |v| {
            let index =
                crate::math::integer_i64(v.number()?.value).ok_or("expected integer successor")?;
            Ok(usize::try_from(index).unwrap_or(usize::MAX))
        })?;
        let legacy = a.get("mesh").is_some() && a.get("next").is_some();
        let mut seen = vec![usize::MAX; n];
        let mut paths = Vec::new();
        let mut total = 0;
        for (k, mut i) in starts.into_iter().enumerate() {
            // The union only needs each suffix once. Individual curves include
            // shared suffixes. The direct mesh API repeats a cycle's first vertex.
            let mark = if selection { 0 } else { k };
            let mut points = Vec::new();
            while i < n {
                let repeated = seen[i] == mark;
                if repeated && !legacy {
                    break;
                }
                if !selection {
                    total += 1;
                    if total > MAX_POINTS {
                        return Err("edge paths exceed point budget".into());
                    }
                    points.push(mesh.points[i]);
                }
                if repeated {
                    break;
                }
                seen[i] = mark;
                if i == next[i] {
                    break;
                }
                i = next[i];
            }
            if legacy && i >= n {
                return Err("path vertex out of range".into());
            }
            if points.len() > 1 {
                reserve(point_cost(points.len()))?;
                paths.push(vector_list(&points, Unit::Length)?);
            }
        }
        if selection {
            return Ok(flags(self.edges.iter().map(|&[u, v]| {
                (seen[u] == 0 && next[u] == v) || (seen[v] == 0 && next[v] == u)
            })));
        }
        Ok(Value::List(crate::List::typed(
            points_type(3, Unit::Length),
            paths,
        )))
    }
}

fn vertices(
    a: Args<'_>,
    key: &str,
    n: usize,
    ordered: bool,
    reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Vec<usize>, String> {
    let selected = if let Some(Value::List(rows)) = a.opt(key)
        && *rows.element_type != Type::Bool
    {
        reserve(NativeCost {
            work: rows.len(),
            bytes: rows.len() * size_of::<usize>(),
            output_bytes: 0,
        })?;
        let mut selected = vec![false; if ordered { n } else { 0 }];
        let mut ids = Vec::new();
        for value in rows.iter() {
            let i = value.number()?.usize()?;
            if i >= n {
                return Err("path vertex out of range".into());
            }
            if ordered {
                selected[i] = true;
            } else {
                ids.push(i);
            }
        }
        if !ordered {
            return Ok(ids);
        }
        selected
    } else {
        bool_field(a, key, n, key == "starts")?
    };
    Ok(selected
        .into_iter()
        .enumerate()
        .filter_map(|(i, s)| s.then_some(i))
        .collect())
}

pub(super) fn mesh_graph(
    a: Args<'_>,
    needs_edges: bool,
    reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<(Mesh, Topology, bool), String> {
    let carrier = geometry_domain::carrier(a)?;
    let g = Args::new(&carrier);
    let network = g.get("network").is_some();
    if !network && g.get("mesh").is_none() {
        return Err("expected a mesh or network".into());
    }
    if !network && g.opt("mesh").is_none() {
        context::validate(g, reserve)?;
        let mesh = Mesh::default();
        return Ok((mesh, Topology::default(), false));
    }
    let (mesh, graph, _) = context::mesh(g, needs_edges, reserve)?;
    Ok((mesh, graph.unwrap_or_default(), network))
}

pub(super) fn mask(a: Args<'_>, n: usize) -> Result<Vec<bool>, String> {
    bool_field(a, "selection", n, true)
}

pub(super) fn bool_field(
    a: Args<'_>,
    key: &str,
    n: usize,
    default: bool,
) -> Result<Vec<bool>, String> {
    match a.opt(key) {
        None => Ok(vec![default; n]),
        Some(Value::Bool(flag)) => Ok(vec![*flag; n]),
        Some(_) => guides::column(a, key, n)?
            .unwrap()
            .iter()
            .map(Value::boolean)
            .collect(),
    }
}

// Angle-weighted vertex normals and geometric face normals. Field reads
// can omit the area/angle tables and avoid building full mesh adjacency.
pub(super) fn surface_normals(
    mesh: &Mesh,
    network: bool,
    corner_angle: impl Fn(DVec3, DVec3) -> f64,
    mut stats: impl FnMut([usize; 3], DVec3, [f64; 3]),
) -> Result<(Vec<DVec3>, Vec<DVec3>), String> {
    let mut vertex_normals = vec![DVec3::ZERO; mesh.points.len()];
    let mut face_normals = Vec::with_capacity(mesh.faces.len());
    let mut attached = vec![false; mesh.points.len()];
    for face in &mesh.faces {
        let p = face.map(|v| mesh.point(v));
        let n = (p[1] - p[0]).cross(p[2] - p[0]);
        let unit = match n.try_normalize() {
            Some(n) => n,
            None if network => DVec3::Z,
            None => return Err("degenerate mesh face".into()),
        };
        face_normals.push(unit);
        let angles = [0, 1, 2].map(|i| {
            let x = p[(i + 1) % 3] - p[i];
            let y = p[(i + 2) % 3] - p[i];
            let theta = if x == DVec3::ZERO || y == DVec3::ZERO {
                std::f64::consts::FRAC_PI_2
            } else {
                corner_angle(x, y)
            };
            attached[face[i]] = true;
            vertex_normals[face[i]] += unit * theta;
            theta
        });
        stats(*face, n, angles);
    }
    for (i, used) in attached.into_iter().enumerate() {
        let n = if used {
            vertex_normals[i]
        } else {
            mesh.point(i)
        };
        vertex_normals[i] = n.normalize_or_zero();
    }
    Ok((vertex_normals, face_normals))
}

pub(super) fn vertex_corners(mesh: &Mesh) -> Vec<Vec<usize>> {
    let mut rows = vec![Vec::new(); mesh.points.len()];
    for (i, &vertex) in mesh.faces.iter().flatten().enumerate() {
        rows[vertex].push(i);
    }
    rows
}

// Each group connects all its members. Sum the group once so that even a
// high-valence vertex or a non-manifold edge takes linear work per iteration.
pub(super) fn diffuse(
    a: Args<'_>,
    field: &mut [[f64; 4]],
    groups: &[impl AsRef<[usize]>],
    iterations: usize,
    kind: Option<attributes::Kind>,
) -> Result<Vec<bool>, String> {
    let n = field.len();
    let selected = mask(a, n)?;
    let weights = guides::column(a, "weights", n)?;
    let factor = kind.is_none() || a.opt("factor").is_some();
    if usize::from(factor) + usize::from(weights.is_some()) + usize::from(a.opt("weight").is_some())
        > 1
    {
        return Err("choose one of factor, weight or weights".into());
    }
    let uniform = if factor {
        a.f64_in("factor", 0., 1., 0.5)?
    } else {
        a.f64_unit_or("weight", Unit::Number, 1.)?
    };
    weighted_blur(field, groups, iterations, kind, selected, factor, |i| {
        weights.map_or(Ok(uniform), |v| guides::scalar(&v[i]))
    })
}

pub(super) fn weighted_blur(
    field: &mut [[f64; 4]],
    groups: &[impl AsRef<[usize]>],
    iterations: usize,
    kind: Option<attributes::Kind>,
    mut selected: Vec<bool>,
    factor: bool,
    weight: impl Fn(usize) -> Result<f64, String>,
) -> Result<Vec<bool>, String> {
    let n = field.len();
    let mut degree = vec![0usize; n];
    for group in groups {
        let ids = group.as_ref();
        for &i in ids {
            degree[i] += ids.len() - 1;
        }
    }
    let mut coefficients = Vec::with_capacity(n);
    for (i, count) in degree.into_iter().enumerate() {
        let w = weight(i)?;
        let d = count as f64;
        // The weight belongs to the receiving element. A factor instead
        // interpolates toward the mean of neighbors, as in SmoothGeometry3D.
        selected[i] &= iterations > 0 && count > 0 && w != 0.;
        coefficients.push(if !selected[i] {
            (1., 0.)
        } else if factor {
            (1. - w, w / d)
        } else if 1. + d * w > 0. {
            let own = 1. / (1. + d * w);
            (own, w * own)
        } else {
            (0., 0.)
        });
    }
    if !selected.iter().any(|&x| x) {
        return Ok(selected);
    }
    let fallback = kind.map_or(DVec4::ZERO, attributes::Kind::empty_mix);
    let mut sums = vec![DVec4::ZERO; n];
    for _ in 0..iterations {
        sums.fill(DVec4::ZERO);
        for group in groups {
            let ids = group.as_ref();
            if let &[i, j] = ids {
                sums[i] += DVec4::from_array(field[j]);
                sums[j] += DVec4::from_array(field[i]);
                continue;
            }
            if ids.len() < 2 {
                continue;
            }
            let total = ids
                .iter()
                .map(|&i| DVec4::from_array(field[i]))
                .sum::<DVec4>();
            for &i in ids {
                sums[i] += total - DVec4::from_array(field[i]);
            }
        }
        for (i, &(own, neighbor)) in coefficients.iter().enumerate() {
            if !selected[i] {
                continue;
            }
            field[i] = if own == 0. && neighbor == 0. {
                fallback
            } else {
                DVec4::from_array(field[i]) * own + sums[i] * neighbor
            }
            .to_array();
        }
    }
    Ok(selected)
}

pub(super) fn curve_point_count(curves: &crate::Values) -> Result<usize, String> {
    let mut total = 0;
    for curve in curves {
        let count = curve.list()?.len();
        if count == 0 || count > MAX_POINTS - total {
            return Err("expected nonempty curves within the point budget".into());
        }
        total += count;
    }
    Ok(total)
}

pub(super) fn curve_edges(edges: &mut Vec<[usize; 2]>, start: usize, end: usize, closed: bool) {
    if end > start + 1 {
        edges.extend((start + 1..end).map(|j| [j - 1, j]));
        if closed {
            edges.push([end - 1, start]);
        }
    }
}

/// Rows refer to original faces, including repetitions for disconnected copies.
pub(super) fn remap_faces(
    mesh: &Value,
    input: Mesh,
    rows: &[usize],
    op: Op,
    reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let duplicate = op == Op::DuplicateElements;
    if rows.len() > MAX_POINTS || (duplicate && rows.len() > MAX_POINTS / 3) {
        return Err("face edit exceeds mesh limits".into());
    }
    let n = input.points.len();
    let f = input.faces.len();
    let mut cost = point_cost(if duplicate {
        rows.len() * 7
    } else {
        n * 2 + rows.len()
    });
    cost.work = (n + 6 * (f + rows.len())) * 9;
    reserve(cost)?;
    let mut args = ArgMap::new();
    args.insert("mesh".into(), mesh.clone());
    edit_faces(Args::new(&args), input, rows, op, None, reserve)
}

fn edit_faces(
    a: Args<'_>,
    mut mesh: Mesh,
    rows: &[usize],
    op: Op,
    selection: Option<&[bool]>,
    reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let input = std::mem::take(&mut mesh.faces);
    let mut corners = Vec::with_capacity(rows.len());
    for &i in rows {
        let mut face = *input.get(i).ok_or("source face out of range")?;
        let mut src = [3 * i, 3 * i + 1, 3 * i + 2];
        if selection.is_none_or(|mask| mask[i]) {
            match op {
                Op::Flip => {
                    face.swap(1, 2);
                    src.swap(1, 2);
                }
                Op::Delete => continue,
                Op::Split | Op::DuplicateElements => face = face.map(|v| mesh.duplicate(v)),
                _ => {}
            }
        }
        mesh.faces.push(face);
        corners.push(src);
    }
    if !matches!(op, Op::Flip | Op::SortElements | Op::SortFaces) {
        mesh.compact();
    }
    finish_edit(a, mesh, &input, &corners, op != Op::Flip, reserve)
}

fn finish_edit(
    a: Args<'_>,
    mesh: Mesh,
    input: &[[usize; 3]],
    corners: &[[usize; 3]],
    copy_normals: bool,
    reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    mesh.check()?;
    let mut style = a.map.clone();
    if let Some(colors) = a.req("mesh")?.fields()?.get("instance_colors") {
        style.insert("instance_colors".into(), colors.clone());
    }
    let mut source = attributes::Sources::new(input);
    source.copy_normals = copy_normals;
    attributes::remap(a, &mesh, &source, corners, &mut style, reserve)?;
    mesh.finish(&style)
}

fn split_edges(
    a: Args<'_>,
    mut mesh: Mesh,
    reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let graph = Topology::new(&mesh);
    let selected = mask(a, graph.edges.len())?;
    let n = mesh.points.len();
    let mut touched = vec![false; n];
    for (&[u, v], &cut) in graph.edges.iter().zip(&selected) {
        if cut {
            touched[u] = true;
            touched[v] = true;
        }
    }
    // Uncut edges join incident face corners into fans around each endpoint.
    // A chain suffices even when more than two faces share the edge.
    let mut adjacent = vec![Vec::new(); 3 * mesh.faces.len()];
    for (edge, row) in graph.corners.iter().enumerate() {
        if selected[edge] {
            continue;
        }
        for v in graph.edges[edge] {
            if !touched[v] {
                continue;
            }
            let endpoint = |c: usize| {
                if mesh.faces[c / 3][c % 3] == v {
                    c
                } else {
                    3 * (c / 3) + (c + 1) % 3
                }
            };
            for pair in row.windows(2) {
                let (x, y) = (endpoint(pair[0]), endpoint(pair[1]));
                adjacent[x].push(y);
                adjacent[y].push(x);
            }
        }
    }
    drop(graph);
    let (fans, count) = components(&adjacent);
    drop(adjacent);
    let input = mesh.faces.clone();
    let mut points = vec![usize::MAX; count];
    for (v, row) in vertex_corners(&mesh).into_iter().enumerate() {
        if !touched[v] {
            continue;
        }
        // Leave the last fan on the original vertex. Append earlier fans
        // in vertex order, then by the first corner of each fan.
        let mut last = None;
        for &corner in &row {
            let fan = fans[corner];
            if points[fan] == usize::MAX {
                if let Some(previous) = last {
                    if mesh.points.len() == MAX_POINTS {
                        return Err("edge split exceeds vertex limit".into());
                    }
                    points[previous] = mesh.duplicate(v);
                }
                points[fan] = v;
                last = Some(fan);
            }
        }
        for c in row {
            mesh.faces[c / 3][c % 3] = points[fans[c]];
        }
    }
    reserve(point_cost((mesh.points.len() - n) * 2))?;
    let corners: Vec<_> = (0..input.len())
        .map(|i| [3 * i, 3 * i + 1, 3 * i + 2])
        .collect();
    finish_edit(a, mesh, &input, &corners, true, reserve)
}

// A network already carries an explicit edge index space. For a mesh, defer
// building adjacency until the operation actually needs it.
pub(super) fn mesh_or_network(
    a: Args<'_>,
    reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<(Mesh, Option<Topology>), String> {
    match (a.opt("mesh"), a.opt("network")) {
        (Some(mesh), None) => Ok((Mesh::read(mesh)?, None)),
        (None, Some(net)) => {
            let (mesh, graph) = network::read(net, reserve)?;
            Ok((mesh, Some(graph)))
        }
        _ => Err("choose exactly one of mesh or network".into()),
    }
}

// Selection and both optional fields use the complete, flattened point domain.
pub(super) fn position_edits<'a>(
    a: Args<'a>,
    n: usize,
    selected: &[bool],
) -> Result<impl Fn(usize) -> (Option<&'a Value>, Option<&'a Value>), String> {
    let positions = guides::column(a, "positions", n)?;
    let offsets = guides::column(a, "offsets", n)?;
    let offset = a.opt("offset");
    if offset.is_some() && offsets.is_some() {
        return Err("choose either offset or offsets".into());
    }
    for v in offset
        .into_iter()
        .chain(positions.into_iter().flatten())
        .chain(offsets.into_iter().flatten())
    {
        read_vector::<3>(v, Unit::Length)?;
    }
    Ok(move |i| {
        if selected[i] {
            (
                positions.map(|rows| &rows[i]),
                offset.or_else(|| offsets.map(|rows| &rows[i])),
            )
        } else {
            (None, None)
        }
    })
}

// Keep exact scene coordinates. Affine translations use unitless scene
// units, while explicit point lists use lengths.
pub(super) fn position_value(
    base: &Value,
    position: Option<&Value>,
    offset: Option<&Value>,
    unit: Unit,
) -> Result<Value, String> {
    use num_traits::CheckedAdd;
    let p = position.unwrap_or(base);
    if offset.is_none() && (position.is_none() || unit == Unit::Length) {
        return Ok(p.clone());
    }
    let delta = offset.map(Value::list).transpose()?;
    let components = p
        .list()?
        .iter()
        .enumerate()
        .map(|(i, x)| {
            let x = x.number()?.value;
            let value = if let Some(delta) = delta {
                let y = delta[i].number()?.value;
                // Spline samples can use most of the denominator. Round only on overflow.
                match x.checked_add(&y) {
                    Some(sum) => sum,
                    None => super::super::from_visual_f64(
                        super::super::to_f64(x)? + super::super::to_f64(y)?,
                    )?,
                }
            } else {
                x
            };
            Ok(Value::num(value, unit))
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(Value::List(crate::List::typed(
        Type::Numeric(unit),
        components,
    )))
}

fn set_position_lists(
    a: Args<'_>,
    reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let curves = a.opt_list("curves")?;
    let network = a.opt("network");
    let source = match (curves, network, a.opt("points")) {
        (Some(rows), None, None) => rows,
        (None, Some(net), None) => {
            network::read(net, reserve)?;
            Args::new(net.fields()?).list("points")?
        }
        (None, None, Some(points)) => points.list()?,
        _ => return Err("choose exactly one of mesh, network, curves or points".into()),
    };
    let n = if curves.is_some() {
        curve_point_count(source)?
    } else {
        source.len()
    };
    if n > MAX_POINTS {
        return Err("too many points".into());
    }
    let mut cost = point_cost(n + curves.map_or(0, |rows| rows.len()));
    cost.work = n * 16;
    cost.bytes = n * size_of::<bool>();
    reserve(cost)?;
    let selected = mask(a, n)?;
    let edits = position_edits(a, n, &selected)?;
    let mut i = 0;
    let mut update = |points: &crate::Values| -> Result<Value, String> {
        let mut result = Vec::with_capacity(points.len());
        for point in points {
            if network.is_none() {
                read_vector::<3>(point, Unit::Length)?;
            }
            let (position, offset) = edits(i);
            i += 1;
            result.push(position_value(point, position, offset, Unit::Length)?);
        }
        Ok(Value::List(crate::List::typed(Type::vec(LEN, 3), result)))
    };
    if let Some(rows) = curves {
        let values = rows
            .iter()
            .map(|row| update(row.list()?))
            .collect::<Result<Vec<_>, _>>()?;
        return Ok(Value::List(crate::List::typed(
            points_type(3, Unit::Length),
            values,
        )));
    }
    let points = update(source)?;
    if let Some(net) = network {
        let mut result = net.fields()?.clone();
        result.insert("points".into(), points);
        return Ok(Value::Record(result));
    }
    Ok(points)
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    if op == Op::SetPosition {
        if a.opt("mesh").is_none() {
            return set_position_lists(a, &mut reserve);
        }
        if ["network", "curves", "points"]
            .iter()
            .any(|k| a.opt(k).is_some())
        {
            return Err("choose exactly one of mesh, network, curves or points".into());
        }
    }
    if matches!(
        op,
        Op::Topology | Op::Paths | Op::Follow | Op::PathSelection
    ) {
        let (mesh, graph, network) = mesh_graph(a, op != Op::Follow, &mut reserve)?;
        let (n, e, f) = (mesh.points.len(), graph.edges.len(), mesh.faces.len());
        let mut cost = point_cost(match op {
            Op::Topology => n * 4 + f * 6 + e * 4,
            Op::Paths => n * 2,
            Op::PathSelection => e,
            _ => 0,
        });
        cost.work = (n + e + f) * 12;
        cost.bytes = (n + e) * size_of::<[usize; 8]>();
        if op == Op::Topology {
            cost.bytes = (n + e + f) * size_of::<[usize; 24]>();
            reserve(cost)?;
            return graph.info(&mesh, network, &mut reserve);
        }
        if op == Op::Paths {
            cost.work += (n + 2 * e) * (1 + e.max(1).ilog2() as usize);
            reserve(cost)?;
            let ends = vertices(a, "ends", n, true, &mut reserve)?;
            return graph.paths(&mesh, a, ends);
        }
        reserve(cost)?;
        let starts = vertices(a, "starts", n, a.get("mesh").is_none(), &mut reserve)?;
        return graph.follow(&mesh, a, starts, op == Op::PathSelection, &mut reserve);
    }
    let iterations = a.usize_in("iterations", 0, 1024, 1)?;
    let mut mesh = Mesh::read(a.req("mesh")?)?;
    let n = mesh.points.len();
    let f = mesh.faces.len();
    let mut cost = point_cost(n * 2 + f);
    cost.work = (n + 6 * f) * (iterations + 8);
    if op == Op::SplitEdges {
        cost.work += 3 * f * 24;
        cost.bytes = (n + 3 * f) * std::mem::size_of::<[usize; 24]>();
    }
    if op == Op::Smooth {
        cost.work += 12 * f * iterations;
        cost.bytes = (n + 3 * f) * std::mem::size_of::<[DVec4; 8]>();
    }
    reserve(cost)?;
    match op {
        Op::SplitEdges => return split_edges(a, mesh, &mut reserve),
        Op::Flip | Op::Delete | Op::Split | Op::SortFaces => {
            let selection = mask(a, f)?;
            let order = if op == Op::SortFaces {
                super::elements::sorted(a, &selection)?
            } else {
                (0..f).collect()
            };
            return edit_faces(a, mesh, &order, op, Some(&selection), &mut reserve);
        }
        Op::SetPosition => {
            let selected = mask(a, n)?;
            let edits = position_edits(a, n, &selected)?;
            for (i, p) in mesh.points.iter_mut().enumerate() {
                let (position, offset) = edits(i);
                if let Some(v) = position {
                    *p = read_vector(v, Unit::Length)?;
                }
                if let Some(v) = offset {
                    *p = (DVec3::from_array(*p) + DVec3::from_array(read_vector(v, Unit::Length)?))
                        .to_array();
                }
            }
        }
        Op::Smooth => {
            let mut field: Vec<_> = mesh.points.iter().map(|&[x, y, z]| [x, y, z, 0.]).collect();
            diffuse(a, &mut field, &Topology::new(&mesh).edges, iterations, None)?;
            for (p, [x, y, z, _]) in mesh.points.iter_mut().zip(field) {
                *p = [x, y, z];
            }
        }
        _ => unreachable!(),
    }
    let mut style = a.map.clone();
    for key in ["attributes", "instance_colors"] {
        if let Some(values) = a.req("mesh")?.fields()?.get(key) {
            style.insert(key.into(), values.clone());
        }
    }
    mesh.finish(&style)
}
