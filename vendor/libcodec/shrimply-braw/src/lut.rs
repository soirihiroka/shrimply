// SPDX-License-Identifier: LGPL-3.0-or-later

//! Adobe `.cube` 1D and 3D LUT parsing and tetrahedral evaluation.

/// Maximum supported 3D LUT grid dimension per axis (65³ = 274,625 entries).
pub const MAX_LUT_3D_SIZE: u32 = 65;

/// Parsed Adobe `.cube` color lookup table.
#[derive(Clone, Debug, PartialEq)]
pub struct CubeLut {
    pub title: Option<String>,
    pub size: u32,
    pub is_3d: bool,
    pub domain_min: [f32; 3],
    pub domain_max: [f32; 3],
    /// RGB triplets in `.cube` order (red varies fastest for 3D LUTs).
    pub table: Vec<[f32; 3]>,
}

impl CubeLut {
    /// Parse an Adobe `.cube` LUT from UTF-8 text.
    pub fn parse(text: &str) -> Result<Self, &'static str> {
        let mut title = None;
        let mut size_3d: Option<u32> = None;
        let mut size_1d: Option<u32> = None;
        let mut domain_min = [0.0_f32; 3];
        let mut domain_max = [1.0_f32; 3];
        let mut table = Vec::new();

        for raw_line in text.trim_start_matches('\u{feff}').lines() {
            let line = raw_line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            if let Some(rest) = line.strip_prefix("TITLE") {
                let value = rest.trim().trim_matches('"').trim();
                if !value.is_empty() {
                    title = Some(value.to_owned());
                }
                continue;
            }
            if let Some(rest) = line.strip_prefix("LUT_3D_SIZE") {
                let size = rest
                    .trim()
                    .parse::<u32>()
                    .map_err(|_| "Invalid LUT_3D_SIZE")?;
                if !(2..=MAX_LUT_3D_SIZE).contains(&size) {
                    return Err("LUT_3D_SIZE out of supported range");
                }
                size_3d = Some(size);
                table.reserve((size as usize).pow(3));
                continue;
            }
            if let Some(rest) = line.strip_prefix("LUT_1D_SIZE") {
                let size = rest
                    .trim()
                    .parse::<u32>()
                    .map_err(|_| "Invalid LUT_1D_SIZE")?;
                if !(2..=65536).contains(&size) {
                    return Err("LUT_1D_SIZE out of supported range");
                }
                size_1d = Some(size);
                table.reserve(size as usize);
                continue;
            }
            if let Some(rest) = line.strip_prefix("DOMAIN_MIN") {
                domain_min = parse_rgb(rest)?;
                continue;
            }
            if let Some(rest) = line.strip_prefix("DOMAIN_MAX") {
                domain_max = parse_rgb(rest)?;
                continue;
            }
            if let Some(rest) = line
                .strip_prefix("LUT_1D_INPUT_RANGE")
                .or_else(|| line.strip_prefix("LUT_3D_INPUT_RANGE"))
            {
                let (min, max) = rest
                    .trim()
                    .split_once(char::is_whitespace)
                    .ok_or("Invalid Cube LUT input range")?;
                let min = min
                    .parse::<f32>()
                    .map_err(|_| "Invalid Cube LUT input minimum")?;
                let max = max
                    .trim()
                    .parse::<f32>()
                    .map_err(|_| "Invalid Cube LUT input maximum")?;
                domain_min = [min; 3];
                domain_max = [max; 3];
                continue;
            }
            if line
                .chars()
                .next()
                .is_some_and(|ch| ch.is_ascii_alphabetic())
            {
                continue;
            }
            table.push(parse_rgb(line)?);
        }

        let (is_3d, size, expected) = match (size_3d, size_1d) {
            (Some(s), None) => (true, s, (s as usize).pow(3)),
            (None, Some(s)) => (false, s, s as usize),
            _ => return Err("Cube LUT must specify either LUT_3D_SIZE or LUT_1D_SIZE"),
        };

        if table.len() != expected {
            return Err("Cube LUT entry count does not match declared size");
        }
        for c in 0..3 {
            if !domain_min[c].is_finite()
                || !domain_max[c].is_finite()
                || domain_max[c] <= domain_min[c]
            {
                return Err("Invalid Cube LUT domain bounds");
            }
        }

        Ok(Self {
            title,
            size,
            is_3d,
            domain_min,
            domain_max,
            table,
        })
    }

    /// Build a 3D LUT from raw little-endian `f32` RGB triplets laid out with
    /// the blue axis varying fastest (`index = (r * N + g) * N + b`), reordering
    /// into canonical `.cube` red-fastest order (`index = (b * N + g) * N + r`).
    pub fn from_b_fastest_f32(
        size: u32,
        title: Option<String>,
        raw_le_f32: &[u8],
    ) -> Result<Self, &'static str> {
        if !(2..=MAX_LUT_3D_SIZE).contains(&size) {
            return Err("Embedded 3D LUT size out of supported range");
        }
        let n = size as usize;
        let entries = n * n * n;
        if raw_le_f32.len() != entries * 12 {
            return Err("Embedded 3D LUT byte length does not match declared size");
        }
        let mut table = vec![[0.0_f32; 3]; entries];
        for r in 0..n {
            for g in 0..n {
                for b in 0..n {
                    let src = ((r * n + g) * n + b) * 12;
                    let rv = f32::from_le_bytes([
                        raw_le_f32[src],
                        raw_le_f32[src + 1],
                        raw_le_f32[src + 2],
                        raw_le_f32[src + 3],
                    ]);
                    let gv = f32::from_le_bytes([
                        raw_le_f32[src + 4],
                        raw_le_f32[src + 5],
                        raw_le_f32[src + 6],
                        raw_le_f32[src + 7],
                    ]);
                    let bv = f32::from_le_bytes([
                        raw_le_f32[src + 8],
                        raw_le_f32[src + 9],
                        raw_le_f32[src + 10],
                        raw_le_f32[src + 11],
                    ]);
                    if !rv.is_finite() || !gv.is_finite() || !bv.is_finite() {
                        return Err("Non-finite entry in embedded 3D LUT");
                    }
                    table[(b * n + g) * n + r] = [rv, gv, bv];
                }
            }
        }
        Ok(Self {
            title,
            size,
            is_3d: true,
            domain_min: [0.0; 3],
            domain_max: [1.0; 3],
            table,
        })
    }

    /// Pack the LUT directly into native-endian RGBA32F bytes for GPU buffer uploads.
    pub fn pack_rgba32f_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.table.len() * 16);
        for &[r, g, b] in &self.table {
            out.extend_from_slice(&r.to_ne_bytes());
            out.extend_from_slice(&g.to_ne_bytes());
            out.extend_from_slice(&b.to_ne_bytes());
            out.extend_from_slice(&1.0_f32.to_ne_bytes());
        }
        out
    }
}

fn parse_rgb(text: &str) -> Result<[f32; 3], &'static str> {
    let mut parts = text.split_whitespace();
    let r = parts
        .next()
        .ok_or("Missing LUT red value")?
        .parse::<f32>()
        .map_err(|_| "Invalid LUT float")?;
    let g = parts
        .next()
        .ok_or("Missing LUT green value")?
        .parse::<f32>()
        .map_err(|_| "Invalid LUT float")?;
    let b = parts
        .next()
        .ok_or("Missing LUT blue value")?
        .parse::<f32>()
        .map_err(|_| "Invalid LUT float")?;
    if !r.is_finite() || !g.is_finite() || !b.is_finite() {
        return Err("Non-finite LUT entry");
    }
    Ok([r, g, b])
}
