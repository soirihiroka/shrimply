//! Accelerated queries and solid modeling on explicit meshes.
use super::{geometry::Mesh, *};
use parry3d::{
    math::{Pose, Vector},
    query::{PointQueryWithLocation, Ray, RayCast},
    shape::{TriMesh, TriMeshFlags},
    transformation::{intersect_meshes, try_convex_hull},
};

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
    let mesh = Mesh::read(a.req("mesh")?)?;
    if op == Op::Boolean {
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
    let points = read_points::<3>(a.req("points")?, Unit::Length)?;
    let dirs = a.opt_list("directions")?;
    if dirs.is_some_and(|v| v.len() != points.len()) {
        return Err("one ray direction required per origin".into());
    }
    let limit = a.nonnegative_f64_unit("max_distance", Unit::Length, f64::from(f32::MAX))? as f32;
    let mut cost = point_cost(points.len() * 6);
    cost.work = (points.len() + mesh.faces.len()) * 32;
    reserve(cost)?;
    let target = surface(&mesh, false)?;
    let mut hits = Vec::new();
    let mut normals = Vec::new();
    let mut faces = Vec::new();
    let mut ids = Vec::new();
    let mut bary = Vec::new();
    let mut distances = Vec::new();
    for (i, point) in points.into_iter().enumerate() {
        let p = vector(point)?;
        let (q, index) = if let Some(dirs) = dirs {
            let d = vector(read_vector(&dirs[i], Unit::Number)?)?
                .try_normalize()
                .ok_or("ray direction cannot be zero")?;
            let ray = Ray::new(p, d);
            let Some(hit) = target.cast_local_ray_and_get_normal(&ray, limit, false) else {
                continue;
            };
            (ray.point_at(hit.time_of_impact), hit.subshape)
        } else {
            let (proj, (index, _)) = target.project_local_point_and_get_location(p, false);
            if p.distance(proj.point) > limit {
                continue;
            }
            (proj.point, index)
        };
        let tri = target.triangle(index);
        let n = tri.normal().ok_or("cannot sample degenerate face")?;
        let (_, loc) = tri.project_local_point_and_get_location(q, false);
        let weights = loc
            .barycentric_coordinates()
            .ok_or("invalid surface coordinates")?;
        hits.push(q.to_array().map(f64::from));
        normals.push(n.to_array().map(f64::from));
        faces.push(Value::scalar(u64::from(index)));
        bary.push(weights.map(f64::from));
        ids.push(Value::scalar(i as u64));
        distances.push(f64::from(p.distance(q)));
    }
    Ok(Value::record([
        ("points", vector_list(&hits, Unit::Length)?),
        ("normals", vector_list(&normals, Unit::Number)?),
        ("faces", Value::List(faces.into())),
        ("barycentric", vector_list(&bary, Unit::Number)?),
        ("ids", Value::List(ids.into())),
        ("distances", numbers(distances, Unit::Length)?),
    ]))
}
