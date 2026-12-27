use half::f16;
use moxcms::{ColorProfile, Layout, TransformOptions};
use std::sync::Arc;

use crate::pixels::try_vec_zeroed;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ColorModel {
    Rgb,
    Gray,
    Cmyk,
    Lab,
    Xyz,
    YCbCr,
    Alpha,
}

#[derive(Clone)]
pub enum ColorMap {
    Alpha,
    SrgbDirect,
    GrayDirect,
    CmykFallback,
    Icc(Arc<moxcms::Transform8BitExecutor>),
}

pub fn unit_float_to_u8(value: f32) -> u8 {
    if !value.is_finite() {
        return 0;
    }
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

pub fn linear_to_srgb(v: f32) -> f32 {
    if !v.is_finite() || v <= 0.0 {
        return 0.0;
    }
    if v >= 1.0 {
        return 1.0;
    }
    if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

pub fn linear_to_srgb_u8(value: f32) -> u8 {
    unit_float_to_u8(linear_to_srgb(value))
}

pub fn srgb_u8_from_u8(value: u8, linear: bool) -> u8 {
    if linear {
        linear_to_srgb_u8(f32::from(value) / 255.0)
    } else {
        value
    }
}

pub fn srgb_u8_from_u16(value: u16, linear: bool) -> u8 {
    if linear {
        linear_to_srgb_u8(f32::from(value) / 65535.0)
    } else {
        (value >> 8) as u8
    }
}

pub fn srgb_u8_from_u32(value: u32, linear: bool) -> u8 {
    if linear {
        linear_to_srgb_u8((value as f64 / u32::MAX as f64) as f32)
    } else {
        (value >> 24) as u8
    }
}

pub fn srgb_u8_from_f16(value: f16, linear: bool) -> u8 {
    let f = value.to_f32();
    if linear {
        linear_to_srgb_u8(f)
    } else {
        unit_float_to_u8(f)
    }
}

pub fn srgb_u8_from_f32(value: f32, linear: bool) -> u8 {
    if linear {
        linear_to_srgb_u8(value)
    } else {
        unit_float_to_u8(value)
    }
}

pub fn bgra_to_rgba(src: &[u8], dst: &mut [u8]) {
    for (s, d) in src
        .as_chunks::<4>()
        .0
        .iter()
        .zip(dst.as_chunks_mut::<4>().0)
    {
        *d = [s[2], s[1], s[0], s[3]];
    }
}

pub fn bgra_to_rgba_in_place(buf: &mut [u8]) {
    for p in buf.as_chunks_mut::<4>().0 {
        p.swap(0, 2);
    }
}

pub fn cmyk_to_rgb_u8(c: u8, m: u8, y: u8, k: u8) -> [u8; 3] {
    let k_inv = 255u32 - u32::from(k);
    let r = ((255 - u32::from(c)) * k_inv + 127) / 255;
    let g = ((255 - u32::from(m)) * k_inv + 127) / 255;
    let b = ((255 - u32::from(y)) * k_inv + 127) / 255;
    [r as u8, g as u8, b as u8]
}

pub fn apply_mask_alpha(rgba: &mut [u8], mask_alpha: &[u8]) {
    for (px, &m) in rgba
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(mask_alpha.iter())
    {
        px[3] = ((u16::from(px[3]) * u16::from(m) + 127) / 255) as u8;
    }
}

pub fn is_identity_rgba8(transform: &Arc<moxcms::Transform8BitExecutor>) -> bool {
    const STEPS: [u8; 9] = [0, 32, 64, 96, 128, 160, 192, 224, 255];
    let mut input = Vec::with_capacity((9 * 9 * 9 + 256) * 4);
    for r in STEPS {
        for g in STEPS {
            for b in STEPS {
                input.extend_from_slice(&[r, g, b, 255]);
            }
        }
    }
    for v in 0..=255u8 {
        input.extend_from_slice(&[v, v, v, 255]);
    }
    let mut output = vec![0u8; input.len()];
    transform.transform(&input, &mut output).is_ok() && output == input
}

/// Build a color transform to 8-bit sRGB RGBA.
/// When `allow_fallback` is true, Grayscale and CMYK without an embedded ICC profile
/// fall back to direct gray expansion or standard subtractive CMYK conversion.
pub fn color_transform(
    model: ColorModel,
    profile: Option<&[u8]>,
    profile_name: Option<&str>,
    allow_fallback: bool,
) -> Result<ColorMap, String> {
    if model == ColorModel::Alpha {
        return Ok(ColorMap::Alpha);
    }
    if let Some(profile) = profile {
        let source_profile = ColorProfile::new_from_slice(profile)
            .map_err(|error| format!("could not parse embedded ICC profile: {error:?}"))?;
        let destination_profile = ColorProfile::new_srgb();
        let layout = match model {
            ColorModel::Gray => Layout::GrayAlpha,
            ColorModel::Cmyk => Layout::Cmyka,
            _ => Layout::Rgba,
        };
        let transform = source_profile
            .create_transform_8bit(
                layout,
                &destination_profile,
                Layout::Rgba,
                TransformOptions::default(),
            )
            .map_err(|error| format!("could not create ICC transform: {error:?}"))?;
        if model == ColorModel::Rgb && is_identity_rgba8(&transform) {
            return Ok(ColorMap::SrgbDirect);
        }
        return Ok(ColorMap::Icc(transform));
    }
    match model {
        ColorModel::Rgb
            if allow_fallback
                || profile_name.is_none_or(|name| {
                    name.is_empty() || name.to_ascii_lowercase().contains("srgb")
                }) =>
        {
            Ok(ColorMap::SrgbDirect)
        }
        ColorModel::Gray if allow_fallback => Ok(ColorMap::GrayDirect),
        ColorModel::Cmyk if allow_fallback => Ok(ColorMap::CmykFallback),
        _ => Err(format!("{model:?} pixels require an embedded ICC profile")),
    }
}

pub fn convert_to_rgba(map: &ColorMap, src: &[u8], dst_rgba: &mut [u8]) -> Result<(), String> {
    match map {
        ColorMap::Icc(transform) => transform
            .transform(src, dst_rgba)
            .map_err(|e| format!("ICC transform failed: {e:?}")),
        ColorMap::SrgbDirect => {
            dst_rgba.copy_from_slice(src);
            Ok(())
        }
        ColorMap::GrayDirect => {
            for (s, d) in src
                .as_chunks::<2>()
                .0
                .iter()
                .zip(dst_rgba.as_chunks_mut::<4>().0)
            {
                *d = [s[0], s[0], s[0], s[1]];
            }
            Ok(())
        }
        ColorMap::CmykFallback => {
            for (s, d) in src
                .as_chunks::<5>()
                .0
                .iter()
                .zip(dst_rgba.as_chunks_mut::<4>().0)
            {
                let [r, g, b] = cmyk_to_rgb_u8(s[0], s[1], s[2], s[3]);
                *d = [r, g, b, s[4]];
            }
            Ok(())
        }
        ColorMap::Alpha => {
            for (&gray, pixel) in src.iter().zip(dst_rgba.as_chunks_mut::<4>().0) {
                *pixel = [gray, gray, gray, u8::MAX];
            }
            Ok(())
        }
    }
}

/// Convert an owned RGBA8 buffer using `map`, avoiding allocation when `map` is `SrgbDirect`.
pub fn convert_rgba_owned(map: &ColorMap, rgba: Vec<u8>) -> Result<Vec<u8>, String> {
    if matches!(map, ColorMap::SrgbDirect) {
        return Ok(rgba);
    }
    let mut converted = try_vec_zeroed(rgba.len())?;
    convert_to_rgba(map, &rgba, &mut converted)?;
    Ok(converted)
}

/// Populate an RGBA8 buffer and apply `color_map`, avoiding an extra buffer when `SrgbDirect`.
pub fn fill_and_convert_rgba(
    color_map: &ColorMap,
    rgba: &mut [u8],
    fill: impl FnOnce(&mut [u8]),
) -> Result<(), String> {
    if matches!(color_map, ColorMap::SrgbDirect) {
        fill(rgba);
        return Ok(());
    }
    let mut src = try_vec_zeroed(rgba.len())?;
    fill(&mut src);
    convert_to_rgba(color_map, &src, rgba)
}
