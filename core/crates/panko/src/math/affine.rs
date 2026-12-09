//! Two-dimensional affine transforms in scene and editor coordinates.

use std::ops::{Mul, MulAssign};

use serde::{Deserialize, Serialize};

use crate::{DMat2, DVec2, Mat2, Vec2};

macro_rules! affine2 {
    ($name:ident, $matrix:ident, $vector:ident, $scalar:ty, $serialized:literal) => {
        #[repr(C)]
        #[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
        #[serde(from = $serialized, into = $serialized)]
        pub struct $name {
            pub matrix2: $matrix,
            pub translation: $vector,
        }

        impl $name {
            pub const IDENTITY: Self = Self {
                matrix2: $matrix::IDENTITY,
                translation: $vector::ZERO,
            };

            pub const fn from_cols_array(values: &[$scalar; 6]) -> Self {
                let [a, b, c, d, x, y] = *values;
                Self {
                    matrix2: $matrix::from_cols_array(&[a, b, c, d]),
                    translation: $vector::new(x, y),
                }
            }

            pub const fn to_cols_array(self) -> [$scalar; 6] {
                let [a, b, c, d] = self.matrix2.to_cols_array();
                [a, b, c, d, self.translation.x, self.translation.y]
            }

            pub const fn from_scale(scale: $vector) -> Self {
                Self {
                    matrix2: $matrix::from_cols(
                        $vector::new(scale.x, 0.0),
                        $vector::new(0.0, scale.y),
                    ),
                    translation: $vector::ZERO,
                }
            }

            pub const fn from_translation(translation: $vector) -> Self {
                Self {
                    translation,
                    ..Self::IDENTITY
                }
            }

            pub fn from_scale_angle_translation(
                scale: $vector,
                angle: $scalar,
                translation: $vector,
            ) -> Self {
                let rotation = $matrix::from_angle(angle);
                Self {
                    matrix2: $matrix::from_cols(
                        rotation.x_axis * scale.x,
                        rotation.y_axis * scale.y,
                    ),
                    translation,
                }
            }

            #[inline]
            pub fn transform_point2(self, point: $vector) -> $vector {
                self.transform_vector2(point) + self.translation
            }

            #[inline]
            pub fn transform_vector2(self, vector: $vector) -> $vector {
                self.matrix2 * vector
            }

            pub fn inverse(self) -> Self {
                let matrix2 = self.matrix2.inverse();
                Self {
                    matrix2,
                    translation: -(matrix2 * self.translation),
                }
            }

            pub fn is_finite(self) -> bool {
                self.matrix2.is_finite() && self.translation.is_finite()
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self::IDENTITY
            }
        }

        impl From<[$scalar; 6]> for $name {
            fn from(values: [$scalar; 6]) -> Self {
                Self::from_cols_array(&values)
            }
        }

        impl From<$name> for [$scalar; 6] {
            fn from(transform: $name) -> Self {
                transform.to_cols_array()
            }
        }

        impl Mul for $name {
            type Output = Self;

            fn mul(self, rhs: Self) -> Self {
                Self {
                    matrix2: self.matrix2 * rhs.matrix2,
                    translation: self.transform_point2(rhs.translation),
                }
            }
        }

        impl MulAssign for $name {
            fn mul_assign(&mut self, rhs: Self) {
                *self = *self * rhs;
            }
        }
    };
}

affine2!(Affine2, Mat2, Vec2, f32, "[f32; 6]");
affine2!(DAffine2, DMat2, DVec2, f64, "[f64; 6]");

impl DAffine2 {
    pub fn as_affine2(self) -> Affine2 {
        Affine2::from_cols_array(&self.to_cols_array().map(|component| component as f32))
    }
}
