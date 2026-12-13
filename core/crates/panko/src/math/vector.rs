//! Scalar vector math with C-compatible layouts and array serialization.

use serde::{Deserialize, Serialize};
use std::{
    iter::Sum,
    ops::{
        Add, AddAssign, BitAnd, BitOr, Div, DivAssign, Index, IndexMut, Mul, MulAssign, Neg, Sub,
        SubAssign,
    },
};

#[derive(Clone, Copy)]
pub struct Mask<const N: usize>([bool; N]);

impl<const N: usize> Mask<N> {
    pub fn all(self) -> bool {
        self.0.into_iter().all(|value| value)
    }

    pub fn any(self) -> bool {
        self.0.into_iter().any(|value| value)
    }
}

macro_rules! mask_op {
    ($trait:ident::$method:ident, |$a:ident, $b:ident| $body:expr) => {
        impl<const N: usize> $trait for Mask<N> {
            type Output = Self;

            fn $method(self, rhs: Self) -> Self {
                Self(std::array::from_fn(|index| {
                    let ($a, $b) = (self.0[index], rhs.0[index]);
                    $body
                }))
            }
        }
    };
}

mask_op!(BitAnd::bitand, |a, b| a && b);
mask_op!(BitOr::bitor, |a, b| a || b);

macro_rules! vector_op {
    ($vector:ident, $scalar:ty, [$($field:ident),+], $trait:ident::$method:ident, $assign:ident::$assign_method:ident, $op:tt) => {
        impl $trait for $vector {
            type Output = Self;

            #[inline]
            fn $method(self, rhs: Self) -> Self {
                Self::new($(self.$field $op rhs.$field),+)
            }
        }

        impl $trait<$scalar> for $vector {
            type Output = Self;

            #[inline]
            fn $method(self, rhs: $scalar) -> Self {
                Self::new($(self.$field $op rhs),+)
            }
        }

        impl $trait<$vector> for $scalar {
            type Output = $vector;

            #[inline]
            fn $method(self, rhs: $vector) -> $vector {
                $vector::new($(self $op rhs.$field),+)
            }
        }

        impl $assign for $vector {
            #[inline]
            fn $assign_method(&mut self, rhs: Self) {
                *self = *self $op rhs;
            }
        }

        impl $assign<$scalar> for $vector {
            #[inline]
            fn $assign_method(&mut self, rhs: $scalar) {
                *self = *self $op rhs;
            }
        }
    };
}

macro_rules! vector_cmp {
    ($len:literal, [$($field:ident),+], $($method:ident $op:tt),+) => {
        $(
            #[inline]
            pub fn $method(self, rhs: Self) -> Mask<$len> {
                Mask([$(self.$field $op rhs.$field),+])
            }
        )+
    };
}

macro_rules! vector_unary {
    ([$($field:ident),+], $($method:ident),+) => {
        $(
            #[inline]
            pub fn $method(self) -> Self {
                Self::new($(self.$field.$method()),+)
            }
        )+
    };
}

macro_rules! vector {
    (
        $(#[$attr:meta])* $vector:ident, $scalar:ty, $len:literal, $array:literal,
        [$first:ident:0 $(, $field:ident:$index:literal)+]
    ) => {
        $(#[$attr])*
        #[repr(C)]
        #[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
        #[serde(from = $array, into = $array)]
        pub struct $vector {
            pub $first: $scalar,
            $(pub $field: $scalar,)+
        }

        impl $vector {
            pub const ZERO: Self = Self::splat(0 as $scalar);
            pub const ONE: Self = Self::splat(1 as $scalar);

            pub const fn new($first: $scalar, $($field: $scalar),+) -> Self {
                Self { $first, $($field),+ }
            }

            pub const fn splat(value: $scalar) -> Self {
                Self { $first: value, $($field: value),+ }
            }

            pub const fn from_array([$first, $($field),+]: [$scalar; $len]) -> Self {
                Self::new($first, $($field),+)
            }

            pub const fn to_array(self) -> [$scalar; $len] {
                [self.$first, $(self.$field),+]
            }

            #[inline]
            pub fn min(self, rhs: Self) -> Self {
                Self::new(
                    if self.$first < rhs.$first { self.$first } else { rhs.$first },
                    $(if self.$field < rhs.$field { self.$field } else { rhs.$field }),+
                )
            }

            #[inline]
            pub fn max(self, rhs: Self) -> Self {
                Self::new(
                    if self.$first > rhs.$first { self.$first } else { rhs.$first },
                    $(if self.$field > rhs.$field { self.$field } else { rhs.$field }),+
                )
            }

            #[inline]
            pub fn clamp(self, min: Self, max: Self) -> Self {
                self.max(min).min(max)
            }

            #[inline]
            pub fn min_element(self) -> $scalar {
                self.$first$(.min(self.$field))+
            }

            #[inline]
            pub fn max_element(self) -> $scalar {
                self.$first$(.max(self.$field))+
            }

            #[inline]
            pub fn dot(self, rhs: Self) -> $scalar {
                self.$first * rhs.$first $(+ self.$field * rhs.$field)+
            }

            vector_cmp!($len, [$first, $($field),+], cmpeq ==, cmplt <, cmple <=, cmpgt >, cmpge >=);
        }

        impl From<[$scalar; $len]> for $vector {
            fn from(values: [$scalar; $len]) -> Self {
                Self::from_array(values)
            }
        }

        impl From<$vector> for [$scalar; $len] {
            fn from(value: $vector) -> Self {
                value.to_array()
            }
        }

        impl Index<usize> for $vector {
            type Output = $scalar;

            fn index(&self, index: usize) -> &Self::Output {
                match index {
                    0 => &self.$first,
                    $($index => &self.$field,)+
                    _ => panic!("vector index {index} out of bounds for length {}", $len),
                }
            }
        }

        impl IndexMut<usize> for $vector {
            fn index_mut(&mut self, index: usize) -> &mut Self::Output {
                match index {
                    0 => &mut self.$first,
                    $($index => &mut self.$field,)+
                    _ => panic!("vector index {index} out of bounds for length {}", $len),
                }
            }
        }

        impl Sum for $vector {
            fn sum<I: Iterator<Item = Self>>(iter: I) -> Self {
                iter.fold(Self::ZERO, Self::add)
            }
        }

        impl<'a> Sum<&'a Self> for $vector {
            fn sum<I: Iterator<Item = &'a Self>>(iter: I) -> Self {
                iter.copied().sum()
            }
        }

        vector_op!($vector, $scalar, [$first, $($field),+], Add::add, AddAssign::add_assign, +);
        vector_op!($vector, $scalar, [$first, $($field),+], Sub::sub, SubAssign::sub_assign, -);
        vector_op!($vector, $scalar, [$first, $($field),+], Mul::mul, MulAssign::mul_assign, *);
        vector_op!($vector, $scalar, [$first, $($field),+], Div::div, DivAssign::div_assign, /);
    };
}

vector!(Vec2, f32, 2, "[f32; 2]", [x:0, y:1]);
vector!(DVec2, f64, 2, "[f64; 2]", [x:0, y:1]);
vector!(Vec3, f32, 3, "[f32; 3]", [x:0, y:1, z:2]);
vector!(DVec3, f64, 3, "[f64; 3]", [x:0, y:1, z:2]);
vector!(
    #[repr(align(16))]
    Vec4, f32, 4, "[f32; 4]", [x:0, y:1, z:2, w:3]
);
vector!(DVec4, f64, 4, "[f64; 4]", [x:0, y:1, z:2, w:3]);
vector!(#[derive(Eq, Hash)] IVec2, i32, 2, "[i32; 2]", [x:0, y:1]);
vector!(#[derive(Eq, Hash)] I64Vec2, i64, 2, "[i64; 2]", [x:0, y:1]);
vector!(#[derive(Eq, Hash)] UVec2, u32, 2, "[u32; 2]", [x:0, y:1]);

macro_rules! signed_vector {
    ($vector:ident, $scalar:ty, [$($field:ident),+]) => {
        impl Neg for $vector {
            type Output = Self;

            #[inline]
            fn neg(self) -> Self {
                Self::new($(-self.$field),+)
            }
        }

        impl $vector {
            pub const NEG_ONE: Self = Self::splat(-1 as $scalar);
            vector_unary!([$($field),+], abs);
        }
    };
}

signed_vector!(IVec2, i32, [x, y]);
signed_vector!(I64Vec2, i64, [x, y]);

macro_rules! float_vector {
    ($vector:ident, $scalar:ty, [$($field:ident),+]) => {
        signed_vector!($vector, $scalar, [$($field),+]);

        impl $vector {
            pub const NAN: Self = Self::splat(<$scalar>::NAN);
            pub const INFINITY: Self = Self::splat(<$scalar>::INFINITY);
            pub const NEG_INFINITY: Self = Self::splat(<$scalar>::NEG_INFINITY);

            #[inline]
            pub fn is_finite(self) -> bool {
                true $(&& self.$field.is_finite())+
            }

            #[inline]
            pub fn length_squared(self) -> $scalar {
                self.dot(self)
            }

            #[inline]
            pub fn length(self) -> $scalar {
                self.length_squared().sqrt()
            }

            #[inline]
            pub fn distance_squared(self, rhs: Self) -> $scalar {
                (self - rhs).length_squared()
            }

            #[inline]
            pub fn distance(self, rhs: Self) -> $scalar {
                (self - rhs).length()
            }

            #[inline]
            pub fn normalize(self) -> Self {
                self * self.length().recip()
            }

            #[inline]
            pub fn try_normalize(self) -> Option<Self> {
                let inverse = self.length().recip();
                (inverse.is_finite() && inverse > 0.0).then(|| self * inverse)
            }

            #[inline]
            pub fn normalize_or_zero(self) -> Self {
                self.try_normalize().unwrap_or(Self::ZERO)
            }

            #[inline]
            pub fn lerp(self, rhs: Self, amount: $scalar) -> Self {
                self * (1.0 - amount) + rhs * amount
            }

            #[inline]
            pub fn abs_diff_eq(self, rhs: Self, tolerance: $scalar) -> bool {
                (self - rhs).abs().cmple(Self::splat(tolerance)).all()
            }

            vector_unary!([$($field),+], round, floor, ceil, recip);
        }
    };
}

float_vector!(Vec2, f32, [x, y]);
float_vector!(DVec2, f64, [x, y]);
float_vector!(Vec3, f32, [x, y, z]);
float_vector!(DVec3, f64, [x, y, z]);
float_vector!(Vec4, f32, [x, y, z, w]);
float_vector!(DVec4, f64, [x, y, z, w]);

macro_rules! float_vector2 {
    ($vector:ident, $scalar:ty, $long:ident) => {
        impl $vector {
            pub const X: Self = Self::new(1.0, 0.0);
            pub const Y: Self = Self::new(0.0, 1.0);
            pub const NEG_X: Self = Self::new(-1.0, 0.0);
            pub const NEG_Y: Self = Self::new(0.0, -1.0);

            pub const fn extend(self, z: $scalar) -> $long {
                $long::new(self.x, self.y, z)
            }

            #[inline]
            pub fn from_angle(angle: $scalar) -> Self {
                let (sin, cos) = angle.sin_cos();
                Self::new(cos, sin)
            }

            #[inline]
            pub fn to_angle(self) -> $scalar {
                self.y.atan2(self.x)
            }

            #[inline]
            pub fn angle_to(self, rhs: Self) -> $scalar {
                self.perp_dot(rhs).atan2(self.dot(rhs))
            }

            #[inline]
            pub fn perp(self) -> Self {
                Self::new(-self.y, self.x)
            }

            #[inline]
            pub fn perp_dot(self, rhs: Self) -> $scalar {
                self.x * rhs.y - self.y * rhs.x
            }

            #[inline]
            pub fn rotate(self, rhs: Self) -> Self {
                Self::new(
                    self.x * rhs.x - self.y * rhs.y,
                    self.y * rhs.x + self.x * rhs.y,
                )
            }
        }
    };
}

float_vector2!(Vec2, f32, Vec3);
float_vector2!(DVec2, f64, DVec3);

macro_rules! float_vector3 {
    ($vector:ident, $scalar:ty, $short:ident, $long:ident) => {
        impl $vector {
            pub const X: Self = Self::new(1.0, 0.0, 0.0);
            pub const Y: Self = Self::new(0.0, 1.0, 0.0);
            pub const Z: Self = Self::new(0.0, 0.0, 1.0);
            pub const NEG_X: Self = Self::new(-1.0, 0.0, 0.0);
            pub const NEG_Y: Self = Self::new(0.0, -1.0, 0.0);
            pub const NEG_Z: Self = Self::new(0.0, 0.0, -1.0);

            pub const fn extend(self, w: $scalar) -> $long {
                $long::new(self.x, self.y, self.z, w)
            }

            pub const fn truncate(self) -> $short {
                $short::new(self.x, self.y)
            }

            #[inline]
            pub fn cross(self, rhs: Self) -> Self {
                Self::new(
                    self.y * rhs.z - self.z * rhs.y,
                    self.z * rhs.x - self.x * rhs.z,
                    self.x * rhs.y - self.y * rhs.x,
                )
            }

            /// Return a unit vector orthogonal to this unit vector.
            #[inline]
            pub fn any_orthonormal_vector(self) -> Self {
                // Duff et al.'s orthonormal basis remains defined at either pole.
                let sign = self.z.signum();
                let scale = -1.0 / (sign + self.z);
                Self::new(
                    self.x * self.y * scale,
                    sign + self.y * self.y * scale,
                    -self.y,
                )
            }
        }
    };
}

float_vector3!(Vec3, f32, Vec2, Vec4);
float_vector3!(DVec3, f64, DVec2, DVec4);

macro_rules! float_vector4 {
    ($vector:ident, $short:ident) => {
        impl $vector {
            pub const X: Self = Self::new(1.0, 0.0, 0.0, 0.0);
            pub const Y: Self = Self::new(0.0, 1.0, 0.0, 0.0);
            pub const Z: Self = Self::new(0.0, 0.0, 1.0, 0.0);
            pub const W: Self = Self::new(0.0, 0.0, 0.0, 1.0);

            pub const fn truncate(self) -> $short {
                $short::new(self.x, self.y, self.z)
            }
        }
    };
}

float_vector4!(Vec4, Vec3);
float_vector4!(DVec4, DVec3);

pub const fn vec2(x: f32, y: f32) -> Vec2 {
    Vec2::new(x, y)
}

pub const fn vec3(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

pub const fn vec4(x: f32, y: f32, z: f32, w: f32) -> Vec4 {
    Vec4::new(x, y, z, w)
}

macro_rules! convert_vector {
    ($vector:ident, $fields:tt, $($method:ident: $target:ident, $scalar:ty);+ $(;)?) => {
        impl $vector {
            $(convert_vector!(@method $method: $target, $scalar, $fields);)+
        }
    };
    (@method $method:ident: $target:ident, $scalar:ty, [$($field:ident),+]) => {
        pub const fn $method(self) -> $target {
            $target::new($(self.$field as $scalar),+)
        }
    };
}

convert_vector!(Vec2, [x, y], as_dvec2: DVec2, f64; as_ivec2: IVec2, i32; as_uvec2: UVec2, u32);
convert_vector!(DVec2, [x, y], as_vec2: Vec2, f32);
convert_vector!(DVec3, [x, y, z], as_vec3: Vec3, f32);
convert_vector!(IVec2, [x, y], as_i64vec2: I64Vec2, i64; as_vec2: Vec2, f32);
convert_vector!(UVec2, [x, y], as_i64vec2: I64Vec2, i64; as_vec2: Vec2, f32);
