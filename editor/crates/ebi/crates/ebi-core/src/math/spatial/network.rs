//! Edges and isolated points can drive simulations, curves and instancing without triangles.
use super::*;
use super::{
    geometry::Mesh,
    topology::{Topology, flags, indices},
};
use std::collections::BTreeMap;

pub(super) fn ty() -> Type {
    let pts = points_type(3, Unit::Length);
    let edges = points_type(2, Unit::Number);
    let triangles = points_type(3, Unit::Number);
    let mask = Type::list(Type::Bool);
    Type::record([
        ("points", pts),
        ("edges", edges),
        ("triangles", triangles),
        ("loose_edges", mask.clone()),
        ("loose_points", mask),
    ])
}

const POINT_COLUMNS: [(&str, &str); 5] = [
    ("fields", ""),
    ("point_fields", "point"),
    ("edge_fields", "edge"),
    ("face_fields", "face"),
    ("corner_fields", "corner"),
];

const POINT_METADATA: [(&str, &str); 2] = [("colors", "color"), ("tilts", "tilt")];

pub(super) fn checked_result(
    op: Op,
    args: &BTreeMap<String, Type>,
    result: Type,
) -> Result<Type, String> {
    if op == Op::EdgeCurvesInfo {
        return modeling::checked_result(args, result);
    }
    let captured = args.contains_key("geometry");
    if op == Op::Vertices {
        if captured == args.contains_key("points") {
            return Err("choose exactly one of points or geometry".into());
        }
        if !captured {
            return Ok(result);
        }
        let source = elements::carrier_types(args)?;
        let key = elements::source(|k| source.contains_key(k))?;
        if !matches!(key, "points" | "elements")
            || !points_type(3, Unit::Length).accepts(&source[key])
        {
            return Err("expected captured 3D points".into());
        }
        let mut out = BTreeMap::from([
            ("network".to_owned(), result),
            ("point_indices".to_owned(), Type::list(NUM)),
        ]);
        if source.contains_key("ids") {
            out.insert("point_ids".into(), Type::list(NUM));
        }
        let mut fields = source
            .get("fields")
            .map(|v| elements::field_record("fields", v))
            .transpose()?
            .unwrap_or_default();
        for (key, name) in POINT_METADATA {
            if let Some(ty) = source.get(key)
                && fields
                    .insert(name.into(), Type::list(geometry_domain::item_type(ty)?))
                    .is_some()
            {
                return Err(format!("duplicate vertex field {name}"));
            }
        }
        if !fields.is_empty() {
            out.insert("point_fields".into(), Type::Record(fields));
        }
        return Ok(Type::Record(out));
    }
    let Type::Record(mut output) = result else {
        unreachable!()
    };
    let source;
    let (fields, columns) = if captured {
        if args.contains_key("mesh")
            || args.contains_key("network")
            || POINT_COLUMNS.iter().any(|(k, _)| args.contains_key(*k))
        {
            return Err("geometry already supplies the mesh and its fields".into());
        }
        source = elements::carrier_types(args)?;
        let key = elements::source(|k| source.contains_key(k))?;
        if !matches!(key, "mesh" | "network") {
            return Err("expected mesh or network geometry".into());
        }
        if key == "mesh" || source.contains_key("point_ids") {
            output.insert("ids".into(), Type::list(NUM));
        }
        (&source, named::domains(key))
    } else {
        if args.contains_key("mesh") == args.contains_key("network") {
            return Err("choose exactly one of mesh or network".into());
        }
        (args, POINT_COLUMNS.as_slice())
    };
    let mut merged = BTreeMap::new();
    for &(name, _) in columns {
        if let Some(input) = fields.get(name) {
            for (key, ty) in elements::field_record(name, input)? {
                let item = geometry_domain::item_type(&ty)?;
                if merged.insert(key, Type::list(item)).is_some() {
                    return Err("point output field names must be unique across domains".into());
                }
            }
        }
    }
    if columns.iter().any(|(key, _)| fields.contains_key(*key)) {
        output.insert("fields".into(), Type::Record(merged));
    }
    Ok(Type::Record(output))
}

pub(super) fn signature(op: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    let pts = points_type(3, Unit::Length);
    let mask = Type::list(Type::Bool);
    if matches!(op, Op::EdgeCurvesInfo | Op::MeshPoints) {
        let mut params = vec![
            ("mesh", Series::ty(), false),
            ("network", ty(), false),
            ("selection", selection_type(), false),
        ];
        let indices = Type::list(NUM);
        if op == Op::EdgeCurvesInfo {
            params.extend([
                ("mode", Type::String, false),
                ("point_fields", Type::Unknown, false),
                ("geometry", Type::Unknown, false),
            ]);
            return (
                params,
                Type::record([
                    ("curves", Type::list(pts)),
                    ("cyclic", mask),
                    ("point_indices", indices),
                ]),
            );
        }
        params.extend([
            ("domain", Type::String, false),
            ("positions", pts.clone(), false),
            ("radius", Type::union_of([LEN, Type::list(LEN)]), false),
        ]);
        params.extend(POINT_COLUMNS.map(|(name, _)| (name, Type::Unknown, false)));
        params.push(("geometry", Type::Unknown, false));
        return (
            params,
            Type::record([
                ("points", pts),
                ("radii", Type::list(LEN)),
                ("indices", indices),
            ]),
        );
    }
    let params = match op {
        Op::Network => vec![
            ("points", pts, false),
            ("edges", points_type(2, Unit::Number), false),
            ("triangles", points_type(3, Unit::Number), false),
            ("mesh", Series::ty(), false),
        ],
        Op::Vertices => vec![
            ("points", pts, false),
            ("selection", selection_type(), false),
            ("geometry", Type::Unknown, false),
        ],
        Op::NetworkCurves => {
            return (
                vec![
                    ("network", ty(), true),
                    ("selection", selection_type(), false),
                ],
                Type::list(pts),
            );
        }
        Op::MeshCircle => vec![
            ("radius", LEN, true),
            ("count", NUM, false),
            ("fill", Type::Bool, false),
        ],
        Op::MeshLine => vec![
            ("start", Type::vec(LEN, 3), true),
            ("end", Type::vec(LEN, 3), true),
            ("count", NUM, true),
        ],
        _ => unreachable!(),
    };
    (params, ty())
}

pub(super) fn edge(value: &Value, n: usize) -> Result<[usize; 2], String> {
    let pair = value.list()?;
    if pair.len() != 2 {
        return Err("expected edge index pairs".into());
    }
    let (i, j) = (pair[0].number()?.usize()?, pair[1].number()?.usize()?);
    if i >= n || j >= n || i == j {
        return Err("invalid edge endpoints".into());
    }
    Ok([i, j])
}

// Both a constructed network and a network literal may arrive here.
// Validate the edge index space before any attribute or selection access.
fn topology(
    a: Args<'_>,
    reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<(Mesh, Topology), String> {
    let n = a.list("points")?.len();
    let e = a.opt_list("edges")?.map_or(0, |v| v.len());
    let f = a.opt_list("triangles")?.map_or(0, |v| v.len());
    if n > MAX_POINTS || e > 3 * MAX_POINTS || f > MAX_POINTS {
        return Err("network exceeds vertex, edge or triangle limit".into());
    }
    let count = n + e + 3 * f;
    reserve(NativeCost {
        work: count * (4 + count.max(1).ilog2() as usize),
        bytes: count * size_of::<[usize; 20]>(),
        output_bytes: 0,
    })?;
    let points = read_points(a.req("points")?, Unit::Length)?;
    let faces = a
        .opt("triangles")
        .map(|v| mesh_triangles(v, n))
        .transpose()?
        .unwrap_or_default();
    let edges = a
        .opt_list("edges")?
        .into_iter()
        .flatten()
        .map(|v| edge(v, n))
        .collect::<Result<_, _>>()?;
    let mesh = Mesh {
        points,
        faces,
        ..Mesh::default()
    };
    let graph = Topology::with_edges(&mesh, edges)?;
    if graph.edges.len() > 3 * MAX_POINTS {
        return Err("too many network edges".into());
    }
    Ok((mesh, graph))
}

pub(super) fn read(
    input: &Value,
    reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<(Mesh, Topology), String> {
    let a = Args::new(input.fields()?);
    let (mesh, graph) = topology(a, reserve)?;
    if graph.edges.len() != a.list("edges")?.len() {
        return Err("incomplete network, construct all triangle edges with EdgeNetwork3D".into());
    }
    Ok((mesh, graph))
}

pub(super) fn value(
    points: Value,
    edges: &[[usize; 2]],
    faces: &[[usize; 3]],
    face_edges: &[[usize; 3]],
) -> Result<Value, String> {
    let mut loose_points = vec![true; points.list()?.len()];
    for &v in edges.iter().flatten() {
        loose_points[v] = false;
    }
    let mut loose_edges = vec![true; edges.len()];
    for &e in face_edges.iter().flatten() {
        loose_edges[e] = false;
    }
    Ok(Value::record([
        ("points", points),
        (
            "edges",
            Value::List(edges.iter().copied().map(indices).collect()),
        ),
        ("triangles", triangle_list(faces)),
        ("loose_edges", flags(loose_edges)),
        ("loose_points", flags(loose_points)),
    ]))
}

// Keep the first winding of each welded triangle.
pub(super) fn weld_faces(ids: &[usize]) -> impl FnMut(&mut [usize; 3]) -> bool + '_ {
    let mut seen = std::collections::BTreeSet::new();
    move |face| {
        *face = face.map(|i| ids[i]);
        let mut key = *face;
        key.sort_unstable();
        key[0] != key[1] && key[1] != key[2] && seen.insert(key)
    }
}

pub(super) fn weld(
    mesh: &Mesh,
    graph: &Topology,
    points: Value,
    ids: &[usize],
    sizes: &[usize],
) -> Result<Value, String> {
    if sizes.len() == ids.len() {
        return value(points, &graph.edges, &mesh.faces, &graph.face_edges);
    }
    // A collapsed triangle can leave a loose edge. Remap all edges first,
    // retaining the first occurrence's direction and position in the list.
    let mut edges = Vec::new();
    let mut edge_ids = vec![usize::MAX; graph.edges.len()];
    let mut seen = std::collections::BTreeMap::new();
    for (index, edge) in graph.edges.iter().enumerate() {
        let [a, b] = edge.map(|v| ids[v]);
        if a != b {
            edge_ids[index] = *seen.entry([a.min(b), a.max(b)]).or_insert_with(|| {
                edges.push([a, b]);
                edges.len() - 1
            });
        }
    }
    let mut faces = Vec::new();
    let mut face_edges = Vec::new();
    let mut keep = weld_faces(ids);
    for (mut face, sides) in mesh.faces.iter().copied().zip(&graph.face_edges) {
        // Existing duplicates outside the welded region remain untouched.
        if keep(&mut face) || face.iter().all(|&v| sizes[v] == 1) {
            faces.push(face);
            face_edges.push(sides.map(|e| edge_ids[e]));
        }
    }
    value(points, &edges, &faces, &face_edges)
}

// A network retains exact Ebi lengths. Mesh::read has already applied
// the model transform to an explicit triangle mesh.
pub(super) fn positions(a: Args<'_>, mesh: &Mesh) -> Result<Value, String> {
    match a.opt("network") {
        Some(network) => Ok(Args::new(network.fields()?).req("points")?.clone()),
        None => vector_list(&mesh.points, Unit::Length),
    }
}

pub(super) fn domain_positions(
    a: Args<'_>,
    mesh: &Mesh,
    edges: &[[usize; 2]],
    domain: &str,
    rows: impl Iterator<Item = usize>,
) -> Result<Value, String> {
    if matches!(domain, "point" | "corner") {
        let input = positions(a, mesh)?;
        elements::gather(
            &input,
            mesh.points.len(),
            rows.map(|i| {
                if domain == "point" {
                    i
                } else {
                    mesh.faces[i / 3][i % 3]
                }
            }),
        )
    } else {
        sockets::vectors(
            rows.map(|i| match domain {
                "edge" => {
                    let [a, b] = edges[i];
                    ((mesh.point(a) + mesh.point(b)) * 0.5).to_array()
                }
                "face" => {
                    let [a, b, c] = mesh.faces[i].map(|j| mesh.point(j));
                    ((a + b + c) / 3.).to_array()
                }
                _ => unreachable!(),
            }),
            Unit::Length,
        )
    }
}

pub(super) fn converted_column(
    mesh: &Mesh,
    topo: &impl std::ops::Deref<Target = Topology>,
    values: &Value,
    from: &str,
    target: &str,
    rows: &[usize],
    reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let n = attributes::size(mesh, topo, target)?;
    reserve(point_cost(rows.len()))?;
    let converted;
    let field = if from.is_empty() || from == target {
        values
    } else {
        let bound = mesh.points.len()
            + 3 * mesh.faces.len()
            + if from == "edge" || target == "edge" {
                topo.edges.len()
            } else {
                0
            };
        reserve(NativeCost {
            work: bound * 4,
            bytes: bound * size_of::<[f64; 10]>() + n * size_of::<[Value; 5]>(),
            output_bytes: 0,
        })?;
        converted = attributes::adapt(mesh, topo, values, from, target)?;
        &converted
    };
    elements::gather(field, n, rows.iter().copied())
}

pub(super) fn selected(a: Args<'_>, n: usize) -> Result<Vec<usize>, String> {
    let rows: Vec<_> = topology::mask(a, n)?
        .into_iter()
        .enumerate()
        .filter_map(|(i, yes)| yes.then_some(i))
        .collect();
    if rows.len() > MAX_POINTS {
        return Err("too many output points".into());
    }
    Ok(rows)
}

// IDs are integers, not ordinary floating-point fields. The edge midpoint
// uses float endpoints; the triangle mixer accumulates before weighting.
pub(super) fn point_ids(
    g: Args<'_>,
    mesh: &Mesh,
    topo: &impl std::ops::Deref<Target = Topology>,
    domain: &str,
    rows: &[usize],
    reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Option<Value>, String> {
    let ids = if let Some(input) = g.opt("mesh") {
        context::mesh_id(input, mesh.points.len(), reserve)?
    } else {
        g.opt("point_ids")
    };
    if ids.is_none() && g.get("mesh").is_none() {
        return Ok(None);
    }
    reserve(point_cost(rows.len()))?;
    let Some(ids) = ids else {
        // Mesh attribute names are dynamic, so the static result includes IDs.
        return Ok(Some(indices(0..rows.len())));
    };
    let values = ids.list()?;
    let id = |i: usize| guides::scalar(&values[i]);
    let items = rows
        .iter()
        .map(|&i| {
            let average = match domain {
                "point" => return Ok(values[i].clone()),
                "corner" => return Ok(values[mesh.faces[i / 3][i % 3]].clone()),
                "edge" => {
                    let [a, b] = topo.edges[i];
                    f64::from((id(a)? as f32 + id(b)? as f32) * 0.5)
                }
                "face" => {
                    let [a, b, c] = mesh.faces[i];
                    (id(a)? + id(b)? + id(c)?) * f64::from(1.0f32 / 3.0)
                }
                _ => unreachable!(),
            };
            Ok(Value::scalar(i64::from(average.round() as i32)))
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(Some(Value::List(crate::List::typed(NUM, items))))
}

// Selection is evaluated on the source domain. Attributes are converted on
// the complete topology before picking rows, so unselected neighbors still
// contribute to e.g. a face average or a vertex's incident corner values.
fn mesh_points(
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let domain = a.str_or("domain", "point")?;
    let (mesh, graph, g, columns) = if a.get("geometry").is_some() {
        let (mesh, graph, network) = topology::mesh_graph(a, domain == "edge", &mut reserve)?;
        let key = if network { "network" } else { "mesh" };
        (
            mesh,
            Some(graph),
            Args::new(a.fields("geometry")?),
            named::domains(key),
        )
    } else {
        let (mesh, graph) = topology::mesh_or_network(a, &mut reserve)?;
        (mesh, graph, a, POINT_COLUMNS.as_slice())
    };
    let bound =
        mesh.points.len() + 3 * mesh.faces.len() + graph.as_ref().map_or(0, |g| g.edges.len());
    reserve(NativeCost {
        work: bound * 16,
        bytes: bound * size_of::<[usize; 8]>(),
        output_bytes: 0,
    })?;
    let topo = std::cell::LazyCell::new(|| graph.unwrap_or_else(|| Topology::new(&mesh)));
    let n = attributes::size(&mesh, &topo, domain)?;
    let rows = selected(a, n)?;
    reserve(point_cost(3 * rows.len()))?;
    let positions = if let Some(input) = a.get("positions") {
        for p in input.list()? {
            read_vector::<3>(p, Unit::Length)?;
        }
        elements::gather(input, n, rows.iter().copied())?
    } else {
        let edges = if domain == "edge" {
            topo.edges.as_slice()
        } else {
            &[]
        };
        domain_positions(g, &mesh, edges, domain, rows.iter().copied())?
    };
    let radii = radii(a, n)?;
    let mut output = vec![
        ("points", positions),
        (
            "radii",
            Value::List(crate::List::typed(
                LEN,
                rows.iter().map(|&i| Value::length(radii[i])).collect(),
            )),
        ),
        ("indices", indices(rows.iter().copied())),
    ];
    if a.get("geometry").is_some()
        && let Some(ids) = point_ids(g, &mesh, &topo, domain, &rows, &mut reserve)?
    {
        output.push(("ids", ids));
    }
    let mut merged = OrdMap::new();
    let mut attached = false;
    for &(key, source) in columns {
        let Some(input) = g.get(key) else {
            continue;
        };
        attached = true;
        let fields = input.fields()?;
        reserve(point_cost(fields.len()))?;
        for (name, column) in fields {
            let selected =
                converted_column(&mesh, &topo, column, source, domain, &rows, &mut reserve)?;
            if merged.insert(name.clone(), selected).is_some() {
                return Err("point output field names must be unique across domains".into());
            }
        }
    }
    if attached {
        output.push(("fields", Value::Record(merged)));
    }
    Ok(Value::record(output))
}

pub(super) fn default_radius() -> crate::Fraction {
    crate::Fraction::new(1u64, 20u64)
}

pub(super) fn radii(a: Args<'_>, n: usize) -> Result<Vec<crate::Fraction>, String> {
    let radius = |v: &Value| {
        let r = v.number()?;
        if r.unit != Unit::Length || !super::super::finite(&r.value) {
            return Err("expected finite particle radius".to_string());
        }
        Ok(r.value.max(0.into()))
    };
    match a.opt("radius") {
        Some(v @ Value::List(_)) => {
            let values = v.list()?;
            if values.len() != n {
                return Err("expected one radius per source element".into());
            }
            values.iter().map(radius).collect()
        }
        Some(v) => Ok(vec![radius(v)?; n]),
        None => Ok(vec![default_radius(); n]),
    }
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    if op == Op::MeshPoints {
        return mesh_points(a, reserve);
    }
    if op == Op::NetworkCurves {
        let (mesh, graph) = read(a.req("network")?, &mut reserve)?;
        reserve(point_cost(3 * graph.edges.len() + mesh.points.len()))?;
        return modeling::curves(&mesh.points, &graph.edges, a);
    }
    if op == Op::Network {
        let (mesh, graph) = if let Some(src) = a.opt("mesh") {
            if ["points", "edges", "triangles"]
                .iter()
                .any(|k| a.get(k).is_some())
            {
                return Err("choose mesh or indexed network inputs".into());
            }
            let mesh = Mesh::read(src)?;
            let mut cost = point_cost(mesh.points.len() + mesh.faces.len() * 3);
            cost.work *= 18;
            reserve(cost)?;
            let graph = Topology::new(&mesh);
            (mesh, graph)
        } else {
            topology(a, &mut reserve)?
        };
        reserve(point_cost(
            mesh.points.len() * 2 + graph.edges.len() * 2 + mesh.faces.len(),
        ))?;
        let points = match a.get("points") {
            Some(v) => v.clone(),
            None => vector_list(&mesh.points, Unit::Length)?,
        };
        return value(points, &graph.edges, &mesh.faces, &graph.face_edges);
    }
    let mut faces = Vec::new();
    let mut edges = Vec::new();
    let points: Vec<_> = match op {
        Op::MeshCircle => {
            let n = a.usize_in("count", 3, MAX_POINTS - 1, 32)?;
            let r = a.positive_f64("radius", 0.)?;
            let fill = a.bool_or("fill", false)?;
            reserve(point_cost(4 * n + if fill { 7 * (n - 2) } else { 0 }))?;
            edges.extend((0..n).map(|i| [i, (i + 1) % n]));
            if fill {
                faces.extend((1..n - 1).map(|i| [0, i, i + 1]))
            }
            (0..n)
                .map(|i| {
                    let (s, c) = (TAU * i as f64 / n as f64).sin_cos();
                    [c * r, s * r, 0.]
                })
                .collect()
        }
        Op::MeshLine => {
            let n = a.usize_in("count", 2, MAX_POINTS, 0)?;
            let start = DVec3::from_array(read_vector(a.req("start")?, Unit::Length)?);
            let end = DVec3::from_array(read_vector(a.req("end")?, Unit::Length)?);
            if start == end {
                return Err("line endpoints must be distinct".into());
            }
            reserve(point_cost(4 * n - 2))?;
            edges.extend((1..n).map(|i| [i - 1, i]));
            (0..n)
                .map(|i| start.lerp(end, i as f64 / (n - 1) as f64).to_array())
                .collect()
        }
        Op::Vertices => {
            let captured = a.get("geometry").is_some();
            let g = if captured {
                Args::new(a.fields("geometry")?)
            } else {
                a
            };
            let input = g
                .get("points")
                .or_else(|| g.get("elements"))
                .ok_or("expected points")?;
            let n = input.list()?.len();
            if n > MAX_POINTS {
                return Err("too many network vertices".into());
            }
            reserve(point_cost(n * 2))?;
            let rows = selected(a, n)?;
            let pts = elements::gather(input, n, rows.iter().copied())?;
            let network = value(pts, &[], &[], &[])?;
            if !captured {
                return Ok(network);
            }
            context::validate(g, &mut reserve)?;
            let mut output = vec![
                ("network", network),
                ("point_indices", indices(rows.iter().copied())),
            ];
            if let Some(ids) = g.opt("ids") {
                output.push(("point_ids", elements::gather(ids, n, rows.iter().copied())?));
            }
            // Radius is a built-in of points only. Preserve ordinary typed
            // fields and carry color and tilt as named vertex attributes.
            let mut fields = g
                .opt("fields")
                .map(|v| v.fields().cloned())
                .transpose()?
                .unwrap_or_default();
            for (src, name) in POINT_METADATA {
                if let Some(column) = g.opt(src) {
                    fields.insert(name.into(), column.clone());
                }
            }
            if !fields.is_empty() {
                output.push((
                    "point_fields",
                    elements::gather_fields(&Value::Record(fields), n, &rows, &mut reserve)?,
                ));
            }
            return Ok(Value::record(output));
        }
        _ => unreachable!(),
    };
    let mesh = Mesh {
        points,
        faces,
        ..Mesh::default()
    };
    let graph = Topology::with_edges(&mesh, edges)?;
    value(
        vector_list(&mesh.points, Unit::Length)?,
        &graph.edges,
        &mesh.faces,
        &graph.face_edges,
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Domain {
    Point,
    Edge,
    Face,
}

pub(super) struct Edit {
    mesh: Mesh,
    graph: Topology,
    domain: Domain,
}

// Each map is output -> input and includes loose elements. Corner order
// follows the winding of the corresponding source triangle.
#[derive(Default)]
pub(super) struct Maps {
    pub points: Vec<usize>,
    pub edges: Vec<usize>,
    pub faces: Vec<usize>,
    pub corners: Vec<usize>,
}

impl Edit {
    pub fn read(
        a: Args<'_>,
        reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
    ) -> Result<Self, String> {
        let domain = match a.str_or("domain", "point")? {
            "point" => Domain::Point,
            "edge" => Domain::Edge,
            "face" => Domain::Face,
            _ => return Err("expected point, edge or face network domain".into()),
        };
        let (mesh, graph) = read(a.req("network")?, reserve)?;
        Ok(Self {
            mesh,
            graph,
            domain,
        })
    }

    pub fn counts(&self) -> [usize; 3] {
        [
            self.mesh.points.len(),
            self.graph.edges.len(),
            self.mesh.faces.len(),
        ]
    }

    pub fn size(&self) -> usize {
        let [n, e, f] = self.counts();
        match self.domain {
            Domain::Point => n,
            Domain::Edge => e,
            Domain::Face => f,
        }
    }

    pub fn stride(&self) -> usize {
        match self.domain {
            Domain::Point => 1,
            Domain::Edge => 2,
            Domain::Face => 3,
        }
    }

    pub fn active<'a>(&self, maps: &'a Maps) -> &'a [usize] {
        match self.domain {
            Domain::Point => &maps.points,
            Domain::Edge => &maps.edges,
            Domain::Face => &maps.faces,
        }
    }

    fn retained(&self, a: Args<'_>, rows: &[usize], sort: bool) -> Result<Maps, String> {
        let [n, e, f] = self.counts();
        let mode = a.str_or("mode", "all")?;
        if !matches!(mode, "all" | "edge_face" | "only_face") {
            return Err("expected all, edge_face or only_face deletion mode".into());
        }
        let size = self.size();
        // A scalar pass-through preserves loose elements. An evaluated
        // field may still discard them even when all its entries agree.
        let constant = !matches!(a.opt("selection"), Some(Value::List(_)));
        if sort || size == 0 || (mode == "all" && rows.len() == size && constant) {
            let order = |domain, len| {
                if self.domain == domain {
                    rows.to_vec()
                } else {
                    (0..len).collect()
                }
            };
            return Ok(Maps {
                points: order(Domain::Point, n),
                edges: order(Domain::Edge, e),
                faces: order(Domain::Face, f),
                ..Maps::default()
            });
        }
        let mut selected = vec![false; size];
        for &i in rows {
            selected[i] = true;
        }
        let mut points = vec![false; n];
        let mut edges = vec![false; e];
        // First decide which faces survive, before retaining additional
        // loose points or edges for the requested deletion mode.
        let mut faces = Vec::new();
        for (i, tri) in self.mesh.faces.iter().enumerate() {
            let keep = match self.domain {
                Domain::Point => tri.iter().all(|&v| selected[v]),
                Domain::Edge => self.graph.face_edges[i].iter().all(|&e| selected[e]),
                Domain::Face => selected[i],
            };
            if keep {
                faces.push(i);
                for edge in self.graph.face_edges[i] {
                    edges[edge] = true;
                }
            }
        }
        for (i, &[u, v]) in self.graph.edges.iter().enumerate() {
            edges[i] = mode == "only_face"
                || match self.domain {
                    Domain::Point => selected[u] && selected[v],
                    Domain::Edge => selected[i],
                    Domain::Face => edges[i],
                };
            if edges[i] {
                points[u] = true;
                points[v] = true;
            }
        }
        if mode != "all" {
            points.fill(true);
        }
        let ids = |mask: Vec<bool>| {
            mask.into_iter()
                .enumerate()
                .filter_map(|(i, keep)| keep.then_some(i))
                .collect()
        };
        Ok(Maps {
            points: if self.domain == Domain::Point && mode == "all" {
                rows.to_vec()
            } else {
                ids(points)
            },
            edges: ids(edges),
            faces,
            ..Maps::default()
        })
    }

    pub fn remap(
        &self,
        op: Op,
        a: Args<'_>,
        rows: &[usize],
        reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
    ) -> Result<(Value, Maps), String> {
        let [n, e, f] = self.counts();
        let duplicate = op == Op::DuplicateElements;
        let input = n + e + 3 * f;
        reserve(NativeCost {
            work: input * 4,
            bytes: input * size_of::<[usize; 4]>(),
            output_bytes: 0,
        })?;
        let mut edges = Vec::new();
        let mut faces = Vec::new();
        let mut face_edges = Vec::new();
        let mut maps = if duplicate {
            reserve(point_cost(rows.len() * self.stride() * 4))?;
            let mut maps = Maps::default();
            for &i in rows {
                let j = maps.points.len();
                match self.domain {
                    Domain::Point => maps.points.push(i),
                    Domain::Edge => {
                        maps.points.extend(self.graph.edges[i]);
                        maps.edges.push(i);
                        edges.push([j, j + 1]);
                    }
                    Domain::Face => {
                        maps.points.extend(self.mesh.faces[i]);
                        maps.edges.extend(self.graph.face_edges[i]);
                        maps.faces.push(i);
                        edges.extend([[j, j + 1], [j + 1, j + 2], [j + 2, j]]);
                        faces.push([j, j + 1, j + 2]);
                        face_edges.push([j, j + 1, j + 2]);
                    }
                }
            }
            maps
        } else {
            let maps = self.retained(a, rows, op == Op::SortElements)?;
            reserve(point_cost(
                maps.points.len() * 2 + maps.edges.len() * 2 + maps.faces.len() * 2,
            ))?;
            let inverse = |count, src: &[usize]| {
                let mut dest = vec![usize::MAX; count];
                for (i, &j) in src.iter().enumerate() {
                    dest[j] = i;
                }
                dest
            };
            let point = inverse(n, &maps.points);
            let edge = inverse(e, &maps.edges);
            edges.extend(
                maps.edges
                    .iter()
                    .map(|&i| self.graph.edges[i].map(|v| point[v])),
            );
            for &i in &maps.faces {
                faces.push(self.mesh.faces[i].map(|v| point[v]));
                face_edges.push(self.graph.face_edges[i].map(|v| edge[v]));
            }
            maps
        };
        maps.corners = maps.faces.iter().flat_map(|&i| 3 * i..3 * i + 3).collect();
        let source = Args::new(a.fields("network")?);
        let points = elements::gather(source.req("points")?, n, maps.points.iter().copied())?;
        Ok((value(points, &edges, &faces, &face_edges)?, maps))
    }
}
