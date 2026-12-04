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
                let x = columns[i][i];
                let y = columns[j][i];
                let cosine = (x * x + y * y).sqrt();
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
                    return Self::IDENTITY;
                }
                if dot < -aligned {
                    return Self::from_axis_angle(
                        from.any_orthonormal_vector(),
                        std::$scalar::consts::PI,
                    );
                }
                Self::from_parts(from.cross(to), 1.0 + dot).normalize()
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
                let from = self.to_array();
                let to = to.to_array();
                if dot > 1.0 - $scalar::EPSILON {
                    return Self::from_array(std::array::from_fn(|index| {
                        from[index] + (to[index] - from[index]) * progress
                    }))
                    .normalize();
                }
                let angle = dot.acos();
                let reciprocal = angle.sin().recip();
                let start = ((1.0 - progress) * angle).sin() * reciprocal;
                let end = (progress * angle).sin() * reciprocal;
                Self::from_array(std::array::from_fn(|index| {
                    start * from[index] + end * to[index]
                }))
            }

            pub(super) fn rotation_axes(self) -> [$vector; 3] {
                let [x, y, z, w] = self.to_array();
                let xx = x * (2.0 * x);
                let xy = x * (2.0 * y);
                let xz = x * (2.0 * z);
                let yy = y * (2.0 * y);
                let yz = y * (2.0 * z);
                let zz = z * (2.0 * z);
                let wx = w * (2.0 * x);
                let wy = w * (2.0 * y);
                let wz = w * (2.0 * z);
                [
                    $vector::new(1.0 - (yy + zz), xy + wz, xz - wy),
                    $vector::new(xy - wz, 1.0 - (xx + zz), yz + wx),
                    $vector::new(xz + wy, yz - wx, 1.0 - (xx + yy)),
                ]
            }

            pub(super) fn from_rotation_axes(x: $vector, y: $vector, z: $vector) -> Self {
                let diagonal = [x.x, y.y, z.z];
                let candidates = [
                    1.0 + diagonal[0] - diagonal[1] - diagonal[2],
                    1.0 - diagonal[0] + diagonal[1] - diagonal[2],
                    1.0 - diagonal[0] - diagonal[1] + diagonal[2],
                    1.0 + diagonal[0] + diagonal[1] + diagonal[2],
                ];
                let mut largest = 0;
                for index in 1..4 {
                    if candidates[index] > candidates[largest] {
                        largest = index;
                    }
                }
                let component = candidates[largest].sqrt() * 0.5;
                let denominator = 4.0 * component;
                let related = |value| value / denominator;
                match largest {
                    0 => Self::from_xyzw(
                        component,
                        related(x.y + y.x),
                        related(x.z + z.x),
                        related(y.z - z.y),
                    ),
                    1 => Self::from_xyzw(
                        related(x.y + y.x),
                        component,
                        related(y.z + z.y),
                        related(z.x - x.z),
                    ),
                    2 => Self::from_xyzw(
                        related(x.z + z.x),
                        related(y.z + z.y),
                        component,
                        related(x.y - y.x),
                    ),
                    _ => Self::from_xyzw(
                        related(y.z - z.y),
                        related(z.x - x.z),
                        related(x.y - y.x),
                        component,
                    ),
                }
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self::IDENTITY
            }
        }

        impl From<[$scalar; 4]> for $name {
            fn from(values: [$scalar; 4]) -> Self {
                Self::from_array(values)
            }
        }

        impl From<$name> for [$scalar; 4] {
            fn from(rotation: $name) -> Self {
                rotation.to_array()
            }
        }

        impl Neg for $name {
            type Output = Self;

            fn neg(self) -> Self {
                Self::from_xyzw(-self.x, -self.y, -self.z, -self.w)
            }
        }

        impl Mul for $name {
            type Output = Self;

            fn mul(self, rhs: Self) -> Self {
                let left = self.vector();
                let right = rhs.vector();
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
