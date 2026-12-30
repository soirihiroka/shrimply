//! Accelerated queries and solid modeling on explicit meshes.
use super::{geometry::Mesh, *};
use parry3d::{
    math::{Pose, Vector},
    shape::{TriMesh, TriMeshFlags},
    transformation::{intersect_meshes, try_convex_hull},
};
use rstar::{
    AABB, RTree, SelectionFunction,
    primitives::{GeomWithData, Rectangle},
};
use std::{cell::LazyCell, collections::BTreeMap};

pub(super) fn vector(point: [f64; 3]) -> Result<Vector, String> {
    let p = Vector::from_array(point.map(|v| v as f32));
    p.is_finite()
        .then_some(p)
        .ok_or_else(|| "point exceeds mesh query precision".into())
}

pub(super) fn surface(mesh: &Mesh, solid: bool) -> Result<TriMesh, String> {
    let flags = if solid {
        TriMeshFlags::ORIENTED
            | TriMeshFlags::HALF_EDGE_TOPOLOGY
            | TriMeshFlags::MERGE_DUPLICATE_VERTICES
    } else {
        TriMeshFlags::empty()
    };
    let vertices = mesh
        .points
        .iter()
        .copied()
        .map(vector)
        .collect::<Result<_, _>>()?;
    let faces = mesh.faces.iter().map(|f| f.map(|i| i as u32)).collect();
    let surface =
        TriMesh::with_flags(vertices, faces, flags).map_err(|e| format!("invalid mesh: {e}"))?;
    if solid
        && surface
            .topology()
            .is_none_or(|t| t.half_edges.iter().any(|e| e.twin == u32::MAX))
    {
        return Err("expected a closed oriented surface".into());
    }
    Ok(surface)
}

fn output(vertices: &[Vector], indices: &[[u32; 3]], reverse: bool) -> Mesh {
    Mesh {
        points: vertices
            .iter()
            .map(|v| v.to_array().map(f64::from))
            .collect(),
        faces: indices
            .iter()
            .map(|f| {
                let mut f = f.map(|i| i as usize);
                if reverse {
                    f.swap(1, 2);
                }
                f
            })
            .collect(),
        ..Mesh::default()
    }
}

pub(super) fn hull(points: &[[f64; 3]]) -> Result<Mesh, String> {
    let vertices = points
        .iter()
        .copied()
        .map(vector)
        .collect::<Result<Vec<_>, _>>()?;
    let (v, f) = try_convex_hull(&vertices).map_err(|e| format!("no convex hull: {e:?}"))?;
    Ok(output(&v, &f, false))
}

// Point distribution propagates mesh attributes except those on edges.
// Ray and closest-surface fields can also interpolate adjacent edge pairs.
fn domains(op: Op, key: &str) -> impl Iterator<Item = (&'static str, &'static str)> {
    named::domains(key)
        .iter()
        .copied()
        .filter(move |&(_, domain)| op != Op::Distribute || domain != "edge")
}

pub(super) fn checked_result(
    op: Op,
    args: &BTreeMap<String, Type>,
    result: Type,
) -> Result<Type, String> {
    if op == Op::Proximity && args.contains_key("geometry") {
        if args.contains_key("mesh") || args.contains_key("network") {
            return Err("geometry already provides the proximity source".into());
        }
        let source = elements::carrier_types(args)?;
        match elements::source(|k| source.contains_key(k))? {
            "network" | "mesh" | "points" => {}
            "elements" if points_type(3, Unit::Length).accepts(&source["elements"]) => {}
            _ => return Err("proximity requires mesh, network or point geometry".into()),
        }
        return Ok(result);
    }
    let Type::Record(mut out) = mesh_query::checked_result(op, args, result)? else {
        unreachable!()
    };
    if op == Op::Proximity {
        return Ok(Type::Record(out));
    }
    if op == Op::Distribute {
        if scatter::uses_density_fields(|key| args.contains_key(key)) {
            out.insert("radii".into(), Type::list(LEN));
        } else if matches!(args.get("density"), Some(Type::List(..)))
            || args
                .get("density_factors")
                .is_some_and(|t| !matches!(t, Type::List(..)))
        {
            return Err("choose mode = \"random\" for a density field or mode = \"poisson\" for a density factor".into());
        }
    }
    if let Some(input) = args.get("values") {
        let ty = if let Type::Record(columns) = input {
            let mut types = BTreeMap::new();
            for (name, values) in columns {
                types.insert(name.clone(), attributes::sampled_type(values)?);
            }
            Type::Record(types)
        } else {
            attributes::sampled_type(input)?
        };
        out.insert("values".into(), ty);
    }
    if args.contains_key("geometry") {
        let source = elements::carrier_types(args)?;
        let key = elements::source(|k| source.contains_key(k))?;
        let mut fields = BTreeMap::new();
        for (column, _) in domains(op, key) {
            if let Some(Type::Record(cols)) = source.get(column) {
                for (name, values) in cols {
                    if fields
                        .insert(name.clone(), attributes::sampled_type(values)?)
                        .is_some()
                    {
                        return Err(format!("duplicate surface field {name}"));
                    }
                }
            }
        }
        if !fields.is_empty() {
            out.insert("fields".into(), Type::Record(fields));
        }
    } else if op == Op::Raycast && !args.contains_key("directions") {
        return Err("expected ray directions".into());
    } else if op == Op::NearestSurface && !args.contains_key("values") {
        return Err("expected values to sample".into());
    }
    Ok(Type::Record(out))
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    if op == Op::Hull {
        let points = read_points::<3>(a.req("points")?, Unit::Length)?;
        let mut cost = point_cost(points.len() * 3);
        cost.work = points.len() * points.len();
        reserve(cost)?;
        return hull(&points)?.finish(a.map);
    }
    if op == Op::Boolean {
        let mesh = Mesh::read(a.req("mesh")?)?;
        let other = Mesh::read(a.req("other")?)?;
        let (left, right) = match a.str("operation")? {
            "intersection" => (false, false),
            "difference" => (false, true),
            "union" => (true, true),
            _ => return Err("expected union, intersection or difference".into()),
        };
        let mut cost = point_cost(4 * (mesh.faces.len() + other.faces.len()));
        cost.work = mesh.faces.len() * other.faces.len();
        reserve(cost)?;
        let identity = Pose::IDENTITY;
        let result = intersect_meshes(
            &identity,
            &surface(&mesh, true)?,
            left,
            &identity,
            &surface(&other, true)?,
            right,
        )
        .map_err(|e| format!("mesh boolean failed: {e:?}"))?
        .ok_or("empty mesh boolean result")?;
        return output(result.vertices(), result.indices(), left).finish(a.map);
    }
    let captured = a.get("geometry").is_some();
    let mut target = a.str_or("target", "face")?;
    let (mesh, graph) = if captured {
        let g = Args::new(a.fields("geometry")?);
        let key = elements::source(|k| g.get(k).is_some())?;
        if op == Op::Proximity && matches!(key, "points" | "elements") {
            target = a.str_or("target", "point")?;
            if target != "point" {
                return Err("point geometry requires point proximity".into());
            }
            context::validate(g, &mut reserve)?;
            (
                Mesh {
                    points: read_points(g.req(key)?, Unit::Length)?,
                    ..Mesh::default()
                },
                None,
            )
        } else {
            let edges = target == "edge" || a.str_or("domain", "point")? == "edge";
            let (mesh, graph, _) = topology::mesh_graph(a, edges, &mut reserve)?;
            (mesh, Some(graph))
        }
    } else {
        topology::mesh_or_network(a, &mut reserve)?
    };
    let topology = LazyCell::new(|| graph.unwrap_or_else(|| topology::Topology::new(&mesh)));
    if op == Op::Nearest {
        let hits = nearest(a, &mesh, &topology, &mut reserve)?;
        return points::nearest_result(&hits, false);
    }
    let hits = if op == Op::UvSample {
        regions::sample(&mesh, a, &mut reserve)?
    } else {
        query(op, a, target, &mesh, &topology, &mut reserve)?
    };
    samples(op, target == "face", &mesh, &topology, a, hits, reserve)
}

pub(super) fn nearest(
    a: Args<'_>,
    mesh: &Mesh,
    topology: &LazyCell<topology::Topology, impl FnOnce() -> topology::Topology>,
    reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<points::Neighbors, String> {
    let hits = query(
        Op::Nearest,
        a,
        a.str_or("domain", "point")?,
        mesh,
        topology,
        reserve,
    )?;
    Ok(hits
        .into_iter()
        .map(|hit| hit.map(|h| (h.face, h.distance)))
        .collect())
}

fn query(
    op: Op,
    a: Args<'_>,
    target: &str,
    mesh: &Mesh,
    topology: &LazyCell<topology::Topology, impl FnOnce() -> topology::Topology>,
    reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Vec<Option<Hit>>, String> {
    let queries = if op == Op::Nearest {
        "queries"
    } else {
        "points"
    };
    let points = read_points::<3>(a.req(queries)?, Unit::Length)?;
    if a.opt("lengths").is_some() && a.opt("max_distance").is_some() {
        return Err("choose lengths or max_distance".into());
    }
    let ray_default = op == Op::Raycast && a.get("geometry").is_some();
    let limit = a.nonnegative_f64_unit(
        "max_distance",
        Unit::Length,
        if ray_default { 100. } else { f64::MAX },
    )?;
    let rays = if op == Op::Raycast {
        let dirs = sockets::directions(a, "directions", points.len(), DVec3::new(0., 0., -1.))?;
        let lengths = sockets::read(
            a,
            "lengths",
            points.len(),
            limit,
            sockets::Shape::Scalar,
            guides::scalar,
        )?;
        Some((dirs, lengths))
    } else {
        None
    };

    // Sample Nearest chooses a corner of the closest face, even if a
    // different triangle has a closer vertex.
    let corners = op == Op::Nearest && target == "corner";
    let target = if corners { "face" } else { target };
    if target == "edge" && a.opt("mesh").is_some() {
        let mut cost = point_cost(0);
        let links = mesh.points.len() + 3 * mesh.faces.len();
        cost.bytes = links * size_of::<[usize; 24]>();
        cost.work = 32 * links;
        reserve(cost)?;
    }
    let count = match target {
        "point" => mesh.points.len(),
        "edge" => topology.edges.len(),
        "face" => mesh.faces.len(),
        _ => return Err("expected point, edge or face target".into()),
    };
    let mut cost = point_cost(points.len() * 6 + count);
    cost.work = (points.len() + count) * 32;
    cost.bytes = count * size_of::<[usize; 40]>() + points.len() * size_of::<[usize; 16]>();
    reserve(cost)?;
    let vertices = |i: usize| {
        let tri = match target {
            "point" => [i; 3],
            "edge" => {
                let [x, y] = topology.edges[i];
                [x, y, y]
            }
            "face" => mesh.faces[i],
            _ => unreachable!(),
        };
        tri.map(|j| mesh.point(j))
    };
    let mut groups = BTreeMap::new();
    for (i, id) in guides::groups(a, "groups", count)?.into_iter().enumerate() {
        let [x, y, z] = vertices(i);
        let bounds =
            Rectangle::from_corners(x.min(y).min(z).to_array(), x.max(y).max(z).to_array());
        groups
            .entry(id)
            .or_insert_with(Vec::new)
            .push(GeomWithData::new(bounds, i));
    }
    let trees: BTreeMap<_, _> = groups
        .into_iter()
        .map(|(id, entries)| (id, RTree::bulk_load(entries)))
        .collect();
    let ids = guides::groups(a, "sample_groups", points.len())?;
    let compare_edge = op == Op::NearestSurface && a.get("geometry").is_some();
    let mut hits = Vec::with_capacity(points.len());
    for (i, point) in points.into_iter().enumerate() {
        let Some(tree) = trees.get(&ids[i]) else {
            hits.push(None);
            continue;
        };
        let origin = DVec3::from_array(point);
        let mut best = None;
        let mut work = 0;
        if let Some((dirs, lengths)) = &rays {
            let max = lengths[i];
            if let Some(dir) = dirs[i].try_normalize()
                && max >= 0.
            {
                let ray = Ray { origin, dir, max };
                for entry in tree.locate_with_selection_function(ray) {
                    work += 1;
                    let face = entry.data;
                    let tri = vertices(face);
                    let [x, y, z] = tri;
                    let n = (y - x).cross(z - x);
                    let distance = n.dot(x - origin) / n.dot(dir);
                    if !(0. ..=max).contains(&distance) {
                        continue;
                    }
                    let q = origin + distance * dir;
                    if let Some(w) = inside(q, tri, n) {
                        Hit::uv(q.to_array(), face, w).consider(distance, &mut best, None);
                    }
                }
            }
        } else {
            for (entry, lower) in tree.nearest_neighbor_iter_with_distance_2(point) {
                let max = best.as_ref().map_or(limit, |h| h.distance);
                // The bounding box stores squared distance. Rounding a
                // square root down must not prune another tied primitive.
                if lower > max * max * (1. + 16. * f64::EPSILON) {
                    break;
                }
                work += 1;
                let hit = closest(origin, entry.data, vertices(entry.data));
                let distance = origin.distance(DVec3::from_array(hit.point));
                if distance <= limit {
                    hit.consider(distance, &mut best, compare_edge.then_some((mesh, origin)));
                }
            }
        }
        reserve(NativeCost {
            work: work * 32,
            bytes: 0,
            output_bytes: 0,
        })?;
        if corners && let Some(h) = &mut best {
            let face = mesh.faces[h.face];
            let d2 = face.map(|i| origin.distance_squared(mesh.point(i)));
            let corner = (0..3).min_by(|&i, &j| d2[i].total_cmp(&d2[j])).unwrap();
            h.face = 3 * h.face + corner;
            h.distance = d2[corner].sqrt();
        }
        hits.push(best);
    }
    Ok(hits)
}

type Entry = GeomWithData<Rectangle<[f64; 3]>, usize>;

struct Ray {
    origin: DVec3,
    dir: DVec3,
    max: f64,
}

impl SelectionFunction<Entry> for Ray {
    fn should_unpack_parent(&self, bounds: &AABB<[f64; 3]>) -> bool {
        let mut start = 0_f64;
        let mut end = self.max;
        for i in 0..3 {
            let lo = bounds.lower()[i] - self.origin[i];
            let hi = bounds.upper()[i] - self.origin[i];
            if self.dir[i] == 0. {
                if lo > 0. || hi < 0. {
                    return false;
                }
            } else {
                let a = lo / self.dir[i];
                let b = hi / self.dir[i];
                start = start.max(a.min(b));
                end = end.min(a.max(b));
            }
        }
        start <= end
    }
}

// Signed subtriangle areas also give the coordinates of a perpendicular
// projection. Work in f64 throughout to preserve offsets on translated meshes.
fn inside(p: DVec3, [a, b, c]: [DVec3; 3], n: DVec3) -> Option<[f64; 3]> {
    let area = n.length_squared();
    if area == 0. {
        return None;
    }
    let weights = [
        (b - p).cross(c - b),
        (c - p).cross(a - c),
        (a - p).cross(b - a),
    ]
    .map(|v| v.dot(n) / area);
    // Roundoff in the two products at a shared edge must not open a crack.
    if weights.iter().any(|&w| w < -8. * f64::EPSILON) {
        return None;
    }
    let weights = weights.map(|w| w.max(0.));
    let sum = weights.iter().sum::<f64>();
    (sum > 0.).then(|| weights.map(|w| w / sum))
}

fn closest(p: DVec3, face: usize, tri: [DVec3; 3]) -> Hit {
    let [a, b, c] = tri;
    let n = (b - a).cross(c - a);
    if let Some(w) = inside(p, tri, n) {
        let point = a + (b - a) * w[1] + (c - a) * w[2];
        return Hit::uv(point.to_array(), face, w);
    }
    let mut best = Hit::uv(a.to_array(), face, [1., 0., 0.]);
    let mut min = p.distance_squared(a);
    // Points and edges use repeated endpoints in the same spatial index.
    let sides = if b == c { 1 } else { 3 };
    for i in 0..sides {
        let j = (i + 1) % 3;
        let edge = tri[j] - tri[i];
        let length = edge.length_squared();
        if length == 0. {
            continue;
        }
        let t = ((p - tri[i]).dot(edge) / length).clamp(0., 1.);
        let q = tri[i] + t * edge;
        let d = p.distance_squared(q);
        if d < min {
            min = d;
            let mut w = [0.; 3];
            w[i] = 1. - t;
            w[j] = t;
            best = Hit::uv(q.to_array(), face, w);
        }
    }
    best
}

pub(super) struct Hit {
    point: [f64; 3],
    face: usize,
    weights: [f64; 3],
    distance: f64,
}

impl Hit {
    pub(super) fn uv(point: [f64; 3], face: usize, weights: [f64; 3]) -> Self {
        Self {
            point,
            face,
            weights,
            distance: 0.,
        }
    }

    // A shared edge can have discontinuous face and corner attributes.
    // Break geometric ties at the float precision of the field socket.
    // Compute the projected coordinate from signed endpoint distances in
    // each triangle's local basis, without changing the f64 output point.
    fn edge_distance_squared(&self, mesh: &Mesh, origin: DVec3) -> Option<f32> {
        let opposite = self.weights.iter().position(|&w| w == 0.)?;
        let p = origin.as_vec3();
        let [a, b, c] = mesh.faces[self.face].map(|i| mesh.point(i).as_vec3());
        let (start, end) = [(b, c), (a, c), (a, b)][opposite];
        let along = |x| {
            if opposite == 0 {
                (c - a).dot(x) - (b - a).dot(x)
            } else {
                (end - start).dot(x)
            }
        };
        let left = along(p - start);
        let right = along(p - end);
        let t = (left / (left - right)).clamp(0., 1.);
        let d = p.distance_squared(start + (end - start) * t);
        d.is_finite().then_some(d)
    }

    fn consider(
        mut self,
        distance: f64,
        best: &mut Option<Self>,
        compare_edge: Option<(&Mesh, DVec3)>,
    ) {
        if best.as_ref().is_none_or(|h| {
            // Opposite windings project a shared edge from opposite ends.
            if (distance - h.distance).abs() <= 8. * f64::EPSILON * distance.max(h.distance) {
                if let Some((mesh, origin)) = compare_edge
                    && let Some(a) = self.edge_distance_squared(mesh, origin)
                    && let Some(b) = h.edge_distance_squared(mesh, origin)
                    && a != b
                {
                    return a < b;
                }
                self.face < h.face
            } else {
                distance < h.distance
            }
        }) {
            self.distance = distance;
            *best = Some(self);
        }
    }
}

fn samples(
    op: Op,
    faces: bool,
    mesh: &Mesh,
    topology: &LazyCell<topology::Topology, impl FnOnce() -> topology::Topology>,
    a: Args<'_>,
    hits: Vec<Option<Hit>>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let captured = a.get("geometry").is_some();
    let dense = a.bool_or("keep_misses", captured || op == Op::NearestSurface)?;
    let keep = |h: &Option<Hit>| dense || h.is_some();
    let ids = hits
        .iter()
        .enumerate()
        .filter_map(|(i, h)| keep(h).then_some(i));
    let rows: Vec<_> = hits.iter().filter(|h| keep(h)).collect();
    let mut result = OrdMap::new();
    result.insert("ids".into(), topology::indices(ids.clone()));
    result.insert(
        "valid".into(),
        topology::flags(rows.iter().map(|h| h.is_some())),
    );
    let indices = Value::List(
        rows.iter()
            .map(|h| Value::scalar(h.as_ref().map_or(-1, |h| h.face as i64)))
            .collect(),
    );
    result.insert(
        "faces".into(),
        if faces {
            indices.clone()
        } else {
            Value::List(vec![Value::scalar(-1); rows.len()].into())
        },
    );
    if op == Op::Proximity {
        result.insert("indices".into(), indices);
    }
    let vectors = |f: fn(&Hit) -> [f64; 3], unit| {
        sockets::vectors(rows.iter().map(|h| h.as_ref().map_or([0.; 3], f)), unit)
    };
    result.insert("points".into(), vectors(|h| h.point, Unit::Length)?);
    result.insert("barycentric".into(), vectors(|h| h.weights, Unit::Number)?);
    if op != Op::UvSample {
        let lengths = a.opt("lengths");
        let mut distances = Vec::with_capacity(rows.len());
        let mut normals = Vec::with_capacity(rows.len());
        for (i, row) in ids.zip(&rows) {
            let mut normal = DVec3::ZERO;
            let distance = if let Some(hit) = row {
                if faces {
                    let [x, y, z] = mesh.faces[hit.face].map(|j| mesh.point(j));
                    normal = (y - x).cross(z - x).normalize_or_zero();
                }
                Value::num(super::super::from_visual_f64(hit.distance)?, Unit::Length)
            } else if op == Op::Raycast {
                lengths
                    .map(|v| {
                        if let Value::List(list) = v {
                            &list[i]
                        } else {
                            v
                        }
                    })
                    .or_else(|| a.opt("max_distance"))
                    .cloned()
                    .unwrap_or_else(|| Value::length(if captured { 100 } else { 0 }))
            } else {
                Value::num(0.into(), Unit::Length)
            };
            normals.push(normal.to_array());
            distances.push(distance);
        }
        result.insert("distances".into(), Value::List(distances.into()));
        result.insert(
            "normals".into(),
            sockets::vectors(normals.into_iter(), Unit::Number)?,
        );
    }
    if op == Op::Proximity {
        return Ok(Value::Record(result));
    }
    let nearest = match a.str_or("interpolation", "interpolated")? {
        "nearest" => true,
        "interpolated" => false,
        _ => return Err("expected nearest or interpolated".into()),
    };
    let coordinates = rows.into_iter().map(|row| {
        row.as_ref().map(|h| {
            let mut w = h.weights;
            if nearest {
                let p = DVec3::from_array(h.point);
                let d = mesh.faces[h.face].map(|j| mesh.point(j).distance_squared(p));
                let j = (0..3).min_by(|&x, &y| d[x].total_cmp(&d[y])).unwrap();
                w = [0.; 3];
                w[j] = 1.;
            }
            (h.face, w)
        })
    });
    transfer(
        op,
        a,
        mesh,
        topology,
        coordinates,
        &mut result,
        &mut reserve,
    )?;
    Ok(Value::Record(result))
}

pub(super) fn transfer(
    op: Op,
    a: Args<'_>,
    mesh: &Mesh,
    topology: &LazyCell<topology::Topology, impl FnOnce() -> topology::Topology>,
    rows: impl ExactSizeIterator<Item = Option<(usize, [f64; 3])>>,
    result: &mut OrdMap<String, Value>,
    reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<(), String> {
    let captured = a.get("geometry").is_some();
    let field = a.opt("values");
    let mut columns = Vec::new();
    if captured {
        let g = Args::new(a.fields("geometry")?);
        let key = elements::source(|k| g.get(k).is_some())?;
        for (name, domain) in domains(op, key) {
            if let Some(fields) = g.opt(name) {
                for (label, column) in fields.fields()? {
                    columns.push((label, domain, column));
                }
            }
        }
    }
    if field.is_none()
        && (a.opt("domain").is_some() || (columns.is_empty() && a.opt("interpolation").is_some()))
    {
        return Err("domain needs explicit values and interpolation needs a sampled field".into());
    }
    if field.is_some() || !columns.is_empty() {
        let count = columns.len()
            + match field {
                Some(Value::Record(cols)) => cols.len(),
                Some(_) => 1,
                None => 0,
            };
        let mut cost = point_cost((rows.len() + 1).saturating_mul(count));
        cost.work = cost.work.saturating_mul(3);
        cost.bytes = rows.len() * size_of::<Option<(usize, [f64; 3])>>();
        reserve(cost)?;
        let coordinates: Vec<_> = rows.collect();
        let sample = |v: &Value, domain: &str| {
            attributes::sample(
                mesh,
                topology,
                v,
                domain,
                coordinates.iter().copied().map(Ok),
                captured.then_some(op),
            )
        };
        if let Some(field) = field {
            let domain = a.str_or("domain", "point")?;
            let values = if let Value::Record(fields) = field {
                let mut output = OrdMap::new();
                for (key, v) in fields {
                    output.insert(key.clone(), sample(v, domain)?);
                }
                Value::Record(output)
            } else {
                sample(field, domain)?
            };
            result.insert("values".into(), values);
        }
        if !columns.is_empty() {
            let mut output = OrdMap::new();
            for (key, domain, v) in columns {
                output.insert(key.clone(), sample(v, domain)?);
            }
            result.insert("fields".into(), Value::Record(output));
        }
    }
    Ok(())
}
