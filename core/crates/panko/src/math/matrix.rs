//! Column-major matrices for scene, image, and editor transforms.

use std::ops::{Mul, MulAssign};

use serde::{Deserialize, Serialize};

use crate::{Affine2, DQuat, DVec2, DVec3, DVec4, Quat, Vec2, Vec3, Vec4};

macro_rules! mat2 {
    ($(#[$attribute:meta])* $name:ident, $vector:ident, $scalar:ty, $serialized:literal) => {
        $(#[$attribute])*
        #[repr(C)]
        #[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
        #[serde(from = $serialized, into = $serialized)]
        pub struct $name {
            pub x_axis: $vector,
            pub y_axis: $vector,
        }

        impl $name {
            pub const IDENTITY: Self = Self::from_cols($vector::X, $vector::Y);

            pub const fn from_cols(x_axis: $vector, y_axis: $vector) -> Self {
                Self { x_axis, y_axis }
            }

            pub const fn from_cols_array(values: &[$scalar; 4]) -> Self {
                let [a, b, c, d] = *values;
                Self::from_cols($vector::new(a, b), $vector::new(c, d))
            }

            pub const fn to_cols_array(self) -> [$scalar; 4] {
                [self.x_axis.x, self.x_axis.y, self.y_axis.x, self.y_axis.y]
            }

            pub fn from_angle(angle: $scalar) -> Self {
                let x = $vector::from_angle(angle);
                Self::from_cols(x, x.perp())
            }

            pub fn determinant(self) -> $scalar {
                self.x_axis.perp_dot(self.y_axis)
            }

            pub fn inverse(self) -> Self {
                let [a, b, c, d] = self.to_cols_array();
                let reciprocal = self.determinant().recip();
                Self::from_cols(
                    $vector::new(d, -b) * reciprocal,
                    $vector::new(-c, a) * reciprocal,
                )
            }

            pub fn is_finite(self) -> bool {
                self.x_axis.is_finite() && self.y_axis.is_finite()
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self::IDENTITY
            }
        }

        impl From<[$scalar; 4]> for $name {
            fn from(values: [$scalar; 4]) -> Self {
                Self::from_cols_array(&values)
            }
        }

        impl From<$name> for [$scalar; 4] {
            fn from(matrix: $name) -> Self {
                matrix.to_cols_array()
            }
        }

        impl Mul<$vector> for $name {
            type Output = $vector;

            #[inline]
            fn mul(self, vector: $vector) -> $vector {
                self.x_axis * vector.x + self.y_axis * vector.y
            }
        }

        impl Mul for $name {
            type Output = Self;

            fn mul(self, rhs: Self) -> Self {
                Self::from_cols(self * rhs.x_axis, self * rhs.y_axis)
            }
        }
    };
}

mat2!(
    #[repr(align(16))]
    Mat2,
    Vec2,
    f32,
    "[f32; 4]"
);
mat2!(DMat2, DVec2, f64, "[f64; 4]");

// GPU motion buffers read these three packed columns directly.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "[f32; 9]", into = "[f32; 9]")]
pub struct Mat3 {
    pub x_axis: Vec3,
    pub y_axis: Vec3,
    pub z_axis: Vec3,
}

const _: () = assert!(std::mem::size_of::<Mat3>() == 9 * std::mem::size_of::<f32>());

impl Mat3 {
    pub const IDENTITY: Self = Self::from_cols(Vec3::X, Vec3::Y, Vec3::Z);

    pub const fn from_cols(x_axis: Vec3, y_axis: Vec3, z_axis: Vec3) -> Self {
        Self {
            x_axis,
            y_axis,
            z_axis,
        }
    }

    pub const fn from_cols_array(values: &[f32; 9]) -> Self {
        let [a, b, c, d, e, f, g, h, i] = *values;
        Self::from_cols(Vec3::new(a, b, c), Vec3::new(d, e, f), Vec3::new(g, h, i))
    }

    pub const fn to_cols_array(self) -> [f32; 9] {
        let [a, b, c] = self.x_axis.to_array();
        let [d, e, f] = self.y_axis.to_array();
        let [g, h, i] = self.z_axis.to_array();
        [a, b, c, d, e, f, g, h, i]
    }

    pub fn from_mat4(matrix: Mat4) -> Self {
        Self::from_cols(
            matrix.x_axis.truncate(),
            matrix.y_axis.truncate(),
            matrix.z_axis.truncate(),
        )
    }

    pub fn from_translation(translation: Vec2) -> Self {
        Self::from_cols(
            Vec3::X,
            Vec3::Y,
            Vec3::new(translation.x, translation.y, 1.0),
        )
    }

    pub fn from_scale(scale: Vec2) -> Self {
        Self::from_cols(
            Vec3::new(scale.x, 0.0, 0.0),
            Vec3::new(0.0, scale.y, 0.0),
            Vec3::Z,
        )
    }

    pub fn from_angle(angle: f32) -> Self {
        Self::from_scale_angle_translation(Vec2::ONE, angle, Vec2::ZERO)
    }

    pub fn from_scale_angle_translation(scale: Vec2, angle: f32, translation: Vec2) -> Self {
        let transform = Affine2::from_scale_angle_translation(scale, angle, translation);
        Self::from_cols(
            transform.matrix2.x_axis.extend(0.0),
            transform.matrix2.y_axis.extend(0.0),
            translation.extend(1.0),
        )
    }

    #[inline]
    pub fn transform_vector2(self, vector: Vec2) -> Vec2 {
        (self.x_axis * vector.x + self.y_axis * vector.y).truncate()
    }

    #[inline]
    pub fn transform_point2(self, point: Vec2) -> Vec2 {
        (self.x_axis * point.x + self.y_axis * point.y + self.z_axis).truncate()
    }

    pub fn determinant(self) -> f32 {
        self.x_axis.dot(self.y_axis.cross(self.z_axis))
    }

    pub fn transpose(self) -> Self {
        let [a, b, c, d, e, f, g, h, i] = self.to_cols_array();
        Self::from_cols_array(&[a, d, g, b, e, h, c, f, i])
    }

    pub fn inverse(self) -> Self {
        let x = self.y_axis.cross(self.z_axis);
        let y = self.z_axis.cross(self.x_axis);
        let z = self.x_axis.cross(self.y_axis);
        let reciprocal = self.x_axis.dot(x).recip();
        Self::from_cols(x * reciprocal, y * reciprocal, z * reciprocal).transpose()
    }

    pub fn is_finite(self) -> bool {
        self.x_axis.is_finite() && self.y_axis.is_finite() && self.z_axis.is_finite()
    }
}

impl Default for Mat3 {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl From<[f32; 9]> for Mat3 {
    fn from(values: [f32; 9]) -> Self {
        Self::from_cols_array(&values)
    }
}

impl From<Mat3> for [f32; 9] {
    fn from(matrix: Mat3) -> Self {
        matrix.to_cols_array()
    }
}

impl Mul<Vec3> for Mat3 {
    type Output = Vec3;

    #[inline]
    fn mul(self, vector: Vec3) -> Vec3 {
        self.x_axis * vector.x + self.y_axis * vector.y + self.z_axis * vector.z
    }
}

impl Mul for Mat3 {
    type Output = Self;

    fn mul(self, rhs: Self) -> Self {
        Self::from_cols(self * rhs.x_axis, self * rhs.y_axis, self * rhs.z_axis)
    }
}

impl MulAssign for Mat3 {
    fn mul_assign(&mut self, rhs: Self) {
        *self = *self * rhs;
    }
}

macro_rules! mat4 {
    ($name:ident, $vector3:ident, $vector4:ident, $quat:ident, $scalar:ty, $serialized:literal) => {
        #[repr(C)]
        #[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
        #[serde(from = $serialized, into = $serialized)]
        pub struct $name {
            pub x_axis: $vector4,
            pub y_axis: $vector4,
            pub z_axis: $vector4,
            pub w_axis: $vector4,
        }

        impl $name {
            pub const IDENTITY: Self =
                Self::from_cols($vector4::X, $vector4::Y, $vector4::Z, $vector4::W);

            pub const fn from_cols(
                x_axis: $vector4,
                y_axis: $vector4,
                z_axis: $vector4,
                w_axis: $vector4,
            ) -> Self {
                Self {
                    x_axis,
                    y_axis,
                    z_axis,
                    w_axis,
                }
            }

            pub const fn from_cols_array(values: &[$scalar; 16]) -> Self {
                let [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p] = *values;
                Self::from_cols_array_2d(&[[a, b, c, d], [e, f, g, h], [i, j, k, l], [m, n, o, p]])
            }

            pub const fn from_cols_array_2d(values: &[[$scalar; 4]; 4]) -> Self {
                let [x, y, z, w] = *values;
                Self::from_cols(
                    $vector4::from_array(x),
                    $vector4::from_array(y),
                    $vector4::from_array(z),
                    $vector4::from_array(w),
                )
            }

            pub const fn to_cols_array(self) -> [$scalar; 16] {
                let [[a, b, c, d], [e, f, g, h], [i, j, k, l], [m, n, o, p]] =
                    self.to_cols_array_2d();
                [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p]
            }

            pub const fn to_cols_array_2d(self) -> [[$scalar; 4]; 4] {
                [
                    self.x_axis.to_array(),
                    self.y_axis.to_array(),
                    self.z_axis.to_array(),
                    self.w_axis.to_array(),
                ]
            }

            pub const fn from_diagonal(values: $vector4) -> Self {
                Self::from_cols(
                    $vector4::new(values.x, 0.0, 0.0, 0.0),
                    $vector4::new(0.0, values.y, 0.0, 0.0),
                    $vector4::new(0.0, 0.0, values.z, 0.0),
                    $vector4::new(0.0, 0.0, 0.0, values.w),
                )
            }

            pub fn from_scale(scale: $vector3) -> Self {
                Self::from_diagonal(scale.extend(1.0))
            }

            pub fn from_translation(translation: $vector3) -> Self {
                Self {
                    w_axis: translation.extend(1.0),
                    ..Self::IDENTITY
                }
            }

            pub fn from_quat(rotation: $quat) -> Self {
                Self::from_rotation_translation(rotation, $vector3::ZERO)
            }

            pub fn from_rotation_translation(rotation: $quat, translation: $vector3) -> Self {
                Self::from_scale_rotation_translation($vector3::ONE, rotation, translation)
            }

            pub fn from_scale_rotation_translation(
                scale: $vector3,
                rotation: $quat,
                translation: $vector3,
            ) -> Self {
                let [x, y, z] = rotation.rotation_axes();
                Self::from_cols(
                    (x * scale.x).extend(0.0),
                    (y * scale.y).extend(0.0),
                    (z * scale.z).extend(0.0),
                    translation.extend(1.0),
                )
            }

            pub fn to_scale_rotation_translation(self) -> ($vector3, $quat, $vector3) {
                let x = self.x_axis.truncate();
                let y = self.y_axis.truncate();
                let z = self.z_axis.truncate();
                let handedness = x.dot(y.cross(z)).signum();
                let scale = $vector3::new(x.length() * handedness, y.length(), z.length());
                let rotation = $quat::from_rotation_axes(x / scale.x, y / scale.y, z / scale.z);
                (scale, rotation, self.w_axis.truncate())
            }

            #[inline]
            pub fn transform_point3(self, point: $vector3) -> $vector3 {
                (self * point.extend(1.0)).truncate()
            }

            pub fn transpose(self) -> Self {
                let columns = self.to_cols_array_2d();
                Self::from_cols_array_2d(&std::array::from_fn(|row| {
                    columns.map(|column| column[row])
                }))
            }

            pub fn inverse(self) -> Self {
                // Treat columns as rows on both sides of the elimination. The
                // inverse of the transpose yields the inverse's columns.
                let mut matrix = self.to_cols_array_2d();
                let mut inverse = Self::IDENTITY.to_cols_array_2d();
                for column in 0..4 {
                    let mut pivot = column;
                    for row in column + 1..4 {
                        if matrix[row][column].abs() > matrix[pivot][column].abs() {
                            pivot = row;
                        }
                    }
                    let divisor = matrix[pivot][column];
                    if divisor == 0.0 || !divisor.is_finite() {
                        return Self::from_cols_array_2d(&[[<$scalar>::NAN; 4]; 4]);
                    }
                    matrix.swap(column, pivot);
                    inverse.swap(column, pivot);
                    let pivot_row = matrix[column].map(|value| value / divisor);
                    let inverse_row = inverse[column].map(|value| value / divisor);
                    matrix[column] = pivot_row;
                    inverse[column] = inverse_row;
                    for row in 0..4 {
                        if row != column {
                            let factor = matrix[row][column];
                            for component in column..4 {
                                matrix[row][component] -= factor * pivot_row[component];
                            }
                            for component in 0..4 {
                                inverse[row][component] -= factor * inverse_row[component];
                            }
                        }
                    }
                }
                Self::from_cols_array_2d(&inverse)
            }

            pub fn is_finite(self) -> bool {
                self.x_axis.is_finite()
                    && self.y_axis.is_finite()
                    && self.z_axis.is_finite()
                    && self.w_axis.is_finite()
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self::IDENTITY
            }
        }

        impl From<[$scalar; 16]> for $name {
            fn from(values: [$scalar; 16]) -> Self {
                Self::from_cols_array(&values)
            }
        }

        impl From<$name> for [$scalar; 16] {
            fn from(matrix: $name) -> Self {
                matrix.to_cols_array()
            }
        }

        impl Mul<$vector4> for $name {
            type Output = $vector4;

            #[inline]
            fn mul(self, vector: $vector4) -> $vector4 {
                self.x_axis * vector.x
                    + self.y_axis * vector.y
                    + self.z_axis * vector.z
                    + self.w_axis * vector.w
            }
        }

        impl Mul for $name {
            type Output = Self;

            fn mul(self, rhs: Self) -> Self {
                Self::from_cols(
                    self * rhs.x_axis,
                    self * rhs.y_axis,
                    self * rhs.z_axis,
                    self * rhs.w_axis,
                )
            }
        }

        impl MulAssign for $name {
            fn mul_assign(&mut self, rhs: Self) {
                *self = *self * rhs;
            }
        }
    };
}

mat4!(Mat4, Vec3, Vec4, Quat, f32, "[f32; 16]");
mat4!(DMat4, DVec3, DVec4, DQuat, f64, "[f64; 16]");
