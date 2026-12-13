// SPDX-License-Identifier: LGPL-3.0-or-later

//! RFC 6716 Section 4.3 Opus CELT Decoder (zero allocations per frame, FFT-accelerated IMDCT).

use std::f32::consts::FRAC_1_SQRT_2;

use crate::codec::opus::range::{RangeDecoder, opus_ilog};
use crate::codec::opus::tables::*;
use crate::container::{Error, Result};
use crate::math::{Imdct, exp2_f32_fast, sincos_small_f32};

pub const CELT_SHORT_BLOCKSIZE: usize = 120;
pub const CELT_OVERLAP: usize = 120;
pub const CELT_MAX_FRAME_SIZE: usize = 960;
pub const CELT_MAX_BAND_SIZE: usize = 192;
pub const CELT_MAX_BANDS: usize = 21;
const CELT_BUF_LEN: usize = 1024 + CELT_MAX_FRAME_SIZE + CELT_OVERLAP;
const CELT_VECTORS: usize = 11;
const CELT_ALLOC_STEPS: usize = 6;
const CELT_FINE_OFFSET: i32 = 21;
const CELT_MAX_FINE_BITS: i32 = 8;
const CELT_QTHETA_OFFSET: i32 = 4;
const CELT_QTHETA_OFFSET_TWOPHASE: i32 = 16;
const CELT_POSTFILTER_MINPERIOD: usize = 15;
const CELT_ENERGY_SILENCE: f32 = -28.0;

#[inline(always)]
fn round_mul16(a: i32, b: i32) -> i32 {
    (a * b + 16384) >> 15
}

#[inline(always)]
fn celt_cos(x: i32) -> i32 {
    let x = (x * x + 4096) >> 13;
    let t = (32767 - x) + round_mul16(x, -7651 + round_mul16(x, 8277 + round_mul16(-626, x)));
    t + 1
}

#[inline(always)]
fn celt_log2tan(isin: i32, icos: i32) -> i32 {
    let lc = opus_ilog(icos as u32) as i32;
    let ls = opus_ilog(isin as u32) as i32;
    let icos = icos << (15 - lc);
    let isin = isin << (15 - ls);
    (ls << 11) - (lc << 11) + round_mul16(isin, round_mul16(isin, -2597) + 7932)
        - round_mul16(icos, round_mul16(icos, -2597) + 7932)
}

#[inline(always)]
fn celt_bits2pulses(cache: &[u8], bits: i32) -> usize {
    let mut low = 0usize;
    let mut high = cache[0] as usize;
    let bits = bits - 1;
    for _ in 0..6 {
        let center = (low + high + 1) >> 1;
        if cache[center] as i32 >= bits {
            high = center;
        } else {
            low = center;
        }
    }
    let lo_v = if low == 0 { -1 } else { cache[low] as i32 };
    if bits - lo_v <= cache[high] as i32 - bits {
        low
    } else {
        high
    }
}

#[inline(always)]
fn celt_pulses2bits(cache: &[u8], pulses: usize) -> i32 {
    if pulses == 0 {
        0
    } else {
        cache[pulses] as i32 + 1
    }
}

/// Reusable scratch buffers for `CeltDecoder::decode_bands`.
pub struct CeltScratch {
    lb_scratch: [f32; CELT_MAX_BAND_SIZE],
    lb_tmp: [f32; CELT_MAX_BAND_SIZE],
}

impl Default for CeltScratch {
    fn default() -> Self {
        Self::new()
    }
}

impl CeltScratch {
    pub fn new() -> Self {
        Self {
            lb_scratch: [0.0; CELT_MAX_BAND_SIZE],
            lb_tmp: [0.0; CELT_MAX_BAND_SIZE],
        }
    }
}

/// PVQ state accessed during recursive band decoding (split out so `block.coeffs` and
/// `norm_buf` can be borrowed directly without per-band copies).
struct PvqState {
    seed: u32,
    remaining2: i32,
    intensity_stereo: usize,
    spread: usize,
    tf_change: [i32; CELT_MAX_BANDS],
    qcoeff: [i32; CELT_MAX_BAND_SIZE],
    hadamard_tmp: [f32; CELT_MAX_BAND_SIZE],
}

impl PvqState {
    #[inline(always)]
    fn rng(&mut self) -> u32 {
        self.seed = self
            .seed
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        self.seed
    }
}

struct CeltBlock {
    energy: [f32; CELT_MAX_BANDS],
    prev_energy: [[f32; CELT_MAX_BANDS]; 2],
    collapse_masks: [u8; CELT_MAX_BANDS],
    /// History + IMDCT + postfilter buffer: `[0..1024]` history, `[1024..2104]` current + overlap.
    buf: [f32; CELT_BUF_LEN],
    coeffs: [f32; CELT_MAX_FRAME_SIZE],
    pf_period_new: usize,
    pf_gains_new: [f32; 3],
    pf_period: usize,
    pf_gains: [f32; 3],
    pf_period_old: usize,
    pf_gains_old: [f32; 3],
    emph_coeff: f32,
}

impl CeltBlock {
    fn new() -> Self {
        Self {
            energy: [0.0; CELT_MAX_BANDS],
            prev_energy: [[CELT_ENERGY_SILENCE; CELT_MAX_BANDS]; 2],
            collapse_masks: [0; CELT_MAX_BANDS],
            buf: [0.0; CELT_BUF_LEN],
            coeffs: [0.0; CELT_MAX_FRAME_SIZE],
            pf_period_new: 0,
            pf_gains_new: [0.0; 3],
            pf_period: 0,
            pf_gains: [0.0; 3],
            pf_period_old: 0,
            pf_gains_old: [0.0; 3],
            emph_coeff: 0.0,
        }
    }

    fn flush(&mut self) {
        self.prev_energy = [[CELT_ENERGY_SILENCE; CELT_MAX_BANDS]; 2];
        self.energy.fill(0.0);
        self.buf.fill(0.0);
        self.pf_gains = [0.0; 3];
        self.pf_gains_old = [0.0; 3];
        self.pf_gains_new = [0.0; 3];
        self.emph_coeff = 0.0;
    }
}

pub struct CeltDecoder {
    output_channels: usize,
    imdct: [Imdct; 4],
    block: [CeltBlock; 2],
    flushed: bool,
    // Per-frame state
    channels: usize,
    size: usize,
    start_band: usize,
    end_band: usize,
    coded_bands: usize,
    transient: bool,
    blocks: usize,
    blocksize: usize,
    silence: bool,
    anticollapse_needed: i32,
    anticollapse: bool,
    dual_stereo: bool,
    alloc_trim: i32,
    framebits: i32,
    remaining: i32,
    caps: [i32; CELT_MAX_BANDS],
    fine_bits: [i32; CELT_MAX_BANDS],
    fine_priority: [bool; CELT_MAX_BANDS],
    pulses: [i32; CELT_MAX_BANDS],
    pvq: PvqState,
    // Reusable scratch (zero alloc per frame)
    imdct_in: [f32; CELT_MAX_FRAME_SIZE],
    norm_buf: [f32; 2 * CELT_MAX_FRAME_SIZE],
}

impl CeltDecoder {
    pub fn new(output_channels: usize) -> Self {
        // CELT IMDCT lengths N = 2 * (120 << i) = 240, 480, 960, 1920 with scale 1/32768.
        let imdct = [
            Imdct::new(240, 1.0 / 32768.0),
            Imdct::new(480, 1.0 / 32768.0),
            Imdct::new(960, 1.0 / 32768.0),
            Imdct::new(1920, 1.0 / 32768.0),
        ];
        Self {
            output_channels,
            imdct,
            block: [CeltBlock::new(), CeltBlock::new()],
            flushed: true,
            channels: output_channels,
            size: 0,
            start_band: 0,
            end_band: CELT_MAX_BANDS,
            coded_bands: CELT_MAX_BANDS,
            transient: false,
            blocks: 1,
            blocksize: 960,
            silence: false,
            anticollapse_needed: 0,
            anticollapse: false,
            dual_stereo: false,
            alloc_trim: 5,
            framebits: 0,
            remaining: 0,
            caps: [0; CELT_MAX_BANDS],
            fine_bits: [0; CELT_MAX_BANDS],
            fine_priority: [false; CELT_MAX_BANDS],
            pulses: [0; CELT_MAX_BANDS],
            pvq: PvqState {
                seed: 0,
                remaining2: 0,
                intensity_stereo: 0,
                spread: 2,
                tf_change: [0; CELT_MAX_BANDS],
                qcoeff: [0; CELT_MAX_BAND_SIZE],
                hadamard_tmp: [0.0; CELT_MAX_BAND_SIZE],
            },
            imdct_in: [0.0; CELT_MAX_FRAME_SIZE],
            norm_buf: [0.0; 2 * CELT_MAX_FRAME_SIZE],
        }
    }

    pub fn flush(&mut self) {
        if self.flushed {
            return;
        }
        self.block[0].flush();
        self.block[1].flush();
        self.pvq.seed = 0;
        self.flushed = true;
    }

    #[allow(clippy::too_many_arguments)]
    pub fn decode_frame(
        &mut self,
        rc: &mut RangeDecoder<'_>,
        out_l: &mut [f32],
        out_r: Option<&mut [f32]>,
        coded_channels: usize,
        frame_size: usize,
        start_band: usize,
        end_band: usize,
        frame_bytes: usize,
        scratch: &mut CeltScratch,
    ) -> Result<()> {
        let size = match frame_size {
            120 => 0,
            240 => 1,
            480 => 2,
            960 => 3,
            _ => return Err(Error::InvalidData("invalid CELT frame_size".into())),
        };
        if !(1..=2).contains(&coded_channels) || start_band > end_band || end_band > CELT_MAX_BANDS
        {
            return Err(Error::InvalidData("invalid CELT parameters".into()));
        }

        self.silence = false;
        self.transient = false;
        self.anticollapse = false;
        self.flushed = false;
        self.channels = coded_channels;
        self.start_band = start_band;
        self.end_band = end_band;
        self.size = size;
        self.framebits = (frame_bytes * 8) as i32;

        for b in self.block.iter_mut().take(coded_channels) {
            b.coeffs.fill(0.0);
            b.collapse_masks.fill(0);
        }

        let mut consumed = rc.tell() as i32;
        if consumed >= self.framebits {
            self.silence = true;
        } else if consumed == 1 {
            self.silence = rc.dec_log(15) != 0;
        }
        if self.silence {
            consumed = self.framebits;
            rc.total_bits = rc
                .total_bits
                .wrapping_add((self.framebits - rc.tell() as i32) as u32);
        }

        // Postfilter parameters
        self.block[0].pf_gains_new = [0.0; 3];
        self.block[1].pf_gains_new = [0.0; 3];
        if self.start_band == 0 && consumed + 16 <= self.framebits {
            if rc.dec_log(1) != 0 {
                let octave = rc.dec_uint(6);
                let period = ((16u32 << octave) + rc.get_raw(4 + octave) - 1) as usize;
                let gain = 0.09375f32 * (rc.get_raw(3) + 1) as f32;
                let tapset = if (rc.tell() as i32) + 2 <= self.framebits {
                    rc.dec_cdf(CELT_MODEL_TAPSET)
                } else {
                    0
                };
                for b in &mut self.block {
                    b.pf_period_new = period.max(CELT_POSTFILTER_MINPERIOD);
                    b.pf_gains_new[0] = gain * CELT_POSTFILTER_TAPS[tapset][0];
                    b.pf_gains_new[1] = gain * CELT_POSTFILTER_TAPS[tapset][1];
                    b.pf_gains_new[2] = gain * CELT_POSTFILTER_TAPS[tapset][2];
                }
            }
            consumed = rc.tell() as i32;
        }

        // Transient flag
        if self.size != 0 && consumed + 3 <= self.framebits {
            self.transient = rc.dec_log(3) != 0;
        }
        self.blocks = if self.transient { 1 << self.size } else { 1 };
        self.blocksize = frame_size / self.blocks;

        if coded_channels == 1 {
            for i in 0..CELT_MAX_BANDS {
                self.block[0].energy[i] = self.block[0].energy[i].max(self.block[1].energy[i]);
            }
        }

        self.decode_coarse_energy(rc);
        self.decode_tf_changes(rc);
        self.bitalloc(rc);
        self.decode_fine_energy(rc);
        self.decode_bands(rc, scratch);

        if self.anticollapse_needed != 0 {
            self.anticollapse = rc.get_raw(1) != 0;
        }
        self.decode_final_energy(rc);

        for ch in 0..coded_channels {
            if self.anticollapse {
                self.process_anticollapse(ch);
            }
            self.denormalize(ch);
        }

        let mut downmix = false;
        if self.output_channels < coded_channels {
            let (b0, b1) = self.block.split_at_mut(1);
            for i in 0..frame_size {
                b0[0].coeffs[i] += b1[0].coeffs[i];
            }
            downmix = true;
        } else if self.output_channels > coded_channels {
            let (b0, b1) = self.block.split_at_mut(1);
            b1[0].coeffs[..frame_size].copy_from_slice(&b0[0].coeffs[..frame_size]);
        }

        if self.silence {
            for b in &mut self.block {
                b.energy.fill(CELT_ENERGY_SILENCE);
                b.coeffs.fill(0.0);
            }
        }

        // Fused IMDCT + overlap-add directly into `block.buf` (zero `imdct_out`, zero memcpy!), then postfilter.
        let tx_idx = if self.transient { 0 } else { self.size };
        for ch in 0..self.output_channels {
            for blk in 0..self.blocks {
                let dst_base = 1024 + blk * self.blocksize;
                let dst =
                    &mut self.block[ch].buf[dst_base..dst_base + self.blocksize + CELT_OVERLAP];
                if self.blocks == 1 {
                    self.imdct[tx_idx].process_celt_overlap(
                        &self.block[ch].coeffs[..self.blocksize],
                        dst,
                        CELT_WINDOW,
                    );
                } else {
                    for k in 0..self.blocksize {
                        self.imdct_in[k] = self.block[ch].coeffs[k * self.blocks + blk];
                    }
                    self.imdct[tx_idx].process_celt_overlap(
                        &self.imdct_in[..self.blocksize],
                        dst,
                        CELT_WINDOW,
                    );
                }
            }

            if downmix {
                for s in &mut self.block[ch].buf[1024..1024 + frame_size] {
                    *s *= 0.5;
                }
            }

            // Postfilter + shift history buffer.
            celt_postfilter(&mut self.block[ch], frame_size);
        }

        // 4-step recursive-doubling deemphasis (4x shorter IIR dependency chain; lockstep stereo for 2x ILP).
        if self.output_channels == 2 {
            let (sl_chunks, sl_rem) = self.block[0].buf[1024 - frame_size..1024].as_chunks::<4>();
            let (sr_chunks, sr_rem) = self.block[1].buf[1024 - frame_size..1024].as_chunks::<4>();
            let (dl_chunks, dl_rem) = out_l[..frame_size].as_chunks_mut::<4>();
            let (dr_chunks, dr_rem) = out_r.unwrap()[..frame_size].as_chunks_mut::<4>();
            let mut cl = self.block[0].emph_coeff;
            let mut cr = self.block[1].emph_coeff;
            for ((sl, dl), (sr, dr)) in sl_chunks
                .iter()
                .zip(dl_chunks.iter_mut())
                .zip(sr_chunks.iter().zip(dr_chunks.iter_mut()))
            {
                cl = deemph_step4(sl, dl, cl);
                cr = deemph_step4(sr, dr, cr);
            }
            for ((&xl, yl), (&xr, yr)) in sl_rem
                .iter()
                .zip(dl_rem.iter_mut())
                .zip(sr_rem.iter().zip(dr_rem.iter_mut()))
            {
                cl = xl + cl * CELT_EMPH_COEFF;
                *yl = cl;
                cr = xr + cr * CELT_EMPH_COEFF;
                *yr = cr;
            }
            self.block[0].emph_coeff = if cl.is_normal() { cl } else { 0.0 };
            self.block[1].emph_coeff = if cr.is_normal() { cr } else { 0.0 };
        } else {
            let (s_chunks, s_rem) = self.block[0].buf[1024 - frame_size..1024].as_chunks::<4>();
            let (d_chunks, d_rem) = out_l[..frame_size].as_chunks_mut::<4>();
            let mut c = self.block[0].emph_coeff;
            for (s, d) in s_chunks.iter().zip(d_chunks.iter_mut()) {
                c = deemph_step4(s, d, c);
            }
            for (&x, y) in s_rem.iter().zip(d_rem.iter_mut()) {
                c = x + c * CELT_EMPH_COEFF;
                *y = c;
            }
            self.block[0].emph_coeff = if c.is_normal() { c } else { 0.0 };
        }

        if coded_channels == 1 {
            let e0 = self.block[0].energy;
            self.block[1].energy = e0;
        }
        for b in &mut self.block {
            if !self.transient {
                b.prev_energy[1] = b.prev_energy[0];
                b.prev_energy[0] = b.energy;
            } else {
                for j in 0..CELT_MAX_BANDS {
                    b.prev_energy[0][j] = b.prev_energy[0][j].min(b.energy[j]);
                }
            }
            for j in 0..self.start_band {
                b.prev_energy[0][j] = CELT_ENERGY_SILENCE;
                b.energy[j] = 0.0;
            }
            for j in self.end_band..CELT_MAX_BANDS {
                b.prev_energy[0][j] = CELT_ENERGY_SILENCE;
                b.energy[j] = 0.0;
            }
        }
        self.pvq.seed = rc.range;
        Ok(())
    }

    fn decode_coarse_energy(&mut self, rc: &mut RangeDecoder<'_>) {
        let mut prev = [0.0f32; 2];
        let mut alpha = CELT_ALPHA_COEF[self.size];
        let mut beta = CELT_BETA_COEF[self.size];
        let mut model = &CELT_COARSE_ENERGY_DIST[self.size][0];

        if (rc.tell() as i32) + 3 <= self.framebits && rc.dec_log(3) != 0 {
            alpha = 0.0;
            beta = 1.0 - (4915.0 / 32768.0);
            model = &CELT_COARSE_ENERGY_DIST[self.size][1];
        }

        for i in 0..CELT_MAX_BANDS {
            for j in 0..self.channels {
                if i < self.start_band || i >= self.end_band {
                    self.block[j].energy[i] = 0.0;
                    continue;
                }
                let avail = self.framebits - rc.tell() as i32;
                let value = if avail >= 15 {
                    let k = i.min(20) << 1;
                    rc.dec_laplace((model[k] as u32) << 7, (model[k + 1] as u32) << 6) as f32
                } else if avail >= 2 {
                    let x = rc.dec_cdf(CELT_MODEL_TAPSET) as i32;
                    ((x >> 1) ^ -(x & 1)) as f32
                } else if avail >= 1 {
                    -(rc.dec_log(1) as f32)
                } else {
                    -1.0
                };
                self.block[j].energy[i] =
                    self.block[j].energy[i].max(-9.0) * alpha + prev[j] + value;
                prev[j] += beta * value;
            }
        }
    }

    fn decode_fine_energy(&mut self, rc: &mut RangeDecoder<'_>) {
        for i in self.start_band..self.end_band {
            let fb = self.fine_bits[i];
            if fb <= 0 {
                continue;
            }
            for j in 0..self.channels {
                let q2 = rc.get_raw(fb as u32) as f32;
                let offset = (q2 + 0.5) * ((1 << (14 - fb)) as f32) / 16384.0 - 0.5;
                self.block[j].energy[i] += offset;
            }
        }
    }

    fn decode_final_energy(&mut self, rc: &mut RangeDecoder<'_>) {
        let mut bits_left = self.framebits - rc.tell() as i32;
        for prio in [false, true] {
            for i in self.start_band..self.end_band {
                if bits_left < self.channels as i32 {
                    break;
                }
                if self.fine_priority[i] != prio || self.fine_bits[i] >= CELT_MAX_FINE_BITS {
                    continue;
                }
                for j in 0..self.channels {
                    let q2 = rc.get_raw(1) as f32;
                    let offset =
                        (q2 - 0.5) * ((1 << (14 - self.fine_bits[i] - 1)) as f32) / 16384.0;
                    self.block[j].energy[i] += offset;
                    bits_left -= 1;
                }
            }
        }
    }

    fn decode_tf_changes(&mut self, rc: &mut RangeDecoder<'_>) {
        let mut diff = 0usize;
        let mut tf_select = 0usize;
        let mut tf_changed = 0usize;
        let mut bits = if self.transient { 2u32 } else { 4u32 };
        let mut consumed = rc.tell() as i32;
        let tf_select_bit = self.size != 0 && consumed + (bits as i32) < self.framebits;

        for i in self.start_band..self.end_band {
            if consumed + bits as i32 + i32::from(tf_select_bit) <= self.framebits {
                diff ^= rc.dec_log(bits) as usize;
                consumed = rc.tell() as i32;
                tf_changed |= diff;
            }
            self.pvq.tf_change[i] = diff as i32;
            bits = if self.transient { 4 } else { 5 };
        }
        let tr = usize::from(self.transient);
        if tf_select_bit
            && CELT_TF_SELECT[self.size][tr][0][tf_changed]
                != CELT_TF_SELECT[self.size][tr][1][tf_changed]
        {
            tf_select = rc.dec_log(1) as usize;
        }
        for i in self.start_band..self.end_band {
            self.pvq.tf_change[i] =
                CELT_TF_SELECT[self.size][tr][tf_select][self.pvq.tf_change[i] as usize] as i32;
        }
    }

    #[inline(always)]
    fn normc(&self, bits: i32) -> i32 {
        (bits << (self.channels - 1) << self.size) >> 2
    }

    fn bitalloc(&mut self, rc: &mut RangeDecoder<'_>) {
        let mut skip_startband = self.start_band;
        let mut skip_bit = 0i32;
        let mut is_bit = 0i32;
        let mut ds_bit = 0i32;
        let mut dynalloc = 6u32;
        let mut extrabits = 0i32;

        let mut boost = [0i32; CELT_MAX_BANDS];
        let mut trim_offset = [0i32; CELT_MAX_BANDS];
        let mut threshold = [0i32; CELT_MAX_BANDS];
        let mut bits1 = [0i32; CELT_MAX_BANDS];
        let mut bits2 = [0i32; CELT_MAX_BANDS];

        self.pvq.spread = if (rc.tell() as i32) + 4 <= self.framebits {
            rc.dec_cdf(CELT_MODEL_SPREAD)
        } else {
            2
        };

        for i in 0..CELT_MAX_BANDS {
            self.caps[i] = self.normc(
                (CELT_STATIC_CAPS[self.size][self.channels - 1][i] as i32 + 64)
                    * CELT_FREQ_RANGE[i] as i32,
            );
        }

        let mut tbits_8ths = self.framebits << 3;
        for i in self.start_band..self.end_band {
            let mut quanta = (CELT_FREQ_RANGE[i] as i32) << (self.channels - 1) << self.size;
            quanta = (quanta << 3).min((6 << 3).max(quanta));
            let mut b_dyn = dynalloc;
            while (rc.tell_frac() as i32) + ((b_dyn as i32) << 3) < tbits_8ths
                && boost[i] < self.caps[i]
            {
                if rc.dec_log(b_dyn) == 0 {
                    break;
                }
                boost[i] += quanta;
                tbits_8ths -= quanta;
                b_dyn = 1;
            }
            if boost[i] != 0 {
                dynalloc = (dynalloc - 1).max(2);
            }
        }

        self.alloc_trim = 5;
        if (rc.tell_frac() as i32) + (6 << 3) <= tbits_8ths {
            self.alloc_trim = rc.dec_cdf(CELT_MODEL_ALLOC_TRIM) as i32;
        }

        tbits_8ths = (self.framebits << 3) - (rc.tell_frac() as i32) - 1;
        self.anticollapse_needed = 0;
        if self.transient && self.size >= 2 && tbits_8ths >= ((self.size as i32 + 2) << 3) {
            self.anticollapse_needed = 1 << 3;
        }
        tbits_8ths -= self.anticollapse_needed;

        if tbits_8ths >= (1 << 3) {
            skip_bit = 1 << 3;
        }
        tbits_8ths -= skip_bit;

        if self.channels == 2 {
            is_bit = CELT_LOG2_FRAC[self.end_band - self.start_band] as i32;
            if is_bit <= tbits_8ths {
                tbits_8ths -= is_bit;
                if tbits_8ths >= (1 << 3) {
                    ds_bit = 1 << 3;
                    tbits_8ths -= 1 << 3;
                }
            } else {
                is_bit = 0;
            }
        }

        let ch_bits = (self.channels as i32) << 3;
        for i in self.start_band..self.end_band {
            let trim = self.alloc_trim - 5 - self.size as i32;
            let band = CELT_FREQ_RANGE[i] as i32 * (self.end_band - i - 1) as i32;
            let duration = self.size as i32 + 3;
            let scale = duration + self.channels as i32 - 1;
            threshold[i] = ((3 * CELT_FREQ_RANGE[i] as i32) << duration >> 4).max(ch_bits);
            trim_offset[i] = (trim * (band << scale)) >> 6;
            if (CELT_FREQ_RANGE[i] as usize) << self.size == 1 {
                trim_offset[i] -= ch_bits;
            }
        }

        // Bisection 1: coarse static allocation vector
        let mut low = 1i32;
        let mut high = (CELT_VECTORS - 1) as i32;
        while low <= high {
            let center = ((low + high) >> 1) as usize;
            let mut done = false;
            let mut total = 0i32;
            for i in (self.start_band..self.end_band).rev() {
                let mut bb =
                    self.normc(CELT_FREQ_RANGE[i] as i32 * CELT_STATIC_ALLOC[center][i] as i32);
                if bb != 0 {
                    bb = (bb + trim_offset[i]).max(0);
                }
                bb += boost[i];
                if bb >= threshold[i] || done {
                    done = true;
                    total += bb.min(self.caps[i]);
                } else if bb >= ch_bits {
                    total += ch_bits;
                }
            }
            if total > tbits_8ths {
                high = center as i32 - 1;
            } else {
                low = center as i32 + 1;
            }
        }
        let hi_idx = low as usize;
        let lo_idx = (low - 1) as usize;

        for i in self.start_band..self.end_band {
            bits1[i] = self.normc(CELT_FREQ_RANGE[i] as i32 * CELT_STATIC_ALLOC[lo_idx][i] as i32);
            bits2[i] = if hi_idx >= CELT_VECTORS {
                self.caps[i]
            } else {
                self.normc(CELT_FREQ_RANGE[i] as i32 * CELT_STATIC_ALLOC[hi_idx][i] as i32)
            };
            if bits1[i] != 0 {
                bits1[i] = (bits1[i] + trim_offset[i]).max(0);
            }
            if bits2[i] != 0 {
                bits2[i] = (bits2[i] + trim_offset[i]).max(0);
            }
            if lo_idx != 0 {
                bits1[i] += boost[i];
            }
            bits2[i] += boost[i];
            if boost[i] != 0 {
                skip_startband = i;
            }
            bits2[i] = (bits2[i] - bits1[i]).max(0);
        }

        // Bisection 2: fine interpolation between bits1 and bits2
        let mut lo = 0i32;
        let mut hi = 1i32 << CELT_ALLOC_STEPS;
        for _ in 0..CELT_ALLOC_STEPS {
            let center = (lo + hi) >> 1;
            let mut done = false;
            let mut total = 0i32;
            for j in (self.start_band..self.end_band).rev() {
                let bb = bits1[j] + ((center * bits2[j]) >> CELT_ALLOC_STEPS);
                if bb >= threshold[j] || done {
                    done = true;
                    total += bb.min(self.caps[j]);
                } else if bb >= ch_bits {
                    total += ch_bits;
                }
            }
            if total > tbits_8ths {
                hi = center;
            } else {
                lo = center;
            }
        }

        let mut done = false;
        let mut total = 0i32;
        for i in (self.start_band..self.end_band).rev() {
            let mut bb = bits1[i] + ((lo * bits2[i]) >> CELT_ALLOC_STEPS);
            if bb >= threshold[i] || done {
                done = true;
            } else {
                bb = if bb >= ch_bits { ch_bits } else { 0 };
            }
            bb = bb.min(self.caps[i]);
            self.pulses[i] = bb;
            total += bb;
        }

        // Band skipping
        self.coded_bands = self.end_band;
        loop {
            let j = self.coded_bands - 1;
            if j == skip_startband {
                tbits_8ths += skip_bit;
                break;
            }
            let span = (CELT_FREQ_BANDS[j + 1] - CELT_FREQ_BANDS[self.start_band]) as i32;
            let mut rem = tbits_8ths - total;
            let bb = rem / span;
            rem -= bb * span;
            let mut alloc = self.pulses[j] + bb * CELT_FREQ_RANGE[j] as i32;
            alloc += (rem - (CELT_FREQ_BANDS[j] - CELT_FREQ_BANDS[self.start_band]) as i32).max(0);

            if alloc >= threshold[j].max((self.channels as i32 + 1) << 3) {
                if rc.dec_log(1) != 0 {
                    break;
                }
                total += 1 << 3;
                alloc -= 1 << 3;
            }
            total -= self.pulses[j];
            if is_bit != 0 {
                total -= is_bit;
                is_bit = CELT_LOG2_FRAC[j - self.start_band] as i32;
                total += is_bit;
            }
            self.pulses[j] = if alloc >= ch_bits { ch_bits } else { 0 };
            total += self.pulses[j];
            self.coded_bands -= 1;
        }

        self.pvq.intensity_stereo = 0;
        self.dual_stereo = false;
        if is_bit != 0 {
            self.pvq.intensity_stereo = self.start_band
                + rc.dec_uint((self.coded_bands + 1 - self.start_band) as u32) as usize;
        }
        if self.pvq.intensity_stereo <= self.start_band {
            tbits_8ths += ds_bit;
        } else if ds_bit != 0 {
            self.dual_stereo = rc.dec_log(1) != 0;
        }

        // Supply remaining bits to lower bands
        let span = (CELT_FREQ_BANDS[self.coded_bands] - CELT_FREQ_BANDS[self.start_band]) as i32;
        let mut rem = tbits_8ths - total;
        let bb = rem / span;
        rem -= bb * span;
        for i in self.start_band..self.coded_bands {
            let bits = rem.min(CELT_FREQ_RANGE[i] as i32);
            self.pulses[i] += bits + bb * CELT_FREQ_RANGE[i] as i32;
            rem -= bits;
        }

        // Split bits between fine energy and PVQ pulses
        for i in self.start_band..self.coded_bands {
            let n = (CELT_FREQ_RANGE[i] as i32) << self.size;
            let prev_extra = extrabits;
            self.pulses[i] += extrabits;

            if n > 1 {
                extrabits = (self.pulses[i] - self.caps[i]).max(0);
                self.pulses[i] -= extrabits;
                let extra_dof = i32::from(
                    self.channels == 2
                        && n > 2
                        && !self.dual_stereo
                        && i < self.pvq.intensity_stereo,
                );
                let dof = n * self.channels as i32 + extra_dof;
                let temp = dof * (CELT_LOG_FREQ_RANGE[i] as i32 + ((self.size as i32) << 3));
                let mut offset = (temp >> 1) - dof * CELT_FINE_OFFSET;
                if n == 2 {
                    offset += dof << 1;
                }
                if self.pulses[i] + offset < 2 * (dof << 3) {
                    offset += temp >> 2;
                } else if self.pulses[i] + offset < 3 * (dof << 3) {
                    offset += temp >> 3;
                }
                let fb = (self.pulses[i] + offset + (dof << 2)) / (dof << 3);
                let max_b =
                    ((self.pulses[i] >> 3) >> (self.channels - 1)).clamp(0, CELT_MAX_FINE_BITS);
                self.fine_bits[i] = fb.clamp(0, max_b);
                self.fine_priority[i] = self.fine_bits[i] * (dof << 3) >= self.pulses[i] + offset;
                self.pulses[i] -= self.fine_bits[i] << (self.channels - 1) << 3;
            } else {
                extrabits = (self.pulses[i] - ch_bits).max(0);
                self.pulses[i] -= extrabits;
                self.fine_bits[i] = 0;
                self.fine_priority[i] = true;
            }

            if extrabits > 0 {
                let mut fineextra =
                    (extrabits >> (self.channels + 2)).min(CELT_MAX_FINE_BITS - self.fine_bits[i]);
                self.fine_bits[i] += fineextra;
                fineextra <<= self.channels + 2;
                self.fine_priority[i] = fineextra >= extrabits - prev_extra;
                extrabits -= fineextra;
            }
        }
        self.remaining = extrabits;

        for i in self.coded_bands..self.end_band {
            self.fine_bits[i] = self.pulses[i] >> (self.channels - 1) >> 3;
            self.pulses[i] = 0;
            self.fine_priority[i] = self.fine_bits[i] < 1;
        }
    }

    fn decode_bands(&mut self, rc: &mut RangeDecoder<'_>, scratch: &mut CeltScratch) {
        let totalbits = (self.framebits << 3) - self.anticollapse_needed;
        let mut update_lowband = true;
        let mut lowband_offset = 0usize;
        let norm2_base = CELT_MAX_FRAME_SIZE;
        let lb_scratch = &mut scratch.lb_scratch;
        let lb_tmp = &mut scratch.lb_tmp;

        for i in self.start_band..self.end_band {
            let mut cm = [((1u32 << self.blocks) - 1); 2];
            let band_offset = (CELT_FREQ_BANDS[i] as usize) << self.size;
            let band_size = (CELT_FREQ_RANGE[i] as usize) << self.size;

            let consumed = rc.tell_frac() as i32;
            let mut effective_lowband: isize = -1;
            let mut b = 0i32;

            if i != self.start_band {
                self.remaining -= consumed;
            }
            self.pvq.remaining2 = totalbits - consumed - 1;
            if i < self.coded_bands {
                let curr_balance = self.remaining / (3usize.min(self.coded_bands - i) as i32);
                b = (self.pvq.remaining2 + 1)
                    .min(self.pulses[i] + curr_balance)
                    .clamp(0, (1 << 14) - 1);
            }

            if (CELT_FREQ_BANDS[i] as i32 - CELT_FREQ_RANGE[i] as i32
                >= CELT_FREQ_BANDS[self.start_band] as i32
                || i == self.start_band + 1)
                && (update_lowband || lowband_offset == 0)
            {
                lowband_offset = i;
            }

            if i == self.start_band + 1 {
                let count = ((CELT_FREQ_RANGE[i] - CELT_FREQ_RANGE[i - 1]) as usize) << self.size;
                self.norm_buf
                    .copy_within(band_offset - count..band_offset, band_offset);
                if self.channels == 2 {
                    self.norm_buf.copy_within(
                        norm2_base + band_offset - count..norm2_base + band_offset,
                        norm2_base + band_offset,
                    );
                }
            }

            if lowband_offset != 0
                && (self.pvq.spread != 3 || self.blocks > 1 || self.pvq.tf_change[i] < 0)
            {
                let eff = (CELT_FREQ_BANDS[self.start_band] as i32)
                    .max(CELT_FREQ_BANDS[lowband_offset] as i32 - CELT_FREQ_RANGE[i] as i32)
                    as usize;
                effective_lowband = eff as isize;
                let mut foldstart = lowband_offset;
                while foldstart > 0 && CELT_FREQ_BANDS[foldstart - 1] as usize > eff {
                    foldstart -= 1;
                }
                foldstart = foldstart.saturating_sub(1);
                let mut foldend = lowband_offset;
                while foldend < i
                    && (CELT_FREQ_BANDS[foldend] as usize) < eff + CELT_FREQ_RANGE[i] as usize
                {
                    foldend += 1;
                }
                cm = [0, 0];
                for j in foldstart..foldend {
                    cm[0] |= self.block[0].collapse_masks[j] as u32;
                    cm[1] |= self.block[self.channels - 1].collapse_masks[j] as u32;
                }
            }

            if self.dual_stereo && i == self.pvq.intensity_stereo {
                self.dual_stereo = false;
                let s = (CELT_FREQ_BANDS[self.start_band] as usize) << self.size;
                for j in s..band_offset {
                    self.norm_buf[j] = 0.5 * (self.norm_buf[j] + self.norm_buf[norm2_base + j]);
                }
            }

            let lb1_idx = if effective_lowband >= 0 {
                Some((effective_lowband as usize) << self.size)
            } else {
                None
            };
            let lb2_idx = lb1_idx.map(|o| norm2_base + o);
            let (blk0, blk1) = self.block.split_at_mut(1);
            let x_slice = &mut blk0[0].coeffs[band_offset..band_offset + band_size];

            if self.dual_stereo {
                let y_slice = &mut blk1[0].coeffs[band_offset..band_offset + band_size];
                {
                    let (lb1, lb_out1) = split_norm_lowband(
                        &mut self.norm_buf,
                        band_offset,
                        lb1_idx,
                        band_size,
                        lb_tmp,
                    );
                    cm[0] = self.pvq.pvq_decode_band(
                        rc,
                        i,
                        x_slice,
                        None,
                        b >> 1,
                        self.blocks,
                        lb1,
                        self.size as i32,
                        Some(lb_out1),
                        0,
                        1.0,
                        &mut lb_scratch[..band_size],
                        cm[0],
                    );
                }
                {
                    let (lb2, lb_out2) = split_norm_lowband(
                        &mut self.norm_buf,
                        norm2_base + band_offset,
                        lb2_idx,
                        band_size,
                        lb_tmp,
                    );
                    cm[1] = self.pvq.pvq_decode_band(
                        rc,
                        i,
                        y_slice,
                        None,
                        b >> 1,
                        self.blocks,
                        lb2,
                        self.size as i32,
                        Some(lb_out2),
                        0,
                        1.0,
                        &mut lb_scratch[..band_size],
                        cm[1],
                    );
                }
            } else {
                let (lb1, lb_out1) =
                    split_norm_lowband(&mut self.norm_buf, band_offset, lb1_idx, band_size, lb_tmp);
                let y_opt = if self.channels == 2 {
                    Some(&mut blk1[0].coeffs[band_offset..band_offset + band_size])
                } else {
                    None
                };
                cm[0] = self.pvq.pvq_decode_band(
                    rc,
                    i,
                    x_slice,
                    y_opt,
                    b,
                    self.blocks,
                    lb1,
                    self.size as i32,
                    Some(lb_out1),
                    0,
                    1.0,
                    &mut lb_scratch[..band_size],
                    cm[0] | cm[1],
                );
                cm[1] = cm[0];
            }

            self.block[0].collapse_masks[i] = cm[0] as u8;
            self.block[self.channels - 1].collapse_masks[i] = cm[1] as u8;
            self.remaining += self.pulses[i] + consumed;
            update_lowband = b > ((band_size as i32) << 3);
        }
    }
}

impl PvqState {
    #[allow(clippy::too_many_arguments)]
    fn pvq_decode_band(
        &mut self,
        rc: &mut RangeDecoder<'_>,
        band: usize,
        x: &mut [f32],
        mut y: Option<&mut [f32]>,
        mut b: i32,
        mut blocks: usize,
        lowband_in: Option<&[f32]>,
        mut duration: i32,
        mut lowband_out: Option<&mut [f32]>,
        level: usize,
        gain: f32,
        lowband_scratch: &mut [f32],
        mut fill: u32,
    ) -> u32 {
        let mut n = x.len();
        let n0 = n;
        let stereo = y.is_some();
        let mut split = stereo;
        let mut n_b = n >> blocks.trailing_zeros();
        let mut n_b0 = n_b;
        let mut b0 = blocks;
        let mut time_divide = 0usize;
        let mut recombine = 0usize;
        let mut inv = false;
        let mut mid = 0.0f32;
        let longblocks = b0 == 1;
        let mut cm = 0u32;

        if n == 1 {
            let sign0 = if self.remaining2 >= (1 << 3) {
                self.remaining2 -= 1 << 3;
                rc.get_raw(1)
            } else {
                0
            };
            x[0] = 1.0 - 2.0 * sign0 as f32;
            if let Some(yv) = y.as_deref_mut() {
                let sign1 = if self.remaining2 >= (1 << 3) {
                    self.remaining2 -= 1 << 3;
                    rc.get_raw(1)
                } else {
                    0
                };
                yv[0] = 1.0 - 2.0 * sign1 as f32;
            }
            if let Some(lbo) = lowband_out {
                lbo[0] = x[0];
            }
            return 1;
        }

        let mut lb_slice_len = 0usize;
        let mut use_scratch_lb = false;
        if !stereo && level == 0 {
            let mut tf_change = self.tf_change[band];
            if tf_change > 0 {
                recombine = tf_change as usize;
            }
            if let Some(lb) = lowband_in
                && (recombine > 0 || ((n_b & 1) == 0 && tf_change < 0) || b0 > 1)
            {
                lowband_scratch[..n].copy_from_slice(&lb[..n]);
                use_scratch_lb = true;
                lb_slice_len = n;
            }
            for k in 0..recombine {
                if use_scratch_lb {
                    celt_haar1(&mut lowband_scratch[..lb_slice_len], n >> k, 1 << k);
                }
                fill = (CELT_BIT_INTERLEAVE[(fill & 0xF) as usize] as u32)
                    | ((CELT_BIT_INTERLEAVE[((fill >> 4) & 0xF) as usize] as u32) << 2);
            }
            blocks >>= recombine;
            n_b <<= recombine;
            while (n_b & 1) == 0 && tf_change < 0 {
                if use_scratch_lb {
                    celt_haar1(&mut lowband_scratch[..lb_slice_len], n_b, blocks);
                }
                fill |= fill << blocks;
                blocks <<= 1;
                n_b >>= 1;
                time_divide += 1;
                tf_change += 1;
            }
            b0 = blocks;
            n_b0 = n_b;
            if b0 > 1 && use_scratch_lb {
                celt_deinterleave_hadamard(
                    &mut self.hadamard_tmp,
                    &mut lowband_scratch[..lb_slice_len],
                    n_b >> recombine,
                    b0 << recombine,
                    longblocks,
                );
            }
        }

        let cache_idx =
            CELT_CACHE_INDEX[((duration + 1) as usize) * CELT_MAX_BANDS + band] as usize;
        let cache = &CELT_CACHE_BITS[cache_idx..];
        let mut split_in_place = false;
        if !stereo && duration >= 0 && b > cache[cache[0] as usize] as i32 + 12 && n > 2 {
            n >>= 1;
            split = true;
            split_in_place = true;
            duration -= 1;
            if blocks == 1 {
                fill = (fill & 1) | (fill << 1);
            }
            blocks = (blocks + 1) >> 1;
        }

        // Effective lowband slice without stack copies:
        // - If `use_scratch_lb` (only possible when `!stereo && level == 0`), children run at
        //   `next_level >= 1` and never write to `lowband_scratch`, so borrowing it immutably is free.
        // - Otherwise `lowband_in` is already independent of `lowband_scratch`.
        let (eff_lb, child_scratch): (Option<&[f32]>, &mut [f32]) = if use_scratch_lb {
            (Some(&lowband_scratch[..lb_slice_len]), &mut [])
        } else {
            (lowband_in, lowband_scratch)
        };

        if split {
            let pulse_cap = CELT_LOG_FREQ_RANGE[band] as i32 + duration * 8;
            let offset = (pulse_cap >> 1)
                - if stereo && n == 2 {
                    CELT_QTHETA_OFFSET_TWOPHASE
                } else {
                    CELT_QTHETA_OFFSET
                };
            let qn = if stereo && band >= self.intensity_stereo {
                1
            } else {
                celt_compute_qn(n as i32, b, offset, pulse_cap, stereo)
            };
            let tell = rc.tell_frac() as i32;
            let itheta: i32;
            if qn != 1 {
                let raw_t = if stereo && n > 2 {
                    rc.dec_uint_step((qn / 2) as u32)
                } else if stereo || b0 > 1 {
                    rc.dec_uint((qn + 1) as u32)
                } else {
                    rc.dec_uint_tri(qn as u32)
                };
                itheta = (raw_t as i32 * 16384) / qn;
            } else if stereo {
                inv = if b > (2 << 3) && self.remaining2 > (2 << 3) {
                    rc.dec_log(2) != 0
                } else {
                    false
                };
                itheta = 0;
            } else {
                itheta = 0;
            }
            let qalloc = rc.tell_frac() as i32 - tell;
            b -= qalloc;

            let orig_fill = fill;
            let (imid, iside, mut delta) = if itheta == 0 {
                fill &= (1u32 << blocks) - 1;
                (32767, 0, -16384)
            } else if itheta == 16384 {
                fill &= ((1u32 << blocks) - 1) << blocks;
                (0, 32767, 16384)
            } else {
                let im = celt_cos(itheta);
                let is = celt_cos(16384 - itheta);
                let d = round_mul16((n as i32 - 1) << 7, celt_log2tan(is, im));
                (im, is, d)
            };
            mid = imid as f32 / 32768.0;
            let side = iside as f32 / 32768.0;

            if n == 2 && stereo {
                let yv = y.as_deref_mut().unwrap();
                let sbits = if itheta != 0 && itheta != 16384 {
                    1 << 3
                } else {
                    0
                };
                let mbits = b - sbits;
                let c = itheta > 8192;
                self.remaining2 -= qalloc + sbits;
                let sign_bit = if sbits != 0 { rc.get_raw(1) as i32 } else { 0 };
                let sign = (1 - 2 * sign_bit) as f32;

                let (x2, y2): (&mut [f32], &mut [f32]) = if c { (yv, x) } else { (x, yv) };
                cm = self.pvq_decode_band(
                    rc,
                    band,
                    x2,
                    None,
                    mbits,
                    blocks,
                    eff_lb.map(|s| &s[..n]),
                    duration,
                    lowband_out.as_deref_mut(),
                    level,
                    gain,
                    child_scratch,
                    orig_fill,
                );
                y2[0] = -sign * x2[1];
                y2[1] = sign * x2[0];
                x[0] *= mid;
                x[1] *= mid;
                yv[0] *= side;
                yv[1] *= side;
                let t0 = x[0];
                let y0 = yv[0];
                x[0] = t0 - y0;
                yv[0] = t0 + y0;
                let t1 = x[1];
                let y1 = yv[1];
                x[1] = t1 - y1;
                yv[1] = t1 + y1;
            } else {
                if b0 > 1 && !stereo && (itheta & 0x3FFF) != 0 {
                    if itheta > 8192 {
                        delta -= delta >> (4 - duration);
                    } else {
                        delta = 0.min(delta + ((n as i32) << 3 >> (5 - duration)));
                    }
                }
                let mut mbits = ((b - delta) / 2).clamp(0, b);
                let mut sbits = b - mbits;
                self.remaining2 -= qalloc;

                let lb1 = eff_lb.map(|s| &s[..n]);
                let lb2 = if !stereo {
                    eff_lb.map(|s| &s[n..2 * n])
                } else {
                    None
                };
                let next_level = if stereo { 0 } else { level + 1 };
                let cm_shift = if stereo { 0 } else { b0 >> 1 };

                let mut sub_x_y = |x_part: &mut [f32],
                                   y_part: &mut [f32],
                                   lbo_stereo: Option<&mut [f32]>|
                 -> u32 {
                    let mut rebalance = self.remaining2;
                    let scratch_slice = if child_scratch.len() >= n {
                        &mut child_scratch[..n]
                    } else {
                        &mut []
                    };
                    if mbits >= sbits {
                        let cm1 = self.pvq_decode_band(
                            rc,
                            band,
                            x_part,
                            None,
                            mbits,
                            blocks,
                            lb1,
                            duration,
                            lbo_stereo,
                            next_level,
                            if stereo { 1.0 } else { gain * mid },
                            scratch_slice,
                            fill,
                        );
                        rebalance = mbits - (rebalance - self.remaining2);
                        if rebalance > (3 << 3) && itheta != 0 {
                            sbits += rebalance - (3 << 3);
                        }
                        let cm2 = self.pvq_decode_band(
                            rc,
                            band,
                            y_part,
                            None,
                            sbits,
                            blocks,
                            lb2,
                            duration,
                            None,
                            next_level,
                            gain * side,
                            scratch_slice,
                            fill >> blocks,
                        );
                        cm1 | (cm2 << cm_shift)
                    } else {
                        let mut cm_acc = self.pvq_decode_band(
                            rc,
                            band,
                            y_part,
                            None,
                            sbits,
                            blocks,
                            lb2,
                            duration,
                            None,
                            next_level,
                            gain * side,
                            scratch_slice,
                            fill >> blocks,
                        );
                        cm_acc <<= cm_shift;
                        rebalance = sbits - (rebalance - self.remaining2);
                        if rebalance > (3 << 3) && itheta != 16384 {
                            mbits += rebalance - (3 << 3);
                        }
                        cm_acc
                            | self.pvq_decode_band(
                                rc,
                                band,
                                x_part,
                                None,
                                mbits,
                                blocks,
                                lb1,
                                duration,
                                lbo_stereo,
                                next_level,
                                if stereo { 1.0 } else { gain * mid },
                                scratch_slice,
                                fill,
                            )
                    }
                };

                if split_in_place {
                    let (xh, yh) = x.split_at_mut(n);
                    cm = sub_x_y(xh, yh, None);
                } else {
                    let yv = y.as_deref_mut().unwrap();
                    cm = sub_x_y(x, yv, lowband_out.as_deref_mut());
                }
            }
        } else {
            // Leaf PVQ unquantization or folding/noise fill
            let mut q = celt_bits2pulses(cache, b);
            let mut curr_bits = celt_pulses2bits(cache, q);
            self.remaining2 -= curr_bits;
            while self.remaining2 < 0 && q > 0 {
                self.remaining2 += curr_bits;
                q -= 1;
                curr_bits = celt_pulses2bits(cache, q);
                self.remaining2 -= curr_bits;
            }

            if q != 0 {
                let k = if q < 8 {
                    q
                } else {
                    (8 + (q & 7)) << ((q >> 3) - 1)
                };
                let idx = rc.dec_uint(celt_pvq_v(n, k));
                if k == 1 {
                    // O(1) single-pulse PVQ fast path (zero cwrsi loop, zero sqrt, zero qcoeff pass).
                    let (pos, sign) = if (idx as usize) < n {
                        (idx as usize, gain)
                    } else {
                        (2 * n - 1 - idx as usize, -gain)
                    };
                    x[..n].fill(0.0);
                    x[pos] = sign;
                    celt_exp_rotation(x, blocks, 1, self.spread);
                    cm = if blocks <= 1 {
                        1
                    } else {
                        1u32 << (pos / (n / blocks))
                    };
                } else if k == 2 {
                    // Zero-table, zero-sqrt two-pulse PVQ fast path (at most 2 non-zero bins).
                    cm = celt_pvq_k2(&mut x[..n], idx, gain, blocks);
                    celt_exp_rotation(x, blocks, 2, self.spread);
                } else {
                    let (norm, nz_end) = celt_cwrsi(n, k, idx, &mut self.qcoeff[..n]);
                    let g = gain / (norm as f32).sqrt();
                    for (dst, &q) in x[..nz_end].iter_mut().zip(self.qcoeff[..nz_end].iter()) {
                        *dst = g * q as f32;
                    }
                    if nz_end < n {
                        x[nz_end..n].fill(0.0);
                    }
                    celt_exp_rotation(x, blocks, k, self.spread);
                    cm = celt_extract_collapse_mask(&self.qcoeff[..n], blocks);
                }
            } else {
                let cm_mask = (1u32 << blocks) - 1;
                fill &= cm_mask;
                if fill != 0 {
                    if let Some(lb) = eff_lb {
                        for (dst, &src) in x[..n].iter_mut().zip(lb[..n].iter()) {
                            let dither = if (self.rng() & 0x8000) != 0 {
                                1.0 / 256.0
                            } else {
                                -1.0 / 256.0
                            };
                            *dst = src + dither;
                        }
                        cm = fill;
                    } else {
                        for slot in x[..n].iter_mut() {
                            *slot = ((self.rng() as i32) >> 20) as f32;
                        }
                        cm = cm_mask;
                    }
                    celt_renormalize_vector(&mut x[..n], gain);
                } else {
                    x[..n].fill(0.0);
                }
            }
        }

        if stereo {
            let yv = y.unwrap();
            if n > 2 {
                celt_stereo_merge(x, yv, mid);
            }
            if inv {
                for s in yv[..n].iter_mut() {
                    *s = -*s;
                }
            }
        } else if level == 0 {
            if b0 > 1 {
                celt_interleave_hadamard(
                    &mut self.hadamard_tmp,
                    x,
                    n_b >> recombine,
                    b0 << recombine,
                    longblocks,
                );
            }
            let mut nb = n_b0;
            let mut bl = b0;
            for _ in 0..time_divide {
                bl >>= 1;
                nb <<= 1;
                cm |= cm >> bl;
                celt_haar1(x, nb, bl);
            }
            for k in 0..recombine {
                cm = CELT_BIT_DEINTERLEAVE[(cm & 0xFF) as usize] as u32;
                celt_haar1(x, n0 >> k, 1 << k);
            }
            bl <<= recombine;
            if let Some(lbo) = lowband_out {
                let s = (n0 as f32).sqrt();
                for i in 0..n0 {
                    lbo[i] = s * x[i];
                }
            }
            cm &= (1u32 << bl) - 1;
        }
        cm
    }
}

impl CeltDecoder {
    fn process_anticollapse(&mut self, ch: usize) {
        let size = self.size;
        let channels = self.channels;
        for i in self.start_band..self.end_band {
            let range = CELT_FREQ_RANGE[i] as usize;
            let depth = (1 + self.pulses[i]) / ((range << size) as i32);
            let thresh = exp2_f32_fast(-1.0 - 0.125 * depth as f32);
            let sqrt_1 = 1.0 / ((range << size) as f32).sqrt();
            let band_off = (CELT_FREQ_BANDS[i] as usize) << size;

            let mut p0 = self.block[ch].prev_energy[0][i];
            let mut p1 = self.block[ch].prev_energy[1][i];
            if channels == 1 {
                p0 = p0.max(self.block[1].prev_energy[0][i]);
                p1 = p1.max(self.block[1].prev_energy[1][i]);
            }
            let ediff = (self.block[ch].energy[i] - p0.min(p1)).max(0.0);
            let mut r = exp2_f32_fast(1.0 - ediff);
            if size == 3 {
                r *= std::f32::consts::SQRT_2;
            }
            r = thresh.min(r) * sqrt_1;
            let mask = self.block[ch].collapse_masks[i];
            let mut renorm = false;
            for k in 0..(1usize << size) {
                if (mask & (1 << k)) == 0 {
                    for j in 0..range {
                        let sign = if (self.pvq.rng() & 0x8000) != 0 {
                            r
                        } else {
                            -r
                        };
                        self.block[ch].coeffs[band_off + (j << size) + k] = sign;
                    }
                    renorm = true;
                }
            }
            if renorm {
                celt_renormalize_vector(
                    &mut self.block[ch].coeffs[band_off..band_off + (range << size)],
                    1.0,
                );
            }
        }
    }

    fn denormalize(&mut self, ch: usize) {
        let size = self.size;
        for i in self.start_band..self.end_band {
            let off = (CELT_FREQ_BANDS[i] as usize) << size;
            let len = (CELT_FREQ_RANGE[i] as usize) << size;
            let log_norm = (self.block[ch].energy[i] + CELT_MEAN_ENERGY[i]).min(32.0);
            let norm = exp2_f32_fast(log_norm);
            for s in &mut self.block[ch].coeffs[off..off + len] {
                *s *= norm;
            }
        }
    }
}

#[inline]
fn celt_renormalize_vector(x: &mut [f32], gain: f32) {
    let mut g = 1e-15f32;
    for &v in x.iter() {
        g += v * v;
    }
    let s = gain / g.sqrt();
    for v in x.iter_mut() {
        *v *= s;
    }
}

#[inline]
fn celt_compute_qn(n: i32, b: i32, offset: i32, pulse_cap: i32, stereo: bool) -> i32 {
    let mut n2 = 2 * n - 1;
    if stereo && n == 2 {
        n2 -= 1;
    }
    let lim = b - pulse_cap - (4 << 3);
    if lim < 4 {
        return 1;
    }
    let num = b + n2 * offset;
    if num < 4 * n2 {
        return 1;
    }
    let qb = if num >= (8 << 3) * n2 {
        lim.min(8 << 3)
    } else {
        lim.min(num / n2).min(8 << 3)
    };
    (((CELT_QN_EXP2[(qb & 7) as usize] as i32) >> (14 - (qb >> 3))) + 1) >> 1 << 1
}

/// Exact zero-table, zero-sqrt `k == 2` PVQ unquantizer writing normalized pulses into `x`
/// and returning the collapse mask directly.
#[inline]
fn celt_pvq_k2(x: &mut [f32], mut rem_i: u32, gain: f32, blocks: usize) -> u32 {
    let n = x.len();
    x.fill(0.0);
    let mut pos = 0usize;
    let mut rem_n = n;
    while rem_n > 2 {
        let p = (2 * rem_n - 1) as u32;
        let q = (2 * rem_n * (rem_n - 1) + 1) as u32;
        if rem_i >= p && rem_i < q {
            rem_i -= p;
            pos += 1;
            rem_n -= 1;
        } else {
            break;
        }
    }
    let block_n0 = if blocks <= 1 { 0 } else { n / blocks };
    let cm_bit = |idx: usize| -> u32 {
        if blocks <= 1 {
            1
        } else {
            1u32 << (idx / block_n0)
        }
    };
    let g2 = gain * FRAC_1_SQRT_2;
    if rem_n == 2 {
        return match rem_i {
            0 => {
                x[pos] = gain;
                cm_bit(pos)
            }
            1 => {
                x[pos] = g2;
                x[pos + 1] = g2;
                cm_bit(pos) | cm_bit(pos + 1)
            }
            2 => {
                x[pos] = g2;
                x[pos + 1] = -g2;
                cm_bit(pos) | cm_bit(pos + 1)
            }
            3 => {
                x[pos + 1] = gain;
                cm_bit(pos + 1)
            }
            4 => {
                x[pos + 1] = -gain;
                cm_bit(pos + 1)
            }
            5 => {
                x[pos] = -gain;
                cm_bit(pos)
            }
            6 => {
                x[pos] = -g2;
                x[pos + 1] = g2;
                cm_bit(pos) | cm_bit(pos + 1)
            }
            _ => {
                x[pos] = -g2;
                x[pos + 1] = -g2;
                cm_bit(pos) | cm_bit(pos + 1)
            }
        };
    }
    let p = (2 * rem_n - 1) as u32;
    let (s1, sub_i) = if rem_i < p {
        (1.0f32, rem_i)
    } else {
        (-1.0f32, rem_i - (2 * rem_n * (rem_n - 1) + 1) as u32)
    };
    if sub_i == 0 {
        x[pos] = s1 * gain;
        cm_bit(pos)
    } else {
        let i1 = (sub_i - 1) as usize;
        let rem1 = rem_n - 1;
        let (off2, s2) = if i1 < rem1 {
            (i1, g2)
        } else {
            (2 * rem1 - 1 - i1, -g2)
        };
        let pos2 = pos + 1 + off2;
        x[pos] = s1 * g2;
        x[pos2] = s2;
        cm_bit(pos) | cm_bit(pos2)
    }
}

fn celt_cwrsi(mut n: usize, mut k: usize, mut i: u32, y: &mut [i32]) -> (u32, usize) {
    let total_n = n;
    let mut norm = 0u32;
    let mut pos = 0usize;
    while n > 3 {
        if k == 0 {
            y[pos..pos + n].fill(0);
            return (norm, pos);
        }
        if k >= n {
            let row_off = CELT_PVQ_U_ROW_OFFSET[n];
            let p = CELT_PVQ_U[row_off + k + 1];
            let s: i32 = if i >= p { -1 } else { 0 };
            if s != 0 {
                i -= p;
            }
            let k0 = k;
            let q = CELT_PVQ_U[row_off + n];
            let p_found = if q > i {
                k = n;
                loop {
                    k -= 1;
                    let pv = celt_pvq_u(k, n);
                    if pv <= i {
                        break pv;
                    }
                }
            } else {
                let row = &CELT_PVQ_U[row_off + n..=row_off + k];
                let last = row.len() - 1;
                let idx = if row[last] <= i {
                    last
                } else if last >= 1 && row[last - 1] <= i {
                    last - 1
                } else if last >= 2 && row[last - 2] <= i {
                    last - 2
                } else if last >= 3 && row[last - 3] <= i {
                    last - 3
                } else if last > 16 {
                    row[..last - 3]
                        .partition_point(|&pv| pv <= i)
                        .saturating_sub(1)
                } else {
                    let mut idx = last - 4;
                    while row[idx] > i {
                        idx -= 1;
                    }
                    idx
                };
                k = n + idx;
                row[idx]
            };
            i -= p_found;
            let val = ((k0 - k) as i32 + s) ^ s;
            norm = norm.wrapping_add((val * val) as u32);
            y[pos] = val;
            pos += 1;
        } else {
            let mut rk = CELT_PVQ_U_ROW_OFFSET[k];
            let mut rk1 = CELT_PVQ_U_ROW_OFFSET[k + 1];
            let mut row_k = &CELT_PVQ_U[rk..rk + n + 1];
            let mut row_k1 = &CELT_PVQ_U[rk1..rk1 + n + 1];
            loop {
                let p = row_k[n];
                let q = row_k1[n];
                if p <= i && i < q {
                    i -= p;
                    y[pos] = 0;
                    pos += 1;
                    n -= 1;
                    if n <= 3 || k >= n {
                        break;
                    }
                } else {
                    let s: i32 = if i >= q { -1 } else { 0 };
                    if s != 0 {
                        i -= q;
                    }
                    let k0 = k;
                    let p_found = loop {
                        k -= 1;
                        let pv = CELT_PVQ_U[CELT_PVQ_U_ROW_OFFSET[k] + n];
                        if pv <= i {
                            break pv;
                        }
                    };
                    i -= p_found;
                    let val = ((k0 - k) as i32 + s) ^ s;
                    norm = norm.wrapping_add((val * val) as u32);
                    y[pos] = val;
                    pos += 1;
                    n -= 1;
                    if k == 0 {
                        y[pos..pos + n].fill(0);
                        return (norm, pos);
                    }
                    if n <= 3 || k >= n {
                        break;
                    }
                    rk = CELT_PVQ_U_ROW_OFFSET[k];
                    rk1 = CELT_PVQ_U_ROW_OFFSET[k + 1];
                    row_k = &CELT_PVQ_U[rk..rk + n + 1];
                    row_k1 = &CELT_PVQ_U[rk1..rk1 + n + 1];
                }
            }
            continue;
        }
        n -= 1;
    }

    // Closed-form N == 3: U(3, m) = 2*m*(m - 1) + 1 (hardware `sqrtsd` / WASM `f64.sqrt`).
    if n == 3 {
        if k == 0 {
            y[pos..pos + 3].fill(0);
            return (norm, pos);
        }
        let p = (2 * k * (k + 1) + 1) as u32;
        let s: i32 = if i >= p { -1 } else { 0 };
        if s != 0 {
            i -= p;
        }
        let k0 = k;
        if i == 0 {
            k = 0;
        } else {
            let root = ((2u64 * i as u64 - 1) as f64).sqrt() as usize;
            k = (root + 1) >> 1;
            i -= (2 * k * (k - 1) + 1) as u32;
        }
        let val = ((k0 - k) as i32 + s) ^ s;
        norm = norm.wrapping_add((val * val) as u32);
        y[pos] = val;
        pos += 1;
    }

    // N == 2
    let p = (2 * k + 1) as u32;
    let s: i32 = if i >= p { -1 } else { 0 };
    if s != 0 {
        i -= p;
    }
    let k0 = k;
    k = i.div_ceil(2) as usize;
    if k != 0 {
        i -= (2 * k - 1) as u32;
    }
    let val = ((k0 - k) as i32 + s) ^ s;
    norm = norm.wrapping_add((val * val) as u32);
    y[pos] = val;
    pos += 1;

    // N == 1
    let s = -(i as i32);
    let val = (k as i32 + s) ^ s;
    norm = norm.wrapping_add((val * val) as u32);
    y[pos] = val;
    (norm, total_n)
}

#[inline(always)]
fn deemph_step4(src: &[f32; 4], dst: &mut [f32; 4], c: f32) -> f32 {
    const A1: f32 = CELT_EMPH_COEFF;
    const A2: f32 = A1 * A1;
    const A3: f32 = A2 * A1;
    const A4: f32 = A2 * A2;
    let [x0, x1, x2, x3] = *src;
    let t1 = x1 + A1 * x0;
    let t2 = x2 + A1 * x1;
    let t3 = x3 + A1 * x2;
    let p2 = t2 + A2 * x0;
    let p3 = t3 + A2 * t1;
    dst[0] = x0 + A1 * c;
    dst[1] = t1 + A2 * c;
    dst[2] = p2 + A3 * c;
    let next = p3 + A4 * c;
    dst[3] = next;
    next
}

#[inline(always)]
fn split_norm_lowband<'a>(
    norm_buf: &'a mut [f32],
    out_off: usize,
    lb_idx: Option<usize>,
    band_size: usize,
    lb_tmp: &'a mut [f32],
) -> (Option<&'a [f32]>, &'a mut [f32]) {
    let (nb_pre, nb_post) = norm_buf.split_at_mut(out_off);
    let lb = lb_idx.map(|o| {
        if o + band_size <= out_off {
            &nb_pre[o..o + band_size]
        } else {
            let pre_len = out_off - o;
            lb_tmp[..pre_len].copy_from_slice(&nb_pre[o..out_off]);
            lb_tmp[pre_len..band_size].copy_from_slice(&nb_post[..band_size - pre_len]);
            &lb_tmp[..band_size]
        }
    });
    (lb, &mut nb_post[..band_size])
}

#[inline(always)]
fn rotate_chunk(slice: &mut [f32], stride: usize, chunk: usize, c: f32, s: f32) {
    let (lo, hi) = slice.split_at_mut(stride);
    let a = &mut lo[..chunk];
    let b = &mut hi[..chunk];
    for k in 0..chunk {
        let x1 = a[k];
        let x2 = b[k];
        b[k] = c * x2 + s * x1;
        a[k] = c * x1 - s * x2;
    }
}

fn celt_exp_rotation_impl(x: &mut [f32], stride: usize, c: f32, s: f32) {
    let len = x.len();
    if stride == 1 {
        if len < 2 {
            return;
        }
        // 2-step lookahead cuts the 1st-order Givens rotation IIR critical path in half!
        let cc = c * c;
        let cs = c * s;
        let ss = s * s;
        let mut prev = x[0];
        let mut i = 0usize;
        while i + 2 < len {
            let x1 = x[i + 1];
            let x2 = x[i + 2];
            x[i] = c * prev - s * x1;
            x[i + 1] = (cc * x1 - s * x2) + cs * prev;
            prev = (c * x2 + cs * x1) + ss * prev;
            i += 2;
        }
        while i + 1 < len {
            let next = x[i + 1];
            x[i] = c * prev - s * next;
            prev = c * next + s * prev;
            i += 1;
        }
        x[len - 1] = prev;
        if len >= 3 {
            let mut prev = x[len - 2];
            let mut i = len - 2;
            while i >= 2 {
                let lo1 = x[i - 1];
                let lo2 = x[i - 2];
                x[i] = c * prev + s * lo1;
                x[i - 1] = (cc * lo1 + s * lo2) - cs * prev;
                prev = (c * lo2 - cs * lo1) + ss * prev;
                i -= 2;
            }
            while i >= 1 {
                let lo = x[i - 1];
                x[i] = c * prev + s * lo;
                prev = c * lo - s * prev;
                i -= 1;
            }
            x[0] = prev;
        }
        return;
    }
    if stride >= 4 {
        // Non-overlapping chunks of `stride` prove disjointness so LLVM auto-vectorizes!
        let limit = len - stride;
        let mut i = 0usize;
        while i < limit {
            let chunk = (limit - i).min(stride);
            rotate_chunk(&mut x[i..i + stride + chunk], stride, chunk, c, s);
            i += chunk;
        }
        let mut end = len.saturating_sub(2 * stride);
        while end > 0 {
            let chunk = end.min(stride);
            let start = end - chunk;
            rotate_chunk(&mut x[start..start + stride + chunk], stride, chunk, c, s);
            end = start;
        }
        return;
    }
    for i in 0..len - stride {
        let x1 = x[i];
        let x2 = x[i + stride];
        x[i + stride] = c * x2 + s * x1;
        x[i] = c * x1 - s * x2;
    }
    for i in (0..len.saturating_sub(2 * stride)).rev() {
        let x1 = x[i];
        let x2 = x[i + stride];
        x[i + stride] = c * x2 + s * x1;
        x[i] = c * x1 - s * x2;
    }
}

fn celt_exp_rotation(x: &mut [f32], stride: usize, k: usize, spread: usize) {
    let len = x.len();
    if 2 * k >= len || spread == 0 {
        return;
    }
    let gain = len as f32 / (len + (20 - 5 * spread) * k) as f32;
    let theta = std::f32::consts::FRAC_PI_4 * gain * gain;
    let (s, c) = sincos_small_f32(theta);

    let mut stride2 = 0usize;
    if len >= (stride << 3) {
        stride2 = 1;
        while (stride2 * stride2 + stride2) * stride + (stride >> 2) < len {
            stride2 += 1;
        }
    }
    let sub_len = len >> stride.trailing_zeros();
    for i in 0..stride {
        let part = &mut x[i * sub_len..(i + 1) * sub_len];
        if stride2 != 0 {
            celt_exp_rotation_impl(part, stride2, s, c);
        }
        celt_exp_rotation_impl(part, 1, c, s);
    }
}

#[inline]
fn celt_extract_collapse_mask(iy: &[i32], blocks: usize) -> u32 {
    if blocks <= 1 {
        return 1;
    }
    let n0 = iy.len() / blocks;
    let mut cm = 0u32;
    for i in 0..blocks {
        for j in 0..n0 {
            if iy[i * n0 + j] != 0 {
                cm |= 1 << i;
                break;
            }
        }
    }
    cm
}

fn celt_stereo_merge(x: &mut [f32], y: &mut [f32], mid: f32) {
    let n = x.len();
    let mut xp = 0.0f32;
    let mut side = 0.0f32;
    for i in 0..n {
        xp += x[i] * y[i];
        side += y[i] * y[i];
    }
    xp *= mid;
    let e0 = mid * mid + side - 2.0 * xp;
    let e1 = mid * mid + side + 2.0 * xp;
    if e0 < 6e-4 || e1 < 6e-4 {
        y.copy_from_slice(x);
        return;
    }
    let g0 = 1.0 / e0.sqrt();
    let g1 = 1.0 / e1.sqrt();
    for i in 0..n {
        let v0 = mid * x[i];
        let v1 = y[i];
        x[i] = g0 * (v0 - v1);
        y[i] = g1 * (v0 + v1);
    }
}

fn celt_haar1(x: &mut [f32], n0: usize, stride: usize) {
    let half = n0 >> 1;
    for i in 0..stride {
        for j in 0..half {
            let a = stride * (2 * j) + i;
            let b = stride * (2 * j + 1) + i;
            let x0 = x[a];
            let x1 = x[b];
            x[a] = (x0 + x1) * FRAC_1_SQRT_2;
            x[b] = (x0 - x1) * FRAC_1_SQRT_2;
        }
    }
}

fn celt_interleave_hadamard(
    tmp: &mut [f32],
    x: &mut [f32],
    n0: usize,
    stride: usize,
    hadamard: bool,
) {
    let n = n0 * stride;
    let ord = &CELT_HADAMARD_ORDER[if hadamard { stride - 2 } else { 30 }..];
    for i in 0..stride {
        let oi = ord[i] as usize;
        for j in 0..n0 {
            tmp[j * stride + i] = x[oi * n0 + j];
        }
    }
    x[..n].copy_from_slice(&tmp[..n]);
}

fn celt_deinterleave_hadamard(
    tmp: &mut [f32],
    x: &mut [f32],
    n0: usize,
    stride: usize,
    hadamard: bool,
) {
    let n = n0 * stride;
    let ord = &CELT_HADAMARD_ORDER[if hadamard { stride - 2 } else { 30 }..];
    for i in 0..stride {
        let oi = ord[i] as usize;
        for j in 0..n0 {
            tmp[oi * n0 + j] = x[j * stride + i];
        }
    }
    x[..n].copy_from_slice(&tmp[..n]);
}

fn celt_postfilter_apply_transition(block: &mut CeltBlock, base: usize) {
    if block.pf_gains[0] == 0.0 && block.pf_gains_old[0] == 0.0 {
        return;
    }
    let t0 = block.pf_period_old;
    let t1 = block.pf_period;
    let [g00, g01, g02] = block.pf_gains_old;
    let [g10, g11, g12] = block.pf_gains;
    let b = &mut block.buf;

    let mut x1 = b[base - t1 + 1];
    let mut x2 = b[base - t1];
    let mut x3 = b[base - t1 - 1];
    let mut x4 = b[base - t1 - 2];

    for i in 0..CELT_OVERLAP {
        let w = CELT_WINDOW2[i];
        let x0 = b[base + i - t1 + 2];
        let old_term = (1.0 - w)
            * (g00 * b[base + i - t0]
                + g01 * (b[base + i - t0 - 1] + b[base + i - t0 + 1])
                + g02 * (b[base + i - t0 - 2] + b[base + i - t0 + 2]));
        let new_term = w * (g10 * x2 + g11 * (x1 + x3) + g12 * (x0 + x4));
        b[base + i] += old_term + new_term;
        x4 = x3;
        x3 = x2;
        x2 = x1;
        x1 = x0;
    }
}

fn celt_postfilter(block: &mut CeltBlock, len: usize) {
    celt_postfilter_apply_transition(block, 1024);

    block.pf_period_old = block.pf_period;
    block.pf_gains_old = block.pf_gains;
    block.pf_period = block.pf_period_new;
    block.pf_gains = block.pf_gains_new;

    if len > CELT_OVERLAP {
        celt_postfilter_apply_transition(block, 1024 + CELT_OVERLAP);
        let filter_len = len.saturating_sub(2 * CELT_OVERLAP);
        if block.pf_gains[0] > f32::EPSILON && filter_len > 0 {
            let base = 1024 + 2 * CELT_OVERLAP;
            let p = block.pf_period;
            debug_assert!(p >= CELT_POSTFILTER_MINPERIOD);
            let [g0, g1, g2] = block.pf_gains;
            let b = &mut block.buf;
            // `p >= 15` in CELT: splitting at `dst_off` proves non-aliasing for `chunk <= p - 2`
            // so the 5-tap symmetric FIR auto-vectorizes cleanly.
            let max_chunk = p - 2;
            let mut done = 0usize;
            while done < filter_len {
                let chunk = (filter_len - done).min(max_chunk);
                let dst_off = base + done;
                let src_off = dst_off - p - 2;
                let (hist_part, cur_part) = b.split_at_mut(dst_off);
                let src = &hist_part[src_off..src_off + chunk + 4];
                let dst = &mut cur_part[..chunk];
                for i in 0..chunk {
                    dst[i] += g0 * src[i + 2]
                        + g1 * (src[i + 1] + src[i + 3])
                        + g2 * (src[i] + src[i + 4]);
                }
                done += chunk;
            }
        }
        block.pf_period_old = block.pf_period;
        block.pf_gains_old = block.pf_gains;
    }

    // Shift history + remaining 120-sample right overlap left by `len`.
    block.buf.copy_within(len..len + 1024 + CELT_OVERLAP, 0);
}
