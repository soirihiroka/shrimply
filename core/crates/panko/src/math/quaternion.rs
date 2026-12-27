//! Unit quaternion rotations and intrinsic Euler angle conversion.

use std::ops::{Mul, Neg};

use serde::{Deserialize, Serialize};

use crate::{DVec3, Vec3};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EulerRot {
    XYZ,
    XZY,
    YXZ,
    YZX,
    ZXY,
    ZYX,
}

impl EulerRot {
    const fn axes(self) -> ([usize; 3], bool) {
        match self {
            Self::XYZ => ([0, 1, 2], true),
            Self::XZY => ([0, 2, 1], false),
            Self::YXZ => ([1, 0, 2], false),
            Self::YZX => ([1, 2, 0], true),
            Self::ZXY => ([2, 0, 1], true),
            Self::ZYX => ([2, 1, 0], false),
        }
    }
}

macro_rules! quaternion {
    ($(#[$attribute:meta])* $name:ident, $vector:ident, $scalar:ident, $serialized:literal) => {
        $(#[$attribute])*
        #[repr(C)]
        #[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
        #[serde(from = $serialized, into = $serialized)]
        pub struct $name {
            pub x: $scalar,
            pub y: $scalar,
            pub z: $scalar,
            pub w: $scalar,
        }

        impl $name {
            pub const IDENTITY: Self = Self::from_xyzw(0.0, 0.0, 0.0, 1.0);

            pub const fn from_xyzw(x: $scalar, y: $scalar, z: $scalar, w: $scalar) -> Self {
                Self { x, y, z, w }
            }

            pub const fn from_array([x, y, z, w]: [$scalar; 4]) -> Self {
                Self::from_xyzw(x, y, z, w)
            }

            pub const fn to_array(self) -> [$scalar; 4] {
                [self.x, self.y, self.z, self.w]
            }

            fn from_parts(vector: $vector, w: $scalar) -> Self {
                Self::from_xyzw(vector.x, vector.y, vector.z, w)
            }

            fn vector(self) -> $vector {
                $vector::new(self.x, self.y, self.z)
            }

            pub fn from_axis_angle(axis: $vector, angle: $scalar) -> Self {
                let (sin, cos) = (angle * 0.5).sin_cos();
                Self::from_parts(axis * sin, cos)
            }

            pub fn from_rotation_y(angle: $scalar) -> Self {
                Self::from_axis_angle($vector::Y, angle)
            }

            pub fn from_euler(order: EulerRot, a: $scalar, b: $scalar, c: $scalar) -> Self {
                let ([i, j, k], _) = order.axes();
                let axes = [$vector::X, $vector::Y, $vector::Z];
                Self::from_axis_angle(axes[i], a)
                    * Self::from_axis_angle(axes[j], b)
                    * Self::from_axis_angle(axes[k], c)
            }

            pub fn to_euler(self, order: EulerRot) -> ($scalar, $scalar, $scalar) {
                let ([i, j, k], even) = order.axes();
                let columns = self.rotation_axes().map($vector::to_array);
                let (x, y) = (columns[i][i], columns[j][i]);
                let cosine = x.hypot(y);
                let middle = (-columns[k][i]).atan2(cosine);
                let (first, last) = if cosine > 16.0 * $scalar::EPSILON {
                    (columns[k][j].atan2(columns[k][k]), y.atan2(x))
                } else {
                    ((-columns[j][k]).atan2(columns[j][j]), 0.0)
                };
                if even {
                    (-first, -middle, -last)
                } else {
                    (first, middle, last)
                }
            }

            pub fn from_rotation_arc(from: $vector, to: $vector) -> Self {
                let dot = from.dot(to);
                let aligned = 1.0 - 2.0 * $scalar::EPSILON;
                if dot > aligned {
                    Self::IDENTITY
                } else if dot < -aligned {
                    Self::from_axis_angle(
                        from.any_orthonormal_vector(),
                        std::$scalar::consts::PI,
                    )
                } else {
                    Self::from_parts(from.cross(to), 1.0 + dot).normalize()
                }
            }

            pub fn dot(self, rhs: Self) -> $scalar {
                self.vector().dot(rhs.vector()) + self.w * rhs.w
            }

            pub fn length_squared(self) -> $scalar {
                self.dot(self)
            }

            pub fn normalize(self) -> Self {
                let scale = self.length_squared().sqrt().recip();
                Self::from_array(self.to_array().map(|component| component * scale))
            }

            pub fn try_normalize(self) -> Option<Self> {
                let sq = self.length_squared();
                (sq.is_finite() && sq > 1e-12).then(|| self.normalize())
            }

            pub fn normalize_or_identity(self) -> Self {
                self.try_normalize().unwrap_or(Self::IDENTITY)
            }

            /// Decompose `self` into `(swing, twist)` where `twist` rotates purely around `axis`.
            pub fn decompose_swing_twist(self, axis: $vector) -> (Self, Self) {
                let Some(axis) = axis.try_normalize() else {
                    return (self, Self::IDENTITY);
                };
                let proj = axis * self.vector().dot(axis);
                let twist = Self::from_parts(proj, self.w).normalize_or_identity();
                let swing = (self * twist.inverse()).normalize_or_identity();
                (swing, twist)
            }

            pub fn inverse(self) -> Self {
                // The inverse of a unit quaternion is its conjugate.
                Self::from_parts(-self.vector(), self.w)
            }

            pub fn is_finite(self) -> bool {
                self.vector().is_finite() && self.w.is_finite()
            }

            pub fn slerp(self, mut to: Self, progress: $scalar) -> Self {
                let mut dot = self.dot(to);
                if dot < 0.0 {
                    to = -to;
                    dot = -dot;
                }
                let (from, to) = (self.to_array(), to.to_array());
                if dot > 1.0 - $scalar::EPSILON {
                    return Self::from_array(std::array::from_fn(|i| {
                        from[i] + (to[i] - from[i]) * progress
                    }))
                    .normalize();
                }
                let angle = dot.acos();
                let reciprocal = angle.sin().recip();
                let start = ((1.0 - progress) * angle).sin() * reciprocal;
                let end = (progress * angle).sin() * reciprocal;
                Self::from_array(std::array::from_fn(|i| start * from[i] + end * to[i]))
            }

            pub(super) fn rotation_axes(self) -> [$vector; 3] {
                let [x, y, z, w] = self.to_array();
                let (x2, y2, z2) = (2.0 * x, 2.0 * y, 2.0 * z);
                let (xx, xy, xz, yy, yz, zz) = (x * x2, x * y2, x * z2, y * y2, y * z2, z * z2);
                let (wx, wy, wz) = (w * x2, w * y2, w * z2);
                [
                    $vector::new(1.0 - (yy + zz), xy + wz, xz - wy),
                    $vector::new(xy - wz, 1.0 - (xx + zz), yz + wx),
                    $vector::new(xz + wy, yz - wx, 1.0 - (xx + yy)),
                ]
            }

            pub(super) fn from_rotation_axes(x: $vector, y: $vector, z: $vector) -> Self {
                let candidates = [
                    1.0 + x.x - y.y - z.z,
                    1.0 - x.x + y.y - z.z,
                    1.0 - x.x - y.y + z.z,
                    1.0 + x.x + y.y + z.z,
                ];
                let largest = (0..4)
                    .max_by(|&a, &b| candidates[a].total_cmp(&candidates[b]))
                    .unwrap();
                let component = candidates[largest].sqrt() * 0.5;
                let denominator = 4.0 * component;
                let (xy, xz, yz) = (
                    (x.y + y.x) / denominator,
                    (x.z + z.x) / denominator,
                    (y.z + z.y) / denominator,
                );
                let (dyz, dzx, dxy) = (
                    (y.z - z.y) / denominator,
                    (z.x - x.z) / denominator,
                    (x.y - y.x) / denominator,
                );
                match largest {
                    0 => Self::from_xyzw(component, xy, xz, dyz),
                    1 => Self::from_xyzw(xy, component, yz, dzx),
                    2 => Self::from_xyzw(xz, yz, component, dxy),
                    _ => Self::from_xyzw(dyz, dzx, dxy, component),
                }
            }
        }

        impl_identity_array!($name, $scalar, 4, |values| Self::from_array(values), to_array);

        impl Neg for $name {
            type Output = Self;

            fn neg(self) -> Self {
                Self::from_xyzw(-self.x, -self.y, -self.z, -self.w)
            }
        }

        impl Mul for $name {
            type Output = Self;

            fn mul(self, rhs: Self) -> Self {
                let (left, right) = (self.vector(), rhs.vector());
                Self::from_parts(
                    right * self.w + left * rhs.w + left.cross(right),
                    self.w * rhs.w - left.dot(right),
                )
            }
        }

        impl Mul<$vector> for $name {
            type Output = $vector;

            #[inline]
            fn mul(self, rhs: $vector) -> $vector {
                let imaginary = self.vector();
                rhs * (self.w * self.w - imaginary.length_squared())
                    + imaginary * (2.0 * imaginary.dot(rhs))
                    + imaginary.cross(rhs) * (2.0 * self.w)
            }
        }
    };
}

quaternion!(
    #[repr(align(16))]
    Quat,
    Vec3,
    f32,
    "[f32; 4]"
);
quaternion!(DQuat, DVec3, f64, "[f64; 4]");

impl DQuat {
    pub fn as_quat(self) -> Quat {
        Quat::from_array(self.to_array().map(|component| component as f32))
    }
}

/// Unit dual quaternion for volume-preserving rigid transforms and skinning.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DualQuat {
    pub real: Quat,
    pub dual: Quat,
}

impl Default for DualQuat {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl DualQuat {
    pub const IDENTITY: Self = Self {
        real: Quat::IDENTITY,
        dual: Quat::from_xyzw(0.0, 0.0, 0.0, 0.0),
    };

    pub fn from_rotation_translation(rotation: Quat, t: Vec3) -> Self {
        let r = rotation.normalize_or_identity();
        let d = Quat::from_xyzw(
            0.5 * (t.x * r.w + t.y * r.z - t.z * r.y),
            0.5 * (-t.x * r.z + t.y * r.w + t.z * r.x),
            0.5 * (t.x * r.y - t.y * r.x + t.z * r.w),
            -0.5 * (t.x * r.x + t.y * r.y + t.z * r.z),
        );
        Self { real: r, dual: d }
    }

    pub fn from_mat4(m: crate::Mat4) -> Self {
        let (_, r, t) = m.to_scale_rotation_translation();
        Self::from_rotation_translation(r, t)
    }

    pub fn blend(dqs: &[Self; 4], weights: [f32; 4]) -> Self {
        let Some(ref_idx) = weights.iter().position(|&w| w > 0.0) else {
            return Self::IDENTITY;
        };
        let ref_real = dqs[ref_idx].real;
        let mut real = crate::Vec4::ZERO;
        let mut dual = crate::Vec4::ZERO;
        for (dq, mut w) in dqs.iter().zip(weights) {
            if w <= 0.0 {
                continue;
            }
            if ref_real.dot(dq.real) < 0.0 {
                w = -w;
            }
            real += crate::Vec4::from_array(dq.real.to_array()) * w;
            dual += crate::Vec4::from_array(dq.dual.to_array()) * w;
        }
        let len = real.length();
        if len <= 1e-8 {
            return Self::IDENTITY;
        }
        let inv = len.recip();
        let r_norm = real * inv;
        let d_norm = dual * inv;
        let d_ortho = d_norm - r_norm * r_norm.dot(d_norm);
        Self {
            real: Quat::from_array(r_norm.to_array()),
            dual: Quat::from_array(d_ortho.to_array()),
        }
    }

    pub fn transform_point(self, p: Vec3) -> Vec3 {
        let (r, d) = (self.real, self.dual);
        let t = Vec3::new(
            2.0 * (-d.w * r.x + d.x * r.w - d.y * r.z + d.z * r.y),
            2.0 * (-d.w * r.y + d.x * r.z + d.y * r.w - d.z * r.x),
            2.0 * (-d.w * r.z - d.x * r.y + d.y * r.x + d.z * r.w),
        );
        r * p + t
    }

    pub fn transform_vector(self, v: Vec3) -> Vec3 {
        self.real * v
    }
}
