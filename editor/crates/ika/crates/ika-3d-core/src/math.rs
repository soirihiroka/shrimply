//! Z-up meters 3D coordinate conventions, hierarchy evaluation, and mesh normal/tangent helpers.
//! General linear algebra (`Mat4`, `DMat4`, `Quat`, `DualQuat`, `Aabb3`) lives in `panko`.

pub use panko::{Aabb3, DualQuat};
use panko::{Mat4, Quat, Vec2, Vec3, Vec4};
use serde::{Deserialize, Serialize};

/// Right-handed Y-up (glTF/Mixamo) to Right-handed Z-up (Ika/Houdini/Blender):
/// +X -> +X, +Y (up) -> +Z (up), +Z (forward) -> -Y (front).
pub const YUP_TO_ZUP_COLS: [[f32; 4]; 4] = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, -1.0, 0.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];

/// Inverse of `YUP_TO_ZUP`: -90 degrees around +X.
pub const ZUP_TO_YUP_COLS: [[f32; 4]; 4] = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 0.0, -1.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];

#[inline]
pub fn yup_to_zup_mat4() -> Mat4 {
    Mat4::from_cols_array_2d(&YUP_TO_ZUP_COLS)
}

#[inline]
pub fn zup_to_yup_mat4() -> Mat4 {
    Mat4::from_cols_array_2d(&ZUP_TO_YUP_COLS)
}

#[inline]
pub fn mat4_rotation(m: Mat4) -> Quat {
    m.to_scale_rotation_translation().1.normalize_or_identity()
}

#[inline]
pub fn yup_to_zup_vec3(v: Vec3) -> Vec3 {
    Vec3::new(v.x, -v.z, v.y)
}

#[inline]
pub fn zup_to_yup_vec3(v: Vec3) -> Vec3 {
    Vec3::new(v.x, v.z, -v.y)
}

/// Exact basis conjugation of a quaternion (or tangent 4-vector) from Y-up into Z-up
/// without dividing by zero or rescaling derivative magnitudes.
#[inline]
pub fn yup_to_zup_quat_raw(q: Quat) -> Quat {
    Quat::from_xyzw(q.x, -q.z, q.y, q.w)
}

/// Convert a Y-up local rotation quaternion into a unit Z-up quaternion.
#[inline]
pub fn yup_to_zup_local_quat(q: Quat) -> Quat {
    yup_to_zup_quat_raw(q).normalize_or_identity()
}

/// Convert a Y-up local non-uniform scale vector into Z-up space.
#[inline]
pub fn yup_to_zup_scale(s: Vec3) -> Vec3 {
    Vec3::new(s.x, s.z, s.y)
}

/// Convert a Y-up 4x4 transform matrix into Z-up space by basis similarity: `C * M * C^-1`.
#[inline]
pub fn yup_to_zup_basis_mat4(m: Mat4) -> Mat4 {
    yup_to_zup_mat4() * m * zup_to_yup_mat4()
}

/// Cubic Hermite basis weights `(h00, h10 * dt, h01, h11 * dt)` for normalized `s` in `[0, 1]`.
#[inline]
pub fn hermite_weights(s: f32, dt: f32) -> [f32; 4] {
    let s2 = s * s;
    let s3 = s2 * s;
    [
        2.0 * s3 - 3.0 * s2 + 1.0,
        (s3 - 2.0 * s2 + s) * dt,
        -2.0 * s3 + 3.0 * s2,
        (s3 - s2) * dt,
    ]
}

/// Extract yaw angle (radians) around world +Z (up) from a Z-up rotation.
pub fn extract_z_yaw(q: Quat) -> f32 {
    let (_, twist) = q.decompose_swing_twist(Vec3::Z);
    let sign = if twist.w < 0.0 { -1.0 } else { 1.0 };
    2.0 * (sign * twist.z).atan2(sign * twist.w)
}

/// Canonical TRS transform in Z-up right-handed meters.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Transform3d {
    pub translation: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

impl Default for Transform3d {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Transform3d {
    pub const IDENTITY: Self = Self {
        translation: Vec3::ZERO,
        rotation: Quat::IDENTITY,
        scale: Vec3::ONE,
    };

    pub const fn new(translation: Vec3, rotation: Quat, scale: Vec3) -> Self {
        Self {
            translation,
            rotation,
            scale,
        }
    }

    pub const fn from_translation(translation: Vec3) -> Self {
        Self {
            translation,
            ..Self::IDENTITY
        }
    }

    pub const fn from_rotation(rotation: Quat) -> Self {
        Self {
            rotation,
            ..Self::IDENTITY
        }
    }

    pub fn to_mat4(self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.scale, self.rotation, self.translation)
    }

    pub fn from_mat4(m: Mat4) -> Self {
        let (scale, rotation, translation) = m.to_scale_rotation_translation();
        Self {
            translation,
            rotation: rotation.normalize_or_identity(),
            scale,
        }
    }

    pub fn is_finite(self) -> bool {
        self.translation.is_finite() && self.rotation.is_finite() && self.scale.is_finite()
    }

    /// Compose `self * rhs` (applies `rhs`, then `self`).
    pub fn compose(self, rhs: Self) -> Self {
        let uniform = (self.scale.x - self.scale.y).abs() <= 1e-5
            && (self.scale.y - self.scale.z).abs() <= 1e-5;
        if uniform {
            Self {
                translation: self.translation + self.rotation * (self.scale * rhs.translation),
                rotation: (self.rotation * rhs.rotation).normalize_or_identity(),
                scale: self.scale * rhs.scale,
            }
        } else {
            Self::from_mat4(self.to_mat4() * rhs.to_mat4())
        }
    }

    pub fn inverse(self) -> Self {
        Self::from_mat4(self.to_mat4().inverse())
    }

    pub fn transform_point(self, p: Vec3) -> Vec3 {
        self.translation + self.rotation * (self.scale * p)
    }

    pub fn lerp(self, other: Self, t: f32) -> Self {
        Self {
            translation: self.translation.lerp(other.translation, t),
            rotation: self.rotation.slerp(other.rotation, t),
            scale: self.scale.lerp(other.scale, t),
        }
    }

    /// Convert a local transform authored in Y-up space into Z-up meters scaled by `unit_scale`.
    pub fn from_yup_scaled(self, unit_scale: f32) -> Self {
        Self {
            translation: yup_to_zup_vec3(self.translation) * unit_scale,
            rotation: yup_to_zup_local_quat(self.rotation),
            scale: yup_to_zup_scale(self.scale),
        }
    }
}

/// Evaluate world/model-space matrices for a parent-indexed hierarchy (any node ordering).
pub fn eval_hierarchy_mats(
    count: usize,
    parent_of: impl Fn(usize) -> Option<usize>,
    local_of: impl Fn(usize) -> Mat4,
) -> Vec<Mat4> {
    let mut out = vec![Mat4::IDENTITY; count];
    let mut done = vec![false; count];
    fn visit(
        idx: usize,
        count: usize,
        parent_of: &impl Fn(usize) -> Option<usize>,
        local_of: &impl Fn(usize) -> Mat4,
        out: &mut [Mat4],
        done: &mut [bool],
        depth: usize,
    ) -> Mat4 {
        if done[idx] || depth > count {
            return out[idx];
        }
        let local = local_of(idx);
        let world = match parent_of(idx) {
            Some(p) if p < count => {
                visit(p, count, parent_of, local_of, out, done, depth + 1) * local
            }
            _ => local,
        };
        out[idx] = world;
        done[idx] = true;
        world
    }
    for i in 0..count {
        visit(i, count, &parent_of, &local_of, &mut out, &mut done, 0);
    }
    out
}

/// Generate area-weighted smooth vertex normals for an indexed triangle mesh.
pub fn compute_smooth_normals(positions: &[Vec3], indices: &[u32]) -> Vec<Vec3> {
    let mut accum = vec![Vec3::ZERO; positions.len()];
    for &tri in indices.as_chunks::<3>().0 {
        let [a, b, c] = [tri[0] as usize, tri[1] as usize, tri[2] as usize];
        if a >= positions.len() || b >= positions.len() || c >= positions.len() {
            continue;
        }
        let area_n = (positions[b] - positions[a]).cross(positions[c] - positions[a]);
        accum[a] += area_n;
        accum[b] += area_n;
        accum[c] += area_n;
    }
    accum
        .into_iter()
        .map(|n| n.try_normalize().unwrap_or(Vec3::Z))
        .collect()
}

/// Compute per-vertex tangents by accumulating triangle tangents across shared vertices.
pub fn compute_vertex_tangents(
    positions: &[Vec3],
    normals: &[Vec3],
    uvs: &[Vec2],
    indices: &[u32],
) -> Vec<Vec4> {
    let n = positions.len();
    let mut tan_sum = vec![Vec3::ZERO; n];
    let mut bitan_sum = vec![Vec3::ZERO; n];
    for &tri in indices.as_chunks::<3>().0 {
        let [i0, i1, i2] = [tri[0] as usize, tri[1] as usize, tri[2] as usize];
        if i0 >= n || i1 >= n || i2 >= n {
            continue;
        }
        let p = [positions[i0], positions[i1], positions[i2]];
        let uv = [
            uvs.get(i0).copied().unwrap_or(Vec2::ZERO),
            uvs.get(i1).copied().unwrap_or(Vec2::ZERO),
            uvs.get(i2).copied().unwrap_or(Vec2::ZERO),
        ];
        let e0 = p[1] - p[0];
        let e1 = p[2] - p[0];
        let d0 = uv[1] - uv[0];
        let d1 = uv[2] - uv[0];
        let det = d0.perp_dot(d1);
        if det.abs() <= 1e-8 {
            continue;
        }
        let inv = det.recip();
        let t = (e0 * d1.y - e1 * d0.y) * inv;
        let b = (e1 * d0.x - e0 * d1.x) * inv;
        for idx in [i0, i1, i2] {
            tan_sum[idx] += t;
            bitan_sum[idx] += b;
        }
    }
    (0..n)
        .map(|i| {
            let normal = normals.get(i).copied().unwrap_or(Vec3::Z);
            let t = tan_sum[i];
            let ortho = (t - normal * normal.dot(t)).normalize_or_zero();
            if ortho.length_squared() <= 1e-8 {
                let fallback = normal.any_orthonormal_vector();
                Vec4::new(fallback.x, fallback.y, fallback.z, 1.0)
            } else {
                let w = if normal.cross(ortho).dot(bitan_sum[i]) < 0.0 {
                    -1.0
                } else {
                    1.0
                };
                Vec4::new(ortho.x, ortho.y, ortho.z, w)
            }
        })
        .collect()
}

/// Select a glTF coordinate stream and apply KHR_texture_transform before wrapping.
pub fn mapped_uv(
    uv_set: u32,
    [x, y, sx, sy]: [f32; 4],
    rotation: f32,
) -> impl Fn([[f32; 2]; 2]) -> [f32; 2] {
    let (s, c) = rotation.sin_cos();
    let index = uv_set.min(1) as usize;
    move |coords| {
        let [u, v] = coords[index];
        let (u, v) = (u * sx, v * sy);
        [x + c * u - s * v, y + s * u + c * v]
    }
}
