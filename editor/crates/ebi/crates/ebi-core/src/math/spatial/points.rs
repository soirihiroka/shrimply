//! World-space point cloud measurements and neighborhood operations.
use super::{geometry::Mesh, topology::indices, *};
use nalgebra::{Matrix3, Vector3};
use rstar::{RTree, primitives::GeomWithData};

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

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let mut mesh = if op == Op::MergeDistance {
        Mesh::read(a.req("mesh")?)?
    } else {
        Mesh {
            points: read_points(a.req("points")?, Unit::Length)?,
            ..Default::default()
        }
    };
    let points = &mesh.points;
    let n = points.len();
    if n == 0 {
        return Err("point set is empty".into());
    }
    let mut cost = point_cost(3 * n + mesh.faces.len());
    cost.work = 64 * n;
    reserve(cost)?;
    if op == Op::Bounds {
        let (lo, hi) = bounds(points)?;
        let v = |p: DVec3| numbers(p.to_array(), Unit::Length);
        return Ok(Value::record([
            ("min", v(lo)?),
            ("max", v(hi)?),
            ("center", v((lo + hi) * 0.5)?),
            ("size", v(hi - lo)?),
        ]));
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
    let mut tree = RTree::bulk_load(
        points
            .iter()
            .enumerate()
            .map(|(i, &p)| GeomWithData::new(p, i))
            .collect(),
    );
    if op == Op::Nearest {
        let queries = a
            .get("queries")
            .map(|v| read_points::<3>(v, Unit::Length))
            .transpose()?;
        if queries.is_none() && n < 2 {
            return Err("nearest other point requires at least two points".into());
        }
        let mut ids = Vec::new();
        let mut distances = Vec::new();
        let samples = queries.as_ref().unwrap_or(points);
        let mut work = point_cost(samples.len() * 2);
        work.work = 32 * samples.len();
        reserve(work)?;
        for (i, p) in samples.iter().enumerate() {
            let closest = tree
                .nearest_neighbor_iter(*p)
                .find(|v| queries.is_some() || v.data != i)
                .ok_or("no nearest neighbor")?;
            ids.push(closest.data);
            distances.push(mesh.point(closest.data).distance(DVec3::from_array(*p)));
        }
        return Ok(Value::record([
            ("indices", indices(ids)),
            ("distances", numbers(distances, Unit::Length)?),
        ]));
    }
    let threshold = a.nonnegative_f64_unit("distance", Unit::Length, 0.)?;
    let mut clusters = vec![usize::MAX; n];
    let mut centers = Vec::new();
    let mut sizes = Vec::new();
    for (i, &p) in points.iter().enumerate() {
        if clusters[i] != usize::MAX {
            continue;
        }
        let mut queue = vec![i];
        tree.remove(&GeomWithData::new(p, i));
        let mut sum = DVec3::ZERO;
        let mut count = 0;
        while let Some(j) = queue.pop() {
            sum += mesh.point(j);
            count += 1;
            clusters[j] = centers.len();
            // Remove a point as it is discovered. A dense clump is visited only once.
            queue.extend(
                tree.drain_within_distance(points[j], threshold * threshold)
                    .map(|item| item.data),
            );
        }
        centers.push((sum / count as f64).to_array());
        sizes.push(count);
    }
    if op == Op::Cluster {
        return Ok(Value::record([
            ("points", vector_list(&centers, Unit::Length)?),
            ("ids", indices(clusters)),
            ("sizes", indices(sizes)),
        ]));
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
    let mut seen = std::collections::BTreeSet::new();
    mesh.faces.retain_mut(|face| {
        *face = face.map(|i| clusters[i]);
        let mut sorted = *face;
        sorted.sort_unstable();
        sorted[0] != sorted[1] && sorted[1] != sorted[2] && seen.insert(sorted)
    });
    mesh.compact();
    mesh.finish(a.map)
}
