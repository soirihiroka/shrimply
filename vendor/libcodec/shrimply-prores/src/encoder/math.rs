// SPDX-License-Identifier: LGPL-3.0-or-later

use std::f32::consts::{FRAC_1_SQRT_2, PI, SQRT_2};
use wide::{f32x8, i16x8, i32x8, u16x8};

pub(super) type Block = [f32x8; 8];
pub(super) type Levels = [i16x8; 8];

// Arai, Agui and Nakajima scaled 8-point DCT. Fold both normalization
// factors and the 10-to-12-bit conversion into the quantizer.
pub(super) fn weights(matrix: &[u8; 64]) -> Block {
    let mut scale = [1.0; 8];
    for (k, s) in scale.iter_mut().enumerate().skip(1) {
        *s = SQRT_2 * (k as f32 * PI / 16.0).cos();
    }
    std::array::from_fn(|y| {
        f32x8::from_array(std::array::from_fn(|x| {
            0.5 / (scale[y] * scale[x] * f32::from(matrix[y * 8 + x]))
        }))
    })
}

#[inline]
fn dct([a, b, c, d, e, f, g, h]: Block) -> Block {
    let (s0, s1, s2, s3) = (a + h, b + g, c + f, d + e);
    let (d0, d1, d2, d3) = (a - h, b - g, c - f, d - e);
    let (u, v) = (s0 + s3, s1 + s2);
    let z = (s0 - s3 + (s1 - s2)) * FRAC_1_SQRT_2;
    let (p, q, r) = (d3 + d2, d2 + d1, d1 + d0);
    let t = (p - r) * 0.382_683_43;
    let left = p * 0.541_196_1 + t;
    let right = r * 1.306_563 + t;
    let mid = q * FRAC_1_SQRT_2;
    [
        u + v,
        d0 + mid + right,
        s0 - s3 + z,
        d0 - mid - left,
        u - v,
        d0 - mid + left,
        s0 - s3 - z,
        d0 + mid - right,
    ]
}

#[inline]
pub(super) fn transform(rows: [u16x8; 8], weights: &Block) -> Levels {
    let columns = u16x8::transpose(rows).map(|v| i32x8::from_u16x8(v).round_float() - 512.0);
    let result = dct(f32x8::transpose(dct(columns)));
    std::array::from_fn(|i| i16x8::from_i32x8_saturate((result[i] * weights[i]).fast_round_int()))
}

// Approximate the bitrate response to quantization with a power law.
pub(super) fn quantizer(q: u8, bytes: usize, budget: usize) -> u8 {
    let ratio = bytes as f32 / budget as f32;
    (f32::from(q) * ratio.powi(4)).round() as u8
}
