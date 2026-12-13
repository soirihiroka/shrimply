// SPDX-License-Identifier: Apache-2.0
// Adapted from Material Color Utilities, Copyright 2021–2022 Google LLC.
//! Expressive HCT role colors at standard contrast, matching Material Color Utilities 0.3.0.
//! Ported from Google's Apache-2.0 CAM16/HCT solver and Expressive scheme.
//! https://github.com/material-foundation/material-color-utilities

use crate::{Color, DMat4, DVec3, DVec4};
use std::{
    array,
    f64::consts::{PI, TAU},
    sync::LazyLock,
};

type Rgb = [f64; 3];

const LUMINANCE: DVec3 = DVec3::new(0.2126, 0.7152, 0.0722);

// Standard linear sRGB primaries (D65) and the CAM16 XYZ-to-cone matrix.
// Matrices are written column-major, with the fourth axis left unchanged.
const SRGB_TO_XYZ: DMat4 = DMat4::from_cols_array_2d(&[
    [0.41233895, LUMINANCE.x, 0.01932141, 0.0],
    [0.35762064, LUMINANCE.y, 0.11916382, 0.0],
    [0.18051042, LUMINANCE.z, 0.95034478, 0.0],
    [0.0, 0.0, 0.0, 1.0],
]);
const XYZ_TO_CAM16: DMat4 = DMat4::from_cols_array_2d(&[
    [0.401288, -0.250268, -0.002079, 0.0],
    [0.650173, 1.204414, 0.048952, 0.0],
    [-0.051461, 0.045854, 0.953127, 0.0],
    [0.0, 0.0, 0.0, 1.0],
]);
const WHITE_D65: DVec4 = DVec4::new(95.047, 100.0, 108.883, 0.0);
const BACKGROUND_TONE: f64 = 50.0;
const AMBIENT_ILLUMINANCE: f64 = 200.0;
const SURROUND: f64 = 0.69; // CAM16 average surround

struct ViewingConditions {
    linear_rgb_to_adapted_cones: DMat4,
    adapted_cones_to_linear_rgb: DMat4,
    background_ratio: f64,
    white_response: f64,
    brightness_weight: f64,
    background_scale: f64,
}

static VIEWING: LazyLock<ViewingConditions> = LazyLock::new(|| {
    let white_cones = (XYZ_TO_CAM16 * WHITE_D65).truncate();
    let background_ratio = luminance_from_tone(BACKGROUND_TONE) / WHITE_D65.y;
    let adapting_luminance = (AMBIENT_ILLUMINANCE / PI) * background_ratio;
    let adaptation = 1.0 - ((-adapting_luminance - 42.0) / 92.0).exp() / 3.6;
    let discount =
        DVec3::splat(WHITE_D65.y) / white_cones * adaptation + DVec3::splat(1.0 - adaptation);
    let k4 = (5.0 * adapting_luminance + 1.0).recip().powi(4);
    let luminance_adaptation =
        k4 * adapting_luminance + 0.1 * (1.0 - k4).powi(2) * (5.0 * adapting_luminance).cbrt();
    let scale = discount * (luminance_adaptation / WHITE_D65.y);
    let matrix = DMat4::from_scale(scale) * XYZ_TO_CAM16 * SRGB_TO_XYZ;
    let brightness_weight = 0.725 / background_ratio.powf(0.2);
    let [r, g, b] = (white_cones * scale).to_array().map(cone_response);
    ViewingConditions {
        linear_rgb_to_adapted_cones: matrix,
        adapted_cones_to_linear_rgb: matrix.inverse(),
        background_ratio,
        brightness_weight,
        white_response: (2.0 * r + g + 0.05 * b) * brightness_weight,
        background_scale: 1.48 + background_ratio.sqrt(),
    }
});

/// Material Expressive color roles at standard contrast.
#[derive(Clone, Copy, PartialEq)]
pub struct Expressive {
    pub surface: Color,
    pub surface_bright: Color,
    pub surface_container_highest: Color,
    pub outline: Color,
    pub surface_container: Color,
    pub surface_container_low: Color,
    pub on_surface: Color,
    pub on_surface_variant: Color,
    pub outline_variant: Color,
    pub primary: Color,
    pub on_primary: Color,
    pub secondary_container: Color,
    pub on_secondary_container: Color,
}

impl Expressive {
    /// The baseline Material seed used when no custom color is supplied.
    pub const DEFAULT_SEED: Color<u8> = Color::from_rgb_u32(0x6750a4);

    /// Generate the light or dark role colors from the seed's sRGB channels.
    pub fn from_seed(seed: Color<u8>, dark: bool) -> Self {
        Self::roles(seed, dark, true)
    }

    /// Use the chosen accent's hue across the same tonal roles. System
    /// accents already represent a color choice, unlike a wallpaper seed.
    pub fn from_accent(accent: Color<u8>, dark: bool) -> Self {
        Self::roles(accent, dark, false)
    }

    fn roles(seed: Color<u8>, dark: bool, rotate: bool) -> Self {
        let hue =
            hue([seed.r, seed.g, seed.b].map(|channel| linearize(f64::from(channel) / 255.0)))
                .rem_euclid(TAU)
                .to_degrees();
        let secondary_rotation = [0.0, 21.0, 51.0, 121.0, 151.0, 191.0, 271.0, 321.0, 360.0]
            .windows(2)
            .zip([45.0, 95.0, 45.0, 20.0, 45.0, 90.0, 45.0, 45.0])
            .find_map(|(range, rotation)| (range[0] < hue && hue < range[1]).then_some(rotation))
            .unwrap_or(0.0);
        let tone = |light, dim| if dark { dim } else { light };
        let palette_hue = |rotation: f64| if rotate { hue + rotation } else { hue };
        let neutral = |value| hct(palette_hue(15.), 8.0, value);
        let primary = |value| hct(palette_hue(240.), 40.0, value);
        let secondary = |value| hct(palette_hue(secondary_rotation), 24.0, value);

        Self {
            surface: neutral(tone(98.0, 6.0)),
            surface_bright: neutral(tone(98.0, 24.0)),
            surface_container: neutral(tone(94.0, 12.0)),
            surface_container_low: neutral(tone(96.0, 10.0)),
            on_surface: neutral(tone(10.0, 90.0)),
            on_surface_variant: hct(palette_hue(15.), 12., tone(30., 80.)),
            outline: hct(palette_hue(15.), 12., tone(50., 60.)),
            surface_container_highest: neutral(tone(90., 22.)),
            outline_variant: hct(palette_hue(15.), 12.0, tone(80.0, 30.0)),
            primary: primary(tone(40.0, 80.0)),
            on_primary: primary(tone(100.0, 20.0)),
            secondary_container: secondary(tone(90.0, 30.0)),
            on_secondary_container: secondary(tone(30.0, 90.0)),
        }
    }
}

fn linearize(value: f64) -> f64 {
    100.0
        * if value <= 0.040449936 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
}

fn srgb(value: f64) -> f64 {
    let value = value / 100.0;
    if value <= 0.0031308 {
        value * 12.92
    } else {
        1.055 * value.powf(1.0 / 2.4) - 0.055
    }
}

fn cone_response(response: f64) -> f64 {
    let magnitude = response.abs().powf(0.42);
    (400.0 * magnitude / (magnitude + 27.13)).copysign(response)
}

fn hue(rgb: Rgb) -> f64 {
    let adapted = VIEWING.linear_rgb_to_adapted_cones * DVec3::from_array(rgb).extend(0.0);
    let [r, g, b] = adapted.truncate().to_array().map(cone_response);
    ((r + g - 2.0 * b) / 9.0).atan2((11.0 * r - 12.0 * g + b) / 11.0)
}

fn luminance_from_tone(tone: f64) -> f64 {
    let lightness = (tone + 16.0) / 116.0;
    100.0
        * if tone > 8.0 {
            lightness.powi(3)
        } else {
            tone / (24389.0 / 27.0)
        }
}

fn hct(degrees: f64, chroma: f64, tone: f64) -> Color {
    let y = luminance_from_tone(tone);
    let hue = degrees.rem_euclid(360.0).to_radians();
    let rgb = if !(0.0001..=99.9999).contains(&tone) || chroma < 0.0001 {
        [y; 3]
    } else {
        solve_lightness(hue, chroma, y).unwrap_or_else(|| gamut_boundary(y, hue))
    };
    let [r, g, b] = rgb.map(|value| (srgb(value).clamp(0.0, 1.0) * 255.0).round() as u8);
    Color::from_rgb8(r, g, b)
}

/// Invert CAM16 for the requested hue and chroma, then solve for L* with Newton iteration.
fn solve_lightness(hue: f64, chroma: f64, y: f64) -> Option<Rgb> {
    let mut j = y.sqrt() * 11.0;
    let conditions = &*VIEWING;
    let scale = (1.64 - 0.29_f64.powf(conditions.background_ratio)).powf(0.73);
    let eccentricity = ((hue + 2.0).cos() + 3.8) * 0.25;
    let p1 = eccentricity * (50_000.0 / 13.0) * conditions.brightness_weight;
    let (sin, cos) = hue.sin_cos();

    for iteration in 0..5 {
        let lightness = j / 100.0;
        let t = (chroma / (lightness.sqrt() * scale)).powf(1.0 / 0.9);
        let p2 = conditions.white_response
            * lightness.powf(1.0 / (SURROUND * conditions.background_scale))
            / conditions.brightness_weight;
        let magnitude = 23.0 * (p2 + 0.305) * t / (23.0 * p1 + t * (11.0 * cos + 108.0 * sin));
        let a = magnitude * cos;
        let b = magnitude * sin;
        let response = [
            (460.0 * p2 + 451.0 * a + 288.0 * b) / 1403.0,
            (460.0 * p2 - 891.0 * a - 261.0 * b) / 1403.0,
            (460.0 * p2 - 220.0 * a - 6300.0 * b) / 1403.0,
        ]
        .map(|value| {
            let magnitude = value.abs();
            (27.13 * magnitude / (400.0 - magnitude))
                .max(0.0)
                .powf(1.0 / 0.42)
                .copysign(value)
        });
        let rgb = (conditions.adapted_cones_to_linear_rgb
            * DVec3::from_array(response).extend(0.0))
        .truncate()
        .to_array();
        let actual_y = LUMINANCE.dot(DVec3::from_array(rgb));
        if actual_y <= 0.0
            || rgb
                .into_iter()
                .any(|value| !value.is_finite() || value < 0.0)
        {
            return None;
        }
        if iteration == 4 || (actual_y - y).abs() < 0.002 {
            return rgb.into_iter().all(|value| value <= 100.01).then_some(rgb);
        }
        j -= (actual_y - y) * j / (2.0 * actual_y);
    }
    None
}

fn cyclic_order(first: f64, middle: f64, last: f64) -> bool {
    (middle - first).rem_euclid(TAU) < (last - first).rem_euclid(TAU)
}

/// Follow the constant-luminance plane on the RGB cube to preserve hue at maximum chroma.
fn gamut_boundary(y: f64, target: f64) -> Rgb {
    let mut vertices = (0..12).filter_map(|index| {
        let axis = index / 4;
        let mut vertex = [0.0; 3];
        vertex[(axis + 1) % 3] = if index % 4 < 2 { 0.0 } else { 100.0 };
        vertex[(axis + 2) % 3] = if index % 2 == 0 { 0.0 } else { 100.0 };
        vertex[axis] = (y - LUMINANCE.dot(DVec3::from_array(vertex))) / LUMINANCE[axis];
        (0.0..=100.0).contains(&vertex[axis]).then_some(vertex)
    });
    let mut left = vertices
        .next()
        .expect("interior luminance intersects the RGB cube");
    let mut right = left;
    let mut left_hue = hue(left);
    let mut right_hue = left_hue;
    let mut cut = false;
    for middle in vertices {
        let middle_hue = hue(middle);
        if !cut || cyclic_order(left_hue, middle_hue, right_hue) {
            cut = true;
            if cyclic_order(left_hue, target, middle_hue) {
                right = middle;
                right_hue = middle_hue;
            } else {
                left = middle;
                left_hue = middle_hue;
            }
        }
    }

    for axis in 0..3 {
        let a = 255.0 * srgb(left[axis]) - 0.5;
        let b = 255.0 * srgb(right[axis]) - 0.5;
        let (mut a, mut b) = if a < b {
            (a.floor() as i32, b.ceil() as i32)
        } else {
            (a.ceil() as i32, b.floor() as i32)
        };
        while (b - a).abs() > 1 {
            let plane = (a + b).div_euclid(2);
            let coordinate = linearize((f64::from(plane) + 0.5) / 255.0);
            let fraction = (coordinate - left[axis]) / (right[axis] - left[axis]);
            let middle = array::from_fn(|i| left[i] + (right[i] - left[i]) * fraction);
            let middle_hue = hue(middle);
            if cyclic_order(left_hue, target, middle_hue) {
                right = middle;
                b = plane;
            } else {
                left = middle;
                left_hue = middle_hue;
                a = plane;
            }
        }
    }
    array::from_fn(|axis| (left[axis] + right[axis]) * 0.5)
}
