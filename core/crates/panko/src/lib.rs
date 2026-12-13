//! Shared color and vector types for rendering and editors.

use num_traits::ConstZero;
use serde::{Deserialize, Serialize};

pub use math::{
    affine::{Affine2, DAffine2},
    matrix::{DMat2, DMat4, Mat2, Mat3, Mat4},
    quaternion::{DQuat, EulerRot, Quat},
    vector::{
        DVec2, DVec3, DVec4, I64Vec2, IVec2, Mask, UVec2, Vec2, Vec3, Vec4, vec2, vec3, vec4,
    },
};
pub use oklab::Oklab;
pub mod math;
pub mod perceptual;

mod adw;
mod blend;
mod css;
pub use css::{css_color_names, parse_css_color};
#[cfg(feature = "gdk")]
mod gdk;
#[cfg(feature = "gif")]
mod gif;
mod transparent_fill;
pub use blend::LayerBlendMode;
#[cfg(feature = "gif")]
pub use gif::*;
pub use transparent_fill::transparent_fill_mask;

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub struct Color<T = f32> {
    pub r: T,
    pub g: T,
    pub b: T,
    pub a: T,
}

const VIDEO_BLACK_CODE: f32 = 16.0;
const VIDEO_LUMA_SPAN: f32 = 219.0;

/// Expand a normalized H.273 narrow-range RGB or luma sample without clipping excursions.
pub fn expand_video_range(bit_depth: u8) -> impl Fn(f32) -> f32 {
    // Express the maximum code at this depth in units of an 8-bit video code.
    let scale = 256.0 - 2.0_f32.powi(8 - i32::from(bit_depth));
    move |sample| (sample * scale - VIDEO_BLACK_CODE) / VIDEO_LUMA_SPAN
}

pub trait ColorChannel: Copy + ConstZero {
    const OPAQUE: Self;
}

impl ColorChannel for f32 {
    const OPAQUE: Self = 1.0;
}

impl ColorChannel for u8 {
    const OPAQUE: Self = u8::MAX;
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ColorCorrectionParams {
    pub exposure: f32,
    pub gamma: f32,
    pub temperature: f32,
    pub tint: f32,
    pub brightness: f32,
    pub contrast: f32,
    pub hue_turns: f32,
    pub saturation: f32,
    pub value: f32,
}

impl<T> Color<T> {
    #[inline]
    pub const fn new(r: T, g: T, b: T, a: T) -> Self {
        Self { r, g, b, a }
    }

    #[inline]
    pub fn map<U>(self, map: impl Fn(T) -> U) -> Color<U> {
        Color::new(map(self.r), map(self.g), map(self.b), map(self.a))
    }

    #[inline]
    pub(crate) fn map_rgb(self, map: impl Fn(T) -> T) -> Self {
        Self::new(map(self.r), map(self.g), map(self.b), self.a)
    }

    #[inline]
    pub fn to_array(self) -> [T; 4] {
        [self.r, self.g, self.b, self.a]
    }

    #[inline]
    pub fn to_rgb_array(self) -> [T; 3] {
        [self.r, self.g, self.b]
    }

    #[inline]
    pub fn with_alpha(mut self, alpha: T) -> Self {
        self.a = alpha;
        self
    }

    #[inline]
    pub const fn from_rgba(r: T, g: T, b: T, a: T) -> Self {
        Self::new(r, g, b, a)
    }
}

impl<T: ColorChannel> Color<T> {
    pub const TRANSPARENT: Self = Self::new(T::ZERO, T::ZERO, T::ZERO, T::ZERO);
    pub const BLACK: Self = Self::new(T::ZERO, T::ZERO, T::ZERO, T::OPAQUE);
    pub const WHITE: Self = Self::new(T::OPAQUE, T::OPAQUE, T::OPAQUE, T::OPAQUE);

    #[inline]
    pub const fn from_rgb(r: T, g: T, b: T) -> Self {
        Self::new(r, g, b, T::OPAQUE)
    }
}

impl<T> From<[T; 4]> for Color<T> {
    fn from([r, g, b, a]: [T; 4]) -> Self {
        Self::new(r, g, b, a)
    }
}

impl<T: core::ops::Mul> core::ops::Mul for Color<T> {
    type Output = Color<T::Output>;

    fn mul(self, right: Self) -> Self::Output {
        Color::new(
            self.r * right.r,
            self.g * right.g,
            self.b * right.b,
            self.a * right.a,
        )
    }
}

impl<T: core::ops::MulAssign> core::ops::MulAssign for Color<T> {
    fn mul_assign(&mut self, right: Self) {
        self.r *= right.r;
        self.g *= right.g;
        self.b *= right.b;
        self.a *= right.a;
    }
}

impl<T: ColorChannel> From<[T; 3]> for Color<T> {
    fn from([r, g, b]: [T; 3]) -> Self {
        Self::from_rgb(r, g, b)
    }
}

pub fn deserialize_array<'de, T: Deserialize<'de>, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Color<T>, D::Error> {
    <[T; 4]>::deserialize(deserializer).map(Color::from)
}

pub fn serialize_array<T: Copy + Serialize, S: serde::Serializer>(
    color: &Color<T>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    color.to_array().serialize(serializer)
}

impl From<Color<u8>> for Color<f32> {
    fn from(color: Color<u8>) -> Self {
        Self::from(color.to_srgba())
    }
}

impl Color<f32> {
    /// Decode straight sRGB channels to linear light, preserving alpha and floating-point precision.
    pub fn to_linear(self) -> Self {
        self.map_rgb(|value| {
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        })
    }

    pub const fn from_rgb8(red: u8, green: u8, blue: u8) -> Self {
        Self::from_rgb8_alpha(red, green, blue, 1.0)
    }

    pub const fn from_rgb8_alpha(red: u8, green: u8, blue: u8, alpha: f32) -> Self {
        Self::new(
            red as f32 / 255.0,
            green as f32 / 255.0,
            blue as f32 / 255.0,
            alpha,
        )
    }

    pub const fn from_rgba8(red: u8, green: u8, blue: u8, alpha: u8) -> Self {
        Self::from_rgb8_alpha(red, green, blue, alpha as f32 / 255.0)
    }

    pub fn is_finite(self) -> bool {
        self.to_array().into_iter().all(f32::is_finite)
    }

    #[inline]
    pub fn alpha_multiply(mut self, alpha: f32) -> Self {
        self.a = (self.a * alpha).clamp(0.0, 1.0);
        self
    }

    #[inline(always)]
    pub fn premultiply(self) -> Self {
        self.map_rgb(|channel| channel * self.a)
    }

    #[inline(always)]
    pub fn unpremultiply(self) -> Self {
        if self.a <= f32::EPSILON {
            Self::TRANSPARENT
        } else {
            self.map_rgb(|channel| channel / self.a)
        }
    }

    #[inline]
    pub fn is_transparent(self) -> bool {
        self.a <= 0.0
    }

    #[inline]
    pub fn from_rgba_u32(value: u32) -> Self {
        Self::from(Color::<u8>::from(value))
    }

    #[inline]
    pub fn to_rgba_u32(self) -> u32 {
        let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
        channel(self.r) | (channel(self.g) << 8) | (channel(self.b) << 16) | (channel(self.a) << 24)
    }

    #[inline(always)]
    pub fn corrected(self, params: ColorCorrectionParams) -> Self {
        let exposure = 2.0_f32.powf(params.exposure);
        let contrast = (1.0 + params.contrast).max(0.0);
        let scaled = Self::new(
            self.r * exposure + params.temperature * 0.1 + params.tint * 0.03,
            self.g * exposure - params.tint * 0.08,
            self.b * exposure - params.temperature * 0.1 + params.tint * 0.03,
            self.a,
        )
        .map_rgb(|channel| ((channel - 0.5) * contrast + 0.5 + params.brightness).clamp(0.0, 1.0));
        let [hue, saturation, value, alpha] = perceptual::rgba_to_hsv(scaled.to_array());
        let adjusted = perceptual::hsv_to_rgba([
            hue + params.hue_turns * 360.0,
            (saturation * params.saturation.max(0.0)).clamp(0.0, 1.0),
            (value * params.value.max(0.0)).clamp(0.0, 1.0),
            alpha,
        ]);
        let inverse_gamma = 1.0 / params.gamma.max(0.01);
        Self::from(adjusted).map_rgb(|channel| channel.powf(inverse_gamma))
    }

    #[inline]
    pub fn lerp(self, other: Self, amount: f32) -> Self {
        Self::new(
            self.r + (other.r - self.r) * amount,
            self.g + (other.g - self.g) * amount,
            self.b + (other.b - self.b) * amount,
            self.a + (other.a - self.a) * amount,
        )
    }

    #[inline]
    pub fn rec709_luma(self) -> f32 {
        0.2126 * self.r + 0.7152 * self.g + 0.0722 * self.b
    }

    #[inline(always)]
    pub fn linear_to_srgb<const CLAMP: bool>(self) -> Self {
        self.map_rgb(|value| {
            let value = if value <= 0.003_130_8 {
                value * 12.92
            } else {
                1.055 * value.powf(1.0 / 2.4) - 0.055
            };
            if CLAMP { value.clamp(0.0, 1.0) } else { value }
        })
    }
}

impl Color<u8> {
    pub const fn to_rgba_u32(self) -> u32 {
        self.r as u32 | (self.g as u32) << 8 | (self.b as u32) << 16 | (self.a as u32) << 24
    }

    pub const fn from_rgb_u32(value: u32) -> Self {
        Self::from_rgb(
            ((value >> 16) & 0xff) as u8,
            ((value >> 8) & 0xff) as u8,
            (value & 0xff) as u8,
        )
    }

    pub fn from_srgb(rgb: [f32; 3]) -> Self {
        Self::from_srgba([rgb[0], rgb[1], rgb[2], 1.0])
    }

    pub fn from_srgba(rgba: [f32; 4]) -> Self {
        Self::from(rgba.map(|channel| (channel.clamp(0.0, 1.0) * 255.0).round() as u8))
    }

    pub fn to_srgba(self) -> [f32; 4] {
        self.to_array().map(|channel| f32::from(channel) / 255.0)
    }

    pub fn to_linear(self) -> Color<f32> {
        Color::<f32>::from(self).to_linear()
    }

    pub fn rec709_luma(self) -> u8 {
        ((54 * u32::from(self.r) + 183 * u32::from(self.g) + 19 * u32::from(self.b) + 128) >> 8)
            as u8
    }

    pub fn alpha_multiply(mut self, alpha: f32) -> Self {
        self.a = (f32::from(self.a) * alpha).round().clamp(0.0, 255.0) as u8;
        self
    }

    #[inline]
    pub fn premultiply(self) -> Self {
        let alpha = u16::from(self.a);
        self.map_rgb(|value| ((u16::from(value) * alpha + 127) / 255) as u8)
    }

    /// Convert premultiplied channels to straight alpha, retaining fully transparent bytes.
    #[inline]
    pub fn unpremultiply(self) -> Self {
        if self.a == 0 || self.a == u8::MAX {
            return self;
        }
        let alpha = u16::from(self.a);
        self.map_rgb(|value| ((u16::from(value) * 255 + alpha / 2) / alpha).min(255) as u8)
    }

    pub fn from_hsv(hue_degrees: f32, saturation: f32, value: f32) -> Self {
        Self::from_hsva(hue_degrees, saturation, value, 1.0)
    }

    pub fn from_hsva(hue_degrees: f32, saturation: f32, value: f32, alpha: f32) -> Self {
        Self::from_srgba(perceptual::hsv_to_rgba([
            hue_degrees,
            saturation,
            value,
            alpha,
        ]))
    }

    pub fn to_hsva(self) -> [f32; 4] {
        perceptual::rgba_to_hsv(self.to_srgba())
    }

    pub fn from_oklaba(l: f32, a: f32, b: f32, alpha: f32) -> Self {
        let rgb = oklab::oklab_to_srgb_f32(Oklab { l, a, b });
        Self::from_srgba([rgb.r, rgb.g, rgb.b, alpha])
    }

    pub fn to_oklab(self) -> Oklab {
        oklab::srgb_to_oklab(oklab::Rgb::new(self.r, self.g, self.b))
    }

    pub fn oklaba_distance(self, other: Self) -> f32 {
        let (left, right) = (self.to_oklab(), other.to_oklab());
        let color_distance =
            ((right.l - left.l).powi(2) + (right.a - left.a).powi(2) + (right.b - left.b).powi(2))
                .sqrt();
        let alpha_distance = f32::from(other.a) / 255.0 - f32::from(self.a) / 255.0;
        color_distance.hypot(alpha_distance)
    }

    pub fn mix_oklaba(self, other: Self, progress: f64) -> Self {
        let (left, right) = (self.to_oklab(), other.to_oklab());
        let mix = |a: f32, b: f32| {
            num_traits::cast(f64::from(a) + f64::from(b - a) * progress)
                .expect("mixed f32 color channel must remain representable")
        };
        Self::from_oklaba(
            mix(left.l, right.l),
            mix(left.a, right.a),
            mix(left.b, right.b),
            mix(f32::from(self.a) / 255.0, f32::from(other.a) / 255.0),
        )
    }
}

impl From<u32> for Color<u8> {
    fn from(value: u32) -> Self {
        Self::new(
            value as u8,
            (value >> 8) as u8,
            (value >> 16) as u8,
            (value >> 24) as u8,
        )
    }
}
