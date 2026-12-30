//! Edges and isolated points can drive simulations, curves and instancing without triangles.
use super::*;
use std::collections::BTreeMap;

pub(super) fn signature(op: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    let pts = points_type(3, Unit::Length);
    let edges = points_type(2, Unit::Number);
    let triangles = points_type(3, Unit::Number);
    let mask = Type::list(Type::Bool);
    let net = Type::record([
        ("points", pts.clone()),
        ("edges", edges.clone()),
        ("triangles", triangles.clone()),
        ("loose_edges", mask.clone()),
        ("loose_points", mask.clone()),
    ]);
    let params = match op {
        Op::Network => vec![
            ("points", pts, true),
            ("edges", edges, false),
            ("triangles", triangles, false),
        ],
        Op::Vertices => vec![("points", pts, true), ("selection", mask, false)],
        Op::NetworkCurves => {
            return (
                vec![("network", net, true), ("selection", mask, false)],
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
    (params, net)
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

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let src = if op == Op::NetworkCurves {
        Args::new(a.fields("network")?)
    } else {
        a
    };
    let mut faces = Vec::new();
    let mut edges = Vec::new();
    let points = match op {
        Op::MeshCircle => {
            let n = a.usize_in("count", 3, MAX_POINTS - 1, 32)?;
            let r = a.positive_f64("radius", 0.)?;
            edges.extend((0..n).map(|i| [i, (i + 1) % n]));
            if a.bool_or("fill", false)? {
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
            edges.extend((1..n).map(|i| [i - 1, i]));
            (0..n)
                .map(|i| start.lerp(end, i as f64 / (n - 1) as f64).to_array())
                .collect()
        }
        _ => {
            let mut points = read_points::<3>(src.req("points")?, Unit::Length)?;
            if op == Op::Vertices {
                let mask = topology::mask(a, points.len())?;
                points = points
                    .into_iter()
                    .zip(mask)
                    .filter_map(|(p, b)| b.then_some(p))
                    .collect();
            }
            if let Some(items) = src.opt_list("edges")? {
                if items.len() > 3 * MAX_POINTS {
                    return Err("edge count exceeds network budget".into());
                }
                for item in items {
                    edges.push(edge(item, points.len())?)
                }
            }
            if op == Op::NetworkCurves {
                reserve(point_cost(3 * edges.len() + points.len()))?;
                return modeling::curves(&points, &edges, a);
            }
            if let Some(t) = src.get("triangles") {
                faces = mesh_triangles(t, points.len())?;
            }
            points
        }
    };
    reserve(point_cost(
        points.len() * 2 + edges.len() * 2 + faces.len() * 7,
    ))?;
    let key = |[a, b]: [usize; 2]| [a.min(b), a.max(b)];
    let mut index = BTreeMap::new();
    for (i, &e) in edges.iter().enumerate() {
        if index.insert(key(e), i).is_some() {
            return Err("duplicate network edge".into());
        }
    }
    let mut loose_edges = vec![true; edges.len()];
    for f in &faces {
        for j in 0..3 {
            let e = [f[j], f[(j + 1) % 3]];
            let id = *index.entry(key(e)).or_insert_with(|| {
                edges.push(e);
                loose_edges.push(false);
                edges.len() - 1
            });
            loose_edges[id] = false;
        }
    }
    if edges.len() > 3 * MAX_POINTS {
        return Err("too many network edges".into());
    }
    let mut loose_points = vec![true; points.len()];
    for &v in edges.iter().flatten() {
        loose_points[v] = false
    }
    use topology::flags;
    Ok(Value::record([
        ("points", vector_list(&points, Unit::Length)?),
        (
            "edges",
            Value::List(edges.into_iter().map(topology::indices).collect()),
        ),
        ("triangles", triangle_list(&faces)),
        ("loose_edges", flags(loose_edges)),
        ("loose_points", flags(loose_points)),
    ]))
}
