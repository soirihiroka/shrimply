// SPDX-License-Identifier: LGPL-2.0-or-later
//! GTK/Pango-compatible picker color syntax, independent of a native toolkit.
//! Adapted from GTK 4.22.5 gdkrgba.c/gdkhsla.c and Pango 1.58.0 pango-color.c.
//! Copyright and original licensing notices are retained in css/NOTICE and css/LICENSE.
use std::sync::LazyLock;

use crate::Color;

mod names {
    include!(concat!(env!("OUT_DIR"), "/css_names.rs"));
}

/// Named colors supported by the picker parser.
pub fn css_color_names() -> impl Iterator<Item = &'static str> {
    static GENERATED: LazyLock<Box<[String]>> = LazyLock::new(|| {
        let shades = names::SHADES
            .iter()
            .flat_map(|(base, _)| (1..=4).map(move |shade| format!("{base}{shade}")));
        let grays = ["gray", "grey"]
            .into_iter()
            .flat_map(|prefix| (0..=100).map(move |level| format!("{prefix}{level}")));
        shades.chain(grays).collect()
    });
    names::SINGLES
        .iter()
        .map(|(name, _)| *name)
        .chain(std::iter::once("transparent"))
        .chain(names::SHADES.iter().map(|(name, _)| *name))
        .chain(GENERATED.iter().map(String::as_str))
}

fn lookup_named(name: &str) -> Option<Color<u8>> {
    if name == "transparent" {
        return Some(Color::TRANSPARENT);
    }
    if let Ok(index) = names::SINGLES.binary_search_by_key(&name, |(entry, _)| *entry) {
        return Some(Color::from_rgb_u32(names::SINGLES[index].1));
    }
    let (base, shade) = match name.as_bytes().last() {
        Some(digit @ b'1'..=b'4') => (&name[..name.len() - 1], usize::from(digit - b'0')),
        _ => (name, 0),
    };
    if let Ok(index) = names::SHADES.binary_search_by_key(&base, |(entry, _)| *entry) {
        return Some(Color::from_rgb_u32(names::SHADES[index].1[shade]));
    }
    let rest = name
        .strip_prefix("gray")
        .or_else(|| name.strip_prefix("grey"))?;
    if !rest.bytes().all(|byte| byte.is_ascii_digit()) || (rest.len() > 1 && rest.starts_with('0'))
    {
        return None;
    }
    let level = rest.parse::<u8>().ok().filter(|&level| level <= 100)?;
    let channel = (f64::from(level) * 2.55 + 0.5) as u8;
    Some(Color::from_rgb(channel, channel, channel))
}

/// Parse the same color strings as the GTK picker, including legacy wide hex channels.
pub fn parse_css_color(value: &str) -> Option<Color<u8>> {
    let value = value.trim();
    if let Some(hex) = value.strip_prefix('#') {
        let (digits, channels) = match hex.len() {
            3 | 6 | 9 | 12 => (hex.len() / 3, 3),
            4 | 8 | 16 => (hex.len() / 4, 4),
            _ => return None,
        };
        if !hex.bytes().all(|digit| digit.is_ascii_hexdigit()) {
            return None;
        }
        let mut rgba = [1.0; 4];
        for (channel, chunk) in rgba
            .iter_mut()
            .zip(hex.as_bytes().chunks(digits))
            .take(channels)
        {
            let mut value = u32::from_str_radix(std::str::from_utf8(chunk).ok()?, 16).ok()?;
            let mut bits = digits * 4;
            value <<= 16 - bits;
            while bits < 16 {
                value |= value >> bits;
                bits *= 2;
            }
            *channel = value as f32 / u16::MAX as f32;
        }
        return Some(Color::from_srgba(rgba));
    }
    let Some(function) = ["rgba", "rgb", "hsla", "hsl"]
        .into_iter()
        .find(|name| value.starts_with(name))
    else {
        let name: Vec<u8> = value
            .bytes()
            .filter(|&byte| byte != b' ')
            .map(|byte| byte.to_ascii_lowercase())
            .collect();
        return lookup_named(std::str::from_utf8(&name).ok()?);
    };
    let body = value
        .strip_prefix(function)?
        .trim_start_matches(' ')
        .strip_prefix('(')?
        .strip_suffix(')')?;
    let is_hsl = function.starts_with('h');
    let values: Vec<_> = body.split(',').collect();
    if values.len() != 3 + usize::from(function.ends_with('a')) {
        return None;
    }
    let mut rgba = [1.0_f64; 4];
    for (index, token) in values.into_iter().enumerate() {
        let token = token.trim_end_matches(' ');
        let percent = token.ends_with('%');
        if index == 3 && percent {
            return None;
        }
        let token = if percent {
            token.strip_suffix('%')?.trim_end_matches(' ')
        } else {
            token
        };
        let parsed = number(token)?;
        let normalized = match (index, percent, is_hsl) {
            (3, _, _) => parsed,
            (_, true, _) => parsed / 100.0,
            (0, false, true) => parsed.rem_euclid(360.0) / 360.0,
            (_, false, true) => parsed / 100.0,
            (_, false, false) => parsed / f64::from(u8::MAX),
        };
        rgba[index] = normalized.clamp(0.0, 1.0);
    }
    let rgba = if is_hsl {
        hsla([
            (rgba[0] * 360.0) as f32,
            rgba[1] as f32,
            rgba[2] as f32,
            rgba[3] as f32,
        ])
    } else {
        rgba.map(|channel| channel as f32)
    };
    Some(Color::from_srgba(rgba))
}

// g_ascii_strtod accepts decimal exponents and C hexadecimal floats, but rejects ERANGE.
fn number(token: &str) -> Option<f64> {
    let token = token.trim_start_matches([' ', '\t', '\r', '\n', '\x0b', '\x0c']);
    if token.is_empty() || token.ends_with(char::is_whitespace) {
        return None;
    }
    let unsigned = token.strip_prefix(['+', '-']).unwrap_or(token);
    let sign = if token.starts_with('-') { -1.0 } else { 1.0 };
    let nonzero;
    let value = if let Some(hex) = unsigned
        .strip_prefix("0x")
        .or_else(|| unsigned.strip_prefix("0X"))
    {
        let (mantissa, exponent) = hex
            .split_once(['p', 'P'])
            .map_or(Some((hex, 0)), |(m, e)| Some((m, e.parse::<i32>().ok()?)))?;
        let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
        if whole.is_empty() && fraction.is_empty() {
            return None;
        }
        nonzero = whole
            .bytes()
            .chain(fraction.bytes())
            .any(|byte| byte != b'0');
        let mut value = 0.0;
        for digit in whole.chars() {
            value = value * 16.0 + digit.to_digit(16)? as f64;
        }
        let mut scale = 1.0 / 16.0;
        for digit in fraction.chars() {
            value += digit.to_digit(16)? as f64 * scale;
            scale /= 16.0;
        }
        if value == 0.0 {
            value * sign
        } else {
            value * 2.0_f64.powi(exponent) * sign
        }
    } else {
        nonzero = unsigned
            .split(['e', 'E'])
            .next()?
            .bytes()
            .any(|byte| matches!(byte, b'1'..=b'9'));
        token.parse::<f64>().ok()?
    };
    (value.is_finite() && !value.is_subnormal() && !(value == 0.0 && nonzero)).then_some(value)
}

// Preserve GDK's single-precision HSL conversion before rounding picker channels to bytes.
fn hsla([hue, saturation, lightness, alpha]: [f32; 4]) -> [f32; 4] {
    if saturation == 0.0 {
        return [lightness, lightness, lightness, alpha];
    }
    let m2 = if lightness <= 0.5 {
        lightness * (1.0 + saturation)
    } else {
        lightness + saturation - lightness * saturation
    };
    let m1 = 2.0 * lightness - m2;
    let channel = |offset: f32| {
        let hue = (hue + offset).rem_euclid(360.0);
        if hue < 60.0 {
            m1 + (m2 - m1) * hue / 60.0
        } else if hue < 180.0 {
            m2
        } else if hue < 240.0 {
            m1 + (m2 - m1) * (240.0 - hue) / 60.0
        } else {
            m1
        }
    };
    [channel(120.0), channel(0.0), channel(-120.0), alpha]
}
