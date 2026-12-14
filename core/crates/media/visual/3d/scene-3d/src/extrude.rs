use panko::{Vec2, Vec3};

use crate::{MeshMaterial, ObjMesh, TextureAtlas};

const MAX_BEVEL_MITER: f32 = 2.0;
const SMOOTH_NORMAL_DOT_THRESHOLD: f32 = 0.8;

pub fn empty_mesh() -> ObjMesh {
    ObjMesh {
        positions: Vec::new(),
        normals: Vec::new(),
        tangents: Vec::new(),
        tex_coords_0: Vec::new(),
        tex_coords_1: Vec::new(),
        colors: Vec::new(),
        materials: Vec::new(),
        texture_atlas: TextureAtlas::default(),
        face_normals: Vec::new(),
        triangles: Vec::new(),
        source_center: Vec3::ZERO,
        source_radius: 1.0,
    }
}

pub fn signed_area(contour: &[Vec2]) -> f32 {
    contour
        .iter()
        .zip(contour.iter().cycle().skip(1))
        .map(|(a, b)| a.perp_dot(*b))
        .sum()
}

fn edge_normal(from: Vec2, to: Vec2, area: f32, use_area_sign: bool) -> Vec2 {
    let edge = (to - from).normalize_or_zero();
    if !use_area_sign || area > 0.0 {
        Vec2::new(edge.y, -edge.x)
    } else {
        Vec2::new(-edge.y, edge.x)
    }
}

pub fn contour_outward(contour: &[Vec2], use_area_sign: bool) -> Option<Vec<Vec2>> {
    let area = signed_area(contour);
    (area.abs() > f32::EPSILON).then(|| {
        (0..contour.len())
            .map(|i| {
                let a = edge_normal(
                    contour[(i + contour.len() - 1) % contour.len()],
                    contour[i],
                    area,
                    use_area_sign,
                );
                let b = edge_normal(
                    contour[i],
                    contour[(i + 1) % contour.len()],
                    area,
                    use_area_sign,
                );
                let dir = (a + b).normalize_or_zero();
                dir * (1.0 / dir.dot(a).abs().max(0.5)).min(MAX_BEVEL_MITER)
            })
            .collect()
    })
}

pub fn safe_roundness(contours: &[Vec<Vec2>], requested: f32, use_area_sign: bool) -> f32 {
    if requested <= 0.0 || bevel_is_valid(contours, requested, use_area_sign) {
        return requested;
    }
    let (mut low, mut high) = (0.0, requested);
    for _ in 0..12 {
        let mid = (low + high) * 0.5;
        if bevel_is_valid(contours, mid, use_area_sign) {
            low = mid;
        } else {
            high = mid;
        }
    }
    low * 0.95
}

fn bevel_is_valid(contours: &[Vec<Vec2>], roundness: f32, use_area_sign: bool) -> bool {
    let Some(rings) = contours
        .iter()
        .map(|contour| {
            let outward = contour_outward(contour, use_area_sign)?;
            let ring: Vec<_> = contour
                .iter()
                .zip(outward)
                .map(|(&p, n)| p + n * roundness)
                .collect();
            (signed_area(contour) * signed_area(&ring) > 0.0).then_some(ring)
        })
        .collect::<Option<Vec<_>>>()
    else {
        return false;
    };
    let cross = |a: Vec2, b: Vec2, c: Vec2, d: Vec2| {
        let side = |p: Vec2, q: Vec2, r: Vec2| (q - p).perp_dot(r - p);
        side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0
    };
    for (ci, c) in rings.iter().enumerate() {
        for i in 0..c.len() {
            let inx = (i + 1) % c.len();
            for j in (i + 1)..c.len() {
                let jnx = (j + 1) % c.len();
                if j != inx && jnx != i && cross(c[i], c[inx], c[j], c[jnx]) {
                    return false;
                }
            }
        }
        for other in &rings[ci + 1..] {
            for i in 0..c.len() {
                for j in 0..other.len() {
                    if cross(
                        c[i],
                        c[(i + 1) % c.len()],
                        other[j],
                        other[(j + 1) % other.len()],
                    ) {
                        return false;
                    }
                }
            }
        }
    }
    true
}

#[derive(Default)]
pub struct MeshBuilder {
    positions: Vec<[f32; 4]>,
    normals: Vec<[f32; 4]>,
    triangles: Vec<[u32; 4]>,
    face_normals: Vec<[f32; 4]>,
}

impl MeshBuilder {
    pub fn cap(&mut self, points: [Vec2; 3], z: f32, front: bool) {
        let mut positions = points.map(|p| p.extend(z));
        if (((positions[1] - positions[0]).cross(positions[2] - positions[0])).z > 0.0) != front {
            positions.swap(1, 2);
        }
        self.triangle(positions, [Vec3::Z * if front { 1.0 } else { -1.0 }; 3]);
    }

    pub fn extrude_contour(
        &mut self,
        contour: &[Vec2],
        half_depth: f32,
        roundness: f32,
        smoothness: u32,
        smooth_edges: bool,
    ) {
        let Some(outward) = contour_outward(contour, smooth_edges) else {
            return;
        };
        let area = signed_area(contour);
        let edges: Option<Vec<Vec2>> = smooth_edges.then(|| {
            contour
                .iter()
                .zip(contour.iter().cycle().skip(1))
                .map(|(&from, &to)| edge_normal(from, to, area, true))
                .collect()
        });
        let vertex_normal = |index: usize, face_edge: usize| match &edges {
            Some(edges) => {
                let prev = edges[(index + edges.len() - 1) % edges.len()];
                let next = edges[index];
                if prev.dot(next) >= SMOOTH_NORMAL_DOT_THRESHOLD {
                    (prev + next).normalize_or_zero()
                } else {
                    edges[face_edge]
                }
            }
            None => outward[index],
        };
        let face_outward = |index: usize| match &edges {
            Some(edges) => edges[index],
            None => outward[index],
        };
        let bevel_segments = if roundness > 0.0 { smoothness } else { 0 };
        let side_z = half_depth - roundness;
        for side in [1.0_f32, -1.0] {
            for segment in 0..bevel_segments {
                let angles = [segment, segment + 1].map(|value| {
                    value as f32 / bevel_segments as f32 * std::f32::consts::FRAC_PI_2
                });
                for i in 0..contour.len() {
                    let next = (i + 1) % contour.len();
                    let (na, nb) = (vertex_normal(i, i), vertex_normal(next, i));
                    let vtx = |pos: Vec2, off: Vec2, angle: f32| {
                        (pos + off * roundness * angle.sin())
                            .extend(side * (half_depth - roundness * (1.0 - angle.cos())))
                    };
                    let nrm = |v: Vec2, angle: f32| {
                        Vec3::new(v.x * angle.sin(), v.y * angle.sin(), side * angle.cos())
                            .normalize_or_zero()
                    };
                    self.oriented_quad(
                        [
                            vtx(contour[i], outward[i], angles[0]),
                            vtx(contour[next], outward[next], angles[0]),
                            vtx(contour[next], outward[next], angles[1]),
                            vtx(contour[i], outward[i], angles[1]),
                        ],
                        [
                            nrm(na, angles[0]),
                            nrm(nb, angles[0]),
                            nrm(nb, angles[1]),
                            nrm(na, angles[1]),
                        ],
                        face_outward(i),
                    );
                }
            }
        }
        for i in 0..contour.len() {
            let next = (i + 1) % contour.len();
            let a2 = contour[i] + outward[i] * roundness;
            let b2 = contour[next] + outward[next] * roundness;
            let na = vertex_normal(i, i).extend(0.0);
            let nb = vertex_normal(next, i).extend(0.0);
            self.oriented_quad(
                [
                    a2.extend(side_z),
                    b2.extend(side_z),
                    b2.extend(-side_z),
                    a2.extend(-side_z),
                ],
                [na, nb, nb, na],
                face_outward(i),
            );
        }
    }

    pub fn oriented_quad(&mut self, p: [Vec3; 4], n: [Vec3; 4], outward: Vec2) {
        if (p[1] - p[0]).cross(p[2] - p[0]).truncate().dot(outward) >= 0.0 {
            self.quad(p, n);
        } else {
            self.triangle([p[0], p[2], p[1]], [n[0], n[2], n[1]]);
            self.triangle([p[0], p[3], p[2]], [n[0], n[3], n[2]]);
        }
    }

    pub fn quad(&mut self, p: [Vec3; 4], n: [Vec3; 4]) {
        self.triangle([p[0], p[1], p[2]], [n[0], n[1], n[2]]);
        self.triangle([p[0], p[2], p[3]], [n[0], n[2], n[3]]);
    }

    pub fn triangle(&mut self, positions: [Vec3; 3], normals: [Vec3; 3]) {
        let face = (positions[1] - positions[0])
            .cross(positions[2] - positions[0])
            .normalize_or_zero();
        if face == Vec3::ZERO {
            return;
        }
        let Ok(first) = u32::try_from(self.positions.len()) else {
            return;
        };
        self.positions
            .extend(positions.map(|p| p.extend(1.0).to_array()));
        self.normals
            .extend(normals.map(|n| n.normalize_or_zero().extend(0.0).to_array()));
        self.triangles.push([first, first + 1, first + 2, 0]);
        self.face_normals.push(face.extend(0.0).to_array());
    }

    pub fn finish(self) -> ObjMesh {
        if self.positions.is_empty() {
            return empty_mesh();
        }
        let pos3 = |p: [f32; 4]| Vec3::new(p[0], p[1], p[2]);
        let first = pos3(self.positions[0]);
        let (minimum, maximum) = self
            .positions
            .iter()
            .skip(1)
            .map(|&p| pos3(p))
            .fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p)));
        let center = (minimum + maximum) * 0.5;
        let radius = self
            .positions
            .iter()
            .map(|&p| (pos3(p) - center).length())
            .fold(0.0, f32::max)
            .max(f32::EPSILON);
        let vertex_count = self.positions.len();
        let triangle_count = self.triangles.len();
        ObjMesh {
            positions: self.positions,
            normals: self.normals,
            tangents: vec![[1.0, 0.0, 0.0, 1.0]; vertex_count],
            tex_coords_0: vec![[0.0; 4]; vertex_count],
            tex_coords_1: vec![[0.0; 4]; vertex_count],
            colors: vec![shrimply_property_model::Color::WHITE; vertex_count],
            materials: vec![MeshMaterial::default(); triangle_count],
            texture_atlas: TextureAtlas::default(),
            face_normals: self.face_normals,
            triangles: self.triangles,
            source_center: center,
            source_radius: radius,
        }
    }
}
