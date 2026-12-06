// SPDX-License-Identifier: LGPL-3.0-or-later

//! GPU entropy lookup table and tile descriptor preparation for BRAW frames.

use crate::packet::{CodingMode, FrameHeader};
use bytemuck::{Pod, Zeroable};

pub const FRAME_TABLES_LEN: usize = 144 + 72;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct DecodeUniforms {
    /// `[mb_cols, tile_count, num_streams, 0]`
    pub grid: [u32; 4],
    /// `[luma_len, chroma_len, 0, 0]`
    pub sizes: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct TileDesc {
    pub mb_x0: u32,
    pub mb_y0: u32,
    pub mb_w: u32,
    pub mb_h: u32,
    pub s0_start: u32,
    pub s0_end: u32,
    pub s1_start: u32,
    pub s1_end: u32,
    pub s2_start: u32,
    pub s2_end: u32,
    pub s3_start: u32,
    pub s3_end: u32,
}

/// Build the packed static VLC lookup buffer (`dc[4096]`, `ac_root[1024]`, `ac_sub[...]`)
/// uploaded once to the WebGPU device. A compact 10-bit AC root table (4 KB) keeps hot
/// AC lookups resident in GPU L1 cache, with 8-bit sub-tables for 11..=18-bit codes.
pub fn build_gpu_vlc_tables() -> Vec<u32> {
    let mut out = vec![0_u32; 4096 + 1024];

    for &(bits, code, category) in DC_CODES {
        let shift = 12 - bits;
        let start = (code as usize) << shift;
        let end = start + (1_usize << shift);
        let packed = u32::from(bits) | (u32::from(category) << 8);
        for slot in &mut out[start..end] {
            *slot = packed;
        }
    }

    // Default invalid AC root entry: bits=0, run=0xff, sub=0xffff.
    for slot in &mut out[4096..4096 + 1024] {
        *slot = (0xff_u32 << 8) | (0xffff_u32 << 16);
    }

    let mut sub_map = [u16::MAX; 1024];
    let mut sub_count = 0_u16;

    for &(bits, code, run, extra) in AC_CODES {
        let run_u8 = if run < 0 { 0xff_u8 } else { run as u8 };
        if bits <= 10 {
            let shift = 10 - bits;
            let start = 4096 + ((code as usize) << shift);
            let end = start + (1_usize << shift);
            let packed = u32::from(bits) | (u32::from(run_u8) << 8) | (u32::from(extra) << 16);
            for slot in &mut out[start..end] {
                *slot = packed;
            }
        } else {
            let rem = bits - 10;
            let prefix = (code >> rem) as usize;
            let sub_idx = if sub_map[prefix] == u16::MAX {
                let idx = sub_count;
                sub_count += 1;
                sub_map[prefix] = idx;
                out.resize(out.len() + 256, 0);
                out[4096 + prefix] = u32::from(idx) << 16;
                idx
            } else {
                sub_map[prefix]
            };
            let suffix = (code & ((1_u32 << rem) - 1)) as usize;
            let shift = 8 - rem;
            let base = 4096 + 1024 + (sub_idx as usize) * 256 + (suffix << shift);
            let count = 1_usize << shift;
            let packed = u32::from(bits) | (u32::from(run_u8) << 8) | (u32::from(extra) << 16);
            for slot in &mut out[base..base + count] {
                *slot = packed;
            }
        }
    }

    out
}

/// Prepare tile descriptors, flat per-frame scan+quant tables, and decode uniforms.
pub fn prepare_tile_dispatch(
    header: &FrameHeader,
    tiles: &mut Vec<TileDesc>,
) -> (DecodeUniforms, [[u32; 2]; FRAME_TABLES_LEN]) {
    let (mb_px_w, mb_px_h) = header.mode.mb_size();
    let mb_cols = header.mb_cols() as u32;
    let luma_len = header.mode.luma_block_len();
    let chroma_len = header.mode.chroma_block_len();

    tiles.clear();
    tiles.reserve(header.tiles_x * header.tiles_y);
    let mut x_acc = 0_u32;
    for cx in 0..header.tiles_x {
        let tw = header.tile_widths[cx];
        let mb_x0 = x_acc / mb_px_w;
        let mb_w = tw / mb_px_w;
        x_acc += tw;
        for cy in 0..header.tiles_y {
            let y0 = (cy as u32) * header.tile_height;
            let th = header.tile_height.min(header.height.saturating_sub(y0));
            if th == 0 {
                continue;
            }
            let mb_y0 = y0 / mb_px_h;
            let mb_h = th / mb_px_h;

            let mut ranges = [(0_u32, 0_u32); 4];
            if header.mode == CodingMode::BayerSingle {
                let ti = cx * header.tiles_y + cy;
                let start = header.tile_offsets[ti];
                let end = header
                    .tile_offsets
                    .get(ti + 1)
                    .copied()
                    .unwrap_or(header.payload_size as u32);
                ranges[0] = (start, end.max(start));
            } else {
                let base = (cx * header.tiles_y + cy) * 4;
                for (s, slot) in ranges.iter_mut().enumerate().take(header.num_streams) {
                    let start = header.tile_offsets[base + s];
                    let end = header
                        .tile_offsets
                        .get(base + s + 1)
                        .copied()
                        .unwrap_or(header.payload_size as u32);
                    *slot = (start, end.max(start));
                }
            }

            tiles.push(TileDesc {
                mb_x0,
                mb_y0,
                mb_w,
                mb_h,
                s0_start: ranges[0].0,
                s0_end: ranges[0].1,
                s1_start: ranges[1].0,
                s1_end: ranges[1].1,
                s2_start: ranges[2].0,
                s2_end: ranges[2].1,
                s3_start: ranges[3].0,
                s3_end: ranges[3].1,
            });
        }
    }

    let (scan_y, scan_c, sw_y, sw_c): (&[u8], &[u8], &[u8], &[u8]) = match header.mode {
        CodingMode::BayerSingle => (&SCAN_Y8_V1, &SCAN_C48_V1, &SWITCH_Y8, &SWITCH_C48),
        CodingMode::BayerMulti => (&SCAN_Y8_V3, &SCAN_C48_V3, &SWITCH_Y8, &SWITCH_C48),
        CodingMode::Rgbw12k | CodingMode::Rgbw24x6 => {
            (&SCAN_Y12, &SCAN_C612, &SWITCH_Y12, &SWITCH_C612)
        }
    };

    let uniforms = DecodeUniforms {
        grid: [mb_cols, tiles.len() as u32, header.num_streams as u32, 0],
        sizes: [luma_len as u32, chroma_len as u32, 0, 0],
    };
    let mut tables = [[0_u32; 2]; FRAME_TABLES_LEN];
    for pos in 0..luma_len {
        let idx = usize::from(scan_y[pos]);
        tables[pos] = [
            header.q_luma[idx] as u32,
            u32::from(scan_y[pos]) | (u32::from(sw_y[pos]) << 8),
        ];
    }
    for pos in 0..chroma_len {
        let idx = usize::from(scan_c[pos]);
        tables[144 + pos] = [
            header.q_chroma[idx] as u32,
            u32::from(scan_c[pos]) | (u32::from(sw_c[pos]) << 8),
        ];
    }

    (uniforms, tables)
}

const DC_CODES: &[(u8, u16, u8)] = &[
    (2, 0b00, 0),
    (3, 0b010, 1),
    (3, 0b011, 2),
    (3, 0b100, 3),
    (3, 0b101, 4),
    (3, 0b110, 5),
    (5, 0b11100, 6),
    (5, 0b11101, 7),
    (5, 0b11110, 13),
    (6, 0b111110, 8),
    (12, 0b1111_1110_1101, 12),
    (12, 0b1111_1111_0100, 9),
    (12, 0b1111_1111_0101, 10),
    (12, 0b1111_1111_0111, 11),
];

const AC_CODES: &[(u8, u32, i8, u8)] = &[
    (2, 0x00000, 0, 1),
    (2, 0x00001, 0, 2),
    (3, 0x00004, 0, 3),
    (4, 0x0000a, -1, 0),
    (4, 0x0000b, 0, 4),
    (4, 0x0000c, 1, 1),
    (5, 0x0001a, 0, 5),
    (5, 0x0001b, 1, 2),
    (5, 0x0001c, 2, 1),
    (6, 0x0003a, 3, 1),
    (6, 0x0003b, 4, 1),
    (7, 0x00078, 0, 6),
    (7, 0x00079, 1, 3),
    (7, 0x0007a, 5, 1),
    (7, 0x0007b, 6, 1),
    (8, 0x000f8, 0, 7),
    (8, 0x000f9, 2, 2),
    (8, 0x000fa, 7, 1),
    (9, 0x001f6, 1, 4),
    (9, 0x001f7, 3, 2),
    (9, 0x001f8, 8, 1),
    (9, 0x001f9, 9, 1),
    (9, 0x001fa, 10, 1),
    (10, 0x003f6, 0, 8),
    (10, 0x003f7, 2, 3),
    (10, 0x003f8, 4, 2),
    (10, 0x003f9, 11, 1),
    (10, 0x003fa, 12, 1),
    (11, 0x007f8, 13, 1),
    (11, 0x007f9, 15, 0),
    (12, 0x00fec, 1, 5),
    (12, 0x00fed, 0, 12),
    (12, 0x00ff4, 0, 9),
    (12, 0x00ff5, 0, 10),
    (12, 0x00ff6, 6, 2),
    (12, 0x00ff7, 0, 11),
    (13, 0x01fdc, 2, 4),
    (13, 0x01fdd, 3, 3),
    (13, 0x01fde, 5, 2),
    (13, 0x01fdf, 7, 2),
    (15, 0x07fc0, 8, 2),
    (16, 0x0ff84, 1, 6),
    (16, 0x0ff85, 1, 7),
    (16, 0x0ff86, 1, 8),
    (16, 0x0ff87, 1, 9),
    (16, 0x0ff88, 1, 10),
    (16, 0x0ff89, 2, 5),
    (16, 0x0ff8a, 2, 6),
    (16, 0x0ff8b, 2, 7),
    (16, 0x0ff8c, 2, 8),
    (16, 0x0ff8d, 2, 9),
    (16, 0x0ff8e, 2, 10),
    (16, 0x0ff8f, 3, 4),
    (16, 0x0ff90, 3, 5),
    (16, 0x0ff91, 3, 6),
    (16, 0x0ff92, 3, 7),
    (16, 0x0ff93, 3, 8),
    (16, 0x0ff94, 3, 9),
    (16, 0x0ff95, 3, 10),
    (16, 0x0ff96, 4, 3),
    (16, 0x0ff97, 4, 4),
    (16, 0x0ff98, 4, 5),
    (16, 0x0ff99, 4, 6),
    (16, 0x0ff9a, 4, 7),
    (16, 0x0ff9b, 4, 8),
    (16, 0x0ff9c, 4, 9),
    (16, 0x0ff9d, 4, 10),
    (16, 0x0ff9e, 5, 3),
    (16, 0x0ff9f, 5, 4),
    (16, 0x0ffa0, 5, 5),
    (16, 0x0ffa1, 5, 6),
    (16, 0x0ffa2, 5, 7),
    (16, 0x0ffa3, 5, 8),
    (16, 0x0ffa4, 5, 9),
    (16, 0x0ffa5, 5, 10),
    (16, 0x0ffa6, 6, 3),
    (16, 0x0ffa7, 6, 4),
    (16, 0x0ffa8, 6, 5),
    (16, 0x0ffa9, 6, 6),
    (16, 0x0ffaa, 6, 7),
    (16, 0x0ffab, 6, 8),
    (16, 0x0ffac, 6, 9),
    (16, 0x0ffae, 7, 3),
    (16, 0x0ffaf, 7, 4),
    (16, 0x0ffb0, 7, 5),
    (16, 0x0ffb1, 7, 6),
    (16, 0x0ffb2, 7, 7),
    (16, 0x0ffb3, 7, 8),
    (16, 0x0ffb4, 7, 9),
    (16, 0x0ffb6, 8, 3),
    (16, 0x0ffb7, 8, 4),
    (16, 0x0ffb8, 8, 5),
    (16, 0x0ffb9, 8, 6),
    (16, 0x0ffba, 8, 7),
    (16, 0x0ffbb, 8, 8),
    (16, 0x0ffbc, 8, 9),
    (16, 0x0ffbe, 9, 2),
    (16, 0x0ffbf, 9, 3),
    (16, 0x0ffc0, 9, 4),
    (16, 0x0ffc1, 9, 5),
    (16, 0x0ffc2, 9, 6),
    (16, 0x0ffc3, 9, 7),
    (16, 0x0ffc4, 9, 8),
    (16, 0x0ffc5, 9, 9),
    (16, 0x0ffc7, 10, 2),
    (16, 0x0ffc8, 10, 3),
    (16, 0x0ffc9, 10, 4),
    (16, 0x0ffca, 10, 5),
    (16, 0x0ffcb, 10, 6),
    (16, 0x0ffcc, 10, 7),
    (16, 0x0ffcd, 10, 8),
    (16, 0x0ffce, 10, 9),
    (16, 0x0ffd0, 11, 2),
    (16, 0x0ffd1, 11, 3),
    (16, 0x0ffd2, 11, 4),
    (16, 0x0ffd3, 11, 5),
    (16, 0x0ffd4, 11, 6),
    (16, 0x0ffd5, 11, 7),
    (16, 0x0ffd6, 11, 8),
    (16, 0x0ffd7, 11, 9),
    (16, 0x0ffd9, 12, 2),
    (16, 0x0ffda, 12, 3),
    (16, 0x0ffdb, 12, 4),
    (16, 0x0ffdc, 12, 5),
    (16, 0x0ffdd, 12, 6),
    (16, 0x0ffde, 12, 7),
    (16, 0x0ffdf, 12, 8),
    (16, 0x0ffe0, 12, 9),
    (16, 0x0ffe2, 13, 2),
    (16, 0x0ffe3, 13, 3),
    (16, 0x0ffe4, 13, 4),
    (16, 0x0ffe5, 13, 5),
    (16, 0x0ffe6, 13, 6),
    (16, 0x0ffe7, 13, 7),
    (16, 0x0ffe8, 13, 8),
    (16, 0x0ffe9, 13, 9),
    (16, 0x0ffeb, 14, 1),
    (16, 0x0ffec, 14, 2),
    (16, 0x0ffed, 14, 3),
    (16, 0x0ffee, 14, 4),
    (16, 0x0ffef, 14, 5),
    (16, 0x0fff0, 14, 6),
    (16, 0x0fff1, 14, 7),
    (16, 0x0fff2, 14, 8),
    (16, 0x0fff3, 14, 9),
    (16, 0x0fff5, 15, 1),
    (16, 0x0fff6, 15, 2),
    (16, 0x0fff7, 15, 3),
    (16, 0x0fff8, 15, 4),
    (16, 0x0fff9, 15, 5),
    (16, 0x0fffa, 15, 6),
    (16, 0x0fffb, 15, 7),
    (16, 0x0fffc, 15, 8),
    (16, 0x0fffd, 15, 9),
    (18, 0x3feb4, 6, 10),
    (18, 0x3feb5, 1, 11),
    (18, 0x3feb6, 1, 12),
    (18, 0x3feb7, 2, 11),
    (18, 0x3fed4, 7, 10),
    (18, 0x3fed5, 2, 12),
    (18, 0x3fed6, 3, 11),
    (18, 0x3fed7, 3, 12),
    (18, 0x3fef4, 8, 10),
    (18, 0x3fef5, 4, 11),
    (18, 0x3fef6, 4, 12),
    (18, 0x3fef7, 5, 11),
    (18, 0x3ff18, 9, 10),
    (18, 0x3ff19, 5, 12),
    (18, 0x3ff1a, 6, 11),
    (18, 0x3ff1b, 6, 12),
    (18, 0x3ff3c, 10, 10),
    (18, 0x3ff3d, 7, 11),
    (18, 0x3ff3e, 7, 12),
    (18, 0x3ff3f, 8, 11),
    (18, 0x3ff60, 11, 10),
    (18, 0x3ff61, 8, 12),
    (18, 0x3ff62, 9, 11),
    (18, 0x3ff63, 9, 12),
    (18, 0x3ff84, 12, 10),
    (18, 0x3ff85, 10, 11),
    (18, 0x3ff86, 10, 12),
    (18, 0x3ff87, 11, 11),
    (18, 0x3ffa8, 13, 10),
    (18, 0x3ffa9, 11, 12),
    (18, 0x3ffaa, 12, 11),
    (18, 0x3ffab, 12, 12),
    (18, 0x3ffd0, 14, 10),
    (18, 0x3ffd1, 13, 11),
    (18, 0x3ffd2, 13, 12),
    (18, 0x3ffd3, 14, 11),
    (18, 0x3fff8, 15, 10),
    (18, 0x3fff9, 14, 12),
    (18, 0x3fffa, 15, 11),
    (18, 0x3fffb, 15, 12),
];

/// Standard 8x8 zigzag scan in column-major (`u * 8 + v`) indexing for v1/v2 frames.
const SCAN_Y8_V1: [u8; 64] = [
    0, 8, 1, 2, 9, 16, 24, 17, 10, 3, 4, 11, 18, 25, 32, 40, 33, 26, 19, 12, 5, 6, 13, 20, 27, 34,
    41, 48, 56, 49, 42, 35, 28, 21, 14, 7, 15, 22, 29, 36, 43, 50, 57, 58, 51, 44, 37, 30, 23, 31,
    38, 45, 52, 59, 60, 53, 46, 39, 47, 54, 61, 62, 55, 63,
];

/// 4x8 chroma scan in column-major (`u * 4 + v`) indexing for v1/v2 frames.
const SCAN_C48_V1: [u8; 32] = [
    0, 4, 8, 12, 1, 5, 2, 6, 9, 13, 16, 20, 24, 28, 17, 21, 10, 14, 3, 7, 11, 15, 18, 22, 25, 29,
    26, 30, 19, 23, 27, 31,
];

/// 8x8 luma scan in column-major (`u * 8 + v`) indexing for v3+ multi-stream frames.
const SCAN_Y8_V3: [u8; 64] = [
    0, 8, 1, 9, 2, 16, 24, 17, 10, 3, 11, 18, 25, 26, 19, 27, 4, 32, 40, 33, 12, 5, 6, 13, 20, 34,
    41, 48, 56, 49, 42, 35, 28, 21, 14, 7, 15, 22, 29, 36, 43, 50, 57, 58, 51, 44, 37, 30, 23, 31,
    38, 45, 52, 59, 60, 53, 46, 39, 47, 54, 61, 62, 55, 63,
];

/// 4x8 chroma scan in column-major (`u * 4 + v`) indexing for v3+ multi-stream frames.
const SCAN_C48_V3: [u8; 32] = [
    0, 4, 8, 12, 1, 5, 9, 13, 2, 6, 16, 20, 24, 28, 17, 21, 10, 14, 3, 7, 11, 15, 18, 22, 25, 29,
    26, 30, 19, 23, 27, 31,
];

const SWITCH_Y8: [u8; 64] = [
    0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 3,
    3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
];

const SWITCH_C48: [u8; 32] = [
    0, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
];

const SCAN_Y12: [u8; 144] = [
    0, 12, 1, 13, 2, 24, 36, 25, 14, 3, 15, 26, 37, 38, 27, 39, 4, 48, 60, 49, 16, 5, 6, 17, 28,
    50, 61, 72, 84, 73, 62, 51, 40, 29, 18, 7, 19, 30, 41, 52, 63, 74, 85, 86, 75, 64, 53, 42, 31,
    43, 54, 65, 76, 87, 88, 77, 66, 55, 67, 78, 89, 90, 79, 91, 8, 96, 108, 97, 20, 9, 10, 21, 32,
    98, 109, 120, 132, 121, 110, 99, 44, 33, 22, 11, 23, 34, 45, 56, 100, 111, 122, 133, 134, 123,
    112, 101, 68, 57, 46, 35, 47, 58, 69, 80, 102, 113, 124, 135, 136, 125, 114, 103, 92, 81, 70,
    59, 71, 82, 93, 104, 115, 126, 137, 138, 127, 116, 105, 94, 83, 95, 106, 117, 128, 139, 140,
    129, 118, 107, 119, 130, 141, 142, 131, 143,
];

const SCAN_C612: [u8; 72] = [
    0, 6, 12, 18, 1, 7, 13, 19, 2, 8, 24, 30, 36, 42, 25, 31, 14, 20, 3, 9, 15, 21, 26, 32, 37, 43,
    38, 44, 27, 33, 39, 45, 4, 10, 48, 54, 60, 66, 49, 55, 16, 22, 5, 11, 17, 23, 28, 34, 50, 56,
    61, 67, 62, 68, 51, 57, 40, 46, 29, 35, 41, 47, 52, 58, 63, 69, 64, 70, 53, 59, 65, 71,
];

const SWITCH_Y12: [u8; 144] = [
    0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2,
    2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 3,
    3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
    3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
    3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
];

const SWITCH_C612: [u8; 72] = [
    0, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 3,
    3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
    3, 3, 3, 3, 3, 3, 3, 3,
];
