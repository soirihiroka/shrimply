// SPDX-License-Identifier: LGPL-3.0-or-later

//! Blackmagic RAW frame header, tile layout, and quantization table parsing.

/// Macroblock coding mode for a BRAW frame.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CodingMode {
    /// Single-stream 16x8 Bayer macroblocks (v1/v2).
    BayerSingle,
    /// Multi-stream 16x8 Bayer macroblocks (v3+).
    BayerMulti,
    /// Multi-stream 24x12 12K macroblocks (v3+).
    Rgbw12k,
    /// Multi-stream 24x6 macroblocks (v3+).
    Rgbw24x6,
}

impl CodingMode {
    pub const fn mb_size(self) -> (u32, u32) {
        match self {
            Self::BayerSingle | Self::BayerMulti => (16, 8),
            Self::Rgbw12k => (24, 12),
            Self::Rgbw24x6 => (24, 6),
        }
    }

    pub const fn luma_block_len(self) -> usize {
        match self {
            Self::BayerSingle | Self::BayerMulti => 64,
            Self::Rgbw12k | Self::Rgbw24x6 => 144,
        }
    }

    pub const fn chroma_block_len(self) -> usize {
        match self {
            Self::BayerSingle | Self::BayerMulti => 32,
            Self::Rgbw12k | Self::Rgbw24x6 => 72,
        }
    }
}

/// Parsed BRAW frame header.
#[derive(Clone, Debug)]
pub struct FrameHeader {
    pub version: u8,
    pub mode: CodingMode,
    pub num_streams: usize,
    pub width: u32,
    pub height: u32,
    pub tile_height: u32,
    pub tiles_x: usize,
    pub tiles_y: usize,
    pub flags: u16,
    pub deblock_weights: [[i8; 2]; 4],
    pub tile_widths: Vec<u32>,
    /// Tile stream byte offsets relative to the start of the `braw` payload.
    /// For `BayerSingle`, indexed as `tx * tiles_y + ty`.
    /// For multi-stream modes, 4 offsets per tile entry.
    pub tile_offsets: Vec<u32>,
    pub payload_size: usize,
    /// Fixed-point (`* 65536`) dequantization factors for Luma coefficients.
    pub q_luma: Vec<i32>,
    /// Fixed-point (`* 65536`) dequantization factors for Chroma coefficients.
    pub q_chroma: Vec<i32>,
}

impl FrameHeader {
    /// Parse a BRAW frame header starting at the `b"braw"` magic.
    pub fn parse(payload: &[u8]) -> Result<Self, &'static str> {
        if payload.len() < 0x1080 || &payload[0..4] != b"braw" {
            return Err("Invalid BRAW frame header");
        }
        let payload_size =
            u32::from_be_bytes([payload[4], payload[5], payload[6], payload[7]]) as usize;
        if payload_size > payload.len() || payload_size < 0x1080 {
            return Err("Truncated BRAW frame payload");
        }
        let version = payload[0x08];
        if version == 0 || version > 5 {
            return Err("Unsupported BRAW frame version");
        }
        let q_param = u32::from(payload[0x09]);
        let luma_scale = (q_param + 4) as f32 / 32.0;
        let chroma_scale = ((q_param + 5) / 2).max(4) as f32 / 32.0;
        let tiles_x = usize::from(payload[0x0a]);
        let tiles_y = usize::from(payload[0x0b]);
        let width = u32::from(u16::from_be_bytes([payload[0x0c], payload[0x0d]]));
        let height = u32::from(u16::from_be_bytes([payload[0x0e], payload[0x0f]]));
        let tile_height = u32::from(u16::from_be_bytes([payload[0x10], payload[0x11]]));
        let flags = u16::from_be_bytes([payload[0x12], payload[0x13]]);

        if tiles_x == 0
            || tiles_x > 32
            || tiles_y == 0
            || width == 0
            || height == 0
            || tile_height == 0
        {
            return Err("Invalid BRAW frame dimensions or tile grid");
        }

        let stream_reduction = usize::from((flags >> 8) & 3);
        let (mode, num_streams) = if version <= 2 {
            (CodingMode::BayerSingle, 1)
        } else {
            let streams = 4 - stream_reduction;
            let mode = match (flags >> 3) & 3 {
                0 => CodingMode::BayerMulti,
                1 => CodingMode::Rgbw12k,
                2 => CodingMode::Rgbw24x6,
                _ => return Err("Unsupported BRAW coding mode"),
            };
            (mode, streams)
        };

        let (mb_w, mb_h) = mode.mb_size();
        if width % mb_w != 0 || height % mb_h != 0 || tile_height % mb_h != 0 {
            return Err("BRAW dimensions are not aligned to macroblock grid");
        }

        let tile_count = tiles_x.checked_mul(tiles_y).ok_or("Tile grid overflow")?;
        let offset_count = if mode == CodingMode::BayerSingle {
            tile_count
        } else {
            tile_count
                .checked_mul(4)
                .ok_or("Tile offset count overflow")?
        };
        if offset_count > 1024 {
            return Err("BRAW tile offset table exceeds header capacity");
        }

        let mut deblock_weights = [[0_i8; 2]; 4];
        for i in 0..4 {
            let mut wx = u32::from(payload[0x14 + i * 2]);
            let mut wy = u32::from(payload[0x14 + i * 2 + 1]);
            let sum = wy + 2 * wx;
            if sum > 0 && sum < 16 {
                let shift = 4_u32.saturating_sub(sum.trailing_zeros());
                wx <<= shift;
                wy <<= shift;
            }
            deblock_weights[i] = [wx as i8, wy as i8];
        }

        let mut tile_widths = Vec::with_capacity(tiles_x);
        let mut width_sum = 0_u32;
        for i in 0..tiles_x {
            let o = 0x40 + i * 2;
            let tw = u32::from(u16::from_be_bytes([payload[o], payload[o + 1]]));
            if tw == 0 || tw % mb_w != 0 {
                return Err("Invalid BRAW tile width");
            }
            width_sum = width_sum.saturating_add(tw);
            tile_widths.push(tw);
        }
        if width_sum != width {
            return Err("BRAW tile widths do not sum to frame width");
        }

        let mut tile_offsets = Vec::with_capacity(offset_count);
        for i in 0..offset_count {
            let o = 0x80 + i * 4;
            let off =
                u32::from_be_bytes([payload[o], payload[o + 1], payload[o + 2], payload[o + 3]]);
            if (off as usize) > payload_size {
                return Err("BRAW tile offset out of bounds");
            }
            tile_offsets.push(off);
        }

        let (dc_cap_luma, dc_cap_chroma) = if version == 1 {
            (0xffff_u16, 0x0100_u16)
        } else {
            (
                u16::from_be_bytes([payload[0x20], payload[0x21]]),
                u16::from_be_bytes([payload[0x22], payload[0x23]]),
            )
        };
        let clamp_low_ac = (flags & 0x0800) != 0;

        let (raw_luma, raw_chroma): (Vec<u16>, Vec<u16>) = if mode == CodingMode::BayerSingle {
            if payload.len() < 0x1140 {
                return Err("Truncated BRAW inline quantization tables");
            }
            let luma = (0..64)
                .map(|i| {
                    let o = 0x1080 + i * 2;
                    u16::from_be_bytes([payload[o], payload[o + 1]])
                })
                .collect();
            let chroma = (0..32)
                .map(|i| {
                    let o = 0x1100 + i * 2;
                    u16::from_be_bytes([payload[o], payload[o + 1]])
                })
                .collect();
            (luma, chroma)
        } else {
            let selector = payload[0x24];
            let luma_idx = usize::from(selector & 7).saturating_sub(1).min(3);
            let chroma_idx = usize::from((selector >> 4) & 7).saturating_sub(1).min(3);
            match mode {
                CodingMode::BayerMulti => {
                    (LUMA_8X8[luma_idx].to_vec(), CHROMA_4X8[chroma_idx].to_vec())
                }
                CodingMode::Rgbw12k | CodingMode::Rgbw24x6 => (
                    LUMA_12X12[luma_idx].to_vec(),
                    CHROMA_6X12[chroma_idx].to_vec(),
                ),
                CodingMode::BayerSingle => unreachable!(),
            }
        };

        let (luma_cols, luma_rows, chroma_cols, chroma_rows) = match mode {
            CodingMode::BayerSingle | CodingMode::BayerMulti => (8, 8, 8, 4),
            CodingMode::Rgbw12k | CodingMode::Rgbw24x6 => (12, 12, 12, 6),
        };
        let q_luma = build_fixed_quant(
            &raw_luma,
            luma_cols,
            luma_rows,
            luma_scale,
            dc_cap_luma,
            clamp_low_ac,
        );
        let q_chroma = build_fixed_quant(
            &raw_chroma,
            chroma_cols,
            chroma_rows,
            chroma_scale,
            dc_cap_chroma,
            false,
        );

        Ok(Self {
            version,
            mode,
            num_streams,
            width,
            height,
            tile_height,
            tiles_x,
            tiles_y,
            flags,
            deblock_weights,
            tile_widths,
            tile_offsets,
            payload_size,
            q_luma,
            q_chroma,
        })
    }

    pub fn mb_cols(&self) -> usize {
        (self.width / self.mode.mb_size().0) as usize
    }

    pub fn mb_rows(&self) -> usize {
        (self.height / self.mode.mb_size().1) as usize
    }
}

/// Scale and transpose a row-major (`rows x cols`) quantization matrix into the
/// column-major (`u * rows + v`) fixed-point (`* 65536`) layout used during entropy decoding.
fn build_fixed_quant(
    raw: &[u16],
    cols: usize,
    rows: usize,
    scale: f32,
    cap_raw: u16,
    clamp_low_ac: bool,
) -> Vec<i32> {
    let cap = f32::from(cap_raw) * 0.03125;
    let mut out = vec![0_i32; cols * rows];
    for v in 0..rows {
        for u in 0..cols {
            let mut val = f32::from(raw[v * cols + u]) * scale;
            if (u == 0 && v == 0) || (clamp_low_ac && u + v == 1) {
                val = val.min(cap);
            }
            out[u * rows + v] = (val * 65536.0) as i32;
        }
    }
    out
}

const LUMA_8X8: [[u16; 64]; 4] = [
    [
        33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33,
        33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33,
        33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33,
    ],
    [
        38, 34, 33, 46, 64, 64, 64, 64, 38, 38, 42, 52, 64, 64, 64, 64, 42, 40, 46, 64, 64, 64, 64,
        84, 42, 48, 62, 64, 64, 64, 84, 84, 50, 62, 64, 64, 64, 84, 84, 84, 64, 64, 64, 64, 84, 84,
        84, 84, 64, 64, 64, 84, 84, 84, 84, 84, 64, 64, 84, 84, 84, 84, 84, 84,
    ],
    [
        50, 45, 41, 66, 98, 98, 98, 98, 50, 50, 57, 78, 98, 98, 98, 98, 57, 53, 66, 98, 98, 98, 98,
        132, 57, 70, 91, 98, 98, 98, 132, 132, 73, 91, 98, 98, 98, 132, 132, 132, 98, 98, 98, 98,
        132, 132, 132, 132, 98, 98, 98, 132, 132, 132, 132, 132, 98, 98, 132, 132, 132, 132, 132,
        132,
    ],
    [
        80, 72, 66, 106, 158, 158, 158, 158, 80, 80, 92, 126, 158, 158, 158, 158, 92, 86, 106, 158,
        158, 158, 158, 212, 92, 112, 146, 158, 158, 158, 212, 212, 118, 146, 158, 158, 158, 212,
        212, 212, 158, 158, 158, 158, 212, 212, 212, 212, 158, 158, 158, 212, 212, 212, 212, 212,
        158, 158, 212, 212, 212, 212, 212, 212,
    ],
];

const CHROMA_4X8: [[u16; 32]; 4] = [
    [
        33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33,
        33, 33, 33, 33, 33, 33, 33, 33, 33,
    ],
    [
        36, 33, 36, 44, 50, 68, 80, 80, 36, 36, 38, 50, 70, 80, 80, 80, 38, 38, 52, 72, 80, 80, 80,
        80, 44, 54, 74, 80, 80, 80, 80, 80,
    ],
    [
        45, 47, 55, 65, 77, 102, 125, 125, 50, 52, 60, 80, 105, 125, 125, 125, 55, 47, 65, 107,
        125, 125, 125, 125, 70, 67, 112, 125, 125, 125, 125, 125,
    ],
    [
        72, 76, 88, 104, 124, 164, 200, 200, 80, 84, 96, 128, 168, 200, 200, 200, 88, 76, 104, 172,
        200, 200, 200, 200, 112, 108, 180, 200, 200, 200, 200, 200,
    ],
];

const LUMA_12X12: [[u16; 144]; 4] = [
    [50; 144],
    [
        57, 53, 50, 50, 62, 77, 96, 96, 96, 96, 96, 96, 57, 56, 56, 59, 69, 81, 96, 96, 96, 96, 96,
        96, 59, 57, 60, 65, 77, 87, 96, 96, 96, 96, 102, 105, 63, 60, 63, 69, 87, 96, 96, 96, 96,
        96, 116, 126, 63, 66, 74, 84, 92, 96, 96, 96, 102, 116, 122, 126, 66, 74, 83, 93, 95, 96,
        96, 102, 113, 126, 126, 126, 75, 87, 93, 96, 96, 96, 96, 116, 126, 126, 126, 126, 89, 93,
        95, 96, 96, 102, 116, 122, 126, 126, 126, 126, 96, 96, 96, 96, 102, 113, 126, 126, 126,
        126, 126, 126, 96, 96, 96, 96, 116, 126, 126, 126, 126, 126, 126, 126, 96, 96, 102, 116,
        122, 126, 126, 126, 126, 126, 126, 126, 96, 96, 105, 126, 126, 126, 126, 126, 126, 126,
        126, 126,
    ],
    [
        75, 70, 65, 62, 77, 108, 145, 148, 148, 148, 148, 148, 75, 72, 72, 77, 92, 117, 146, 148,
        148, 148, 148, 148, 77, 76, 77, 88, 110, 131, 147, 148, 148, 148, 148, 157, 86, 80, 81, 95,
        128, 147, 147, 148, 148, 148, 156, 197, 86, 87, 97, 117, 140, 148, 148, 148, 148, 170, 182,
        198, 87, 101, 118, 138, 146, 148, 148, 148, 153, 192, 198, 198, 105, 123, 138, 147, 147,
        148, 148, 165, 195, 198, 198, 198, 131, 141, 146, 147, 148, 148, 167, 186, 198, 198, 198,
        198, 148, 148, 148, 148, 148, 153, 195, 198, 198, 198, 198, 198, 148, 148, 148, 148, 167,
        191, 198, 198, 198, 198, 198, 198, 148, 148, 150, 156, 185, 198, 198, 198, 198, 198, 198,
        198, 148, 148, 157, 197, 198, 198, 198, 198, 198, 198, 198, 198,
    ],
    [
        120, 112, 104, 100, 124, 174, 232, 238, 238, 238, 238, 238, 120, 116, 116, 124, 148, 188,
        234, 238, 238, 238, 238, 238, 124, 122, 124, 142, 176, 210, 236, 238, 238, 238, 238, 252,
        138, 128, 130, 152, 206, 236, 236, 238, 238, 238, 250, 316, 138, 140, 156, 188, 224, 238,
        238, 238, 238, 272, 292, 318, 140, 162, 190, 222, 234, 238, 238, 238, 246, 308, 318, 318,
        168, 198, 222, 236, 236, 238, 238, 264, 312, 318, 318, 318, 210, 226, 234, 236, 238, 238,
        268, 298, 318, 318, 318, 318, 238, 238, 238, 238, 238, 246, 312, 318, 318, 318, 318, 318,
        238, 238, 238, 238, 268, 306, 318, 318, 318, 318, 318, 318, 238, 238, 240, 250, 296, 318,
        318, 318, 318, 318, 318, 318, 238, 238, 252, 316, 318, 318, 318, 318, 318, 318, 318, 318,
    ],
];

const CHROMA_6X12: [[u16; 72]; 4] = [
    [50; 72],
    [
        54, 51, 51, 54, 62, 69, 75, 92, 108, 120, 120, 120, 54, 53, 53, 56, 66, 80, 95, 107, 116,
        120, 120, 120, 54, 54, 57, 63, 78, 93, 110, 116, 120, 120, 120, 120, 57, 57, 63, 78, 98,
        111, 120, 120, 120, 120, 120, 120, 63, 69, 81, 99, 110, 117, 120, 120, 120, 120, 120, 120,
        66, 75, 90, 111, 117, 120, 120, 120, 120, 120, 120, 120,
    ],
    [
        67, 68, 73, 81, 90, 100, 112, 131, 157, 183, 187, 187, 72, 75, 80, 86, 97, 115, 136, 162,
        181, 186, 187, 187, 76, 76, 80, 90, 108, 133, 160, 178, 187, 187, 187, 187, 80, 72, 75, 92,
        126, 161, 183, 186, 187, 187, 187, 187, 88, 77, 81, 110, 150, 177, 187, 187, 187, 187, 187,
        187, 105, 101, 112, 165, 182, 187, 187, 187, 187, 187, 187, 187,
    ],
    [
        108, 110, 118, 130, 144, 160, 180, 210, 252, 294, 300, 300, 116, 120, 128, 138, 156, 184,
        218, 260, 290, 298, 300, 300, 122, 122, 128, 144, 174, 214, 256, 286, 300, 300, 300, 300,
        128, 116, 120, 148, 202, 258, 294, 298, 300, 300, 300, 300, 142, 124, 130, 176, 240, 284,
        300, 300, 300, 300, 300, 300, 168, 162, 180, 264, 292, 300, 300, 300, 300, 300, 300, 300,
    ],
];
