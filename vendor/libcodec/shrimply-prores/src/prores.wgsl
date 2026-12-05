// SPDX-License-Identifier: LGPL-3.0-or-later
// ProRes entropy tables and scan order from SMPTE RDD 36 and FFmpeg's
// libavcodec/proresdec.c and proresdata.c.
// Copyright (c) 2010–2011 Maxim Poliakovski
// Copyright (c) 2010–2011 Elvis Presley

struct Picture {
    width: u32,
    height: u32,
    pitch: u32,
    rows: u32,
    chroma_pitch: u32,
    chroma_shift: u32,
    depth: u32,
    alpha_bits: u32,
    slice_count: u32,
    kr: f32,
    kb: f32,
    matrices: array<u32, 128>,
    slices_and_scales: array<u32>,
}

struct Bits {
    position: u32,
    end: u32,
}

@group(0) @binding(0) var<storage, read> picture: Picture;
@group(0) @binding(1) var<storage, read> packet: array<u32>;
@group(0) @binding(2) var<storage, read_write> color: array<i32>;
@group(0) @binding(3) var<storage, read_write> alpha: array<u32>;
@group(0) @binding(4) var output: texture_storage_2d<rgba8unorm, write>;

const DC = array<u32, 7>(0x04, 0x28, 0x28, 0x4d, 0x4d, 0x70, 0x70);
const RUN = array<u32, 16>(
    0x06, 0x06, 0x05, 0x05, 0x04, 0x29, 0x29, 0x29,
    0x29, 0x28, 0x28, 0x28, 0x28, 0x28, 0x28, 0x4c,
);
const LEVEL = array<u32, 10>(0x04, 0x0a, 0x05, 0x06, 0x04, 0x28, 0x28, 0x28, 0x28, 0x4c);
const SCAN = array<u32, 64>(
     0,  1,  8,  9,  2,  3, 10, 11,
    16, 17, 24, 25, 18, 19, 26, 27,
     4,  5, 12, 20, 13,  6,  7, 14,
    21, 28, 29, 22, 15, 23, 30, 31,
    32, 33, 40, 48, 41, 34, 35, 42,
    49, 56, 57, 50, 43, 36, 37, 44,
    51, 58, 59, 52, 45, 38, 39, 46,
    53, 60, 61, 54, 47, 55, 62, 63,
);

fn word(index: u32) -> u32 {
    let data = packet[index];
    return ((data & 0xffu) << 24u) | ((data & 0xff00u) << 8u) |
        ((data >> 8u) & 0xff00u) | (data >> 24u);
}

fn peek(bits: ptr<function, Bits>) -> u32 {
    let pos = (*bits).position;
    let left = min((*bits).end - pos, 32u);
    if left == 0u { return 0u; }
    let index = pos >> 5u;
    let shift = pos & 31u;
    var value = word(index) << shift;
    if shift != 0u && left > 32u - shift {
        value |= word(index + 1u) >> (32u - shift);
    }
    return value & (0xffffffffu << (32u - left));
}

fn read_bits(bits: ptr<function, Bits>, count: u32) -> u32 {
    let value = peek(bits) >> (32u - count);
    (*bits).position = min((*bits).position + count, (*bits).end);
    return value;
}

fn codeword(bits: ptr<function, Bits>, book: u32, window: u32) -> u32 {
    let unary = countLeadingZeros(window);
    let threshold = book & 3u;
    let rice = book >> 5u;
    let exp = (book >> 2u) & 7u;
    let count = select(2u * unary + exp - threshold, unary + 1u + rice, unary <= threshold);
    if count > 31u || count > (*bits).end - (*bits).position {
        (*bits).position = (*bits).end;
        return 0u;
    }
    let value = window >> (32u - count);
    (*bits).position += count;
    if unary <= threshold {
        return (unary << rice) + (value & ((1u << rice) - 1u));
    }
    return value - (1u << exp) + ((threshold + 1u) << rice);
}

fn color_pitch(plane: u32) -> u32 {
    return select(picture.chroma_pitch, picture.pitch, plane == 0u);
}

fn color_offset(plane: u32) -> u32 {
    return select((picture.pitch + (plane - 1u) * picture.chroma_pitch) * picture.rows, 0u, plane == 0u);
}

fn block_offset(base: vec2<u32>, block: u32, plane: u32) -> u32 {
    // Chroma blocks are arranged vertically first within each macroblock.
    let x = select(block >> 1u, ((block >> 2u) << 1u) + (block & 1u), plane == 0u);
    let y = select(block & 1u, (block >> 1u) & 1u, plane == 0u);
    return color_offset(plane) + (base.y + y * 8u) * color_pitch(plane) + base.x + x * 8u;
}

fn decode_color(bits: ptr<function, Bits>, mb: vec2<u32>, count: u32, plane: u32) {
    let shift = select(picture.chroma_shift, 0u, plane == 0u);
    let blocks = count << (2u - shift);
    let index_bits = countTrailingZeros(blocks);
    let base = mb * vec2<u32>(16u >> shift, 16u);
    let first = codeword(bits, 0xb8, peek(bits));
    var dc = i32(first >> 1u) ^ -i32(first & 1u);
    color[block_offset(base, 0u, plane)] = dc;
    var code = 5u;
    var sign = 0;
    for (var block = 1u; block < blocks; block++) {
        code = codeword(bits, DC[min(code, 6u)], peek(bits));
        sign = select(sign ^ -i32(code & 1u), 0, code == 0u);
        dc += (i32((code + 1u) >> 1u) ^ sign) - sign;
        color[block_offset(base, block, plane)] = dc;
    }

    var position = blocks - 1u;
    var run = 4u;
    var level = 2u;
    loop {
        let window = peek(bits);
        if window == 0u { break; }
        run = codeword(bits, RUN[min(run, 15u)], window);
        position += run + 1u;
        if position >= blocks * 64u { break; }
        level = codeword(bits, LEVEL[min(level, 9u)], peek(bits)) + 1u;
        let sign_bit = -i32(read_bits(bits, 1u));
        let coordinate = SCAN[position >> index_bits];
        let index = block_offset(base, position & (blocks - 1u), plane) +
            (coordinate >> 3u) * color_pitch(plane) + (coordinate & 7u);
        color[index] = (i32(level) ^ sign_bit) - sign_bit;
    }
}

fn store_alpha_run(base: u32, column_bits: u32, start: u32, end: u32, opacity: u32) {
    if opacity == 0u { return; }
    let mask = (1u << column_bits) - 1u;
    for (var position = start; position < end; position++) {
        alpha[base + (position >> column_bits) * picture.pitch + (position & mask)] = opacity;
    }
}

fn decode_alpha(bits: ptr<function, Bits>, mb: vec2<u32>, count: u32) {
    let width = count * 16u;
    let column_bits = countTrailingZeros(width);
    let base = mb.y * 16u * picture.pitch + mb.x * 16u;
    let length = width * min(picture.height - mb.y * 16u, 16u);
    let mask = (1u << picture.alpha_bits) - 1u;
    let small = select(4u, 7u, picture.alpha_bits == 16u);
    var opacity = mask;
    var position = 0u;
    while position < length && (*bits).position < (*bits).end {
        if read_bits(bits, 1u) == 1u {
            opacity = (opacity + read_bits(bits, picture.alpha_bits)) & mask;
        } else {
            let delta = read_bits(bits, small);
            let sign = -i32(delta & 1u);
            opacity = (opacity + u32((i32((delta + 2u) >> 1u) ^ sign) - sign)) & mask;
        }
        var repeat = 0u;
        if position + 1u < length && read_bits(bits, 1u) == 0u {
            repeat = read_bits(bits, 4u);
            if repeat == 0u { repeat = read_bits(bits, 11u); }
        }
        let end = min(position + 1u + repeat, length);
        store_alpha_run(base, column_bits, position, end, opacity);
        position = end;
    }
    if position < length {
        store_alpha_run(base, column_bits, position, length, opacity);
    }
}

@compute @workgroup_size(32)
fn entropy(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= picture.slice_count { return; }
    let index = id.x * 8u;
    let mb = vec2<u32>(picture.slices_and_scales[index], picture.slices_and_scales[index + 1u]);
    let count = picture.slices_and_scales[index + 2u];
    let start = picture.slices_and_scales[index + 3u + id.y];
    let end = picture.slices_and_scales[index + 4u + id.y];
    var bits = Bits(start * 8u, end * 8u);
    if id.y < 3u {
        if start < end { decode_color(&bits, mb, count, id.y); }
    } else {
        decode_alpha(&bits, mb, count);
    }
}

// Reflection around the center retains even frequencies and negates odd ones.
const EVEN = array<vec4<f32>, 4>(
    vec4(0.353553391, 0.461939766, 0.353553391, 0.191341716),
    vec4(0.353553391, 0.191341716, -0.353553391, -0.461939766),
    vec4(0.353553391, -0.191341716, -0.353553391, 0.461939766),
    vec4(0.353553391, -0.461939766, 0.353553391, -0.191341716),
);
const ODD = array<vec4<f32>, 4>(
    vec4(0.490392640, 0.415734806, 0.277785117, 0.097545161),
    vec4(0.415734806, -0.097545161, -0.490392640, -0.277785117),
    vec4(0.277785117, -0.490392640, 0.097545161, 0.415734806),
    vec4(0.097545161, -0.277785117, 0.415734806, -0.490392640),
);

fn inverse_1d(even: vec4<f32>, odd: vec4<f32>) -> array<f32, 8> {
    let e = vec4(dot(even, EVEN[0]), dot(even, EVEN[1]), dot(even, EVEN[2]), dot(even, EVEN[3]));
    let o = vec4(dot(odd, ODD[0]), dot(odd, ODD[1]), dot(odd, ODD[2]), dot(odd, ODD[3]));
    let first = e + o;
    let last = e - o;
    return array(first.x, first.y, first.z, first.w, last.w, last.z, last.y, last.x);
}

// Each set of eight lanes transforms one 8×8 block. A lane owns a
// column first, then a row, so each coefficient is fetched once.
var<workgroup> columns: array<f32, 256>;

@compute @workgroup_size(32)
fn inverse(@builtin(workgroup_id) group: vec3<u32>, @builtin(local_invocation_index) local: u32) {
    let lane = local & 7u;
    let block_in_group = local >> 3u;
    let group_offset = block_in_group * 64u;
    let block_x = group.x * 4u + block_in_group;
    let start_cb = picture.pitch / 8u;
    let start_cr = start_cb + picture.chroma_pitch / 8u;
    let valid_block = block_x < start_cr + picture.chroma_pitch / 8u;
    let plane = u32(block_x >= start_cb) + u32(block_x >= start_cr);
    let x = block_x - select(select(start_cb, start_cr, plane == 2u), 0u, plane == 0u);
    let pitch = color_pitch(plane);
    let base = color_offset(plane) + group.y * 8u * pitch + x * 8u;

    var even: vec4<f32>;
    var odd: vec4<f32>;
    if valid_block {
        let shift = select(picture.chroma_shift, 0u, plane == 0u);
        let mb = (group.y >> 1u) * (picture.pitch >> 4u) + (x >> (1u - shift));
        let scale = picture.slices_and_scales[picture.slice_count * 8u + mb];
        let matrix = select(64u, 0u, plane == 0u) + lane;
        for (var i = 0u; i < 4u; i++) {
            let index = base + lane + i * 2u * pitch;
            let step = matrix + i * 16u;
            even[i] = f32(color[index] * i32(scale * picture.matrices[step]));
            odd[i] = f32(color[index + pitch] * i32(scale * picture.matrices[step + 8u]));
        }
        let values = inverse_1d(even, odd);
        for (var i = 0u; i < 8u; i++) {
            columns[group_offset + i * 8u + lane] = values[i];
        }
    }
    workgroupBarrier();
    storageBarrier();
    if valid_block {
        for (var i = 0u; i < 4u; i++) {
            let index = group_offset + lane * 8u + i * 2u;
            even[i] = columns[index];
            odd[i] = columns[index + 1u];
        }
        let values = inverse_1d(even, odd);
        let center = f32(1u << (picture.depth - 1u));
        // ProRes coefficients are normalized to 12 bits, including 10-bit profiles.
        let depth_scale = f32(1u << (12u - picture.depth));
        let upper = i32((1u << picture.depth) - 5u);
        for (var i = 0u; i < 8u; i++) {
            color[base + lane * pitch + i] = clamp(i32(round(center + values[i] / depth_scale)), 4, upper);
        }
    }
}

fn chroma(x: u32, y: u32, plane: u32) -> f32 {
    let row = color_offset(plane) + y * picture.chroma_pitch;
    if picture.chroma_shift == 0u { return f32(color[row + x]); }
    // ProRes 4:2:2 chroma samples are co-sited with the even luma samples.
    let left = x >> 1u;
    let right = min(left + 1u, (picture.width - 1u) >> 1u);
    return mix(f32(color[row + left]), f32(color[row + right]), f32(x & 1u) * 0.5);
}

@compute @workgroup_size(8, 8)
fn rgba(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= picture.width || id.y >= picture.height { return; }
    let index = id.y * picture.pitch + id.x;
    let scale = f32(1u << (picture.depth - 8u));
    let y = (f32(color[index]) / scale - 16.0) / 219.0;
    let cb = (chroma(id.x, id.y, 1u) / scale - 128.0) / 224.0;
    let cr = (chroma(id.x, id.y, 2u) / scale - 128.0) / 224.0;
    let red = 2.0 * (1.0 - picture.kr) * cr;
    let blue = 2.0 * (1.0 - picture.kb) * cb;
    let green = -(picture.kr * red + picture.kb * blue) / (1.0 - picture.kr - picture.kb);
    var opacity = 1.0;
    if picture.alpha_bits != 0u {
        opacity = f32(alpha[index]) / f32((1u << picture.alpha_bits) - 1u);
    }
    textureStore(output, vec2<i32>(id.xy), vec4(y + red, y + green, y + blue, opacity));
}
