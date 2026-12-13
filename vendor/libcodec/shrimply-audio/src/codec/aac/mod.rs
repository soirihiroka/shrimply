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

#[derive(Clone, Default)]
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
            return Err(Error::InvalidData("AAC AudioSpecificConfig too short".into()));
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
        self.pns_rng = self.pns_rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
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
                return Err(Error::Unsupported("AAC-Main predictor not supported in AAC-LC".into()));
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

    fn decode_ics(
        &mut self,
        r: &mut BitReader<'_>,
        ch: usize,
        common_window: bool,
    ) -> Result<()> {
        let tabs = aac_tables();
        let global_gain = r.read(8) as i32;
        self.states[ch].global_gain = global_gain;
        if !common_window {
            let mut ics = IcsInfo::default();
            self.decode_ics_info(r, &mut ics)?;
            self.states[ch].ics = ics;
        }
        let ics = self.states[ch].ics.clone();

        // 1. Section data
        let sect_bits = if ics.window_sequence == EIGHT_SHORT_SEQ { 3u32 } else { 5u32 };
        let sect_esc = (1usize << sect_bits) - 1;
        for g in 0..ics.num_window_groups {
            let mut k = 0usize;
            while k < ics.max_sfb {
                let cb = r.read(4) as u8;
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
                for sfb in k..k + sect_len {
                    self.states[ch].sfb_cb[g][sfb] = cb;
                }
                k += sect_len;
            }
            for sfb in ics.max_sfb..ics.num_swb {
                self.states[ch].sfb_cb[g][sfb] = ZERO_HCB;
            }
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
            return Err(Error::Unsupported("AAC gain control (SSR) not supported".into()));
        }

        // 6. Spectral data + dequantization
        let mut q_buf = [0i32; 1024];
        let mut win_base = 0usize;
        for g in 0..ics.num_window_groups {
            let group_wins = ics.group_len[g];
            let win_stride = 1024 / ics.num_windows;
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
                    match cb {
                        1 | 2 => {
                            // 4-tuple signed [-1, 1]
                            let mut k = start;
                            while k < end {
                                let sym = huff.decode(r) as usize;
                                q_buf[base + k] = (sym / 27) as i32 - 1;
                                q_buf[base + k + 1] = ((sym / 9) % 3) as i32 - 1;
                                q_buf[base + k + 2] = ((sym / 3) % 3) as i32 - 1;
                                q_buf[base + k + 3] = (sym % 3) as i32 - 1;
                                k += 4;
                            }
                        }
                        3 | 4 => {
                            // 4-tuple unsigned [0, 2] + sign bits
                            let mut k = start;
                            while k < end {
                                let sym = huff.decode(r) as usize;
                                let vals = [
                                    (sym / 27) as i32,
                                    ((sym / 9) % 3) as i32,
                                    ((sym / 3) % 3) as i32,
                                    (sym % 3) as i32,
                                ];
                                for (j, &v) in vals.iter().enumerate() {
                                    q_buf[base + k + j] = if v != 0 && r.read_bit() != 0 {
                                        -v
                                    } else {
                                        v
                                    };
                                }
                                k += 4;
                            }
                        }
                        5 | 6 => {
                            // 2-tuple signed [-4, 4]
                            let mut k = start;
                            while k < end {
                                let sym = huff.decode(r) as usize;
                                q_buf[base + k] = (sym / 9) as i32 - 4;
                                q_buf[base + k + 1] = (sym % 9) as i32 - 4;
                                k += 2;
                            }
                        }
                        7 | 8 => {
                            // 2-tuple unsigned [0, 7] + sign bits
                            let mut k = start;
                            while k < end {
                                let sym = huff.decode(r) as usize;
                                let a = (sym >> 3) as i32;
                                let b = (sym & 7) as i32;
                                q_buf[base + k] = if a != 0 && r.read_bit() != 0 { -a } else { a };
                                q_buf[base + k + 1] =
                                    if b != 0 && r.read_bit() != 0 { -b } else { b };
                                k += 2;
                            }
                        }
                        9 | 10 => {
                            // 2-tuple unsigned [0, 12] + sign bits
                            let mut k = start;
                            while k < end {
                                let sym = huff.decode(r) as usize;
                                let a = (sym / 13) as i32;
                                let b = (sym % 13) as i32;
                                q_buf[base + k] = if a != 0 && r.read_bit() != 0 { -a } else { a };
                                q_buf[base + k + 1] =
                                    if b != 0 && r.read_bit() != 0 { -b } else { b };
                                k += 2;
                            }
                        }
                        11 => {
                            // 2-tuple unsigned [0, 16] + sign bits + ESCape
                            let mut k = start;
                            while k < end {
                                let sym = huff.decode(r) as usize;
                                let mut a = (sym / 17) as i32;
                                let mut b = (sym % 17) as i32;
                                let sa = a != 0 && r.read_bit() != 0;
                                let sb = b != 0 && r.read_bit() != 0;
                                if a == 16 {
                                    a = read_escape(r);
                                }
                                if b == 16 {
                                    b = read_escape(r);
                                }
                                q_buf[base + k] = if sa { -a } else { a };
                                q_buf[base + k + 1] = if sb { -b } else { b };
                                k += 2;
                            }
                        }
                        _ => {}
                    }
                }
            }
            win_base += group_wins;
        }

        // Apply optional pulse data in integer spectral domain before dequantization.
        if let Some((num_pulse, start_sfb, offsets, amps)) = pulse
            && start_sfb < ics.num_swb
        {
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

        // Inverse quantize and scale into `self.states[ch].coeffs`.
        self.states[ch].coeffs.fill(0.0);
        let mut win_base = 0usize;
        let win_stride = 1024 / ics.num_windows;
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
                    let gain = 2.0f64.powf(0.25 * (sf as f64)) as f32;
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
                } else {
                    let gain = if (0..256).contains(&sf) {
                        tabs.sf_gain[sf as usize]
                    } else {
                        2.0f64.powf(0.25 * (sf as f64 - 100.0)) as f32
                    };
                    let coeffs = &mut self.states[ch].coeffs;
                    for w in 0..group_wins {
                        let base = (win_base + w) * win_stride;
                        for k in start..end {
                            let q = q_buf[base + k];
                            if q == 0 {
                                continue;
                            }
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
            win_base += group_wins;
        }
        Ok(())
    }

    fn synthesize_channel(&mut self, ch: usize, out_plane_idx: usize) {
        let tabs = aac_tables();
        if self.states[ch].tns.present {
            let ics = self.states[ch].ics.clone();
            let tns = self.states[ch].tns.clone();
            apply_tns(&mut self.states[ch].coeffs, &ics, &tns, self.sr_idx);
        }

        let seq = self.states[ch].ics.window_sequence;
        let cur_shape = self.states[ch].ics.window_shape as usize;
        let prev_shape = self.states[ch].prev_window_shape as usize;
        let w_long_prev = &tabs.long_win[prev_shape];
        let w_long_cur = &tabs.long_win[cur_shape];
        let w_short_prev = &tabs.short_win[prev_shape];
        let w_short_cur = &tabs.short_win[cur_shape];

        let out = &mut self.planes[out_plane_idx][..1024];

        if seq == EIGHT_SHORT_SEQ {
            // Eight 256-sample short IMDCTs positioned at offsets 448 + w * 128 inside the 2048 buffer.
            self.tmp_long.fill(0.0);
            for w in 0..8 {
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
            for i in 0..1024 {
                out[i] = ov[i] + self.tmp_long[i];
                ov[i] = self.tmp_long[1024 + i];
            }
        } else {
            self.imdct_long
                .process(&self.states[ch].coeffs, &mut self.tmp_long);
            let ov = &mut self.states[ch].overlap;

            // Left half (0..1024) windowed with `prev_window_shape` and added to `ov`.
            match seq {
                ONLY_LONG_SEQ | LONG_START_SEQ => {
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

            // Right half (1024..2048) windowed with `cur_window_shape` and saved to `ov`.
            match seq {
                ONLY_LONG_SEQ | LONG_STOP_SEQ => {
                    for i in 0..1024 {
                        ov[i] = self.tmp_long[1024 + i] * w_long_cur[1023 - i];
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
}

impl PacketDecoder for AacDecoder {
    fn decode_packet(&mut self, packet: &[u8]) -> Result<usize> {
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
                    self.synthesize_channel(ch_pos, ch_pos);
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
                            for g in 0..ics.num_window_groups {
                                for sfb in 0..ics.max_sfb {
                                    ms_used[g][sfb] = r.read_bool();
                                }
                            }
                        } else if ms_mask_present == 2 {
                            for g in 0..ics.num_window_groups {
                                for sfb in 0..ics.max_sfb {
                                    ms_used[g][sfb] = true;
                                }
                            }
                        }
                        self.states[ch0].ics = ics.clone();
                        self.states[ch1].ics = ics;
                    }

                    self.decode_ics(&mut r, ch0, common_window)?;
                    self.decode_ics(&mut r, ch1, common_window)?;

                    if common_window {
                        apply_cpe_stereo(
                            &mut self.states,
                            ch0,
                            ch1,
                            ms_mask_present,
                            &ms_used,
                        );
                    }
                    self.synthesize_channel(ch0, ch0);
                    self.synthesize_channel(ch1, ch1);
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
                        count += r.read(8) as usize - 1;
                    }
                    r.skip_bits(count * 8);
                }
                ID_PCE => {
                    skip_pce(&mut r);
                }
                ID_END => break,
                ID_CCE => {
                    return Err(Error::Unsupported("AAC coupling channel element (CCE)".into()));
                }
                _ => break,
            }
        }

        if ch_pos > 0 {
            self.channels = ch_pos;
        }
        Ok(1024)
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
}

#[inline]
fn read_escape(r: &mut BitReader<'_>) -> i32 {
    let mut n = 4u32;
    while r.read_bit() != 0 && n < 20 {
        n += 1;
    }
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
                let mut sign = if cb1 == INTENSITY_HCB { 1.0f32 } else { -1.0f32 };
                if ms_mask_present == 1 && ms_used[g][sfb] {
                    sign = -sign;
                }
                let scale = sign * 2.0f64.powf(-0.25 * s1.sf[g][sfb] as f64) as f32;
                for w in 0..group_wins {
                    let base = (win_base + w) * win_stride;
                    for k in start..end {
                        s1.coeffs[base + k] = s0.coeffs[base + k] * scale;
                    }
                }
            } else if ms_mask_present > 0
                && ms_used[g][sfb]
                && cb0 != NOISE_HCB
                && cb1 != NOISE_HCB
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
        for f in 0..n_filt {
            let length = r.read(length_bits) as usize;
            let order = r.read(order_bits) as usize;
            if order > max_order {
                return Err(Error::InvalidData("AAC TNS order exceeds LC limit".into()));
            }
            if order == 0 {
                tns.filters[w][f] = Some(TnsFilter {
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
            tns.filters[w][f] = Some(TnsFilter {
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
        for f in 0..tns.n_filt[w] {
            let Some(ref filt) = tns.filters[w][f] else {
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
            if !filt.direction {
                for i in 0..size {
                    let pos = base + start + i;
                    let mut v = coeffs[pos];
                    let taps = i.min(order);
                    for j in 0..taps {
                        v -= filt.lpc[j] * coeffs[pos - 1 - j];
                    }
                    coeffs[pos] = v;
                }
            } else {
                for i in 0..size {
                    let pos = base + end - 1 - i;
                    let mut v = coeffs[pos];
                    let taps = i.min(order);
                    for j in 0..taps {
                        v -= filt.lpc[j] * coeffs[pos + 1 + j];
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
