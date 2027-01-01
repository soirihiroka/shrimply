//! Face sets are ordinary named face attributes. UV seams may also duplicate vertices.
use super::{geometry::Mesh, topology::Topology, *};
use std::collections::BTreeMap;

const FACE_SET: &str = ".sculpt_face_set";
pub(super) fn signature(op: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    let mut params = vec![("mesh", Series::ty(), true)];
    if matches!(op, Op::SetFaceSet | Op::SetMaterialIndex) {
        params.extend([
            ("id", NUM, true),
            ("selection", Type::list(Type::Bool), false),
        ]);
        return (params, Series::ty());
    }
    if op == Op::MaterialIndex {
        return (params, Type::list(NUM));
    }
    let flags = || Type::list(Type::Bool);
    params.extend([
        ("corner_uvs", points_type(2, Unit::Number), false),
        ("groups", Type::list(NUM), false),
        ("tolerance", LEN, false),
    ]);
    (
        params,
        Type::record([
            ("face_sets", Type::list(NUM)),
            ("smooth_faces", flags()),
            ("smooth_edges", flags()),
            ("uv_split", flags()),
            ("planar", flags()),
        ]),
    )
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let src = Args::new(a.fields("mesh")?);
    let n = src.list("triangles")?.len();
    reserve(point_cost(n))?;
    let name = if matches!(op, Op::MaterialIndex | Op::SetMaterialIndex) {
        "material_index"
    } else {
        FACE_SET
    };
    let mut ids = vec![0; n];
    for item in src.opt_list("attributes")?.into_iter().flatten() {
        let attr = Args::new(item.fields()?);
        if attr.str("name")? == name {
            let values = attr.list("values")?;
            if attr.str("domain")? != "face" || values.len() != n {
                return Err(format!("invalid face attribute {name}"));
            }
            for (id, v) in ids.iter_mut().zip(values) {
                *id = v.number()?.usize()?;
            }
            break;
        }
    }
    if matches!(op, Op::SetFaceSet | Op::SetMaterialIndex) {
        let id = a.usize("id")?;
        for (v, select) in ids.iter_mut().zip(topology::mask(a, n)?) {
            if select {
                *v = id
            }
        }
        let mut params = a.map.clone();
        params.insert("name".into(), Value::String(name.into()));
        params.insert("domain".into(), Value::String("face".into()));
        params.insert("values".into(), topology::indices(ids));
        return attributes::evaluate(Op::Store, Args::new(&params), reserve);
    }
    let mesh = Mesh::read(a.req("mesh")?)?;
    if op == Op::MaterialIndex {
        return Ok(topology::indices(ids));
    }
    reserve(point_cost(n * 6 + mesh.points.len()))?;
    let normals = read_points::<3>(src.req("normals")?, Unit::Number)?;
    if !normals.is_empty() && normals.len() != mesh.points.len() {
        return Err("incorrect normal count".into());
    }
    let smooth = mesh
        .faces
        .iter()
        .map(|f| !normals.is_empty() && f.iter().all(|&i| normals[i] != [0.; 3]))
        .collect::<Vec<_>>();
    let graph = Topology::new(&mesh);
    let edge_smooth = graph
        .corners
        .iter()
        .map(|v| v.len() == 2 && v.iter().all(|&c| smooth[c / 3]));
    let uv = a.opt_list("corner_uvs")?;
    if uv.as_ref().is_some_and(|u| u.len() != n * 3) {
        return Err("one UV required per corner".into());
    }
    let mut splits = vec![false; graph.edges.len()];
    if uv.is_some() || !mesh.uvs.is_empty() {
        let mut seen = BTreeMap::new();
        let mut keys = Vec::with_capacity(graph.edges.len());
        for (e, corners) in graph.corners.iter().enumerate() {
            for &i in corners {
                let end = |k: usize| -> Result<_, String> {
                    let v = mesh.faces[k / 3][k % 3];
                    let position = mesh.points[v].map(|x| if x == 0. { 0 } else { x.to_bits() });
                    let coords =
                        uv.map_or_else(|| Ok(mesh.uvs[v]), |u| read_vector(&u[k], Unit::Number))?;
                    Ok((position, coords))
                };
                let (mut x, mut y) = (end(i)?, end(i / 3 * 3 + (i + 1) % 3)?);
                if x.0 > y.0 {
                    std::mem::swap(&mut x, &mut y)
                }
                let coords = [x.1, y.1];
                let key = [x.0, y.0];
                if keys.len() == e {
                    keys.push(key)
                }
                let (prev, split) = seen.entry(key).or_insert((coords, false));
                *split |= *prev != coords;
            }
        }
        for (flag, key) in splits.iter_mut().zip(keys) {
            *flag = seen[&key].1;
        }
    }
    let mut planar = vec![true; n];
    if let Some(groups) = a.opt_list("groups")? {
        if groups.len() != n {
            return Err("expected one planar group per face".into());
        }
        let groups = groups
            .iter()
            .map(|g| g.number()?.usize())
            .collect::<Result<Vec<_>, _>>()?;
        let tolerance = a.nonnegative_f64_unit("tolerance", Unit::Length, 1e-6)?;
        let mut planes = BTreeMap::new();
        for ((&group, face), normal) in groups.iter().zip(&mesh.faces).zip(mesh.face_normals()?) {
            let (p, axis, ok) = planes
                .entry(group)
                .or_insert((mesh.point(face[0]), normal, true));
            *ok &= face
                .iter()
                .all(|&i| (mesh.point(i) - *p).dot(*axis).abs() <= tolerance);
        }
        for (v, id) in planar.iter_mut().zip(groups) {
            *v = planes[&id].2;
        }
    }
    use topology::flags;
    Ok(Value::record([
        ("face_sets", topology::indices(ids)),
        ("smooth_edges", flags(edge_smooth)),
        ("smooth_faces", flags(smooth)),
        ("uv_split", flags(splits)),
        ("planar", flags(planar)),
    ]))
}
