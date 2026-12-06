// SPDX-License-Identifier: LGPL-3.0-or-later

// Blackmagic RAW GPU tile entropy decoder (Huffman VLC + fixed-point dequantization).
// One single-thread workgroup decodes one independent tile directly into VRAM coefficient
// buffers so only the compact compressed packet crosses PCIe.

struct DecodeUniforms {
    // x = mb_cols, y = tile_count, z = num_streams, w = unused
    grid: vec4<u32>,
    // x = luma_len (64 or 144), y = chroma_len (32 or 72), z = unused, w = unused
    sizes: vec4<u32>,
}

struct TileDesc {
    mb_x0: u32,
    mb_y0: u32,
    mb_w: u32,
    mb_h: u32,
    s0_start: u32,
    s0_end: u32,
    s1_start: u32,
    s1_end: u32,
    s2_start: u32,
    s2_end: u32,
    s3_start: u32,
    s3_end: u32,
}

// Flat per-frame scan+quant table:
// [0..144]:   vec2(q_y[pos], scan_y[pos] | (switch_y[pos] << 8))
// [144..216]: vec2(q_c[pos], scan_c[pos] | (switch_c[pos] << 8))
const CHROMA_TAB_OFFSET: u32 = 144u;

@group(0) @binding(0) var<uniform> u: DecodeUniforms;
@group(0) @binding(1) var<storage, read> raw_payload: array<u32>;
@group(0) @binding(2) var<storage, read> tiles: array<TileDesc>;
@group(0) @binding(3) var<storage, read> vlc_tables: array<u32>;
@group(0) @binding(4) var<storage, read> frame_tables: array<vec2<u32>>;
@group(0) @binding(5) var<storage, read_write> luma_coeffs: array<vec4<u32>>;
@group(0) @binding(6) var<storage, read_write> chroma1_coeffs: array<vec4<u32>>;
@group(0) @binding(7) var<storage, read_write> chroma2_coeffs: array<vec4<u32>>;
@group(0) @binding(8) var<storage, read_write> deblock_flags: array<u32>;

const AC_ROOT_OFFSET: u32 = 4096u;
const AC_SUB_OFFSET: u32 = 5120u;

var<workgroup> blk: array<u32, 72>;

struct BitReader {
    word_pos: u32,
    end_byte: u32,
    cur_w: u32,
    next_w: u32,
    shift: u32,
    rem_bits: u32,
}

fn read_be_word(word_idx: u32, end_byte: u32) -> u32 {
    let byte_off = word_idx << 2u;
    if byte_off >= end_byte {
        return 0u;
    }
    let w = raw_payload[word_idx];
    let be = ((w & 0xffu) << 24u)
        | ((w & 0xff00u) << 8u)
        | ((w >> 8u) & 0xff00u)
        | (w >> 24u);
    if byte_off + 4u <= end_byte {
        return be;
    }
    let keep_bits = (end_byte - byte_off) * 8u;
    return be & (0xffffffffu << (32u - keep_bits));
}

fn br_init(start_byte: u32, end_byte: u32) -> BitReader {
    let e = max(start_byte, end_byte);
    let wp = start_byte >> 2u;
    let cw = read_be_word(wp, e);
    let nw = read_be_word(wp + 1u, e);
    let sh = (start_byte & 3u) * 8u;
    return BitReader(wp, e, cw, nw, sh, (e - start_byte) * 8u);
}

fn br_peek32(br: ptr<function, BitReader>) -> u32 {
    let sh = (*br).shift;
    return select(
        ((*br).cur_w << sh) | ((*br).next_w >> (32u - sh)),
        (*br).cur_w,
        sh == 0u,
    );
}

fn br_consume(br: ptr<function, BitReader>, n: u32) {
    let s = (*br).shift + n;
    (*br).rem_bits = (*br).rem_bits - min((*br).rem_bits, n);
    if s >= 32u {
        (*br).shift = s - 32u;
        (*br).cur_w = (*br).next_w;
        let np = (*br).word_pos + 1u;
        (*br).word_pos = np;
        (*br).next_w = read_be_word(np + 1u, (*br).end_byte);
    } else {
        (*br).shift = s;
    }
}

fn extend(v: u32, n: u32) -> i32 {
    let half = 1u << (n - 1u);
    let neg = i32(v) - i32((1u << n) - 1u);
    return select(i32(v), neg, v < half);
}

fn dequant(level: i32, q: u32) -> i32 {
    let q_hi = i32(q >> 16u);
    let q_lo = i32(q & 0xffffu);
    let res = level * q_hi + ((level * q_lo + 32768) >> 16u);
    return clamp(res, -32768, 32767);
}

fn decode_dc(br: ptr<function, BitReader>, prev_dc: i32) -> i32 {
    let bits = br_peek32(br);
    let entry = vlc_tables[bits >> 20u];
    let code_bits = entry & 0xffu;
    if code_bits == 0u {
        return prev_dc;
    }
    let cat = (entry >> 8u) & 0xffu;
    var diff = 0;
    if cat != 0u {
        let v = (bits << code_bits) >> (32u - cat);
        diff = extend(v, cat);
    }
    br_consume(br, code_bits + cat);
    return prev_dc + diff;
}

fn decode_ac_loop_single(br: ptr<function, BitReader>, tab_offset: u32, max_pos: u32) {
    var wp = (*br).word_pos;
    let end_byte = (*br).end_byte;
    var cw = (*br).cur_w;
    var nw = (*br).next_w;
    var sh = (*br).shift;
    var rem = (*br).rem_bits;
    var pos = 0u;

    while rem > 0u {
        let bits = select((cw << sh) | (nw >> (32u - sh)), cw, sh == 0u);
        var entry = vlc_tables[AC_ROOT_OFFSET + (bits >> 22u)];
        var code_bits = entry & 0xffu;
        if code_bits == 0u {
            let sub_table = entry >> 16u;
            if sub_table == 0xffffu {
                break;
            }
            entry = vlc_tables[AC_SUB_OFFSET + sub_table * 256u + ((bits >> 14u) & 0xffu)];
            code_bits = entry & 0xffu;
            if code_bits == 0u {
                break;
            }
        }
        let run_u8 = (entry >> 8u) & 0xffu;
        let extra = entry >> 16u;
        let is_eob = run_u8 == 0xffu;
        let step = select(code_bits + extra, code_bits, is_eob);
        let s = sh + step;
        rem = rem - min(rem, step);
        if s >= 32u {
            sh = s - 32u;
            cw = nw;
            wp = wp + 1u;
            nw = read_be_word(wp + 1u, end_byte);
        } else {
            sh = s;
        }
        if is_eob {
            break;
        }
        pos = pos + run_u8 + 1u;
        if pos > max_pos {
            break;
        }
        if extra != 0u {
            let v = (bits << code_bits) >> (32u - extra);
            let level = extend(v, extra);
            let qt = frame_tables[tab_offset + pos];
            let idx = qt.y & 0xffu;
            let val = u32(dequant(level, qt.x)) & 0xffffu;
            let w = idx >> 1u;
            blk[w] = blk[w] | (val << ((idx & 1u) * 16u));
        }
    }

    (*br).word_pos = wp;
    (*br).cur_w = cw;
    (*br).next_w = nw;
    (*br).shift = sh;
    (*br).rem_bits = rem;
}

fn decode_luma_single(br: ptr<function, BitReader>, prev_dc: i32, out_base: u32) -> i32 {
    for (var i = 0u; i < 32u; i = i + 4u) {
        blk[i] = 0u;
        blk[i + 1u] = 0u;
        blk[i + 2u] = 0u;
        blk[i + 3u] = 0u;
    }
    let dc = decode_dc(br, prev_dc);
    blk[0] = u32(dequant(dc, frame_tables[0].x)) & 0xffffu;
    decode_ac_loop_single(br, 0u, 63u);
    let vbase = out_base >> 2u;
    for (var i = 0u; i < 8u; i = i + 1u) {
        let j = i << 2u;
        luma_coeffs[vbase + i] = vec4<u32>(blk[j], blk[j + 1u], blk[j + 2u], blk[j + 3u]);
    }
    return dc;
}

fn decode_chroma_single(
    br: ptr<function, BitReader>,
    prev_dc: i32,
    out_base: u32,
    is_c2: bool,
) -> i32 {
    for (var i = 0u; i < 16u; i = i + 4u) {
        blk[i] = 0u;
        blk[i + 1u] = 0u;
        blk[i + 2u] = 0u;
        blk[i + 3u] = 0u;
    }
    let dc = decode_dc(br, prev_dc);
    blk[0] = u32(dequant(dc, frame_tables[CHROMA_TAB_OFFSET].x)) & 0xffffu;
    decode_ac_loop_single(br, CHROMA_TAB_OFFSET, 31u);
    let vbase = out_base >> 2u;
    if is_c2 {
        for (var i = 0u; i < 4u; i = i + 1u) {
            let j = i << 2u;
            chroma2_coeffs[vbase + i] = vec4<u32>(blk[j], blk[j + 1u], blk[j + 2u], blk[j + 3u]);
        }
    } else {
        for (var i = 0u; i < 4u; i = i + 1u) {
            let j = i << 2u;
            chroma1_coeffs[vbase + i] = vec4<u32>(blk[j], blk[j + 1u], blk[j + 2u], blk[j + 3u]);
        }
    }
    return dc;
}

@compute @workgroup_size(1, 1, 1)
fn decode_tiles_single(@builtin(workgroup_id) wg: vec3<u32>) {
    let ti = wg.x;
    if ti >= u.grid.y {
        return;
    }
    let tile = tiles[ti];
    let mb_cols = u.grid.x;
    var br = br_init(tile.s0_start, tile.s0_end);
    var py = 0;
    var pc1 = 0;
    var pc2 = 0;

    for (var ly = 0u; ly < tile.mb_h; ly = ly + 1u) {
        let row_mb = (tile.mb_y0 + ly) * mb_cols + tile.mb_x0;
        for (var lx = 0u; lx < tile.mb_w; lx = lx + 1u) {
            let mb = row_mb + lx;
            let l_base = mb * 64u;
            py = decode_luma_single(&br, py, l_base);
            py = decode_luma_single(&br, py, l_base + 32u);
            let c_base = mb * 16u;
            pc1 = decode_chroma_single(&br, pc1, c_base, false);
            pc2 = decode_chroma_single(&br, pc2, c_base, true);
            let flag_bits = br_peek32(&br);
            br_consume(&br, 8u);
            deblock_flags[mb] = flag_bits >> 24u;
        }
    }
}

fn decode_ac_multi(br: ptr<function, BitReader>) -> vec2<i32> {
    let bits = br_peek32(br);
    var entry = vlc_tables[AC_ROOT_OFFSET + (bits >> 22u)];
    var code_bits = entry & 0xffu;
    if code_bits == 0u {
        let sub_table = entry >> 16u;
        if sub_table == 0xffffu {
            return vec2<i32>(-1, 0);
        }
        entry = vlc_tables[AC_SUB_OFFSET + sub_table * 256u + ((bits >> 14u) & 0xffu)];
        code_bits = entry & 0xffu;
        if code_bits == 0u {
            return vec2<i32>(-1, 0);
        }
    }
    let run_u8 = (entry >> 8u) & 0xffu;
    if run_u8 == 0xffu {
        br_consume(br, code_bits);
        return vec2<i32>(-1, 0);
    }
    let extra = entry >> 16u;
    var level = 0;
    if extra != 0u {
        let v = (bits << code_bits) >> (32u - extra);
        level = extend(v, extra);
    }
    br_consume(br, code_bits + extra);
    return vec2<i32>(i32(run_u8), level);
}

fn decode_block_multi(
    readers: ptr<function, array<BitReader, 4>>,
    max_stream: u32,
    tab_offset: u32,
    max_pos: u32,
    words: u32,
    prev_dc: i32,
) -> i32 {
    for (var i = 0u; i < words; i = i + 1u) {
        blk[i] = 0u;
    }
    var r0 = (*readers)[0];
    let dc = decode_dc(&r0, prev_dc);
    (*readers)[0] = r0;
    blk[0] = u32(dequant(dc, frame_tables[tab_offset].x)) & 0xffffu;

    var pos = 0u;
    loop {
        let p = min(pos, max_pos);
        let stream_idx = min(frame_tables[tab_offset + p].y >> 8u, max_stream);
        var r = (*readers)[stream_idx];
        if r.rem_bits == 0u {
            break;
        }
        let sym = decode_ac_multi(&r);
        (*readers)[stream_idx] = r;
        if sym.x < 0 {
            break;
        }
        pos = pos + u32(sym.x) + 1u;
        if pos > max_pos {
            break;
        }
        if sym.y != 0 {
            let qt = frame_tables[tab_offset + pos];
            let idx = qt.y & 0xffu;
            let val = u32(dequant(sym.y, qt.x)) & 0xffffu;
            let w = idx >> 1u;
            blk[w] = blk[w] | (val << ((idx & 1u) * 16u));
        }
    }
    return dc;
}

@compute @workgroup_size(1, 1, 1)
fn decode_tiles_multi(@builtin(workgroup_id) wg: vec3<u32>) {
    let ti = wg.x;
    if ti >= u.grid.y {
        return;
    }
    let tile = tiles[ti];
    let mb_cols = u.grid.x;
    let max_stream = max(u.grid.z, 1u) - 1u;
    let luma_len = u.sizes.x;
    let chroma_len = u.sizes.y;
    let luma_words = luma_len >> 1u;
    let chroma_words = chroma_len >> 1u;

    var readers = array<BitReader, 4>(
        br_init(tile.s0_start, tile.s0_end),
        br_init(tile.s1_start, tile.s1_end),
        br_init(tile.s2_start, tile.s2_end),
        br_init(tile.s3_start, tile.s3_end),
    );
    var py = 0;
    var pc1 = 0;
    var pc2 = 0;

    for (var ly = 0u; ly < tile.mb_h; ly = ly + 1u) {
        let row_mb = (tile.mb_y0 + ly) * mb_cols + tile.mb_x0;
        for (var lx = 0u; lx < tile.mb_w; lx = lx + 1u) {
            let mb = row_mb + lx;
            let l_vwords = luma_words >> 2u;
            let l_vbase = mb * (l_vwords * 2u);
            py = decode_block_multi(&readers, max_stream, 0u, luma_len - 1u, luma_words, py);
            for (var i = 0u; i < l_vwords; i = i + 1u) {
                let j = i << 2u;
                luma_coeffs[l_vbase + i] = vec4<u32>(blk[j], blk[j + 1u], blk[j + 2u], blk[j + 3u]);
            }
            py = decode_block_multi(&readers, max_stream, 0u, luma_len - 1u, luma_words, py);
            for (var i = 0u; i < l_vwords; i = i + 1u) {
                let j = i << 2u;
                luma_coeffs[l_vbase + l_vwords + i] = vec4<u32>(blk[j], blk[j + 1u], blk[j + 2u], blk[j + 3u]);
            }
            let c_vwords = chroma_words >> 2u;
            let c_vbase = mb * c_vwords;
            pc1 = decode_block_multi(&readers, max_stream, CHROMA_TAB_OFFSET, chroma_len - 1u, chroma_words, pc1);
            for (var i = 0u; i < c_vwords; i = i + 1u) {
                let j = i << 2u;
                chroma1_coeffs[c_vbase + i] = vec4<u32>(blk[j], blk[j + 1u], blk[j + 2u], blk[j + 3u]);
            }
            pc2 = decode_block_multi(&readers, max_stream, CHROMA_TAB_OFFSET, chroma_len - 1u, chroma_words, pc2);
            for (var i = 0u; i < c_vwords; i = i + 1u) {
                let j = i << 2u;
                chroma2_coeffs[c_vbase + i] = vec4<u32>(blk[j], blk[j + 1u], blk[j + 2u], blk[j + 3u]);
            }
            var r0 = readers[0];
            let flag_bits = br_peek32(&r0);
            br_consume(&r0, 8u);
            readers[0] = r0;
            deblock_flags[mb] = flag_bits >> 24u;
        }
    }
}
