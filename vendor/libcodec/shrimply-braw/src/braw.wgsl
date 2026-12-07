// SPDX-License-Identifier: LGPL-3.0-or-later

// Blackmagic RAW WebGPU compute pipeline:
// 1. idct_luma / idct_luma_12k   - Orthonormal 8x8 or 12x12 inverse DCT -> packed u16 Y plane
// 2. idct_chroma / idct_chroma_12k - 4x8 or 6x12 inverse DCT -> packed i16 C1/C2 planes
// 3. deblock_v / deblock_h       - Macroblock boundary deblocking on the Y plane
// 4. develop_rgba8 / develop_rgb48 - Edge-guided Bayer chroma upsampling, 12-bit linearization,
//    highlight recovery, white balance, color matrix, gamut compression, 1D transfer/tone LUT,
//    saturation, video black level, optional tetrahedral 3D LUT, and crop viewport output.

struct Params {
    width: u32,
    height: u32,
    mb_cols: u32,
    mb_rows: u32,

    crop_rect: vec4<u32>,

    deblock_w0: vec4<i32>,
    deblock_w1: vec4<i32>,

    lin_linear: vec4<f32>,
    lin_quad: vec4<f32>,

    wb_gains: vec4<f32>,

    hr_params: vec4<f32>,
    hr_pair0: vec4<f32>,
    hr_pair1: vec4<f32>,

    mat_row0: vec4<f32>,
    mat_row1: vec4<f32>,
    mat_row2: vec4<f32>,

    grade: vec4<f32>,

    lut_domain_min: vec4<f32>,
    lut_domain_inv_span: vec4<f32>,
}

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> luma_coeffs: array<u32>;
@group(0) @binding(2) var<storage, read> chroma1_coeffs: array<u32>;
@group(0) @binding(3) var<storage, read> chroma2_coeffs: array<u32>;
@group(0) @binding(4) var<storage, read> deblock_flags: array<u32>;
@group(0) @binding(5) var<storage, read_write> y_plane: array<u32>;
@group(0) @binding(6) var<storage, read_write> c1_plane: array<u32>;
@group(0) @binding(7) var<storage, read_write> c2_plane: array<u32>;
@group(0) @binding(8) var<storage, read> curve_lut: array<f32>;
@group(0) @binding(9) var<storage, read> lut_3d: array<vec4<f32>>;
@group(0) @binding(10) var out_rgba8: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(11) var<storage, read_write> out_rgb48: array<u32>;
@group(0) @binding(12) var<storage, read_write> out_rgba8_buf: array<u32>;

const PI: f32 = 3.141592653589793;
const INV_SQRT8: f32 = 0.3535533906;
// Orthonormal DCT-III basis weights: cos(k * pi / 16) / 2.
const DCT8_C1: f32 = 0.4903926402;
const DCT8_C2: f32 = 0.4619397663;
const DCT8_C3: f32 = 0.4157348062;
const DCT8_C5: f32 = 0.2777851165;
const DCT8_C6: f32 = 0.1913417162;
const DCT8_C7: f32 = 0.0975451610;

fn unpack_i16(word: u32, hi: bool) -> f32 {
    let shift = select(0u, 16u, hi);
    return f32(extractBits(i32(word), shift, 16u));
}

fn pack_u16_pair(a: u32, b: u32) -> u32 {
    return (a & 0xffffu) | ((b & 0xffffu) << 16u);
}

fn pack_i16_pair(a: i32, b: i32) -> u32 {
    return (u32(a) & 0xffffu) | ((u32(b) & 0xffffu) << 16u);
}

fn load_y(x: i32, y: i32) -> f32 {
    let cx = u32(clamp(x, 0, i32(params.width) - 1));
    let cy = u32(clamp(y, 0, i32(params.height) - 1));
    let idx = cy * params.width + cx;
    let word = y_plane[idx >> 1u];
    let val = select(word & 0xffffu, word >> 16u, (idx & 1u) != 0u);
    return f32(val);
}

fn load_c1(x: i32, y: i32) -> f32 {
    let cw = params.width >> 1u;
    let ch = params.height >> 1u;
    let cx = u32(clamp(x, 0, i32(cw) - 1));
    let cy = u32(clamp(y, 0, i32(ch) - 1));
    let idx = cy * cw + cx;
    return unpack_i16(c1_plane[idx >> 1u], (idx & 1u) != 0u);
}

fn load_c2(x: i32, y: i32) -> f32 {
    let cw = params.width >> 1u;
    let ch = params.height >> 1u;
    let cx = u32(clamp(x, 0, i32(cw) - 1));
    let cy = u32(clamp(y, 0, i32(ch) - 1));
    let idx = cy * cw + cx;
    return unpack_i16(c2_plane[idx >> 1u], (idx & 1u) != 0u);
}

fn load_flag_byte(mb_idx: u32) -> u32 {
    return deblock_flags[mb_idx] & 0xffu;
}

fn deblock_weight(level: u32) -> vec2<i32> {
    switch level {
        case 0u: { return params.deblock_w0.xy; }
        case 1u: { return params.deblock_w0.zw; }
        case 2u: { return params.deblock_w1.xy; }
        default: { return params.deblock_w1.zw; }
    }
}

// Orthonormal 8-point inverse DCT (DCT-III) via even/odd symmetry decomposition.
fn idct8_1d(
    x0: f32, x1: f32, x2: f32, x3: f32,
    x4: f32, x5: f32, x6: f32, x7: f32,
) -> array<f32, 8> {
    let a0 = (x0 + x4) * INV_SQRT8;
    let a1 = (x0 - x4) * INV_SQRT8;
    let b0 = x2 * DCT8_C2 + x6 * DCT8_C6;
    let b1 = x2 * DCT8_C6 - x6 * DCT8_C2;

    let e0 = a0 + b0;
    let e1 = a1 + b1;
    let e2 = a1 - b1;
    let e3 = a0 - b0;

    let o0 = x1 * DCT8_C1 + x3 * DCT8_C3 + x5 * DCT8_C5 + x7 * DCT8_C7;
    let o1 = x1 * DCT8_C3 - x3 * DCT8_C7 - x5 * DCT8_C1 - x7 * DCT8_C5;
    let o2 = x1 * DCT8_C5 - x3 * DCT8_C1 + x5 * DCT8_C7 + x7 * DCT8_C3;
    let o3 = x1 * DCT8_C7 - x3 * DCT8_C5 + x5 * DCT8_C3 - x7 * DCT8_C1;

    return array<f32, 8>(
        e0 + o0,
        e1 + o1,
        e2 + o2,
        e3 + o3,
        e3 - o3,
        e2 - o2,
        e1 - o1,
        e0 - o0,
    );
}

// 4-point inverse DCT scaled by 1/sqrt(2) so 4x8 chroma matches the 1/8 2D DC gain of 8x8 luma.
fn idct4_chroma_1d(x0: f32, x1: f32, x2: f32, x3: f32) -> vec4<f32> {
    let a0 = (x0 + x2) * INV_SQRT8;
    let a1 = (x0 - x2) * INV_SQRT8;
    let o0 = x1 * DCT8_C2 + x3 * DCT8_C6;
    let o1 = x1 * DCT8_C6 - x3 * DCT8_C2;
    return vec4<f32>(a0 + o0, a1 + o1, a1 - o1, a0 - o0);
}

// Each workgroup processes 8 luma blocks (8 threads per block along u/y, 64 threads total).
var<workgroup> luma_tile: array<array<array<f32, 8>, 8>, 8>;

@compute @workgroup_size(8, 8, 1)
fn idct_luma(
    @builtin(workgroup_id) wg: vec3<u32>,
    @builtin(local_invocation_id) lid: vec3<u32>,
) {
    let block_slot = lid.y;
    let lane = lid.x;
    let bx = wg.x * 8u + block_slot;
    let by = wg.y;
    let total_bx = params.mb_cols * 2u;
    let in_bounds = bx < total_bx && by < params.mb_rows;

    if in_bounds {
        let mb_idx = by * params.mb_cols + (bx >> 1u);
        let sub_blk = bx & 1u;
        let base_word = (mb_idx * 2u + sub_blk) * 32u + lane * 4u;
        let w0 = luma_coeffs[base_word + 0u];
        let w1 = luma_coeffs[base_word + 1u];
        let w2 = luma_coeffs[base_word + 2u];
        let w3 = luma_coeffs[base_word + 3u];
        let col = idct8_1d(
            unpack_i16(w0, false),
            unpack_i16(w0, true),
            unpack_i16(w1, false),
            unpack_i16(w1, true),
            unpack_i16(w2, false),
            unpack_i16(w2, true),
            unpack_i16(w3, false),
            unpack_i16(w3, true),
        );
        for (var y = 0u; y < 8u; y = y + 1u) {
            luma_tile[block_slot][y][lane] = col[y];
        }
    }

    workgroupBarrier();

    if in_bounds {
        let row = idct8_1d(
            luma_tile[block_slot][lane][0],
            luma_tile[block_slot][lane][1],
            luma_tile[block_slot][lane][2],
            luma_tile[block_slot][lane][3],
            luma_tile[block_slot][lane][4],
            luma_tile[block_slot][lane][5],
            luma_tile[block_slot][lane][6],
            luma_tile[block_slot][lane][7],
        );
        let px_x = bx * 8u;
        let px_y = by * 8u + lane;
        let out_word_base = (px_y * params.width + px_x) >> 1u;
        for (var p = 0u; p < 4u; p = p + 1u) {
            let a = u32(clamp(row[p * 2u] + 2048.5, 0.0, 4095.0));
            let b = u32(clamp(row[p * 2u + 1u] + 2048.5, 0.0, 4095.0));
            y_plane[out_word_base + p] = pack_u16_pair(a, b);
        }
    }
}

// Each workgroup processes 8 chroma blocks (8 threads per block along u, 64 threads total).
// Dispatch z = 0 for C1, z = 1 for C2.
var<workgroup> chroma_tile: array<array<array<f32, 8>, 4>, 8>;

@compute @workgroup_size(8, 8, 1)
fn idct_chroma(
    @builtin(workgroup_id) wg: vec3<u32>,
    @builtin(local_invocation_id) lid: vec3<u32>,
) {
    let block_slot = lid.y;
    let lane = lid.x;
    let mb_x = wg.x * 8u + block_slot;
    let mb_y = wg.y;
    let is_c2 = wg.z != 0u;
    let in_bounds = mb_x < params.mb_cols && mb_y < params.mb_rows;

    if in_bounds {
        let mb_idx = mb_y * params.mb_cols + mb_x;
        let base_word = mb_idx * 16u + lane * 2u;
        let w0 = select(chroma1_coeffs[base_word], chroma2_coeffs[base_word], is_c2);
        let w1 = select(chroma1_coeffs[base_word + 1u], chroma2_coeffs[base_word + 1u], is_c2);
        let col = idct4_chroma_1d(
            unpack_i16(w0, false),
            unpack_i16(w0, true),
            unpack_i16(w1, false),
            unpack_i16(w1, true),
        );
        chroma_tile[block_slot][0][lane] = col.x;
        chroma_tile[block_slot][1][lane] = col.y;
        chroma_tile[block_slot][2][lane] = col.z;
        chroma_tile[block_slot][3][lane] = col.w;
    }

    workgroupBarrier();

    if in_bounds && lane < 4u {
        let row = idct8_1d(
            chroma_tile[block_slot][lane][0],
            chroma_tile[block_slot][lane][1],
            chroma_tile[block_slot][lane][2],
            chroma_tile[block_slot][lane][3],
            chroma_tile[block_slot][lane][4],
            chroma_tile[block_slot][lane][5],
            chroma_tile[block_slot][lane][6],
            chroma_tile[block_slot][lane][7],
        );
        let cw = params.width >> 1u;
        let cx = mb_x * 8u;
        let cy = mb_y * 4u + lane;
        let out_word_base = (cy * cw + cx) >> 1u;
        for (var p = 0u; p < 4u; p = p + 1u) {
            let a = i32(clamp(round(row[p * 2u]), -2048.0, 2047.0));
            let b = i32(clamp(round(row[p * 2u + 1u]), -2048.0, 2047.0));
            let packed = pack_i16_pair(a, b);
            if is_c2 {
                c2_plane[out_word_base + p] = packed;
            } else {
                c1_plane[out_word_base + p] = packed;
            }
        }
    }
}

// 12x12 orthonormal iDCT for 12K RGBW luma blocks (one workgroup per 12x12 block).
var<workgroup> luma12_tile: array<array<f32, 12>, 12>;

fn dct12_coeff(n: u32, k: u32) -> f32 {
    let a = select(0.4082482905, 0.2886751346, k == 0u);
    return a * cos(PI * f32(2u * n + 1u) * f32(k) / 24.0);
}

// 6-point chroma basis scaled by 1/sqrt(2) so 6x12 chroma matches the 1/12 2D DC gain of 12x12 luma.
fn dct6_chroma_coeff(n: u32, k: u32) -> f32 {
    let a = select(0.4082482905, 0.2886751346, k == 0u);
    return a * cos(PI * f32(2u * n + 1u) * f32(k) / 12.0);
}

@compute @workgroup_size(12, 1, 1)
fn idct_luma_12k(
    @builtin(workgroup_id) wg: vec3<u32>,
    @builtin(local_invocation_id) lid: vec3<u32>,
) {
    let bx = wg.x;
    let by = wg.y;
    let lane = lid.x;
    if bx >= params.mb_cols * 2u || by >= params.mb_rows {
        return;
    }
    let mb_idx = by * params.mb_cols + (bx >> 1u);
    let sub_blk = bx & 1u;
    let base_word = (mb_idx * 2u + sub_blk) * 72u + lane * 6u;
    var vals: array<f32, 12>;
    for (var p = 0u; p < 6u; p = p + 1u) {
        let w = luma_coeffs[base_word + p];
        vals[p * 2u] = unpack_i16(w, false);
        vals[p * 2u + 1u] = unpack_i16(w, true);
    }
    for (var y = 0u; y < 12u; y = y + 1u) {
        var sum = 0.0;
        for (var v = 0u; v < 12u; v = v + 1u) {
            sum = sum + dct12_coeff(y, v) * vals[v];
        }
        luma12_tile[y][lane] = sum;
    }

    workgroupBarrier();

    let mb_h = params.height / params.mb_rows;
    if lane < mb_h {
        let px_x = bx * 12u;
        let px_y = by * mb_h + lane;
        let out_word_base = (px_y * params.width + px_x) >> 1u;
        var row: array<f32, 12>;
        for (var x = 0u; x < 12u; x = x + 1u) {
            var sum = 0.0;
            for (var u = 0u; u < 12u; u = u + 1u) {
                sum = sum + dct12_coeff(x, u) * luma12_tile[lane][u];
            }
            row[x] = sum;
        }
        for (var p = 0u; p < 6u; p = p + 1u) {
            let a = u32(clamp(row[p * 2u] + 2048.5, 0.0, 4095.0));
            let b = u32(clamp(row[p * 2u + 1u] + 2048.5, 0.0, 4095.0));
            y_plane[out_word_base + p] = pack_u16_pair(a, b);
        }
    }
}

var<workgroup> chroma12_tile: array<array<f32, 12>, 6>;

@compute @workgroup_size(12, 1, 1)
fn idct_chroma_12k(
    @builtin(workgroup_id) wg: vec3<u32>,
    @builtin(local_invocation_id) lid: vec3<u32>,
) {
    let mb_x = wg.x;
    let mb_y = wg.y;
    let is_c2 = wg.z != 0u;
    let lane = lid.x;
    if mb_x >= params.mb_cols || mb_y >= params.mb_rows {
        return;
    }
    let mb_idx = mb_y * params.mb_cols + mb_x;
    let base_word = mb_idx * 36u + lane * 3u;
    var vals: array<f32, 6>;
    for (var p = 0u; p < 3u; p = p + 1u) {
        let w = select(chroma1_coeffs[base_word + p], chroma2_coeffs[base_word + p], is_c2);
        vals[p * 2u] = unpack_i16(w, false);
        vals[p * 2u + 1u] = unpack_i16(w, true);
    }
    for (var y = 0u; y < 6u; y = y + 1u) {
        var sum = 0.0;
        for (var v = 0u; v < 6u; v = v + 1u) {
            sum = sum + dct6_chroma_coeff(y, v) * vals[v];
        }
        chroma12_tile[y][lane] = sum;
    }

    workgroupBarrier();

    let ch_h = (params.height / params.mb_rows) >> 1u;
    if lane < ch_h {
        let cw = params.width >> 1u;
        let cx = mb_x * 12u;
        let cy = mb_y * ch_h + lane;
        let out_word_base = (cy * cw + cx) >> 1u;
        var row: array<f32, 12>;
        for (var x = 0u; x < 12u; x = x + 1u) {
            var sum = 0.0;
            for (var u = 0u; u < 12u; u = u + 1u) {
                sum = sum + dct12_coeff(x, u) * chroma12_tile[lane][u];
            }
            row[x] = sum;
        }
        for (var p = 0u; p < 6u; p = p + 1u) {
            let a = i32(clamp(round(row[p * 2u]), -2048.0, 2047.0));
            let b = i32(clamp(round(row[p * 2u + 1u]), -2048.0, 2047.0));
            let packed = pack_i16_pair(a, b);
            if is_c2 {
                c2_plane[out_word_base + p] = packed;
            } else {
                c1_plane[out_word_base + p] = packed;
            }
        }
    }
}

@compute @workgroup_size(8, 8, 1)
fn deblock_v(@builtin(global_invocation_id) gid: vec3<u32>) {
    let mb_x = gid.x;
    let mb_y = gid.y;
    if mb_x >= params.mb_cols || mb_y + 1u >= params.mb_rows {
        return;
    }
    let mb_idx = (mb_y + 1u) * params.mb_cols + mb_x;
    let flag = load_flag_byte(mb_idx);
    let w_left = deblock_weight((flag >> 6u) & 3u);
    let w_right = deblock_weight((flag >> 2u) & 3u);

    let y6 = mb_y * 8u + 6u;
    let row_words = params.width >> 1u;
    let x_word = (mb_x * 16u) >> 1u;

    for (var half = 0u; half < 2u; half = half + 1u) {
        let w = select(w_left, w_right, half != 0u);
        if w.x == 0 {
            continue;
        }
        let base_x = x_word + half * 4u;
        for (var col = 0u; col < 4u; col = col + 1u) {
            let p6 = y_plane[y6 * row_words + base_x + col];
            let p7 = y_plane[(y6 + 1u) * row_words + base_x + col];
            let p8 = y_plane[(y6 + 2u) * row_words + base_x + col];
            let p9 = y_plane[(y6 + 3u) * row_words + base_x + col];

            let a0 = i32(p6 & 0xffffu);
            let b0 = i32(p7 & 0xffffu);
            let c0 = i32(p8 & 0xffffu);
            let d0 = i32(p9 & 0xffffu);

            let a1 = i32(p6 >> 16u);
            let b1 = i32(p7 >> 16u);
            let c1 = i32(p8 >> 16u);
            let d1 = i32(p9 >> 16u);

            let nb0 = u32(clamp(((a0 + c0) * w.x + b0 * w.y) >> 4u, 0, 4095));
            let nc0 = u32(clamp(((b0 + d0) * w.x + c0 * w.y) >> 4u, 0, 4095));
            let nb1 = u32(clamp(((a1 + c1) * w.x + b1 * w.y) >> 4u, 0, 4095));
            let nc1 = u32(clamp(((b1 + d1) * w.x + c1 * w.y) >> 4u, 0, 4095));

            y_plane[(y6 + 1u) * row_words + base_x + col] = pack_u16_pair(nb0, nb1);
            y_plane[(y6 + 2u) * row_words + base_x + col] = pack_u16_pair(nc0, nc1);
        }
    }
}

@compute @workgroup_size(8, 8, 1)
fn deblock_h(@builtin(global_invocation_id) gid: vec3<u32>) {
    let mb_x = gid.x;
    let mb_y = gid.y;
    if mb_x >= params.mb_cols || mb_y >= params.mb_rows {
        return;
    }
    let mb_idx = mb_y * params.mb_cols + mb_x;
    let flag = load_flag_byte(mb_idx);
    let w_mid = deblock_weight((flag >> 4u) & 3u);
    let w_end = deblock_weight(flag & 3u);
    let has_right = mb_x + 1u < params.mb_cols;

    let row_words = params.width >> 1u;
    let x_word = (mb_x * 16u) >> 1u;
    let y0 = mb_y * 8u;

    for (var dy = 0u; dy < 8u; dy = dy + 1u) {
        let row = (y0 + dy) * row_words;
        if w_mid.x != 0 {
            let p67 = y_plane[row + x_word + 3u];
            let p89 = y_plane[row + x_word + 4u];
            let p6 = i32(p67 & 0xffffu);
            let p7 = i32(p67 >> 16u);
            let p8 = i32(p89 & 0xffffu);
            let p9 = i32(p89 >> 16u);
            let n7 = u32(clamp(((p6 + p8) * w_mid.x + p7 * w_mid.y) >> 4u, 0, 4095));
            let n8 = u32(clamp(((p7 + p9) * w_mid.x + p8 * w_mid.y) >> 4u, 0, 4095));
            y_plane[row + x_word + 3u] = pack_u16_pair(u32(p6), n7);
            y_plane[row + x_word + 4u] = pack_u16_pair(n8, u32(p9));
        }
        if has_right && w_end.x != 0 {
            let p1415 = y_plane[row + x_word + 7u];
            let p1617 = y_plane[row + x_word + 8u];
            let p14 = i32(p1415 & 0xffffu);
            let p15 = i32(p1415 >> 16u);
            let p16 = i32(p1617 & 0xffffu);
            let p17 = i32(p1617 >> 16u);
            let n15 = u32(clamp(((p14 + p16) * w_end.x + p15 * w_end.y) >> 4u, 0, 4095));
            let n16 = u32(clamp(((p15 + p17) * w_end.x + p16 * w_end.y) >> 4u, 0, 4095));
            y_plane[row + x_word + 7u] = pack_u16_pair(u32(p14), n15);
            y_plane[row + x_word + 8u] = pack_u16_pair(n16, u32(p17));
        }
    }
}

fn edge_interp(yc: f32, y0: f32, y1: f32, c0: f32, c1: f32) -> f32 {
    let diff = y0 - y1;
    let ratio = select(0.5, clamp((yc - y1) / diff, 0.0, 1.0), abs(diff) > 0.5);
    let edge_w = clamp(abs(diff) * (1.0 / 32.0), 0.0, 1.0);
    let alpha = mix(0.5, ratio, edge_w);
    return mix(c1, c0, alpha);
}

// Edge-guided Bayer chroma upsampling.
// On the 2x2 GBRG grid, C1 (B-G) is sampled at (1, 0) and C2 (R-G) at (0, 1).
fn sample_chroma_guided(px: i32, py: i32, yc: f32, is_c2: bool) -> f32 {
    let sx = select(px - 1, px, is_c2);
    let sy = select(py, py - 1, is_c2);
    let cx = sx >> 1u;
    let cy = sy >> 1u;
    let ox = sx & 1;
    let oy = sy & 1;

    if ox == 0 && oy == 0 {
        return select(load_c1(cx, cy), load_c2(cx, cy), is_c2);
    }
    if ox == 1 && oy == 0 {
        let y0 = load_y(px - 1, py);
        let y1 = load_y(px + 1, py);
        let c0 = select(load_c1(cx, cy), load_c2(cx, cy), is_c2);
        let c1 = select(load_c1(cx + 1, cy), load_c2(cx + 1, cy), is_c2);
        return edge_interp(yc, y0, y1, c0, c1);
    }
    if ox == 0 && oy == 1 {
        let y0 = load_y(px, py - 1);
        let y1 = load_y(px, py + 1);
        let c0 = select(load_c1(cx, cy), load_c2(cx, cy), is_c2);
        let c1 = select(load_c1(cx, cy + 1), load_c2(cx, cy + 1), is_c2);
        return edge_interp(yc, y0, y1, c0, c1);
    }
    let y00 = load_y(px - 1, py - 1);
    let y11 = load_y(px + 1, py + 1);
    let y10 = load_y(px + 1, py - 1);
    let y01 = load_y(px - 1, py + 1);
    let c00 = select(load_c1(cx, cy), load_c2(cx, cy), is_c2);
    let c11 = select(load_c1(cx + 1, cy + 1), load_c2(cx + 1, cy + 1), is_c2);
    let c10 = select(load_c1(cx + 1, cy), load_c2(cx + 1, cy), is_c2);
    let c01 = select(load_c1(cx, cy + 1), load_c2(cx, cy + 1), is_c2);
    let d0 = edge_interp(yc, y00, y11, c00, c11);
    let d1 = edge_interp(yc, y10, y01, c10, c01);
    return (d0 + d1) * 0.5;
}

fn linearize_12bit(v: f32) -> f32 {
    let knee = params.lin_linear.x;
    let lin = v * params.lin_linear.y + params.lin_linear.z;
    let quad = (v * v) * params.lin_quad.x + (v * params.lin_quad.y + params.lin_quad.z);
    let raw = select(lin, quad, v >= knee);
    return clamp(raw * params.lin_linear.w, 0.0, 1.0);
}

fn apply_highlight_recovery(rgb_in: vec3<f32>) -> vec3<f32> {
    let strength = params.hr_params.x;
    if strength <= 0.0001 {
        return rgb_in;
    }
    var ch = array<f32, 3>(rgb_in.x, rgb_in.y, rgb_in.z);
    let ref_idx = u32(params.hr_params.w);
    let ref_val = ch[ref_idx];
    let clip_scale = params.hr_params.y;
    let clip_offset = params.hr_params.z;

    let pairs = array<vec4<f32>, 2>(params.hr_pair0, params.hr_pair1);
    for (var i = 0u; i < 2u; i = i + 1u) {
        let p = pairs[i];
        let tgt_idx = u32(p.x);
        let nbr_idx = u32(p.y);
        let cur = ch[tgt_idx];
        let nbr = ch[nbr_idx];
        let nbr_clip = clamp(nbr * clip_scale + clip_offset, 0.0, 1.0);
        let w_nbr = 0.5 - 0.5 * nbr_clip;
        let w_ref = 1.0 - w_nbr;
        let est = (w_ref * p.z) * ref_val + (w_nbr * p.w) * nbr;
        if est > cur {
            let blend = clamp(cur * clip_scale + clip_offset, 0.0, 1.0) * strength;
            ch[tgt_idx] = mix(cur, est, blend);
        }
    }
    return vec3<f32>(ch[0], ch[1], ch[2]);
}

fn sample_curve_lut(x: f32) -> f32 {
    let max_lin = params.grade.y;
    let t = clamp(sqrt(sqrt(max(x, 0.0) / max_lin)), 0.0, 1.0);
    let pos = t * 4095.0;
    let i0 = u32(pos);
    let i1 = min(i0 + 1u, 4095u);
    let f = pos - f32(i0);
    return mix(curve_lut[i0], curve_lut[i1], f);
}

fn fetch_lut3d(ri: u32, gi: u32, bi: u32, n: u32) -> vec3<f32> {
    return lut_3d[(bi * n + gi) * n + ri].xyz;
}

fn apply_cube_lut(rgb: vec3<f32>, flags: u32) -> vec3<f32> {
    let n = u32(params.lut_domain_min.w);
    if n < 2u {
        return rgb;
    }
    let u = clamp((rgb - params.lut_domain_min.xyz) * params.lut_domain_inv_span.xyz, vec3<f32>(0.0), vec3<f32>(1.0));
    let max_f = f32(n - 1u);
    let max_i = n - 1u;

    if (flags & 2u) != 0u {
        let rx = u.x * max_f;
        let gx = u.y * max_f;
        let bx = u.z * max_f;
        let r0 = min(u32(rx), max_i);
        let g0 = min(u32(gx), max_i);
        let b0 = min(u32(bx), max_i);
        let r = mix(lut_3d[r0].x, lut_3d[min(r0 + 1u, max_i)].x, rx - f32(r0));
        let g = mix(lut_3d[g0].y, lut_3d[min(g0 + 1u, max_i)].y, gx - f32(g0));
        let b = mix(lut_3d[b0].z, lut_3d[min(b0 + 1u, max_i)].z, bx - f32(b0));
        return vec3<f32>(r, g, b);
    }

    // 3D Cube LUT with tetrahedral interpolation.
    let coord = u * max_f;
    let r0 = min(u32(coord.x), max_i);
    let g0 = min(u32(coord.y), max_i);
    let b0 = min(u32(coord.z), max_i);
    let r1 = min(r0 + 1u, max_i);
    let g1 = min(g0 + 1u, max_i);
    let b1 = min(b0 + 1u, max_i);
    let fr = coord.x - f32(r0);
    let fg = coord.y - f32(g0);
    let fb = coord.z - f32(b0);

    let c000 = fetch_lut3d(r0, g0, b0, n);
    let c111 = fetch_lut3d(r1, g1, b1, n);

    var ca: vec3<f32>;
    var cb: vec3<f32>;
    var w0: f32;
    var wa: f32;
    var wb: f32;
    var w1: f32;

    if fg >= fb && fb >= fr {
        ca = fetch_lut3d(r0, g1, b0, n);
        cb = fetch_lut3d(r0, g1, b1, n);
        w0 = 1.0 - fg; wa = fg - fb; wb = fb - fr; w1 = fr;
    } else if fb > fr && fr > fg {
        ca = fetch_lut3d(r0, g0, b1, n);
        cb = fetch_lut3d(r1, g0, b1, n);
        w0 = 1.0 - fb; wa = fb - fr; wb = fr - fg; w1 = fg;
    } else if fb > fg && fg >= fr {
        ca = fetch_lut3d(r0, g0, b1, n);
        cb = fetch_lut3d(r0, g1, b1, n);
        w0 = 1.0 - fb; wa = fb - fg; wb = fg - fr; w1 = fr;
    } else if fr >= fg && fg > fb {
        ca = fetch_lut3d(r1, g0, b0, n);
        cb = fetch_lut3d(r1, g1, b0, n);
        w0 = 1.0 - fr; wa = fr - fg; wb = fg - fb; w1 = fb;
    } else if fg > fr && fr >= fb {
        ca = fetch_lut3d(r0, g1, b0, n);
        cb = fetch_lut3d(r1, g1, b0, n);
        w0 = 1.0 - fg; wa = fg - fr; wb = fr - fb; w1 = fb;
    } else {
        ca = fetch_lut3d(r1, g0, b0, n);
        cb = fetch_lut3d(r1, g0, b1, n);
        w0 = 1.0 - fr; wa = fr - fb; wb = fb - fg; w1 = fg;
    }

    return c000 * w0 + ca * wa + cb * wb + c111 * w1;
}

fn develop_pixel(px: i32, py: i32) -> vec3<f32> {
    let y = load_y(px, py);
    let c1 = sample_chroma_guided(px, py, y, false);
    let c2 = sample_chroma_guided(px, py, y, true);

    let r_raw = clamp(y - 0.5 * c1 + 1.5 * c2, 0.0, 4095.0);
    let g_raw = clamp(y - 0.5 * c1 - 0.5 * c2, 0.0, 4095.0);
    let b_raw = clamp(y + 1.5 * c1 - 0.5 * c2, 0.0, 4095.0);

    var rgb = vec3<f32>(
        linearize_12bit(r_raw),
        linearize_12bit(g_raw),
        linearize_12bit(b_raw),
    );

    rgb = apply_highlight_recovery(rgb);
    rgb = rgb * params.wb_gains.xyz;

    // CameraWB -> target gamut linear RGB matrix.
    let m0 = dot(params.mat_row0.xyz, rgb);
    let m1 = dot(params.mat_row1.xyz, rgb);
    let m2 = dot(params.mat_row2.xyz, rgb);
    rgb = vec3<f32>(m0, m1, m2);

    // Smooth chroma-preserving gamut clamp for negative out-of-gamut excursions.
    let luma_lin = max(dot(rgb, vec3<f32>(0.2126, 0.7152, 0.0722)), 0.0);
    let min_c = min(rgb.x, min(rgb.y, rgb.z));
    if min_c < 0.0 && luma_lin > 1e-5 {
        let compress = luma_lin / (luma_lin - min_c);
        rgb = mix(vec3<f32>(luma_lin), rgb, compress);
    }
    rgb = max(rgb, vec3<f32>(0.0)) * params.wb_gains.w;

    let flags = u32(params.grade.w);
    if (flags & 8u) == 0u {
        rgb = vec3<f32>(
            sample_curve_lut(rgb.x),
            sample_curve_lut(rgb.y),
            sample_curve_lut(rgb.z),
        );
    }

    // Channel-mean saturation adjustment in log/display space.
    let sat = params.grade.x;
    if abs(sat - 1.0) > 1e-4 {
        let mean = (rgb.x + rgb.y + rgb.z) * (1.0 / 3.0);
        rgb = mix(vec3<f32>(mean), rgb, sat);
    }

    if (flags & 4u) != 0u {
        rgb = rgb * (255.0 / 219.0) - (16.0 / 219.0);
    }

    if (flags & 3u) != 0u {
        let lut_rgb = apply_cube_lut(rgb, flags);
        rgb = mix(rgb, lut_rgb, params.grade.z);
    }

    return clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0));
}

@compute @workgroup_size(16, 8, 1)
fn develop_rgba8(@builtin(global_invocation_id) gid: vec3<u32>) {
    let out_w = params.crop_rect.z;
    let out_h = params.crop_rect.w;
    if gid.x >= out_w || gid.y >= out_h {
        return;
    }
    let scale = max(u32(params.lut_domain_inv_span.w), 1u);
    let sx = i32(gid.x * scale + params.crop_rect.x);
    let sy = i32(gid.y * scale + params.crop_rect.y);
    let rgb = develop_pixel(sx, sy);
    textureStore(out_rgba8, vec2<i32>(i32(gid.x), i32(gid.y)), vec4<f32>(rgb, 1.0));
}

@compute @workgroup_size(16, 8, 1)
fn develop_rgba8_buf(@builtin(global_invocation_id) gid: vec3<u32>) {
    let out_w = params.crop_rect.z;
    let out_h = params.crop_rect.w;
    if gid.x >= out_w || gid.y >= out_h {
        return;
    }
    let scale = max(u32(params.lut_domain_inv_span.w), 1u);
    let sx = i32(gid.x * scale + params.crop_rect.x);
    let sy = i32(gid.y * scale + params.crop_rect.y);
    let rgb = develop_pixel(sx, sy);
    let r = u32(round(rgb.x * 255.0));
    let g = u32(round(rgb.y * 255.0));
    let b = u32(round(rgb.z * 255.0));
    out_rgba8_buf[gid.y * out_w + gid.x] = r | (g << 8u) | (b << 16u) | 0xff000000u;
}

// Each thread develops two horizontally adjacent pixels and packs them directly as 3 u32s
// matching native little-endian RGB48LE memory layout (6 u16 channels = 12 bytes).
@compute @workgroup_size(16, 8, 1)
fn develop_rgb48(@builtin(global_invocation_id) gid: vec3<u32>) {
    let pair_x = gid.x;
    let py = gid.y;
    let out_w = params.crop_rect.z;
    let out_h = params.crop_rect.w;
    let ox0 = pair_x * 2u;
    if ox0 + 1u >= out_w || py >= out_h {
        return;
    }
    let scale = max(u32(params.lut_domain_inv_span.w), 1u);
    let sx0 = i32(ox0 * scale + params.crop_rect.x);
    let sy = i32(py * scale + params.crop_rect.y);
    let c0 = develop_pixel(sx0, sy);
    let c1 = develop_pixel(sx0 + i32(scale), sy);
    let r0 = u32(round(c0.x * 65535.0));
    let g0 = u32(round(c0.y * 65535.0));
    let b0 = u32(round(c0.z * 65535.0));
    let r1 = u32(round(c1.x * 65535.0));
    let g1 = u32(round(c1.y * 65535.0));
    let b1 = u32(round(c1.z * 65535.0));

    let pair_idx = py * (out_w >> 1u) + pair_x;
    let base = pair_idx * 3u;
    out_rgb48[base + 0u] = pack_u16_pair(r0, g0);
    out_rgb48[base + 1u] = pack_u16_pair(b0, r1);
    out_rgb48[base + 2u] = pack_u16_pair(g1, b1);
}
