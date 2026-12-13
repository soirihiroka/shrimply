// SPDX-License-Identifier: LGPL-3.0-or-later

//! Pure-Rust MPEG-1/2/2.5 Layer III (MP3) decoder with zero-alloc hot path and fast minimal seek.

pub mod tables;

use std::f64::consts::PI;

use crate::bits::BitReader;
use crate::codec::PacketDecoder;
use crate::codec::mp3::tables::{
    BAND_WIDTH_LONG, BAND_WIDTH_SHORT, EXP2_Q_OFFSET, HUFF_TABLE_SELECT, LSF_NSF_TABLE, PRETAB,
    SLEN_TABLE, tables as mp3_tables,
};
use crate::container::mp3::parse_mp3_header;
use crate::container::{Error, Result};
use crate::math::{fast_dct32, fast_imdct36_windowed, mp3_synth_window_32, stereo_ms_butterfly};

const RESERVOIR_CAP: usize = 4096;
const SQRT1_2: f32 = std::f32::consts::FRAC_1_SQRT_2;

#[derive(Clone, Default)]
struct GranuleInfo {
    part2_3_length: u32,
    big_values: usize,
    global_gain: i32,
    scalefac_compress: u32,
    window_switching: bool,
    block_type: u8,
    mixed_block: bool,
    table_select: [usize; 3],
    subblock_gain: [i32; 3],
    region0_count: usize,
    region1_count: usize,
    preflag: bool,
    scalefac_scale: u32,
    count1table_select: usize,
    scalefac_l: [u8; 22],
    scalefac_s: [[u8; 3]; 13],
}

pub struct Mp3Decoder {
    channels: usize,
    reservoir: [u8; RESERVOIR_CAP],
    reservoir_len: usize,
    /// IMDCT overlap buffer `[ch][32 subbands * 18 samples]`.
    overlap: [[f32; 576]; 2],
    /// Polyphase synthesis ring buffer `[ch][1024]` + current write offset.
    synth_v: [[f32; 1024]; 2],
    synth_offset: [usize; 2],
    /// Reusable per-granule spectral buffers (zero allocations per frame).
    xr: [[f32; 576]; 2],
    reorder_tmp: [f32; 576],
    sb_time: [[f32; 32]; 18],
    planes: Vec<Vec<f32>>,
    /// Fast precomputed IMDCT-12 cosine matrix.
    cos12: [[f32; 6]; 12],
}

impl Mp3Decoder {
    pub fn new(channels: usize) -> Self {
        let ch = channels.clamp(1, 2);
        let mut cos12 = [[0.0f32; 6]; 12];
        for (i, row) in cos12.iter_mut().enumerate() {
            for (k, slot) in row.iter_mut().enumerate() {
                *slot = (PI / 24.0 * (2 * i + 1 + 6) as f64 * (2 * k + 1) as f64).cos() as f32;
            }
        }
        Self {
            channels: ch,
            reservoir: [0u8; RESERVOIR_CAP],
            reservoir_len: 0,
            overlap: [[0.0; 576]; 2],
            synth_v: [[0.0; 1024]; 2],
            synth_offset: [0; 2],
            xr: [[0.0; 576]; 2],
            reorder_tmp: [0.0; 576],
            sb_time: [[0.0; 32]; 18],
            planes: (0..ch).map(|_| vec![0.0f32; 1152]).collect(),
            cos12,
        }
    }

    /// Append a frame's main_data bytes into the bit reservoir (used by both normal decode and fast seek warmup).
    #[inline]
    fn push_main_data(&mut self, data: &[u8]) {
        if data.len() >= RESERVOIR_CAP {
            let start = data.len() - RESERVOIR_CAP;
            self.reservoir.copy_from_slice(&data[start..]);
            self.reservoir_len = RESERVOIR_CAP;
            return;
        }
        let new_len = self.reservoir_len + data.len();
        if new_len > RESERVOIR_CAP {
            let drop_bytes = new_len - RESERVOIR_CAP;
            self.reservoir
                .copy_within(drop_bytes..self.reservoir_len, 0);
            self.reservoir_len -= drop_bytes;
        }
        self.reservoir[self.reservoir_len..self.reservoir_len + data.len()].copy_from_slice(data);
        self.reservoir_len += data.len();
    }

    /// Fast seek warmup: when `preroll_remaining > 1`, ONLY copy `main_data` into the bit reservoir
    /// without running Huffman, IMDCT, or polyphase synthesis!
    fn feed_reservoir_only(&mut self, packet: &[u8]) -> Result<()> {
        if packet.len() < 4 {
            return Err(Error::InvalidData("short MP3 frame".into()));
        }
        let hdr = parse_mp3_header([packet[0], packet[1], packet[2], packet[3]])
            .ok_or_else(|| Error::InvalidData("invalid MP3 frame header".into()))?;
        let crc = if hdr.protection_absent { 0 } else { 2 };
        let main_off = 4 + crc + hdr.side_info_len;
        if main_off <= packet.len() {
            let main_end = hdr.frame_size.min(packet.len());
            self.push_main_data(&packet[main_off..main_end]);
        }
        Ok(())
    }

    fn decode_frame_internal(
        &mut self,
        packet: &[u8],
        write_output: bool,
        skip_frames: usize,
        overlap_only_last_gr: bool,
    ) -> Result<usize> {
        if packet.len() < 4 {
            return Err(Error::InvalidData("MP3 packet too short".into()));
        }
        let hdr = parse_mp3_header([packet[0], packet[1], packet[2], packet[3]])
            .ok_or_else(|| Error::InvalidData("invalid MP3 frame header".into()))?;
        let crc = if hdr.protection_absent { 0 } else { 2 };
        let side_off = 4 + crc;
        let main_off = side_off + hdr.side_info_len;
        if main_off > packet.len() {
            return Err(Error::InvalidData("truncated MP3 side info".into()));
        }
        let channels = hdr.channels as usize;
        if channels > self.planes.len() {
            self.planes.resize_with(channels, || vec![0.0f32; 1152]);
        }
        self.channels = channels;

        let is_mpeg1 = hdr.version == 3;
        let num_granules = if is_mpeg1 { 2usize } else { 1usize };

        // Parse side information.
        let mut sr = BitReader::new(&packet[side_off..main_off]);
        let main_data_begin = if is_mpeg1 {
            sr.read(9) as usize
        } else {
            sr.read(8) as usize
        };
        if is_mpeg1 {
            sr.consume(if channels == 1 { 5 } else { 3 });
        } else {
            sr.consume(if channels == 1 { 1 } else { 2 });
        }
        let mut scfsi = [[false; 4]; 2];
        if is_mpeg1 {
            for row in scfsi.iter_mut().take(channels) {
                for flag in row.iter_mut() {
                    *flag = sr.read_bool();
                }
            }
        }
        let mut granules: [[GranuleInfo; 2]; 2] = Default::default();
        for gr_row in granules.iter_mut().take(num_granules) {
            for g in gr_row.iter_mut().take(channels) {
                g.part2_3_length = sr.read(12);
                g.big_values = (sr.read(9) as usize).min(288);
                g.global_gain = sr.read(8) as i32;
                g.scalefac_compress = sr.read(if is_mpeg1 { 4 } else { 9 });
                g.window_switching = sr.read_bool();
                if g.window_switching {
                    g.block_type = sr.read(2) as u8;
                    g.mixed_block = sr.read_bool();
                    g.table_select[0] = sr.read(5) as usize;
                    g.table_select[1] = sr.read(5) as usize;
                    g.table_select[2] = 0;
                    for sg in &mut g.subblock_gain {
                        *sg = sr.read(3) as i32;
                    }
                    g.region0_count = if g.block_type == 2 && !g.mixed_block {
                        8
                    } else {
                        7
                    };
                    g.region1_count = 20 - g.region0_count;
                } else {
                    g.block_type = 0;
                    g.mixed_block = false;
                    g.table_select[0] = sr.read(5) as usize;
                    g.table_select[1] = sr.read(5) as usize;
                    g.table_select[2] = sr.read(5) as usize;
                    g.region0_count = sr.read(4) as usize;
                    g.region1_count = sr.read(3) as usize;
                }
                g.preflag = if is_mpeg1 { sr.read_bool() } else { false };
                g.scalefac_scale = sr.read(1);
                g.count1table_select = sr.read(1) as usize;
            }
        }

        // Feed this frame's main_data into reservoir, then locate start via `main_data_begin`.
        let main_end = hdr.frame_size.min(packet.len());
        let frame_main = &packet[main_off..main_end];
        let prev_reservoir_len = self.reservoir_len;
        self.push_main_data(frame_main);

        if main_data_begin > prev_reservoir_len {
            // Incomplete reservoir at start of stream or after a truncated seek — output silence.
            if write_output {
                for plane in self.planes.iter_mut().take(channels) {
                    plane[..hdr.samples_per_frame as usize].fill(0.0);
                }
            }
            return Ok(hdr.samples_per_frame as usize);
        }

        let start_in_res = self
            .reservoir_len
            .saturating_sub(frame_main.len() + main_data_begin);
        let main_slice = &self.reservoir[start_in_res..self.reservoir_len];
        let mut mr = BitReader::new(main_slice);

        let sr_table_idx = match hdr.version {
            3 => hdr.sample_rate_idx,
            2 => 3 + hdr.sample_rate_idx,
            _ => 6 + hdr.sample_rate_idx,
        };
        let tabs = mp3_tables();
        let is_joint_stereo = hdr.mode == 1;
        let ms_stereo = is_joint_stereo && (hdr.mode_ext & 2) != 0;
        let intensity_stereo = is_joint_stereo && (hdr.mode_ext & 1) != 0;

        for gr in 0..num_granules {
            let skip_entire_gr = overlap_only_last_gr && gr + 1 < num_granules;
            let mut max_nonzero = [0usize; 2];
            let mut lsf_is_scale = false;

            for ch in 0..channels {
                let start_bit = mr.bit_pos();
                let end_bit = start_bit + granules[gr][ch].part2_3_length as usize;

                if is_mpeg1 {
                    let prev_sf = if gr == 1 {
                        Some(granules[0][ch].scalefac_l)
                    } else {
                        None
                    };
                    read_scalefactors_mpeg1(
                        &mut mr,
                        &mut granules[gr][ch],
                        prev_sf.as_ref(),
                        &scfsi[ch],
                        gr,
                    );
                } else if !skip_entire_gr {
                    lsf_is_scale = read_scalefactors_lsf(
                        &mut mr,
                        &mut granules[gr][ch],
                        intensity_stereo && ch == 1,
                    );
                }

                if !skip_entire_gr {
                    max_nonzero[ch] = decode_huffman_and_requant(
                        &mut mr,
                        &granules[gr][ch],
                        sr_table_idx,
                        end_bit,
                        &mut self.xr[ch],
                        tabs,
                    );
                }

                // Advance bit reader to exact `end_bit` boundary for the next channel/granule.
                let cur_bit = mr.bit_pos();
                if cur_bit < end_bit {
                    mr.skip_bits(end_bit - cur_bit);
                } else if cur_bit > end_bit {
                    // Re-align safely if corrupt stream overran by a few bits.
                    mr = BitReader::new(main_slice);
                    mr.skip_bits(end_bit);
                }
            }
            if skip_entire_gr {
                continue;
            }

            // Joint stereo processing (M/S and/or Intensity Stereo).
            let max_nz_stereo = max_nonzero[0].max(max_nonzero[1]);
            if channels == 2 && (ms_stereo || intensity_stereo) {
                let (left_slice, right_slice) = self.xr.split_at_mut(1);
                apply_stereo(
                    &mut left_slice[0],
                    &mut right_slice[0],
                    &granules[gr][0],
                    &granules[gr][1],
                    sr_table_idx,
                    is_mpeg1,
                    ms_stereo,
                    intensity_stereo,
                    lsf_is_scale,
                    max_nonzero[1],
                    max_nz_stereo,
                    tabs,
                );
                max_nonzero[0] = max_nz_stereo;
                max_nonzero[1] = max_nz_stereo;
            }

            // Reorder short blocks, anti-alias long blocks, IMDCT + overlap-add, polyphase synthesis!
            let gr_out_off = gr * 576;
            for ch in 0..channels {
                let g = &granules[gr][ch];
                let is_short = g.window_switching && g.block_type == 2;
                let nz_sb = if is_short {
                    32
                } else {
                    max_nonzero[ch].div_ceil(18).min(32)
                };
                if is_short {
                    reorder_short_block(
                        &mut self.xr[ch],
                        &mut self.reorder_tmp,
                        sr_table_idx,
                        g.mixed_block,
                        tabs,
                    );
                }
                if !is_short || g.mixed_block {
                    let sb_limit = if is_short && g.mixed_block {
                        2
                    } else {
                        (nz_sb + 1).min(32)
                    };
                    antialias(&mut self.xr[ch], sb_limit, tabs);
                }

                // Hybrid IMDCT (32 subbands x 18 time slots) with overlap-add + frequency inversion.
                let write_gr = write_output && !(gr == 0 && skip_frames >= 576);
                let need_synth = !overlap_only_last_gr && (write_output || gr + 1 == num_granules);
                let active_sbs = if is_short { 32 } else { (nz_sb + 1).min(32) };
                for sb in 0..32 {
                    let ov = &mut self.overlap[ch][sb * 18..(sb + 1) * 18];
                    let mut out18 = [0.0f32; 18];
                    if sb >= active_sbs {
                        if need_synth {
                            out18.copy_from_slice(ov);
                        }
                        ov.fill(0.0);
                    } else {
                        let in_sb = &self.xr[ch][sb * 18..(sb + 1) * 18];
                        let bt = if is_short && (!g.mixed_block || sb >= 2) {
                            2u8
                        } else if is_short && g.mixed_block && sb < 2 {
                            0u8
                        } else {
                            g.block_type
                        };
                        if bt == 2 {
                            imdct_12_x3(in_sb, ov, &mut out18, &self.cos12, &tabs.imdct_win[2]);
                        } else if in_sb.iter().all(|&v| v == 0.0) {
                            if need_synth {
                                out18.copy_from_slice(ov);
                            }
                            ov.fill(0.0);
                        } else {
                            fast_imdct36_windowed(
                                in_sb,
                                ov,
                                need_synth.then_some(&mut out18),
                                &tabs.imdct_win[bt as usize],
                            );
                        }
                    }

                    if need_synth {
                        // Frequency inversion for odd subbands at odd time indices.
                        if (sb & 1) != 0 {
                            for t in (1..18).step_by(2) {
                                out18[t] = -out18[t];
                            }
                        }
                        for t in 0..18 {
                            self.sb_time[t][sb] = out18[t];
                        }
                    }
                }

                // Polyphase synthesis filterbank: 18 slots x 32 samples = 576 PCM samples.
                if write_gr {
                    let out_plane = &mut self.planes[ch][gr_out_off..gr_out_off + 576];
                    for t in 0..18 {
                        let dst: &mut [f32; 32] =
                            (&mut out_plane[t * 32..(t + 1) * 32]).try_into().unwrap();
                        polyphase_synth(
                            &self.sb_time[t],
                            &mut self.synth_v[ch],
                            &mut self.synth_offset[ch],
                            Some(dst),
                            tabs,
                        );
                    }
                } else if need_synth {
                    // On final warmup granule or skipped granule 0, only the last 16 slots fill
                    // the 1024-sample `synth_v` ring, and no 512-tap PCM window multiply is needed.
                    for sb_row in &self.sb_time[2..18] {
                        polyphase_synth(
                            sb_row,
                            &mut self.synth_v[ch],
                            &mut self.synth_offset[ch],
                            None,
                            tabs,
                        );
                    }
                }
            }
        }

        Ok(hdr.samples_per_frame as usize)
    }
}

impl PacketDecoder for Mp3Decoder {
    fn decode_packet(&mut self, packet: &[u8]) -> Result<usize> {
        self.decode_frame_internal(packet, true, 0, false)
    }

    fn decode_packet_skip(&mut self, packet: &[u8], skip_frames: usize) -> Result<usize> {
        self.decode_frame_internal(packet, true, skip_frames, false)
    }

    fn channels(&self) -> &[Vec<f32>] {
        &self.planes[..self.channels]
    }

    fn reset(&mut self) {
        self.reservoir_len = 0;
        self.overlap = [[0.0; 576]; 2];
        self.synth_v = [[0.0; 1024]; 2];
        self.synth_offset = [0; 2];
    }

    fn preroll_packets(&self, _packet_bytes: &[u8]) -> usize {
        // 5 reservoir-only donor frames (safe even for 32->320 kbps VBR transitions; ~75ns memcpy total)
        // + 1 IMDCT/synth warmup frame `k-1`.
        6
    }

    fn warmup_packet(
        &mut self,
        packet: &[u8],
        remaining_preroll: usize,
        target_skip: usize,
    ) -> Result<()> {
        if remaining_preroll > 0 {
            // Earlier preroll packets ONLY supply bit-reservoir bytes (~15ns memcpy, zero DSP!).
            self.feed_reservoir_only(packet)
        } else {
            // Final preroll packet (`k-1`): when `target_skip >= 576`, granule 0 of target `k`
            // completely overwrites `synth_v`, so `k-1` only needs granule 1's IMDCT overlap!
            let _ = self.decode_frame_internal(packet, false, 0, target_skip >= 576)?;
            Ok(())
        }
    }
}

fn read_scalefactors_mpeg1(
    r: &mut BitReader<'_>,
    g: &mut GranuleInfo,
    prev_l: Option<&[u8; 22]>,
    scfsi: &[bool; 4],
    gr: usize,
) {
    let slen1 = SLEN_TABLE[0][g.scalefac_compress as usize] as u32;
    let slen2 = SLEN_TABLE[1][g.scalefac_compress as usize] as u32;

    if g.window_switching && g.block_type == 2 {
        if g.mixed_block {
            for slot in &mut g.scalefac_l[..8] {
                *slot = r.read(slen1) as u8;
            }
            for row in &mut g.scalefac_s[3..6] {
                for slot in row.iter_mut() {
                    *slot = r.read(slen1) as u8;
                }
            }
            for row in &mut g.scalefac_s[6..12] {
                for slot in row.iter_mut() {
                    *slot = r.read(slen2) as u8;
                }
            }
        } else {
            for row in &mut g.scalefac_s[0..6] {
                for slot in row.iter_mut() {
                    *slot = r.read(slen1) as u8;
                }
            }
            for row in &mut g.scalefac_s[6..12] {
                for slot in row.iter_mut() {
                    *slot = r.read(slen2) as u8;
                }
            }
        }
        g.scalefac_s[12] = [0; 3];
    } else {
        const RANGES: [(usize, usize, bool); 4] = [
            (0, 6, true),
            (6, 11, true),
            (11, 16, false),
            (16, 21, false),
        ];
        for (band_idx, &(start, end, is_s1)) in RANGES.iter().enumerate() {
            if gr == 1
                && scfsi[band_idx]
                && let Some(prev) = prev_l
            {
                g.scalefac_l[start..end].copy_from_slice(&prev[start..end]);
            } else {
                let bits = if is_s1 { slen1 } else { slen2 };
                for slot in &mut g.scalefac_l[start..end] {
                    *slot = r.read(bits) as u8;
                }
            }
        }
        g.scalefac_l[21] = 0;
    }
}

fn read_scalefactors_lsf(
    r: &mut BitReader<'_>,
    g: &mut GranuleInfo,
    is_intensity_right: bool,
) -> bool {
    let sc = g.scalefac_compress;
    let block_kind = if g.window_switching && g.block_type == 2 {
        if g.mixed_block { 2 } else { 1 }
    } else {
        0
    };
    let mut slen = [0u32; 4];
    let table_idx;
    let mut intensity_scale = false;

    if !is_intensity_right {
        if sc < 400 {
            slen[0] = (sc >> 4) / 5;
            slen[1] = (sc >> 4) % 5;
            slen[2] = (sc & 15) >> 2;
            slen[3] = sc & 3;
            g.preflag = false;
            table_idx = 0;
        } else if sc < 500 {
            let v = sc - 400;
            slen[0] = (v >> 2) / 5;
            slen[1] = (v >> 2) % 5;
            slen[2] = v & 3;
            slen[3] = 0;
            g.preflag = false;
            table_idx = 1;
        } else {
            let v = sc - 500;
            slen[0] = v / 3;
            slen[1] = v % 3;
            slen[2] = 0;
            slen[3] = 0;
            g.preflag = true;
            table_idx = 2;
        }
    } else {
        intensity_scale = (sc & 1) != 0;
        let isc = sc >> 1;
        if isc < 180 {
            slen[0] = isc / 36;
            slen[1] = (isc % 36) / 6;
            slen[2] = isc % 6;
            slen[3] = 0;
            table_idx = 3;
        } else if isc < 244 {
            let v = isc - 180;
            slen[0] = (v & 0x3F) >> 4;
            slen[1] = (v & 0x0F) >> 2;
            slen[2] = v & 3;
            slen[3] = 0;
            table_idx = 4;
        } else {
            let v = isc - 244;
            slen[0] = v / 3;
            slen[1] = v % 3;
            slen[2] = 0;
            slen[3] = 0;
            table_idx = 5;
        }
    }

    let nsf = LSF_NSF_TABLE[table_idx][block_kind];
    let mut vals = [0u8; 40];
    let mut k = 0usize;
    for part in 0..4 {
        let bits = slen[part];
        for _ in 0..nsf[part] {
            if k < vals.len() {
                vals[k] = r.read(bits) as u8;
                k += 1;
            }
        }
    }

    if g.window_switching && g.block_type == 2 {
        let mut idx = 0usize;
        if g.mixed_block {
            g.scalefac_l[..6].copy_from_slice(&vals[..6]);
            idx = 6;
            for row in &mut g.scalefac_s[3..12] {
                for slot in row.iter_mut() {
                    *slot = vals[idx];
                    idx += 1;
                }
            }
        } else {
            for row in &mut g.scalefac_s[0..12] {
                for slot in row.iter_mut() {
                    *slot = vals[idx];
                    idx += 1;
                }
            }
        }
        g.scalefac_s[12] = [0; 3];
    } else {
        g.scalefac_l[..21].copy_from_slice(&vals[..21]);
        g.scalefac_l[21] = 0;
    }
    intensity_scale
}

fn decode_huffman_and_requant(
    r: &mut BitReader<'_>,
    g: &GranuleInfo,
    sr_idx: usize,
    end_bit: usize,
    xr: &mut [f32; 576],
    tabs: &tables::Mp3Tables,
) -> usize {
    // Region boundaries in frequency lines (always even, <= 576).
    let (r1_end, r2_end) = if g.window_switching && g.block_type == 2 {
        let r1 = if g.mixed_block {
            36
        } else {
            3 * tabs.band_start_short[sr_idx][3]
        };
        (r1.min(576), 576usize)
    } else {
        let b1 = (g.region0_count + 1).min(22);
        let b2 = (b1 + g.region1_count + 1).min(22);
        (
            tabs.band_start_long[sr_idx][b1],
            tabs.band_start_long[sr_idx][b2],
        )
    };
    let big_end = (g.big_values * 2).min(576);
    let regions = [
        (0, r1_end.min(big_end), g.table_select[0]),
        (r1_end.min(big_end), r2_end.min(big_end), g.table_select[1]),
        (r2_end.min(big_end), big_end, g.table_select[2]),
    ];

    let mut lr = r.clone();
    let mut is_vals = [0i32; 576];
    for &(start, end, tbl_sel) in &regions {
        if start >= end {
            continue;
        }
        let (tbl_idx, linbits) = HUFF_TABLE_SELECT[tbl_sel.min(31)];
        if tbl_idx == 0 {
            continue;
        }
        let table = &tabs.big[tbl_idx as usize];
        let mut i = start;
        if linbits == 0 {
            while i < end {
                if lr.bit_pos() >= end_bit {
                    break;
                }
                let sym = table.decode(&mut lr);
                lr.ensure(2);
                let mut x = (sym >> 4) as i32;
                let mut y = (sym & 0x0F) as i32;
                if x != 0 && lr.read_bit_fast() != 0 {
                    x = -x;
                }
                if y != 0 && lr.read_bit_fast() != 0 {
                    y = -y;
                }
                is_vals[i] = x;
                is_vals[i + 1] = y;
                i += 2;
            }
        } else {
            let lb = linbits as u32;
            while i < end {
                if lr.bit_pos() >= end_bit {
                    break;
                }
                let sym = table.decode(&mut lr);
                let mut x = (sym >> 4) as i32;
                let mut y = (sym & 0x0F) as i32;
                if x == 15 {
                    x += lr.read(lb) as i32;
                }
                if x != 0 && lr.read_bit() != 0 {
                    x = -x;
                }
                if y == 15 {
                    y += lr.read(lb) as i32;
                }
                if y != 0 && lr.read_bit() != 0 {
                    y = -y;
                }
                is_vals[i] = x;
                is_vals[i + 1] = y;
                i += 2;
            }
        }
    }

    // Count1 (quad) region.
    let quad_table = &tabs.quad[g.count1table_select];
    let mut pos = big_end;
    while pos + 4 <= 576 && lr.bit_pos() < end_bit {
        let sym = quad_table.decode(&mut lr);
        lr.ensure(4);
        let v = ((sym >> 3) & 1) as i32;
        let w = ((sym >> 2) & 1) as i32;
        let x = ((sym >> 1) & 1) as i32;
        let y = (sym & 1) as i32;
        is_vals[pos] = if v != 0 && lr.read_bit_fast() != 0 {
            -v
        } else {
            v
        };
        is_vals[pos + 1] = if w != 0 && lr.read_bit_fast() != 0 {
            -w
        } else {
            w
        };
        is_vals[pos + 2] = if x != 0 && lr.read_bit_fast() != 0 {
            -x
        } else {
            x
        };
        is_vals[pos + 3] = if y != 0 && lr.read_bit_fast() != 0 {
            -y
        } else {
            y
        };
        pos += 4;
    }
    *r = lr;

    let max_nz = pos;
    xr[max_nz..576].fill(0.0);

    // Requantize non-zero lines directly using precomputed 2^(0.25*q) LUT (zero `powf()` calls!).
    let sf_q_mult = if g.scalefac_scale == 0 { 2i32 } else { 4i32 };
    let base_q = g.global_gain - 210;
    let gain_lut = |q: i32| -> f32 {
        let idx = q + EXP2_Q_OFFSET;
        if (0..512).contains(&idx) {
            tabs.exp2_quarter[idx as usize]
        } else {
            2.0f32.powf(0.25 * q as f32)
        }
    };

    if g.window_switching && g.block_type == 2 {
        let mut line = 0usize;
        if g.mixed_block {
            let mut sfb = 0usize;
            while line < 36 && sfb < 22 {
                let w = BAND_WIDTH_LONG[sr_idx][sfb] as usize;
                let end = (line + w).min(36);
                let sf = g.scalefac_l[sfb] as i32 + if g.preflag { PRETAB[sfb] as i32 } else { 0 };
                let gain = gain_lut(base_q - sf_q_mult * sf);
                requant_slice(&is_vals[line..end], &mut xr[line..end], gain, &tabs.pow43);
                line = end;
                sfb += 1;
            }
            for sfb in 3..13 {
                let w = BAND_WIDTH_SHORT[sr_idx][sfb] as usize;
                for win in 0..3 {
                    let end = (line + w).min(576);
                    if line >= max_nz {
                        return max_nz;
                    }
                    let gain = gain_lut(
                        base_q
                            - 8 * g.subblock_gain[win]
                            - sf_q_mult * g.scalefac_s[sfb][win] as i32,
                    );
                    requant_slice(&is_vals[line..end], &mut xr[line..end], gain, &tabs.pow43);
                    line = end;
                }
            }
        } else {
            for sfb in 0..13 {
                let w = BAND_WIDTH_SHORT[sr_idx][sfb] as usize;
                for win in 0..3 {
                    let end = (line + w).min(576);
                    if line >= max_nz {
                        return max_nz;
                    }
                    let gain = gain_lut(
                        base_q
                            - 8 * g.subblock_gain[win]
                            - sf_q_mult * g.scalefac_s[sfb][win] as i32,
                    );
                    requant_slice(&is_vals[line..end], &mut xr[line..end], gain, &tabs.pow43);
                    line = end;
                }
            }
        }
    } else {
        let mut line = 0usize;
        for sfb in 0..22 {
            let w = BAND_WIDTH_LONG[sr_idx][sfb] as usize;
            let end = (line + w).min(576);
            if line >= max_nz {
                break;
            }
            let sf = g.scalefac_l[sfb] as i32 + if g.preflag { PRETAB[sfb] as i32 } else { 0 };
            let gain = gain_lut(base_q - sf_q_mult * sf);
            requant_slice(&is_vals[line..end], &mut xr[line..end], gain, &tabs.pow43);
            line = end;
        }
    }
    max_nz
}

#[inline(always)]
fn requant_slice(src: &[i32], dst: &mut [f32], gain: f32, pow43: &[f32]) {
    for (&v, out) in src.iter().zip(dst.iter_mut()) {
        if v == 0 {
            *out = 0.0;
            continue;
        }
        let mag = v.unsigned_abs() as usize;
        let p = if mag < pow43.len() {
            pow43[mag]
        } else {
            (mag as f64).powf(4.0 / 3.0) as f32
        };
        *out = if v < 0 { -p * gain } else { p * gain };
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_stereo(
    left: &mut [f32; 576],
    right: &mut [f32; 576],
    g0: &GranuleInfo,
    g1: &GranuleInfo,
    sr_idx: usize,
    is_mpeg1: bool,
    ms_stereo: bool,
    intensity_stereo: bool,
    lsf_is_scale: bool,
    r_max_nz: usize,
    max_nz: usize,
    tabs: &tables::Mp3Tables,
) {
    let is_short = g0.window_switching && g0.block_type == 2;
    if !intensity_stereo {
        // Pure M/S stereo across non-zero lines only (SIMD128-accelerated on WASM).
        let n = max_nz.min(576);
        stereo_ms_butterfly(&mut left[..n], &mut right[..n], SQRT1_2);
        return;
    }

    // Intensity stereo (optionally combined with M/S below the intensity bound).
    let is_factor = |pos: u8| -> (f32, f32) {
        if is_mpeg1 {
            let k = tabs.is_mpeg1[(pos as usize).min(6)];
            (k, 1.0 - k)
        } else {
            let q_step = if lsf_is_scale { -4i32 } else { -2i32 };
            let q = q_step * ((pos as i32 + 1) / 2);
            let idx = q + EXP2_Q_OFFSET;
            let f = if (0..512).contains(&idx) {
                tabs.exp2_quarter[idx as usize]
            } else {
                2.0f32.powf(0.25 * q as f32)
            };
            if (pos & 1) == 0 { (1.0, f) } else { (f, 1.0) }
        }
    };

    if !is_short {
        let mut sfb_bound = 22usize;
        for sfb in (0..22).rev() {
            let start = tabs.band_start_long[sr_idx][sfb];
            let end = tabs.band_start_long[sr_idx][sfb + 1];
            if start < r_max_nz && right[start..end].iter().any(|&v| v != 0.0) {
                sfb_bound = sfb + 1;
                break;
            }
            if sfb == 0 {
                sfb_bound = 0;
            }
        }
        let split = tabs.band_start_long[sr_idx][sfb_bound];
        if ms_stereo {
            stereo_ms_butterfly(&mut left[..split], &mut right[..split], SQRT1_2);
        }
        for sfb in sfb_bound..22 {
            let pos = g1.scalefac_l[sfb];
            let start = tabs.band_start_long[sr_idx][sfb];
            let end = tabs.band_start_long[sr_idx][sfb + 1];
            if is_mpeg1 && pos == 7 {
                if ms_stereo {
                    stereo_ms_butterfly(&mut left[start..end], &mut right[start..end], SQRT1_2);
                }
            } else {
                let (kl, kr) = is_factor(pos);
                for i in start..end {
                    let v = left[i];
                    left[i] = v * kl;
                    right[i] = v * kr;
                }
            }
        }
    } else {
        // Short / mixed blocks: apply M/S where right is non-zero, IS above.
        if ms_stereo {
            let n = r_max_nz.min(576);
            stereo_ms_butterfly(&mut left[..n], &mut right[..n], SQRT1_2);
        }
        let start_sfb = if g0.mixed_block { 3 } else { 0 };
        let mut line = if g0.mixed_block { 36 } else { 0 };
        for sfb in start_sfb..13 {
            let w = BAND_WIDTH_SHORT[sr_idx][sfb] as usize;
            for &pos in &g1.scalefac_s[sfb] {
                let end = (line + w).min(576);
                if line >= r_max_nz && (!is_mpeg1 || pos != 7) {
                    let (kl, kr) = is_factor(pos);
                    for i in line..end {
                        let v = left[i];
                        left[i] = v * kl;
                        right[i] = v * kr;
                    }
                }
                line = end;
            }
        }
    }
}

fn reorder_short_block(
    xr: &mut [f32; 576],
    tmp: &mut [f32; 576],
    sr_idx: usize,
    mixed: bool,
    tabs: &tables::Mp3Tables,
) {
    let start_line = if mixed { 36 } else { 0 };
    if mixed {
        tmp[..36].copy_from_slice(&xr[..36]);
    }
    let start_sfb = if mixed { 3 } else { 0 };
    let mut src = start_line;
    for sfb in start_sfb..13 {
        let w = BAND_WIDTH_SHORT[sr_idx][sfb] as usize;
        let band_base = tabs.band_start_short[sr_idx][sfb];
        for win in 0..3 {
            for i in 0..w {
                let freq = band_base + i;
                let dst_idx = (freq / 6) * 18 + win * 6 + (freq % 6);
                if dst_idx < 576 && src < 576 {
                    tmp[dst_idx] = xr[src];
                }
                src += 1;
            }
        }
    }
    xr.copy_from_slice(tmp);
}

#[inline]
fn antialias(xr: &mut [f32; 576], sb_limit: usize, tabs: &tables::Mp3Tables) {
    for sb in 1..sb_limit {
        let base = sb * 18;
        for i in 0..8 {
            let lo = base - 1 - i;
            let hi = base + i;
            let a = xr[lo];
            let b = xr[hi];
            let cs = tabs.cs[i];
            let ca = tabs.ca[i];
            xr[lo] = a * cs - b * ca;
            xr[hi] = b * cs + a * ca;
        }
    }
}

#[inline]
fn imdct_12_x3(
    in_sb: &[f32],
    ov: &mut [f32],
    out18: &mut [f32; 18],
    cos12: &[[f32; 6]; 12],
    win: &[f32; 36],
) {
    let mut acc = [0.0f32; 36];
    for w in 0..3 {
        let inp = &in_sb[w * 6..(w + 1) * 6];
        if inp.iter().all(|&v| v == 0.0) {
            continue;
        }
        let base = 6 + w * 6;
        for i in 0..3 {
            let mut s = 0.0f32;
            for k in 0..6 {
                s += inp[k] * cos12[i][k];
            }
            acc[base + i] += s * win[i];
            acc[base + 5 - i] += (-s) * win[5 - i];
        }
        for i in 0..3 {
            let mut s = 0.0f32;
            for k in 0..6 {
                s += inp[k] * cos12[6 + i][k];
            }
            acc[base + 6 + i] += s * win[6 + i];
            acc[base + 11 - i] += s * win[11 - i];
        }
    }
    for i in 0..18 {
        out18[i] = acc[i] + ov[i];
        ov[i] = acc[18 + i];
    }
}

/// Fast 32-band polyphase synthesis filterbank using Lee's 80-mul 32-pt DCT-II.
/// When `out` is `None` (seek warmup), skips the 512-tap synthesis window output completely.
#[inline]
fn polyphase_synth(
    sb: &[f32; 32],
    v: &mut [f32; 1024],
    offset: &mut usize,
    out: Option<&mut [f32; 32]>,
    tabs: &tables::Mp3Tables,
) {
    *offset = (*offset + 1024 - 64) & 1023;
    let off = *offset;

    // 32-point DCT-II `y[m] = sum_k sb[k] * cos(pi/32 * m * (k + 0.5))` maps directly to V[0..64]:
    //   V[0..16]  =  y[16..32]
    //   V[16]     =  0
    //   V[32 - i] = -y[16 + i]  (i = 0..16, covering V[17..=32])
    //   V[48 - m] = -y[m]       (m = 0..16, covering V[33..=48])
    //   V[48 + m] = -y[m]       (m = 1..16, covering V[49..64])
    let mut y = [0.0f32; 32];
    fast_dct32(sb, &mut y);

    let dst_v = &mut v[off..off + 64];
    dst_v[0] = y[16];
    dst_v[16] = 0.0;
    dst_v[32] = -y[16];
    dst_v[48] = -y[0];
    for i in 1..16 {
        let v_hi = y[16 + i];
        dst_v[i] = v_hi;
        dst_v[32 - i] = -v_hi;
        let v_lo = -y[i];
        dst_v[48 - i] = v_lo;
        dst_v[48 + i] = v_lo;
    }

    let Some(out) = out else {
        return;
    };

    mp3_synth_window_32(v, off, &tabs.synth_win, out);
}
