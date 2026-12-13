// SPDX-License-Identifier: LGPL-3.0-or-later

//! Pure-Rust ISO/IEC 14496-3 AAC-LC decoder (FFT-accelerated IMDCT, 1-frame seek preroll).

pub mod tables;

use crate::bits::BitReader;
use crate::codec::PacketDecoder;
use crate::codec::aac::tables::{
    TNS_MAX_BANDS_LONG, TNS_MAX_BANDS_SHORT, sfb_tables, tables as aac_tables,
};
use crate::container::adts::{AAC_SAMPLE_RATES, parse_adts_header};
use crate::container::{Error, Result};
use crate::math::Imdct;

const ID_SCE: u32 = 0;
const ID_CPE: u32 = 1;
const ID_CCE: u32 = 2;
const ID_LFE: u32 = 3;
const ID_DSE: u32 = 4;
const ID_PCE: u32 = 5;
const ID_FIL: u32 = 6;
const ID_END: u32 = 7;

const ONLY_LONG_SEQ: u8 = 0;
const LONG_START_SEQ: u8 = 1;
const EIGHT_SHORT_SEQ: u8 = 2;
const LONG_STOP_SEQ: u8 = 3;

const ZERO_HCB: u8 = 0;
const NOISE_HCB: u8 = 13;
const INTENSITY_HCB2: u8 = 14;
const INTENSITY_HCB: u8 = 15;

#[derive(Clone, Copy, Default)]
struct IcsInfo {
    window_sequence: u8,
    window_shape: u8,
    max_sfb: usize,
    num_window_groups: usize,
    group_len: [usize; 8],
    num_windows: usize,
    num_swb: usize,
    swb_offset: &'static [usize],
}

#[derive(Clone)]
struct TnsFilter {
    length: usize,
    order: usize,
    direction: bool,
    lpc: [f32; 20],
}

#[derive(Clone)]
struct TnsData {
    present: bool,
    n_filt: [usize; 8],
    filters: [[Option<TnsFilter>; 3]; 8],
}

impl Default for TnsData {
    fn default() -> Self {
        Self {
            present: false,
            n_filt: [0; 8],
            filters: std::array::from_fn(|_| [None, None, None]),
        }
    }
}

struct ChannelState {
    ics: IcsInfo,
    global_gain: i32,
    sfb_cb: [[u8; 64]; 8],
    sf: [[i32; 64]; 8],
    tns: TnsData,
    coeffs: [f32; 1024],
    overlap: [f32; 1024],
    prev_window_shape: u8,
}

impl ChannelState {
    fn new() -> Self {
        Self {
            ics: IcsInfo::default(),
            global_gain: 0,
            sfb_cb: [[0; 64]; 8],
            sf: [[0; 64]; 8],
            tns: TnsData::default(),
            coeffs: [0.0; 1024],
            overlap: [0.0; 1024],
            prev_window_shape: 0,
        }
    }

    fn reset(&mut self) {
        self.overlap.fill(0.0);
        self.prev_window_shape = 0;
    }
}

pub struct AacDecoder {
    sr_idx: usize,
    channels: usize,
    is_adts: bool,
    states: Vec<ChannelState>,
    planes: Vec<Vec<f32>>,
    imdct_long: Imdct,
    imdct_short: Imdct,
    tmp_long: [f32; 2048],
    tmp_short: [f32; 256],
    pns_rng: u32,
}

impl AacDecoder {
    pub fn new(asc: &[u8], is_adts: bool) -> Result<Self> {
        if asc.len() < 2 {
            return Err(Error::InvalidData(
                "AAC AudioSpecificConfig too short".into(),
            ));
        }
        let mut r = BitReader::new(asc);
        let mut aot = r.read(5);
        if aot == 31 {
            aot = 32 + r.read(6);
        }
        if aot != 2 {
            return Err(Error::Unsupported(format!(
                "AAC object type {aot} not supported (only AAC-LC = 2)"
            )));
        }
        let sr_idx_raw = r.read(4) as usize;
        let sr_idx = if sr_idx_raw == 15 {
            let sr = r.read(24);
            AAC_SAMPLE_RATES
                .iter()
                .enumerate()
                .min_by_key(|&(_, &v)| v.abs_diff(sr))
                .map_or(3, |(i, _)| i)
        } else if sr_idx_raw < AAC_SAMPLE_RATES.len() {
            sr_idx_raw
        } else {
            return Err(Error::InvalidData("invalid AAC sample rate index".into()));
        };
        let ch_cfg = r.read(4) as usize;
        let channels = match ch_cfg {
            1..=6 => ch_cfg,
            7 => 8,
            0 => 2,
            _ => return Err(Error::InvalidData("invalid AAC channel config".into())),
        };

        // AAC IMDCT scale folded directly into FFT post-twiddle (normalizes 16-bit spectrum to [-1, 1]):
        // long (N=2048): (2/2048) / 32768, short (N=256): (2/256) / 32768.
        let imdct_long = Imdct::new(2048, (1.0 / 1024.0) / 32768.0);
        let imdct_short = Imdct::new(256, (1.0 / 128.0) / 32768.0);

        Ok(Self {
            sr_idx,
            channels,
            is_adts,
            states: (0..channels.max(8)).map(|_| ChannelState::new()).collect(),
            planes: (0..channels).map(|_| vec![0.0f32; 1024]).collect(),
            imdct_long,
            imdct_short,
            tmp_long: [0.0; 2048],
            tmp_short: [0.0; 256],
            pns_rng: 0x1F2E_3D4C,
        })
    }

    #[inline(always)]
    fn next_pns(&mut self) -> f32 {
        // Standard deterministic 32-bit LCG mapped to [-1, 1].
        self.pns_rng = self
            .pns_rng
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        (self.pns_rng as i32) as f32 * (1.0 / 2_147_483_648.0)
    }

    fn decode_ics_info(&self, r: &mut BitReader<'_>, ics: &mut IcsInfo) -> Result<()> {
        let _reserved = r.read_bit();
        ics.window_sequence = r.read(2) as u8;
        ics.window_shape = r.read(1) as u8;
        let (long_sfb, short_sfb) = sfb_tables(self.sr_idx);

        if ics.window_sequence == EIGHT_SHORT_SEQ {
            ics.max_sfb = r.read(4) as usize;
            let grouping = r.read(7);
            ics.num_windows = 8;
            ics.swb_offset = short_sfb;
            ics.num_swb = short_sfb.len() - 1;
            ics.num_window_groups = 1;
            ics.group_len = [0; 8];
            ics.group_len[0] = 1;
            for i in 0..7 {
                if (grouping & (1 << (6 - i))) != 0 {
                    ics.group_len[ics.num_window_groups - 1] += 1;
                } else {
                    ics.num_window_groups += 1;
                    ics.group_len[ics.num_window_groups - 1] = 1;
                }
            }
        } else {
            ics.max_sfb = r.read(6) as usize;
            let predictor_data_present = r.read_bool();
            if predictor_data_present {
                return Err(Error::Unsupported(
                    "AAC-Main predictor not supported in AAC-LC".into(),
                ));
            }
            ics.num_windows = 1;
            ics.num_window_groups = 1;
            ics.group_len = [1, 0, 0, 0, 0, 0, 0, 0];
            ics.swb_offset = long_sfb;
            ics.num_swb = long_sfb.len() - 1;
        }
        if ics.max_sfb > ics.num_swb {
            return Err(Error::InvalidData("AAC max_sfb exceeds band count".into()));
        }
        Ok(())
    }

    fn decode_ics(&mut self, r: &mut BitReader<'_>, ch: usize, common_window: bool) -> Result<()> {
        let tabs = aac_tables();
        let global_gain = r.read(8) as i32;
        self.states[ch].global_gain = global_gain;
        if !common_window {
            let mut ics = IcsInfo::default();
            self.decode_ics_info(r, &mut ics)?;
            self.states[ch].ics = ics;
        }
        let ics = self.states[ch].ics;

        // 1. Section data
        let sect_bits = if ics.window_sequence == EIGHT_SHORT_SEQ {
            3u32
        } else {
            5u32
        };
        let sect_esc = (1usize << sect_bits) - 1;
        for sfb_row in self.states[ch]
            .sfb_cb
            .iter_mut()
            .take(ics.num_window_groups)
        {
            let mut k = 0usize;
            while k < ics.max_sfb {
                let cb = r.read(4) as u8;
                if cb == 12 {
                    return Err(Error::InvalidData("reserved AAC codebook 12".into()));
                }
                let mut sect_len = 0usize;
                loop {
                    let incr = r.read(sect_bits) as usize;
                    sect_len += incr;
                    if incr != sect_esc {
                        break;
                    }
                }
                if sect_len == 0 || k + sect_len > ics.max_sfb {
                    return Err(Error::InvalidData("invalid AAC section length".into()));
                }
                sfb_row[k..k + sect_len].fill(cb);
                k += sect_len;
            }
            sfb_row[ics.max_sfb..ics.num_swb].fill(ZERO_HCB);
        }

        // 2. Scale factor data
        let mut sf_cur = global_gain;
        let mut is_pos = 0i32;
        let mut noise_energy = global_gain - 90;
        let mut noise_pcm_flag = true;

        for g in 0..ics.num_window_groups {
            for sfb in 0..ics.max_sfb {
                let cb = self.states[ch].sfb_cb[g][sfb];
                if cb == ZERO_HCB {
                    self.states[ch].sf[g][sfb] = 0;
                } else if cb == INTENSITY_HCB || cb == INTENSITY_HCB2 {
                    let delta = tabs.sf_huff.decode(r) as i32 - 60;
                    is_pos += delta;
                    self.states[ch].sf[g][sfb] = is_pos;
                } else if cb == NOISE_HCB {
                    if noise_pcm_flag {
                        noise_pcm_flag = false;
                        noise_energy += r.read(9) as i32 - 256;
                    } else {
                        noise_energy += tabs.sf_huff.decode(r) as i32 - 60;
                    }
                    self.states[ch].sf[g][sfb] = noise_energy;
                } else {
                    let delta = tabs.sf_huff.decode(r) as i32 - 60;
                    sf_cur += delta;
                    self.states[ch].sf[g][sfb] = sf_cur;
                }
            }
        }

        // 3. Pulse data (rare, long blocks only)
        let mut pulse: Option<(usize, usize, [usize; 4], [u8; 4])> = None;
        if r.read_bool() {
            if ics.window_sequence == EIGHT_SHORT_SEQ {
                return Err(Error::InvalidData("AAC pulse data in short window".into()));
            }
            let num_pulse = r.read(2) as usize + 1;
            let start_sfb = r.read(6) as usize;
            let mut offsets = [0usize; 4];
            let mut amps = [0u8; 4];
            for i in 0..num_pulse {
                offsets[i] = r.read(5) as usize;
                amps[i] = r.read(4) as u8;
            }
            pulse = Some((num_pulse, start_sfb, offsets, amps));
        }

        // 4. TNS data
        let tns_present = r.read_bool();
        self.states[ch].tns.present = tns_present;
        if tns_present {
            decode_tns(r, &ics, &mut self.states[ch].tns, tabs)?;
        }

        // 5. Gain control (SSR only, never in AAC-LC)
        if r.read_bool() {
            return Err(Error::Unsupported(
                "AAC gain control (SSR) not supported".into(),
            ));
        }

        // 6. Spectral data + fused dequantization directly into `self.states[ch].coeffs`.
        let win_stride = 1024 / ics.num_windows;
        if let Some((num_pulse, start_sfb, offsets, amps)) = pulse {
            self.states[ch].coeffs.fill(0.0);
            // Rare pulse-data path (long blocks only): decode integers first, add pulses, then dequantize.
            let mut q_buf = [0i32; 1024];
            let mut win_base = 0usize;
            for g in 0..ics.num_window_groups {
                let group_wins = ics.group_len[g];
                for sfb in 0..ics.max_sfb {
                    let cb = self.states[ch].sfb_cb[g][sfb];
                    if cb == ZERO_HCB || cb >= NOISE_HCB {
                        continue;
                    }
                    let start = ics.swb_offset[sfb];
                    let end = ics.swb_offset[sfb + 1];
                    let huff = &tabs.spec_huff[cb as usize];
                    for w in 0..group_wins {
                        let base = (win_base + w) * win_stride;
                        decode_spectral_band_int(
                            r,
                            cb,
                            huff,
                            &mut q_buf[base + start..base + end],
                            tabs,
                        );
                    }
                }
                win_base += group_wins;
            }
            if start_sfb < ics.num_swb {
                let mut k = ics.swb_offset[start_sfb];
                for i in 0..num_pulse {
                    k += offsets[i];
                    if k < 1024 {
                        let amp = amps[i] as i32;
                        if q_buf[k] > 0 {
                            q_buf[k] += amp;
                        } else {
                            q_buf[k] -= amp;
                        }
                    }
                }
            }
            let mut win_base = 0usize;
            for g in 0..ics.num_window_groups {
                let group_wins = ics.group_len[g];
                for sfb in 0..ics.max_sfb {
                    let cb = self.states[ch].sfb_cb[g][sfb];
                    if cb == ZERO_HCB || cb == INTENSITY_HCB || cb == INTENSITY_HCB2 {
                        continue;
                    }
                    let start = ics.swb_offset[sfb];
                    let end = ics.swb_offset[sfb + 1];
                    let sf = self.states[ch].sf[g][sfb];
                    if cb == NOISE_HCB {
                        self.fill_pns_band(ch, win_base, group_wins, win_stride, start, end, sf);
                    } else {
                        let gain = sf_gain_lookup(sf, &tabs.sf_gain);
                        let coeffs = &mut self.states[ch].coeffs;
                        for w in 0..group_wins {
                            let base = (win_base + w) * win_stride;
                            for k in start..end {
                                let q = q_buf[base + k];
                                if q != 0 {
                                    let mag = q.unsigned_abs() as usize;
                                    let p = if mag < tabs.pow43.len() {
                                        tabs.pow43[mag]
                                    } else {
                                        (mag as f64).powf(4.0 / 3.0) as f32
                                    };
                                    coeffs[base + k] = if q < 0 { -p * gain } else { p * gain };
                                }
                            }
                        }
                    }
                }
                win_base += group_wins;
            }
            return Ok(());
        }

        // Fast zero-copy fused path (99.9% of all AAC frames): Huffman -> pow43 LUT -> * gain in 1 pass!
        // Only zero bands that are skipped (`ZERO_HCB` / IS) and the tail above `max_sfb`.
        let tail_start = ics.swb_offset[ics.max_sfb];
        if tail_start < win_stride {
            for w in 0..ics.num_windows {
                let base = w * win_stride;
                self.states[ch].coeffs[base + tail_start..base + win_stride].fill(0.0);
            }
        }
        let mut lr = r.clone();
        let mut win_base = 0usize;
        for g in 0..ics.num_window_groups {
            let group_wins = ics.group_len[g];
            for sfb in 0..ics.max_sfb {
                let cb = self.states[ch].sfb_cb[g][sfb];
                let start = ics.swb_offset[sfb];
                let end = ics.swb_offset[sfb + 1];
                if cb == ZERO_HCB || cb == INTENSITY_HCB || cb == INTENSITY_HCB2 {
                    for w in 0..group_wins {
                        let base = (win_base + w) * win_stride;
                        self.states[ch].coeffs[base + start..base + end].fill(0.0);
                    }
                    continue;
                }
                let sf = self.states[ch].sf[g][sfb];
                if cb == NOISE_HCB {
                    self.fill_pns_band(ch, win_base, group_wins, win_stride, start, end, sf);
                    continue;
                }
                let gain = sf_gain_lookup(sf, &tabs.sf_gain);
                let huff = &tabs.spec_huff[cb as usize];
                let coeffs = &mut self.states[ch].coeffs;
                for w in 0..group_wins {
                    let base = (win_base + w) * win_stride;
                    let dst = &mut coeffs[base + start..base + end];
                    match cb {
                        1 | 2 => {
                            let (chunks, _) = dst.as_chunks_mut::<4>();
                            for chunk in chunks {
                                let v = tabs.cb12_val[huff.decode(&mut lr) as usize];
                                chunk[0] = v[0] * gain;
                                chunk[1] = v[1] * gain;
                                chunk[2] = v[2] * gain;
                                chunk[3] = v[3] * gain;
                            }
                        }
                        3 | 4 => {
                            let (chunks, _) = dst.as_chunks_mut::<4>();
                            for chunk in chunks {
                                let v = tabs.cb34_mag[huff.decode(&mut lr) as usize];
                                lr.ensure(4);
                                for (dst_c, &m) in chunk.iter_mut().zip(v.iter()) {
                                    *dst_c = if m != 0.0 {
                                        let g_val = m * gain;
                                        if lr.read_bit_fast() != 0 {
                                            -g_val
                                        } else {
                                            g_val
                                        }
                                    } else {
                                        0.0
                                    };
                                }
                            }
                        }
                        5 | 6 => {
                            let (chunks, _) = dst.as_chunks_mut::<2>();
                            for chunk in chunks {
                                let v = tabs.cb56_val[huff.decode(&mut lr) as usize];
                                chunk[0] = v[0] * gain;
                                chunk[1] = v[1] * gain;
                            }
                        }
                        7..=10 => {
                            let mag_tbl: &[[f32; 2]] = if cb <= 8 {
                                &tabs.cb78_mag
                            } else {
                                &tabs.cb910_mag
                            };
                            let (chunks, _) = dst.as_chunks_mut::<2>();
                            for chunk in chunks {
                                let v = mag_tbl[huff.decode(&mut lr) as usize];
                                lr.ensure(2);
                                chunk[0] = if v[0] != 0.0 {
                                    let g0 = v[0] * gain;
                                    if lr.read_bit_fast() != 0 { -g0 } else { g0 }
                                } else {
                                    0.0
                                };
                                chunk[1] = if v[1] != 0.0 {
                                    let g1 = v[1] * gain;
                                    if lr.read_bit_fast() != 0 { -g1 } else { g1 }
                                } else {
                                    0.0
                                };
                            }
                        }
                        11 => {
                            let (chunks, _) = dst.as_chunks_mut::<2>();
                            for chunk in chunks {
                                let [m0, m1] = tabs.cb11_mag[huff.decode(&mut lr) as usize];
                                lr.ensure(2);
                                let sa = m0 != 0.0 && lr.read_bit_fast() != 0;
                                let sb = m1 != 0.0 && lr.read_bit_fast() != 0;
                                chunk[0] = if m0 == 0.0 {
                                    0.0
                                } else {
                                    let p = if m0 < 0.0 {
                                        let a = read_escape(&mut lr) as usize;
                                        if a < tabs.pow43.len() {
                                            tabs.pow43[a]
                                        } else {
                                            (a as f64).powf(4.0 / 3.0) as f32
                                        }
                                    } else {
                                        m0
                                    };
                                    if sa { -p * gain } else { p * gain }
                                };
                                chunk[1] = if m1 == 0.0 {
                                    0.0
                                } else {
                                    let p = if m1 < 0.0 {
                                        let b = read_escape(&mut lr) as usize;
                                        if b < tabs.pow43.len() {
                                            tabs.pow43[b]
                                        } else {
                                            (b as f64).powf(4.0 / 3.0) as f32
                                        }
                                    } else {
                                        m1
                                    };
                                    if sb { -p * gain } else { p * gain }
                                };
                            }
                        }
                        _ => {}
                    }
                }
            }
            win_base += group_wins;
        }
        *r = lr;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn fill_pns_band(
        &mut self,
        ch: usize,
        win_base: usize,
        group_wins: usize,
        win_stride: usize,
        start: usize,
        end: usize,
        sf: i32,
    ) {
        let gain = sf_gain_lookup(sf + 100, &aac_tables().sf_gain);
        for w in 0..group_wins {
            let base = (win_base + w) * win_stride;
            let mut energy = 0.0f32;
            for k in start..end {
                let n = self.next_pns();
                self.states[ch].coeffs[base + k] = n;
                energy += n * n;
            }
            if energy > 0.0 {
                let scale = gain / energy.sqrt();
                for k in start..end {
                    self.states[ch].coeffs[base + k] *= scale;
                }
            }
        }
    }

    fn synthesize_channel(&mut self, ch: usize, out_plane_idx: usize, write_output: bool) {
        let tabs = aac_tables();
        {
            let st = &mut self.states[ch];
            if st.tns.present {
                apply_tns(&mut st.coeffs, &st.ics, &st.tns, self.sr_idx);
            }
        }

        let seq = self.states[ch].ics.window_sequence;
        let cur_shape = self.states[ch].ics.window_shape as usize;
        let prev_shape = self.states[ch].prev_window_shape as usize;
        let w_long_prev = &tabs.long_win[prev_shape];
        let w_short_prev = &tabs.short_win[prev_shape];
        let w_short_cur = &tabs.short_win[cur_shape];

        if seq == EIGHT_SHORT_SEQ {
            self.tmp_long.fill(0.0);
            // When `write_output` is false (seek warmup), only windows `w >= 3` contribute to `tmp_long[1024..2048]`.
            let start_w = if write_output { 0 } else { 3 };
            for w in start_w..8 {
                let spec = &self.states[ch].coeffs[w * 128..(w + 1) * 128];
                self.imdct_short.process(spec, &mut self.tmp_short);
                let left_win = if w == 0 { w_short_prev } else { w_short_cur };
                let base = 448 + w * 128;
                for i in 0..128 {
                    self.tmp_long[base + i] += self.tmp_short[i] * left_win[i];
                    self.tmp_long[base + 128 + i] += self.tmp_short[128 + i] * w_short_cur[127 - i];
                }
            }
            let ov = &mut self.states[ch].overlap;
            if write_output {
                let out = &mut self.planes[out_plane_idx][..1024];
                for i in 0..1024 {
                    out[i] = ov[i] + self.tmp_long[i];
                    ov[i] = self.tmp_long[1024 + i];
                }
            } else {
                ov.copy_from_slice(&self.tmp_long[1024..2048]);
            }
        } else if seq == ONLY_LONG_SEQ {
            // Fast fused path (95% of AAC frames): IMDCT + windowing + overlap-add in ONE pass, zero tmp_long touch!
            let out_opt = if write_output {
                Some(&mut self.planes[out_plane_idx][..1024])
            } else {
                None
            };
            let st = &mut self.states[ch];
            self.imdct_long.process_windowed_overlap(
                &st.coeffs,
                &mut st.overlap,
                out_opt,
                w_long_prev,
                &tabs.long_win_rev[cur_shape],
            );
        } else {
            if write_output {
                self.imdct_long
                    .process(&self.states[ch].coeffs, &mut self.tmp_long);
            } else {
                self.imdct_long
                    .process_right_half(&self.states[ch].coeffs, &mut self.tmp_long);
            }
            let ov = &mut self.states[ch].overlap;

            if write_output {
                let out = &mut self.planes[out_plane_idx][..1024];
                match seq {
                    LONG_START_SEQ => {
                        for i in 0..1024 {
                            out[i] = ov[i] + self.tmp_long[i] * w_long_prev[i];
                        }
                    }
                    LONG_STOP_SEQ => {
                        out[..448].copy_from_slice(&ov[..448]);
                        for i in 0..128 {
                            out[448 + i] = ov[448 + i] + self.tmp_long[448 + i] * w_short_prev[i];
                        }
                        for i in 576..1024 {
                            out[i] = ov[i] + self.tmp_long[i];
                        }
                    }
                    _ => unreachable!(),
                }
            }

            // Right half (1024..2048) windowed with `cur_window_shape` and saved to `ov`.
            let w_long_cur_rev = &tabs.long_win_rev[cur_shape];
            match seq {
                LONG_STOP_SEQ => {
                    for i in 0..1024 {
                        ov[i] = self.tmp_long[1024 + i] * w_long_cur_rev[i];
                    }
                }
                LONG_START_SEQ => {
                    ov[..448].copy_from_slice(&self.tmp_long[1024..1472]);
                    for i in 0..128 {
                        ov[448 + i] = self.tmp_long[1472 + i] * w_short_cur[127 - i];
                    }
                    ov[576..1024].fill(0.0);
                }
                _ => unreachable!(),
            }
        }
        self.states[ch].prev_window_shape = cur_shape as u8;
    }

    fn decode_frame_internal(&mut self, packet: &[u8], write_output: bool) -> Result<usize> {
        let payload = if self.is_adts {
            let hdr = parse_adts_header(packet)
                .ok_or_else(|| Error::InvalidData("invalid ADTS header".into()))?;
            let end = hdr.frame_len.min(packet.len());
            &packet[hdr.header_len..end]
        } else {
            packet
        };

        let mut r = BitReader::new(payload);
        let mut ch_pos = 0usize;

        while r.bits_left() >= 3 {
            let id = r.read(3);
            match id {
                ID_SCE | ID_LFE => {
                    let _tag = r.read(4);
                    if ch_pos >= self.states.len() {
                        self.states.push(ChannelState::new());
                    }
                    if ch_pos >= self.planes.len() {
                        self.planes.push(vec![0.0; 1024]);
                    }
                    self.decode_ics(&mut r, ch_pos, false)?;
                    self.synthesize_channel(ch_pos, ch_pos, write_output);
                    ch_pos += 1;
                }
                ID_CPE => {
                    let _tag = r.read(4);
                    let common_window = r.read_bool();
                    let mut ms_mask_present = 0u32;
                    let mut ms_used = [[false; 64]; 8];
                    let ch0 = ch_pos;
                    let ch1 = ch_pos + 1;
                    while self.states.len() <= ch1 {
                        self.states.push(ChannelState::new());
                    }
                    while self.planes.len() <= ch1 {
                        self.planes.push(vec![0.0; 1024]);
                    }

                    if common_window {
                        let mut ics = IcsInfo::default();
                        self.decode_ics_info(&mut r, &mut ics)?;
                        ms_mask_present = r.read(2);
                        if ms_mask_present == 1 {
                            for row in ms_used.iter_mut().take(ics.num_window_groups) {
                                for flag in row.iter_mut().take(ics.max_sfb) {
                                    *flag = r.read_bool();
                                }
                            }
                        } else if ms_mask_present == 2 {
                            for row in ms_used.iter_mut().take(ics.num_window_groups) {
                                row[..ics.max_sfb].fill(true);
                            }
                        }
                        self.states[ch0].ics = ics;
                        self.states[ch1].ics = ics;
                    }

                    self.decode_ics(&mut r, ch0, common_window)?;
                    self.decode_ics(&mut r, ch1, common_window)?;

                    if common_window {
                        apply_cpe_stereo(&mut self.states, ch0, ch1, ms_mask_present, &ms_used);
                    }
                    self.synthesize_channel(ch0, ch0, write_output);
                    self.synthesize_channel(ch1, ch1, write_output);
                    ch_pos += 2;
                }
                ID_DSE => {
                    let _tag = r.read(4);
                    let align = r.read_bool();
                    let mut count = r.read(8) as usize;
                    if count == 255 {
                        count += r.read(8) as usize;
                    }
                    if align {
                        r.align_to_byte();
                    }
                    r.skip_bits(count * 8);
                }
                ID_FIL => {
                    let mut count = r.read(4) as usize;
                    if count == 15 {
                        count = count + r.read(8) as usize - 1;
                    }
                    r.skip_bits(count * 8);
                }
                ID_PCE => {
                    skip_pce(&mut r);
                }
                ID_END => break,
                ID_CCE => {
                    return Err(Error::Unsupported(
                        "AAC coupling channel element (CCE)".into(),
                    ));
                }
                _ => break,
            }
        }

        if ch_pos > 0 {
            self.channels = ch_pos;
            if write_output {
                // Remap ISO 14496-3 AAC channel order to SMPTE/WAVE order in-place.
                if ch_pos == 3 {
                    // AAC: FC, FL, FR -> FL, FR, FC
                    self.planes.swap(0, 1);
                    self.planes.swap(1, 2);
                } else if ch_pos == 6 {
                    // AAC: FC, FL, FR, BL, BR, LFE -> FL, FR, FC, LFE, BL, BR
                    self.planes.swap(0, 1);
                    self.planes.swap(1, 2);
                    self.planes.swap(3, 5);
                    self.planes.swap(4, 5);
                }
            }
        }
        Ok(1024)
    }
}

impl PacketDecoder for AacDecoder {
    fn decode_packet(&mut self, packet: &[u8]) -> Result<usize> {
        self.decode_frame_internal(packet, true)
    }

    fn channels(&self) -> &[Vec<f32>] {
        &self.planes[..self.channels]
    }

    fn reset(&mut self) {
        for s in &mut self.states {
            s.reset();
        }
        self.pns_rng = 0x1F2E_3D4C;
    }

    fn preroll_packets(&self, _packet_bytes: &[u8]) -> usize {
        // AAC-LC has exact 50% MDCT overlap with the immediately preceding frame only.
        1
    }

    fn warmup_packet(
        &mut self,
        packet: &[u8],
        _remaining_preroll: usize,
        _target_skip: usize,
    ) -> Result<()> {
        let _ = self.decode_frame_internal(packet, false)?;
        Ok(())
    }
}

#[inline(always)]
fn sf_gain_lookup(sf: i32, lut: &[f32; 256]) -> f32 {
    if (0..256).contains(&sf) {
        lut[sf as usize]
    } else {
        2.0f64.powf(0.25 * (sf as f64 - 100.0)) as f32
    }
}

fn decode_spectral_band_int(
    r: &mut BitReader<'_>,
    cb: u8,
    huff: &crate::bits::HuffTable,
    dst: &mut [i32],
    tabs: &tables::AacTables,
) {
    match cb {
        1 | 2 => {
            let (chunks, _) = dst.as_chunks_mut::<4>();
            for chunk in chunks {
                let sym = huff.decode(r) as usize;
                chunk[0] = (sym / 27) as i32 - 1;
                chunk[1] = ((sym / 9) % 3) as i32 - 1;
                chunk[2] = ((sym / 3) % 3) as i32 - 1;
                chunk[3] = (sym % 3) as i32 - 1;
            }
        }
        3 | 4 => {
            let (chunks, _) = dst.as_chunks_mut::<4>();
            for chunk in chunks {
                let sym = huff.decode(r) as usize;
                let vals = [
                    (sym / 27) as i32,
                    ((sym / 9) % 3) as i32,
                    ((sym / 3) % 3) as i32,
                    (sym % 3) as i32,
                ];
                for (dst_c, v) in chunk.iter_mut().zip(vals) {
                    *dst_c = if v != 0 && r.read_bit() != 0 { -v } else { v };
                }
            }
        }
        5 | 6 => {
            let (chunks, _) = dst.as_chunks_mut::<2>();
            for chunk in chunks {
                let sym = huff.decode(r) as usize;
                chunk[0] = (sym / 9) as i32 - 4;
                chunk[1] = (sym % 9) as i32 - 4;
            }
        }
        7 | 8 => {
            let (chunks, _) = dst.as_chunks_mut::<2>();
            for chunk in chunks {
                let sym = huff.decode(r) as usize;
                let a = (sym >> 3) as i32;
                let b = (sym & 7) as i32;
                chunk[0] = if a != 0 && r.read_bit() != 0 { -a } else { a };
                chunk[1] = if b != 0 && r.read_bit() != 0 { -b } else { b };
            }
        }
        9 | 10 => {
            let (chunks, _) = dst.as_chunks_mut::<2>();
            for chunk in chunks {
                let sym = huff.decode(r) as usize;
                let a = (sym / 13) as i32;
                let b = (sym % 13) as i32;
                chunk[0] = if a != 0 && r.read_bit() != 0 { -a } else { a };
                chunk[1] = if b != 0 && r.read_bit() != 0 { -b } else { b };
            }
        }
        11 => {
            let (chunks, _) = dst.as_chunks_mut::<2>();
            for chunk in chunks {
                let [a0, b0] = tabs.cb11_pair[huff.decode(r) as usize];
                let mut a = a0 as i32;
                let mut b = b0 as i32;
                let sa = a != 0 && r.read_bit() != 0;
                let sb = b != 0 && r.read_bit() != 0;
                if a == 16 {
                    a = read_escape(r);
                }
                if b == 16 {
                    b = read_escape(r);
                }
                chunk[0] = if sa { -a } else { a };
                chunk[1] = if sb { -b } else { b };
            }
        }
        _ => {}
    }
}

#[inline(always)]
fn read_escape(r: &mut BitReader<'_>) -> i32 {
    let n = 4 + r.read_unary_ones_capped(16);
    ((1u32 << n) | r.read(n)) as i32
}

fn apply_cpe_stereo(
    states: &mut [ChannelState],
    ch0: usize,
    ch1: usize,
    ms_mask_present: u32,
    ms_used: &[[bool; 64]; 8],
) {
    let (left_slice, right_slice) = states.split_at_mut(ch1);
    let s0 = &mut left_slice[ch0];
    let s1 = &mut right_slice[0];
    let ics = &s0.ics;
    let win_stride = 1024 / ics.num_windows;
    let mut win_base = 0usize;

    for g in 0..ics.num_window_groups {
        let group_wins = ics.group_len[g];
        for sfb in 0..ics.max_sfb {
            let start = ics.swb_offset[sfb];
            let end = ics.swb_offset[sfb + 1];
            let cb0 = s0.sfb_cb[g][sfb];
            let cb1 = s1.sfb_cb[g][sfb];

            if cb1 == INTENSITY_HCB || cb1 == INTENSITY_HCB2 {
                // Intensity stereo: right = left * sign * 2^(-0.25 * is_pos).
                let mut sign = if cb1 == INTENSITY_HCB {
                    1.0f32
                } else {
                    -1.0f32
                };
                if ms_mask_present == 1 && ms_used[g][sfb] {
                    sign = -sign;
                }
                let scale = sign * sf_gain_lookup(100 - s1.sf[g][sfb], &aac_tables().sf_gain);
                for w in 0..group_wins {
                    let base = (win_base + w) * win_stride;
                    for k in start..end {
                        s1.coeffs[base + k] = s0.coeffs[base + k] * scale;
                    }
                }
            } else if ms_mask_present > 0 && ms_used[g][sfb] && cb0 != NOISE_HCB && cb1 != NOISE_HCB
            {
                for w in 0..group_wins {
                    let base = (win_base + w) * win_stride;
                    for k in start..end {
                        let m = s0.coeffs[base + k];
                        let s = s1.coeffs[base + k];
                        s0.coeffs[base + k] = m + s;
                        s1.coeffs[base + k] = m - s;
                    }
                }
            }
        }
        win_base += group_wins;
    }
}

fn decode_tns(
    r: &mut BitReader<'_>,
    ics: &IcsInfo,
    tns: &mut TnsData,
    tabs: &tables::AacTables,
) -> Result<()> {
    let is_short = ics.window_sequence == EIGHT_SHORT_SEQ;
    let n_filt_bits = if is_short { 1u32 } else { 2u32 };
    let length_bits = if is_short { 4u32 } else { 6u32 };
    let order_bits = if is_short { 3u32 } else { 5u32 };
    let max_order = if is_short { 7usize } else { 12usize };

    for w in 0..ics.num_windows {
        let n_filt = r.read(n_filt_bits) as usize;
        tns.n_filt[w] = n_filt;
        if n_filt == 0 {
            continue;
        }
        let coef_res = r.read(1) as usize;
        for filt_slot in tns.filters[w].iter_mut().take(n_filt) {
            let length = r.read(length_bits) as usize;
            let order = r.read(order_bits) as usize;
            if order > max_order {
                return Err(Error::InvalidData("AAC TNS order exceeds LC limit".into()));
            }
            if order == 0 {
                *filt_slot = Some(TnsFilter {
                    length,
                    order: 0,
                    direction: false,
                    lpc: [0.0; 20],
                });
                continue;
            }
            let direction = r.read_bool();
            let compress = r.read(1) as usize;
            let coef_len = 3 + coef_res - compress;
            let mut refl = [0.0f32; 20];
            for c in refl[..order].iter_mut() {
                let idx = r.read(coef_len as u32) as usize;
                *c = tabs.tns_tmp2_map[coef_res][compress][idx];
            }
            // Convert reflection coefficients to direct-form LPC coefficients (Levinson step-up).
            let mut lpc = [0.0f32; 20];
            let mut tmp = [0.0f32; 20];
            for m in 0..order {
                for j in 0..m {
                    tmp[j] = lpc[j] + refl[m] * lpc[m - 1 - j];
                }
                lpc[..m].copy_from_slice(&tmp[..m]);
                lpc[m] = refl[m];
            }
            *filt_slot = Some(TnsFilter {
                length,
                order,
                direction,
                lpc,
            });
        }
    }
    Ok(())
}

fn apply_tns(coeffs: &mut [f32; 1024], ics: &IcsInfo, tns: &TnsData, sr_idx: usize) {
    let is_short = ics.window_sequence == EIGHT_SHORT_SEQ;
    let max_band = if is_short {
        TNS_MAX_BANDS_SHORT[sr_idx]
    } else {
        TNS_MAX_BANDS_LONG[sr_idx]
    };
    let win_stride = 1024 / ics.num_windows;

    for w in 0..ics.num_windows {
        let mut bottom = ics.num_swb;
        let base = w * win_stride;
        for filt_opt in tns.filters[w].iter().take(tns.n_filt[w]) {
            let Some(ref filt) = *filt_opt else {
                continue;
            };
            let top = bottom;
            bottom = top.saturating_sub(filt.length);
            if filt.order == 0 {
                continue;
            }
            let start_band = bottom.min(max_band).min(ics.max_sfb);
            let end_band = top.min(max_band).min(ics.max_sfb);
            if start_band >= end_band {
                continue;
            }
            let start = ics.swb_offset[start_band];
            let end = ics.swb_offset[end_band];
            let size = end - start;
            if size == 0 {
                continue;
            }
            let order = filt.order;
            let lead = order.min(size);
            let lpc = &filt.lpc[..order];
            if !filt.direction {
                for i in 0..lead {
                    let pos = base + start + i;
                    let mut v = coeffs[pos];
                    for (j, &c) in lpc[..i].iter().enumerate() {
                        v -= c * coeffs[pos - 1 - j];
                    }
                    coeffs[pos] = v;
                }
                for i in lead..size {
                    let pos = base + start + i;
                    let mut v = coeffs[pos];
                    for (j, &c) in lpc.iter().enumerate() {
                        v -= c * coeffs[pos - 1 - j];
                    }
                    coeffs[pos] = v;
                }
            } else {
                for i in 0..lead {
                    let pos = base + end - 1 - i;
                    let mut v = coeffs[pos];
                    for (j, &c) in lpc[..i].iter().enumerate() {
                        v -= c * coeffs[pos + 1 + j];
                    }
                    coeffs[pos] = v;
                }
                for i in lead..size {
                    let pos = base + end - 1 - i;
                    let mut v = coeffs[pos];
                    for (j, &c) in lpc.iter().enumerate() {
                        v -= c * coeffs[pos + 1 + j];
                    }
                    coeffs[pos] = v;
                }
            }
        }
    }
}

fn skip_pce(r: &mut BitReader<'_>) {
    r.consume(4 + 2 + 4); // tag, profile, sr_idx
    let front = r.read(4) as usize;
    let side = r.read(4) as usize;
    let back = r.read(4) as usize;
    let lfe = r.read(2) as usize;
    let assoc = r.read(3) as usize;
    let cc = r.read(4) as usize;
    if r.read_bool() {
        r.consume(4);
    }
    if r.read_bool() {
        r.consume(4);
    }
    if r.read_bool() {
        r.consume(3);
    }
    r.skip_bits((front + side + back) * 5 + lfe * 4 + assoc * 4 + cc * 5);
    r.align_to_byte();
    let comment_bytes = r.read(8) as usize;
    r.skip_bits(comment_bytes * 8);
}
