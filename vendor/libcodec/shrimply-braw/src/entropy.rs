// SPDX-License-Identifier: LGPL-3.0-or-later

//! CPU entropy decoding (Huffman VLC + fixed-point dequantization) for BRAW tiles.

use crate::packet::{CodingMode, FrameHeader};
use std::sync::OnceLock;

/// Decoded transform coefficients and deblocking flags for a single BRAW frame.
pub struct DecodedCoefficients {
    pub width: u32,
    pub height: u32,
    pub mode: CodingMode,
    pub mb_cols: usize,
    pub mb_rows: usize,
    pub deblock_weights: [[i8; 2]; 4],
    /// Two luma blocks per macroblock (`mb_count * 2 * luma_block_len`).
    pub luma: Vec<i16>,
    /// One C1 block per macroblock (`mb_count * chroma_block_len`).
    pub chroma1: Vec<i16>,
    /// One C2 block per macroblock (`mb_count * chroma_block_len`).
    pub chroma2: Vec<i16>,
    /// One deblocking flag byte per macroblock (`mb_count`).
    pub deblock_flags: Vec<u8>,
}

#[derive(Clone, Copy)]
struct DcEntry {
    category: u8,
    bits: u8,
}

#[derive(Clone, Copy)]
struct AcEntry {
    /// Positive (1..=12): direct symbol bit length. Zero: indirect lookup via `sub_index`.
    bits: u8,
    /// Run of zero AC coefficients before this coefficient, or -1 for EOB.
    run: i8,
    /// Number of extra amplitude bits (0..=12), or sub-table index when `bits == 0`.
    extra_or_sub: u16,
}

struct VlcTables {
    dc: [DcEntry; 4096],
    ac_root: [AcEntry; 4096],
    ac_sub: Vec<AcEntry>,
}

static TABLES: OnceLock<VlcTables> = OnceLock::new();

fn vlc_tables() -> &'static VlcTables {
    TABLES.get_or_init(build_vlc_tables)
}

fn build_vlc_tables() -> VlcTables {
    let mut dc = [DcEntry {
        category: 0,
        bits: 0,
    }; 4096];
    for &(bits, code, category) in DC_CODES {
        let shift = 12 - bits;
        let start = (code as usize) << shift;
        let end = start + (1_usize << shift);
        for entry in &mut dc[start..end] {
            *entry = DcEntry { category, bits };
        }
    }

    let mut ac_root = [AcEntry {
        bits: 0,
        run: -1,
        extra_or_sub: u16::MAX,
    }; 4096];
    let mut ac_sub: Vec<AcEntry> = Vec::new();
    let mut sub_map = [u16::MAX; 4096];

    for &(bits, code, run, extra) in AC_CODES {
        if bits <= 12 {
            let shift = 12 - bits;
            let start = (code as usize) << shift;
            let end = start + (1_usize << shift);
            for entry in &mut ac_root[start..end] {
                *entry = AcEntry {
                    bits,
                    run,
                    extra_or_sub: u16::from(extra),
                };
            }
        } else {
            let rem = bits - 12;
            let prefix = (code >> rem) as usize;
            let sub_idx = if sub_map[prefix] == u16::MAX {
                let idx = (ac_sub.len() / 64) as u16;
                sub_map[prefix] = idx;
                ac_sub.resize(
                    ac_sub.len() + 64,
                    AcEntry {
                        bits: 0,
                        run: -1,
                        extra_or_sub: 0,
                    },
                );
                ac_root[prefix] = AcEntry {
                    bits: 0,
                    run: 0,
                    extra_or_sub: idx,
                };
                idx
            } else {
                sub_map[prefix]
            };
            let suffix = (code & ((1_u32 << rem) - 1)) as usize;
            let shift = 6 - rem;
            let base = (sub_idx as usize) * 64 + (suffix << shift);
            let count = 1_usize << shift;
            for entry in &mut ac_sub[base..base + count] {
                *entry = AcEntry {
                    bits,
                    run,
                    extra_or_sub: u16::from(extra),
                };
            }
        }
    }

    VlcTables {
        dc,
        ac_root,
        ac_sub,
    }
}

struct BitReader<'a> {
    data: &'a [u8],
    bit_pos: usize,
    bit_end: usize,
}

impl<'a> BitReader<'a> {
    #[inline]
    fn new(data: &'a [u8], byte_start: usize, byte_end: usize) -> Self {
        let start = byte_start.min(data.len());
        let end = byte_end.min(data.len()).max(start);
        Self {
            data,
            bit_pos: start * 8,
            bit_end: end * 8,
        }
    }

    #[inline]
    fn peek32(&self) -> u32 {
        let byte_idx = self.bit_pos >> 3;
        let bit_off = self.bit_pos & 7;
        let mut raw = 0_u64;
        if byte_idx + 8 <= self.data.len() {
            raw = u64::from_be_bytes([
                self.data[byte_idx],
                self.data[byte_idx + 1],
                self.data[byte_idx + 2],
                self.data[byte_idx + 3],
                self.data[byte_idx + 4],
                self.data[byte_idx + 5],
                self.data[byte_idx + 6],
                self.data[byte_idx + 7],
            ]);
        } else {
            for i in 0..8 {
                let b = self.data.get(byte_idx + i).copied().unwrap_or(0);
                raw = (raw << 8) | u64::from(b);
            }
        }
        ((raw << bit_off) >> 32) as u32
    }

    #[inline]
    fn skip(&mut self, n: usize) {
        self.bit_pos = self.bit_pos.saturating_add(n);
    }

    #[inline]
    fn read_bits(&mut self, n: usize) -> u32 {
        if n == 0 {
            return 0;
        }
        let v = self.peek32() >> (32 - n);
        self.bit_pos += n;
        v
    }

    #[inline]
    fn has_bits(&self) -> bool {
        self.bit_pos < self.bit_end
    }
}

#[inline]
fn extend(v: u32, n: u8) -> i32 {
    if n == 0 {
        return 0;
    }
    let half = 1_u32 << (n - 1);
    if v < half {
        v as i32 - ((1_i32 << n) - 1)
    } else {
        v as i32
    }
}

#[inline]
fn dequant(level: i32, q: i32) -> i16 {
    (((level as i64 * q as i64) + 0x8000) >> 16).clamp(i16::MIN as i64, i16::MAX as i64) as i16
}

#[inline]
fn decode_dc(
    br: &mut BitReader<'_>,
    tables: &VlcTables,
    prev_dc: i32,
) -> Result<i32, &'static str> {
    let bits = br.peek32();
    let entry = tables.dc[(bits >> 20) as usize];
    if entry.bits == 0 {
        return Err("Invalid BRAW DC Huffman code");
    }
    br.skip(usize::from(entry.bits));
    let diff = extend(br.read_bits(usize::from(entry.category)), entry.category);
    Ok(prev_dc.wrapping_add(diff))
}

#[inline]
fn decode_ac_symbol(br: &mut BitReader<'_>, tables: &VlcTables) -> Result<(i8, i32), &'static str> {
    let bits = br.peek32();
    let root = tables.ac_root[(bits >> 20) as usize];
    let (code_bits, run, extra) = if root.bits > 0 {
        (root.bits, root.run, root.extra_or_sub as u8)
    } else {
        if root.extra_or_sub == u16::MAX {
            return Err("Invalid BRAW AC Huffman code");
        }
        let sub_idx = usize::from(root.extra_or_sub) * 64 + (((bits >> 14) & 0x3f) as usize);
        let sub = tables.ac_sub[sub_idx];
        if sub.bits == 0 {
            return Err("Invalid BRAW extended AC Huffman code");
        }
        (sub.bits, sub.run, sub.extra_or_sub as u8)
    };
    br.skip(usize::from(code_bits));
    if run < 0 {
        return Ok((-1, 0));
    }
    let level = extend(br.read_bits(usize::from(extra)), extra);
    Ok((run, level))
}

fn decode_block_single(
    br: &mut BitReader<'_>,
    tables: &VlcTables,
    scan: &[u8],
    qtab: &[i32],
    prev_dc: i32,
    out: &mut [i16],
) -> Result<i32, &'static str> {
    out.fill(0);
    let dc = decode_dc(br, tables, prev_dc)?;
    out[0] = dequant(dc, qtab[0]);

    let max_pos = scan.len() - 1;
    let mut pos = 0_usize;
    while br.has_bits() {
        let (run, level) = decode_ac_symbol(br, tables)?;
        if run < 0 {
            break;
        }
        pos += run as usize + 1;
        if pos > max_pos {
            break;
        }
        if level != 0 {
            let idx = usize::from(scan[pos]);
            out[idx] = dequant(level, qtab[idx]);
        }
    }
    Ok(dc)
}

fn decode_block_multi(
    streams: &mut [BitReader<'_>],
    tables: &VlcTables,
    scan: &[u8],
    switch: &[u8],
    qtab: &[i32],
    prev_dc: i32,
    out: &mut [i16],
) -> Result<i32, &'static str> {
    out.fill(0);
    let dc = decode_dc(&mut streams[0], tables, prev_dc)?;
    out[0] = dequant(dc, qtab[0]);

    let max_pos = scan.len() - 1;
    let mut pos = 0_usize;
    let max_stream = streams.len() - 1;
    loop {
        let stream_idx = usize::from(switch[pos.min(max_pos)]).min(max_stream);
        if !streams[stream_idx].has_bits() {
            break;
        }
        let (run, level) = decode_ac_symbol(&mut streams[stream_idx], tables)?;
        if run < 0 {
            break;
        }
        pos += run as usize + 1;
        if pos > max_pos {
            break;
        }
        if level != 0 {
            let idx = usize::from(scan[pos]);
            out[idx] = dequant(level, qtab[idx]);
        }
    }
    Ok(dc)
}

struct TileJob {
    mb_x0: usize,
    mb_y0: usize,
    mb_w: usize,
    mb_h: usize,
    stream_ranges: [(usize, usize); 4],
    num_streams: usize,
}

/// Entropy-decode all tiles of a BRAW frame into macroblock coefficient buffers.
pub fn decode_frame_coefficients(
    payload: &[u8],
    header: &FrameHeader,
) -> Result<DecodedCoefficients, &'static str> {
    let tables = vlc_tables();
    let (mb_px_w, mb_px_h) = header.mode.mb_size();
    let mb_cols = header.mb_cols();
    let mb_rows = header.mb_rows();
    let mb_count = mb_cols * mb_rows;
    let luma_len = header.mode.luma_block_len();
    let chroma_len = header.mode.chroma_block_len();

    let mut x_starts = Vec::with_capacity(header.tiles_x);
    let mut x_acc = 0_u32;
    for &tw in &header.tile_widths {
        x_starts.push(x_acc);
        x_acc += tw;
    }

    let mut jobs = Vec::with_capacity(header.tiles_x * header.tiles_y);
    for cx in 0..header.tiles_x {
        let tw = header.tile_widths[cx];
        let mb_x0 = (x_starts[cx] / mb_px_w) as usize;
        let mb_w = (tw / mb_px_w) as usize;
        for cy in 0..header.tiles_y {
            let y0 = (cy as u32) * header.tile_height;
            let th = header.tile_height.min(header.height.saturating_sub(y0));
            if th == 0 {
                continue;
            }
            let mb_y0 = (y0 / mb_px_h) as usize;
            let mb_h = (th / mb_px_h) as usize;

            let mut stream_ranges = [(0_usize, 0_usize); 4];
            if header.mode == CodingMode::BayerSingle {
                let ti = cx * header.tiles_y + cy;
                let start = header.tile_offsets[ti] as usize;
                let end = header
                    .tile_offsets
                    .get(ti + 1)
                    .map(|&o| o as usize)
                    .unwrap_or(header.payload_size);
                stream_ranges[0] = (start, end.max(start));
            } else {
                let base = (cx * header.tiles_y + cy) * 4;
                for s in 0..header.num_streams {
                    let start = header.tile_offsets[base + s] as usize;
                    let end = header
                        .tile_offsets
                        .get(base + s + 1)
                        .map(|&o| o as usize)
                        .unwrap_or(header.payload_size);
                    stream_ranges[s] = (start, end.max(start));
                }
            }
            jobs.push(TileJob {
                mb_x0,
                mb_y0,
                mb_w,
                mb_h,
                stream_ranges,
                num_streams: header.num_streams,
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

    let ctx = TileContext {
        payload,
        mode: header.mode,
        tables,
        scan_y,
        scan_c,
        sw_y,
        sw_c,
        q_luma: &header.q_luma,
        q_chroma: &header.q_chroma,
        luma_len,
        chroma_len,
    };
    let tile_results = decode_tiles(&ctx, &jobs)?;

    let mut luma = vec![0_i16; mb_count * 2 * luma_len];
    let mut chroma1 = vec![0_i16; mb_count * chroma_len];
    let mut chroma2 = vec![0_i16; mb_count * chroma_len];
    let mut deblock_flags = vec![0_u8; mb_count];

    for (job, out) in jobs.iter().zip(tile_results) {
        for ly in 0..job.mb_h {
            let row_src = ly * job.mb_w;
            let row_dst = (job.mb_y0 + ly) * mb_cols + job.mb_x0;
            let luma_stride = 2 * luma_len;
            luma[row_dst * luma_stride..(row_dst + job.mb_w) * luma_stride].copy_from_slice(
                &out.luma[row_src * luma_stride..(row_src + job.mb_w) * luma_stride],
            );
            chroma1[row_dst * chroma_len..(row_dst + job.mb_w) * chroma_len].copy_from_slice(
                &out.chroma1[row_src * chroma_len..(row_src + job.mb_w) * chroma_len],
            );
            chroma2[row_dst * chroma_len..(row_dst + job.mb_w) * chroma_len].copy_from_slice(
                &out.chroma2[row_src * chroma_len..(row_src + job.mb_w) * chroma_len],
            );
            deblock_flags[row_dst..row_dst + job.mb_w]
                .copy_from_slice(&out.flags[row_src..row_src + job.mb_w]);
        }
    }

    Ok(DecodedCoefficients {
        width: header.width,
        height: header.height,
        mode: header.mode,
        mb_cols,
        mb_rows,
        deblock_weights: header.deblock_weights,
        luma,
        chroma1,
        chroma2,
        deblock_flags,
    })
}

struct TileOutput {
    luma: Vec<i16>,
    chroma1: Vec<i16>,
    chroma2: Vec<i16>,
    flags: Vec<u8>,
}

struct TileContext<'a> {
    payload: &'a [u8],
    mode: CodingMode,
    tables: &'a VlcTables,
    scan_y: &'a [u8],
    scan_c: &'a [u8],
    sw_y: &'a [u8],
    sw_c: &'a [u8],
    q_luma: &'a [i32],
    q_chroma: &'a [i32],
    luma_len: usize,
    chroma_len: usize,
}

fn decode_one_tile(ctx: &TileContext<'_>, job: &TileJob) -> Result<TileOutput, &'static str> {
    let mb_total = job.mb_w * job.mb_h;
    let luma_len = ctx.luma_len;
    let chroma_len = ctx.chroma_len;
    let mut luma = vec![0_i16; mb_total * 2 * luma_len];
    let mut chroma1 = vec![0_i16; mb_total * chroma_len];
    let mut chroma2 = vec![0_i16; mb_total * chroma_len];
    let mut flags = vec![0_u8; mb_total];

    let mut py = 0_i32;
    let mut pc1 = 0_i32;
    let mut pc2 = 0_i32;

    if ctx.mode == CodingMode::BayerSingle {
        let (start, end) = job.stream_ranges[0];
        let mut br = BitReader::new(ctx.payload, start, end);
        for (idx, flag) in flags.iter_mut().enumerate() {
            let l0 = idx * 2 * luma_len;
            py = decode_block_single(
                &mut br,
                ctx.tables,
                ctx.scan_y,
                ctx.q_luma,
                py,
                &mut luma[l0..l0 + luma_len],
            )?;
            py = decode_block_single(
                &mut br,
                ctx.tables,
                ctx.scan_y,
                ctx.q_luma,
                py,
                &mut luma[l0 + luma_len..l0 + 2 * luma_len],
            )?;
            let c0 = idx * chroma_len;
            pc1 = decode_block_single(
                &mut br,
                ctx.tables,
                ctx.scan_c,
                ctx.q_chroma,
                pc1,
                &mut chroma1[c0..c0 + chroma_len],
            )?;
            pc2 = decode_block_single(
                &mut br,
                ctx.tables,
                ctx.scan_c,
                ctx.q_chroma,
                pc2,
                &mut chroma2[c0..c0 + chroma_len],
            )?;
            *flag = br.read_bits(8) as u8;
        }
    } else {
        let mut readers: Vec<BitReader<'_>> = (0..job.num_streams)
            .map(|s| BitReader::new(ctx.payload, job.stream_ranges[s].0, job.stream_ranges[s].1))
            .collect();
        for (idx, flag) in flags.iter_mut().enumerate() {
            let l0 = idx * 2 * luma_len;
            py = decode_block_multi(
                &mut readers,
                ctx.tables,
                ctx.scan_y,
                ctx.sw_y,
                ctx.q_luma,
                py,
                &mut luma[l0..l0 + luma_len],
            )?;
            py = decode_block_multi(
                &mut readers,
                ctx.tables,
                ctx.scan_y,
                ctx.sw_y,
                ctx.q_luma,
                py,
                &mut luma[l0 + luma_len..l0 + 2 * luma_len],
            )?;
            let c0 = idx * chroma_len;
            pc1 = decode_block_multi(
                &mut readers,
                ctx.tables,
                ctx.scan_c,
                ctx.sw_c,
                ctx.q_chroma,
                pc1,
                &mut chroma1[c0..c0 + chroma_len],
            )?;
            pc2 = decode_block_multi(
                &mut readers,
                ctx.tables,
                ctx.scan_c,
                ctx.sw_c,
                ctx.q_chroma,
                pc2,
                &mut chroma2[c0..c0 + chroma_len],
            )?;
            *flag = readers[0].read_bits(8) as u8;
        }
    }

    Ok(TileOutput {
        luma,
        chroma1,
        chroma2,
        flags,
    })
}

#[cfg(target_arch = "wasm32")]
fn decode_tiles(ctx: &TileContext<'_>, jobs: &[TileJob]) -> Result<Vec<TileOutput>, &'static str> {
    jobs.iter().map(|job| decode_one_tile(ctx, job)).collect()
}

#[cfg(not(target_arch = "wasm32"))]
fn decode_tiles(ctx: &TileContext<'_>, jobs: &[TileJob]) -> Result<Vec<TileOutput>, &'static str> {
    let workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .min(jobs.len().max(1));
    if workers <= 1 || jobs.len() <= 2 {
        return jobs.iter().map(|job| decode_one_tile(ctx, job)).collect();
    }

    let chunk_size = jobs.len().div_ceil(workers);
    let mut chunk_results: Vec<Result<Vec<TileOutput>, &'static str>> = Vec::with_capacity(workers);
    std::thread::scope(|scope| {
        let handles: Vec<_> = jobs
            .chunks(chunk_size)
            .map(|chunk| {
                scope.spawn(move || {
                    chunk
                        .iter()
                        .map(|job| decode_one_tile(ctx, job))
                        .collect::<Result<Vec<_>, _>>()
                })
            })
            .collect();
        for handle in handles {
            chunk_results.push(
                handle
                    .join()
                    .map_err(|_| "BRAW tile decoder thread panicked")?,
            );
        }
        Ok::<(), &'static str>(())
    })?;

    let mut out = Vec::with_capacity(jobs.len());
    for batch in chunk_results {
        out.extend(batch?);
    }
    Ok(out)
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
