//! Convex solid bevels by incremental clipping against tangent planes.
use super::{geometry::Mesh, topology::Topology, *};
use std::collections::{BTreeMap, BTreeSet};

struct Solid {
    points: Vec<DVec3>,
    faces: Vec<Vec<usize>>,
    epsilon: f64,
}

impl Solid {
    fn cut(&mut self, normal: DVec3, origin: DVec3) -> Result<(), String> {
        if !self
            .faces
            .iter()
            .flatten()
            .any(|&id| normal.dot(self.points[id] - origin) > self.epsilon)
        {
            return Ok(());
        }
        let mut hits = BTreeMap::new();
        let mut ring = BTreeSet::new();
        let mut output = Vec::with_capacity(self.faces.len() + 1);
        for face in self.faces.drain(..) {
            let mut row = Vec::new();
            for j in 0..face.len() {
                let (a, b) = (face[j], face[(j + 1) % face.len()]);
                let (p, q) = (self.points[a], self.points[b]);
                let (x, y) = (normal.dot(p - origin), normal.dot(q - origin));
                if x <= self.epsilon {
                    row.push(a);
                }
                if x.abs() <= self.epsilon {
                    ring.insert(a);
                }
                if x.abs() > self.epsilon && y.abs() > self.epsilon && (x < 0.) != (y < 0.) {
                    let id = *hits.entry([a.min(b), a.max(b)]).or_insert_with(|| {
                        self.points.push(p.lerp(q, x / (x - y)));
                        self.points.len() - 1
                    });
                    row.push(id);
                    ring.insert(id);
                }
            }
            if row.len() >= 3 {
                output.push(row)
            }
        }
        if output.is_empty() {
            return Err("bevel consumes the solid".into());
        }
        if ring.len() >= 3 {
            let center = ring.iter().map(|&i| self.points[i]).sum::<DVec3>() / ring.len() as f64;
            let u = normal.any_orthonormal_vector();
            let v = normal.cross(u);
            let mut polygon = ring.into_iter().collect::<Vec<_>>();
            let angle = |i: usize| {
                let p = self.points[i] - center;
                p.dot(v).atan2(p.dot(u))
            };
            polygon.sort_by(|&a, &b| angle(a).total_cmp(&angle(b)));
            output.push(polygon);
        }
        self.faces = output;
        if self.points.len() > MAX_POINTS * 4 || self.faces.len() > MAX_POINTS {
            return Err("bevel exceeds mesh budget".into());
        }
        Ok(())
    }
    fn finish(self) -> Result<Mesh, String> {
        let mut mesh = Mesh {
            points: self.points.iter().map(|p| p.to_array()).collect(),
            ..Mesh::default()
        };
        for face in self.faces {
            if let &[a, b, c] = face.as_slice() {
                mesh.faces.push([a, b, c]);
                continue;
            }
            // A center fan retains collinear boundary vertices from source triangulation.
            let id = mesh.points.len();
            let center = face.iter().map(|&i| self.points[i]).sum::<DVec3>() / face.len() as f64;
            mesh.points.push(center.to_array());
            for j in 0..face.len() {
                mesh.faces.push([face[j], face[(j + 1) % face.len()], id]);
            }
        }
        mesh.compact();
        mesh.check()?;
        if Topology::new(&mesh).corners.iter().any(|v| v.len() != 2) {
            return Err("bevel produced a nonmanifold surface".into());
        }
        Ok(mesh)
    }
}

pub(super) fn evaluate(
    _: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let mesh = Mesh::read(a.req("mesh")?)?;
    if !mesh.uvs.is_empty() {
        return Err("bevel before UV projection".into());
    }
    let graph = Topology::new(&mesh);
    if topology::components(&graph.neighbors).1 != 1 {
        return Err("bevel requires one connected convex solid".into());
    }
    let normals = mesh.face_normals()?;
    let (lo, hi) = points::bounds(&mesh.points)?;
    let epsilon = lo.distance(hi) * 1e-9;
    let width = a.positive_f64("width", 0.)?;
    if width <= epsilon {
        return Err("bevel width is below geometric tolerance".into());
    }
    let segments = a.usize_in("segments", 1, MAX_RESOLUTION, 1)?;
    let vertex = match a.str_or("mode", "edges")? {
        "vertices" if segments == 1 => true,
        "edges" => false,
        _ => return Err("use mode edges or single-segment vertices".into()),
    };
    let mask = topology::mask(
        a,
        if vertex {
            mesh.points.len()
        } else {
            graph.edges.len()
        },
    )?;
    let mut solid = Solid {
        points: mesh.points.iter().copied().map(DVec3::from_array).collect(),
        faces: mesh.faces.iter().map(|v| v.to_vec()).collect(),
        epsilon,
    };
    let mut cut = |normal: DVec3, origin: DVec3| -> Result<(), String> {
        reserve(NativeCost {
            work: solid.faces.len() * 32,
            bytes: 0,
            output_bytes: 0,
        })?;
        solid.cut(normal, origin)
    };
    for (i, corners) in graph.corners.iter().enumerate() {
        let &[a, b] = corners.as_slice() else {
            return Err("bevel requires a closed manifold".into());
        };
        let (left, right) = (normals[a / 3], normals[b / 3]);
        let p = mesh.point(mesh.faces[a / 3][a % 3]);
        let opposite = mesh.point(mesh.faces[b / 3][(b + 2) % 3]);
        if mesh.faces[a / 3][a % 3] == mesh.faces[b / 3][b % 3]
            || (opposite - p).dot(left) > epsilon
        {
            return Err("bevel requires convex outward-facing geometry".into());
        }
        if vertex || !mask[i] {
            continue;
        }
        let theta = topology::angle(left, right);
        if theta < 1e-7 {
            continue;
        }
        let half = theta * 0.5;
        let radius = width / half.tan();
        let center = p - (left + right).normalize() * (radius / half.cos());
        let axis = left
            .cross(right)
            .try_normalize()
            .ok_or("opposite incident faces")?;
        let step = theta / segments as f64;
        for k in 0..segments {
            let normal = DQuat::from_axis_angle(axis, step * (k as f64 + 0.5)) * left;
            cut(normal, center + normal * (radius * (step * 0.5).cos()))?;
        }
    }
    if vertex {
        let mut axes = vec![(DVec3::ZERO, 0.); mesh.points.len()];
        for (f, n) in mesh.faces.iter().zip(normals) {
            for i in 0..3 {
                let p = mesh.point(f[i]);
                let angle = topology::angle(
                    mesh.point(f[(i + 1) % 3]) - p,
                    mesh.point(f[(i + 2) % 3]) - p,
                );
                axes[f[i]].0 += n * angle;
                axes[f[i]].1 += angle;
            }
        }
        for (i, (axis, total)) in axes.into_iter().enumerate() {
            if mask[i] && total < TAU - 1e-8 {
                let normal = axis.try_normalize().ok_or("invalid vertex normal")?;
                cut(normal, mesh.point(i) - normal * width)?;
            }
        }
    }
    let output = solid.finish()?;
    reserve(point_cost(output.points.len() + output.faces.len()))?;
    output.finish(a.map)
}
