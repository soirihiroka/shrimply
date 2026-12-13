//! Column-major matrices for scene, image, and editor transforms.

use std::ops::{Mul, MulAssign};

use serde::{Deserialize, Serialize};

use crate::{Affine2, DQuat, DVec2, DVec3, DVec4, Quat, Vec2, Vec3, Vec4};

macro_rules! matrix_core {
    (
        $(#[$attr:meta])* $name:ident, $vec:ident, $scalar:ty, $len:literal, $serialized:literal,
        [$first_col:ident:$first_axis:ident:$first_comp:ident $(, $col:ident:$axis:ident:$comp:ident)+]
    ) => {
        $(#[$attr])*
        #[repr(C)]
        #[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
        #[serde(from = $serialized, into = $serialized)]
        pub struct $name {
            pub $first_col: $vec,
            $(pub $col: $vec,)+
        }

        impl $name {
            pub const IDENTITY: Self = Self::from_cols($vec::$first_axis, $($vec::$axis),+);

            pub const fn from_cols($first_col: $vec, $($col: $vec),+) -> Self {
                Self { $first_col, $($col),+ }
            }

            pub fn is_finite(self) -> bool {
                self.$first_col.is_finite() $(&& self.$col.is_finite())+
            }
        }

        impl_identity_array!($name, $scalar, $len, |values| Self::from_cols_array(&values), to_cols_array);

        impl Mul<$vec> for $name {
            type Output = $vec;

            #[inline]
            fn mul(self, vector: $vec) -> $vec {
                self.$first_col * vector.$first_comp $(+ self.$col * vector.$comp)+
            }
        }

        impl Mul for $name {
            type Output = Self;

            fn mul(self, rhs: Self) -> Self {
                Self::from_cols(self * rhs.$first_col, $(self * rhs.$col),+)
            }
        }

        impl MulAssign for $name {
            fn mul_assign(&mut self, rhs: Self) {
                *self = *self * rhs;
            }
        }
    };
}

macro_rules! mat2 {
    ($(#[$attr:meta])* $name:ident, $vector:ident, $scalar:ty, $serialized:literal) => {
        matrix_core!($(#[$attr])* $name, $vector, $scalar, 4, $serialized, [x_axis:X:x, y_axis:Y:y]);

        impl $name {
            pub const fn from_cols_array(&[a, b, c, d]: &[$scalar; 4]) -> Self {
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
        }
    };
}

mat2!(#[repr(align(16))] Mat2, Vec2, f32, "[f32; 4]");
mat2!(DMat2, DVec2, f64, "[f64; 4]");

// GPU motion buffers read these three packed columns directly.
matrix_core!(Mat3, Vec3, f32, 9, "[f32; 9]", [x_axis:X:x, y_axis:Y:y, z_axis:Z:z]);

const _: () = assert!(std::mem::size_of::<Mat3>() == 9 * std::mem::size_of::<f32>());

impl Mat3 {
    pub const fn from_cols_array(&[a, b, c, d, e, f, g, h, i]: &[f32; 9]) -> Self {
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
        Self::from_cols(Vec3::X, Vec3::Y, translation.extend(1.0))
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
}

macro_rules! mat4 {
    ($name:ident, $vector3:ident, $vector4:ident, $quat:ident, $scalar:ty, $serialized:literal) => {
        matrix_core!(
            $name,
            $vector4,
            $scalar,
            16,
            $serialized,
            [x_axis:X:x, y_axis:Y:y, z_axis:Z:z, w_axis:W:w]
        );

        impl $name {
            pub const fn from_cols_array(
                &[a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p]: &[$scalar; 16],
            ) -> Self {
                Self::from_cols_array_2d(&[[a, b, c, d], [e, f, g, h], [i, j, k, l], [m, n, o, p]])
            }

            pub const fn from_cols_array_2d(&[x, y, z, w]: &[[$scalar; 4]; 4]) -> Self {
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
                let (x, y, z) = (
                    self.x_axis.truncate(),
                    self.y_axis.truncate(),
                    self.z_axis.truncate(),
                );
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
                    let pivot = (column..4)
                        .max_by(|&a, &b| matrix[a][column].abs().total_cmp(&matrix[b][column].abs()))
                        .unwrap();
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
                            for c in column..4 {
                                matrix[row][c] -= factor * pivot_row[c];
                            }
                            for c in 0..4 {
                                inverse[row][c] -= factor * inverse_row[c];
                            }
                        }
                    }
                }
                Self::from_cols_array_2d(&inverse)
            }
        }
    };
}

mat4!(Mat4, Vec3, Vec4, Quat, f32, "[f32; 16]");
mat4!(DMat4, DVec3, DVec4, DQuat, f64, "[f64; 16]");
