// SPDX-License-Identifier: LGPL-3.0-or-later

//! RFC 6716 Section 4.2 Opus SILK Decoder (NB 8k / MB 12k / WB 16k, mono & stereo MS).

use crate::codec::opus::range::{RangeDecoder, opus_ilog};
use crate::codec::opus::tables::*;
use crate::container::{Error, Result};

const SILK_HISTORY: usize = 322;
const LTP_ORDER: usize = 5;
const SILK_MAX_LAG: usize = 288 + LTP_ORDER / 2;

#[inline(always)]
fn round_mull(a: i32, b: i32, shift: u32) -> i32 {
    ((((a as i64 * b as i64) >> (shift - 1)) + 1) >> 1) as i32
}

#[inline(always)]
fn mulh(a: i32, b: i32) -> i32 {
    ((a as i64 * b as i64) >> 32) as i32
}

#[inline(always)]
fn mull(a: i32, b: i32, shift: u32) -> i32 {
    ((a as i64 * b as i64) >> shift) as i32
}

struct SilkFrame {
    coded: bool,
    log_gain: i32,
    nlsf: [i16; 16],
    lpc: [f32; 16],
    output: [f32; 2 * SILK_HISTORY],
    lpc_history: [f32; 2 * SILK_HISTORY],
    primarylag: i32,
    prev_voiced: bool,
}

impl SilkFrame {
    fn new() -> Self {
        Self {
            coded: false,
            log_gain: 0,
            nlsf: [0; 16],
            lpc: [0.0; 16],
            output: [0.0; 2 * SILK_HISTORY],
            lpc_history: [0.0; 2 * SILK_HISTORY],
            primarylag: 0,
            prev_voiced: false,
        }
    }

    fn flush(&mut self) {
        if !self.coded {
            return;
        }
        self.output.fill(0.0);
        self.lpc_history.fill(0.0);
        self.lpc.fill(0.0);
        self.nlsf.fill(0);
        self.log_gain = 0;
        self.primarylag = 0;
        self.prev_voiced = false;
        self.coded = false;
    }
}

pub struct SilkDecoder {
    output_channels: usize,
    midonly: bool,
    subframes: usize,
    sflength: usize,
    flength: usize,
    nlsf_interp_factor: usize,
    bandwidth: usize, // 0=NB, 1=MB, 2=WB
    wb: bool,
    frame: [SilkFrame; 2],
    prev_stereo_weights: [f32; 2],
    stereo_weights: [f32; 2],
    prev_coded_channels: usize,
}

impl SilkDecoder {
    pub fn new(output_channels: usize) -> Self {
        Self {
            output_channels,
            midonly: false,
            subframes: 4,
            sflength: 80,
            flength: 320,
            nlsf_interp_factor: 4,
            bandwidth: 2,
            wb: true,
            frame: [SilkFrame::new(), SilkFrame::new()],
            prev_stereo_weights: [0.0; 2],
            stereo_weights: [0.0; 2],
            prev_coded_channels: 0,
        }
    }

    pub fn flush(&mut self) {
        self.frame[0].flush();
        self.frame[1].flush();
        self.prev_stereo_weights = [0.0; 2];
    }

    pub fn decode_superframe(
        &mut self,
        rc: &mut RangeDecoder<'_>,
        out_l: &mut [f32],
        mut out_r: Option<&mut [f32]>,
        bandwidth: usize,
        coded_channels: usize,
        duration_ms: usize,
    ) -> Result<usize> {
        if bandwidth > 2 || coded_channels > 2 || duration_ms > 60 {
            return Err(Error::InvalidData("invalid SILK parameters".into()));
        }
        let nb_frames = 1 + usize::from(duration_ms > 20) + usize::from(duration_ms > 40);
        self.subframes = duration_ms / nb_frames / 5;
        self.sflength = 20 * (bandwidth + 2);
        self.flength = self.sflength * self.subframes;
        self.bandwidth = bandwidth;
        self.wb = bandwidth == 2;

        if coded_channels > self.prev_coded_channels {
            self.frame[1].flush();
        }
        self.prev_coded_channels = coded_channels;

        let mut active = [[0u32; 6]; 2];
        let mut redundancy = [0u32; 2];

        for i in 0..coded_channels {
            for slot in active[i].iter_mut().take(nb_frames) {
                *slot = rc.dec_log(1);
            }
            redundancy[i] = rc.dec_log(1);
        }
        for red in redundancy.iter_mut().take(coded_channels) {
            if *red != 0 && duration_ms > 20 {
                let model = if duration_ms == 40 {
                    SILK_MODEL_LBRR_FLAGS_40
                } else {
                    SILK_MODEL_LBRR_FLAGS_60
                };
                *red = rc.dec_cdf(model) as u32;
            }
        }

        // Decode & discard LBRR frames (advancing range coder state).
        for i in 0..nb_frames {
            for j in 0..coded_channels {
                if (redundancy[j] & (1 << i)) != 0 {
                    let active1 = !(j == 0 && (redundancy[1] & (1 << i)) == 0);
                    self.decode_frame(rc, i, j, coded_channels, true, active1, true);
                }
            }
            self.midonly = false;
        }

        // Decode primary SILK frames.
        for i in 0..nb_frames {
            for j in 0..coded_channels {
                if self.midonly {
                    break;
                }
                let active1 = coded_channels > 1 && active[1][i] != 0;
                self.decode_frame(rc, i, j, coded_channels, active[j][i] != 0, active1, false);
            }
            if self.midonly && self.frame[1].coded {
                self.frame[1].flush();
            }

            let off = i * self.flength;
            if coded_channels == 1 || self.output_channels == 1 {
                let src = &self.frame[0].output[SILK_HISTORY - self.flength - 2..SILK_HISTORY - 2];
                out_l[off..off + self.flength].copy_from_slice(src);
                if let Some(r) = out_r.as_deref_mut() {
                    r[off..off + self.flength].copy_from_slice(src);
                }
            } else {
                let r = out_r.as_deref_mut().unwrap();
                self.unmix_ms(
                    &mut out_l[off..off + self.flength],
                    &mut r[off..off + self.flength],
                );
            }
            self.midonly = false;
        }

        Ok(nb_frames * self.flength)
    }

    #[allow(clippy::too_many_arguments)]
    fn decode_frame(
        &mut self,
        rc: &mut RangeDecoder<'_>,
        frame_num: usize,
        channel: usize,
        coded_channels: usize,
        active: bool,
        active1: bool,
        redundant: bool,
    ) {
        if coded_channels == 2 && channel == 0 {
            let n = rc.dec_cdf(SILK_MODEL_STEREO_S1);
            let wi0 = rc.dec_cdf(SILK_MODEL_STEREO_S2) + 3 * (n / 5);
            let ws0 = rc.dec_cdf(SILK_MODEL_STEREO_S3) as i32;
            let wi1 = rc.dec_cdf(SILK_MODEL_STEREO_S2) + 3 * (n % 5);
            let ws1 = rc.dec_cdf(SILK_MODEL_STEREO_S3) as i32;

            let mut w = [0i32; 2];
            for (idx, &(wi, ws)) in [(wi0, ws0), (wi1, ws1)].iter().enumerate() {
                let base = SILK_STEREO_WEIGHTS[wi] as i32;
                let diff = SILK_STEREO_WEIGHTS[wi + 1] as i32 - base;
                w[idx] = base + ((diff * 6554) >> 16) * (ws * 2 + 1);
            }
            self.stereo_weights[0] = (w[0] - w[1]) as f32 / 8192.0;
            self.stereo_weights[1] = w[1] as f32 / 8192.0;
            self.midonly = !active1 && rc.dec_cdf(SILK_MODEL_MID_ONLY) != 0;
        }

        let (qoffset_high, voiced) = if !active {
            (rc.dec_cdf(SILK_MODEL_FRAME_TYPE_INACTIVE), false)
        } else {
            let t = rc.dec_cdf(SILK_MODEL_FRAME_TYPE_ACTIVE);
            (t & 1, (t >> 1) != 0)
        };

        let mut sf_gain = [0.0f32; 4];
        let mut sf_pitchlag = [0usize; 4];
        let mut sf_ltptaps = [[0.0f32; 5]; 4];

        for (i, gain_slot) in sf_gain.iter_mut().enumerate().take(self.subframes) {
            let mut log_gain = if i == 0 && (frame_num == 0 || !self.frame[channel].coded) {
                let x = rc
                    .dec_cdf(&SILK_MODEL_GAIN_HIGHBITS[usize::from(active) + usize::from(voiced)])
                    as i32;
                let mut lg = (x << 3) | (rc.dec_cdf(SILK_MODEL_GAIN_LOWBITS) as i32);
                if self.frame[channel].coded {
                    lg = lg.max(self.frame[channel].log_gain - 16);
                }
                lg
            } else {
                let delta = rc.dec_cdf(SILK_MODEL_GAIN_DELTA) as i32;
                ((delta << 1) - 16)
                    .max(self.frame[channel].log_gain + delta - 4)
                    .clamp(0, 63)
            };
            self.frame[channel].log_gain = log_gain;

            log_gain = ((log_gain as i64 * 0x1D_1C71) >> 16) as i32 + 2090;
            let ipart = (log_gain >> 7) as u32;
            let fpart = log_gain & 127;
            let lingain = (1i32 << ipart)
                + (((-174 * fpart * (128 - fpart)) >> 16) + fpart) * ((1i32 << ipart) >> 7);
            *gain_slot = lingain as f32 / 65536.0;
        }

        let mut lpc_leadin = [0.0f32; 16];
        let mut lpc_body = [0.0f32; 16];
        let (order, has_lpc_leadin) =
            self.decode_lpc(channel, rc, &mut lpc_leadin, &mut lpc_body, voiced);

        if voiced {
            let mut lag_abs = frame_num == 0 || !self.frame[channel].prev_voiced;
            let mut primarylag = 0i32;
            if !lag_abs {
                let delta = rc.dec_cdf(SILK_MODEL_PITCH_DELTA) as i32;
                if delta != 0 {
                    primarylag = self.frame[channel].primarylag + delta - 9;
                } else {
                    lag_abs = true;
                }
            }
            if lag_abs {
                let highbits = rc.dec_cdf(SILK_MODEL_PITCH_HIGHBITS) as i32;
                let low_model: &[u16] = match self.bandwidth {
                    0 => SILK_MODEL_LCG_SEED,
                    1 => SILK_MODEL_PITCH_LOWBITS_MB,
                    _ => SILK_MODEL_GAIN_LOWBITS,
                };
                let lowbits = rc.dec_cdf(low_model) as i32;
                primarylag = SILK_PITCH_MIN_LAG[self.bandwidth] as i32
                    + highbits * SILK_PITCH_SCALE[self.bandwidth] as i32
                    + lowbits;
            }
            self.frame[channel].primarylag = primarylag;

            let offsets: &[i8] = if self.subframes == 2 {
                if self.bandwidth == 0 {
                    &SILK_PITCH_OFFSET_NB10MS[rc.dec_cdf(SILK_MODEL_PITCH_CONTOUR_NB10MS)]
                } else {
                    &SILK_PITCH_OFFSET_MBWB10MS[rc.dec_cdf(SILK_MODEL_PITCH_CONTOUR_MBWB10MS)]
                }
            } else if self.bandwidth == 0 {
                &SILK_PITCH_OFFSET_NB20MS[rc.dec_cdf(SILK_MODEL_PITCH_CONTOUR_NB20MS)]
            } else {
                &SILK_PITCH_OFFSET_MBWB20MS[rc.dec_cdf(SILK_MODEL_PITCH_CONTOUR_MBWB20MS)]
            };

            let min_lag = SILK_PITCH_MIN_LAG[self.bandwidth] as i32;
            let max_lag = SILK_PITCH_MAX_LAG[self.bandwidth] as i32;
            for i in 0..self.subframes {
                sf_pitchlag[i] = (primarylag + offsets[i] as i32).clamp(min_lag, max_lag) as usize;
            }

            let ltpfilter = rc.dec_cdf(SILK_MODEL_LTP_FILTER);
            for taps_out in sf_ltptaps.iter_mut().take(self.subframes) {
                let taps: &[i8; 5] = match ltpfilter {
                    0 => &SILK_LTP_FILTER0_TAPS[rc.dec_cdf(SILK_MODEL_LTP_FILTER0_SEL)],
                    1 => &SILK_LTP_FILTER1_TAPS[rc.dec_cdf(SILK_MODEL_LTP_FILTER1_SEL)],
                    _ => &SILK_LTP_FILTER2_TAPS[rc.dec_cdf(SILK_MODEL_LTP_FILTER2_SEL)],
                };
                for (dst, &t) in taps_out.iter_mut().zip(taps.iter()) {
                    *dst = t as f32 / 128.0;
                }
            }
        }

        let ltpscale = if voiced && frame_num == 0 {
            SILK_LTP_SCALE_FACTOR[rc.dec_cdf(SILK_MODEL_LTP_SCALE_INDEX)] as f32 / 16384.0
        } else {
            15565.0 / 16384.0
        };

        let mut residual = [0.0f32; SILK_MAX_LAG + SILK_HISTORY];
        self.decode_excitation(
            rc,
            &mut residual[SILK_MAX_LAG..],
            qoffset_high,
            active,
            voiced,
        );

        if self.output_channels == channel || redundant {
            return;
        }

        let frame = &mut self.frame[channel];
        for i in 0..self.subframes {
            let lpc_coeff = if i < 2 && has_lpc_leadin {
                &lpc_leadin[..order]
            } else {
                &lpc_body[..order]
            };
            let dst_base = SILK_HISTORY + i * self.sflength;
            let res_base = SILK_MAX_LAG + i * self.sflength;
            let lpc_base = SILK_HISTORY + i * self.sflength;
            let gain = sf_gain[i];

            if voiced {
                let (out_end, scale) = if i < 2 || self.nlsf_interp_factor == 4 {
                    (-(i as isize * self.sflength as isize), ltpscale)
                } else {
                    (-((i - 2) as isize * self.sflength as isize), 1.0f32)
                };
                let start_j = -(sf_pitchlag[i] as isize) - (LTP_ORDER as isize / 2);
                for j in start_j..out_end {
                    let dj = (dst_base as isize + j) as usize;
                    let hist = &frame.output[dj - order..dj];
                    let mut sum = frame.output[dj];
                    for k in 0..order {
                        sum -= lpc_coeff[k] * hist[order - 1 - k];
                    }
                    let rj = (res_base as isize + j) as usize;
                    residual[rj] = sum.clamp(-1.0, 1.0) * scale / gain;
                }
                if out_end != 0 {
                    let rescale = sf_gain[i - 1] / gain;
                    let r_start = (res_base as isize + out_end) as usize;
                    for slot in &mut residual[r_start..res_base] {
                        *slot *= rescale;
                    }
                }
                let lag = sf_pitchlag[i];
                let [t0, t1, t2, t3, t4] = sf_ltptaps[i];
                for j in 0..self.sflength {
                    let rj = res_base + j;
                    let lb = rj + LTP_ORDER / 2 - lag;
                    let mut sum = residual[rj];
                    sum += t0 * residual[lb];
                    sum += t1 * residual[lb - 1];
                    sum += t2 * residual[lb - 2];
                    sum += t3 * residual[lb - 3];
                    sum += t4 * residual[lb - 4];
                    residual[rj] = sum;
                }
            }

            // LPC synthesis (vectorizable 16-tap dot product for WB order=16).
            if order == 16 {
                let mut c_rev = [0.0f32; 16];
                for (dst, &src) in c_rev.iter_mut().zip(lpc_coeff.iter().rev()) {
                    *dst = src;
                }
                for j in 0..self.sflength {
                    let lj = lpc_base + j;
                    let hist: &[f32; 16] = frame.lpc_history[lj - 16..lj].try_into().unwrap();
                    let sum = residual[res_base + j] * gain + crate::math::dot_f32_16(hist, &c_rev);
                    frame.lpc_history[lj] = sum;
                    frame.output[dst_base + j] = sum.clamp(-1.0, 1.0);
                }
            } else {
                for j in 0..self.sflength {
                    let lj = lpc_base + j;
                    let hist = &frame.lpc_history[lj - order..lj];
                    let mut sum = residual[res_base + j] * gain;
                    for k in 0..order {
                        sum += lpc_coeff[k] * hist[order - 1 - k];
                    }
                    frame.lpc_history[lj] = sum;
                    frame.output[dst_base + j] = sum.clamp(-1.0, 1.0);
                }
            }
        }

        frame.prev_voiced = voiced;
        frame
            .lpc_history
            .copy_within(self.flength..self.flength + SILK_HISTORY, 0);
        frame
            .output
            .copy_within(self.flength..self.flength + SILK_HISTORY, 0);
        frame.coded = true;
    }

    fn decode_lpc(
        &mut self,
        channel: usize,
        rc: &mut RangeDecoder<'_>,
        lpc_leadin: &mut [f32; 16],
        lpc_body: &mut [f32; 16],
        voiced: bool,
    ) -> (usize, bool) {
        let wb = self.wb;
        let order = if wb { 16usize } else { 10usize };
        let lsf_i1 = rc.dec_cdf(&SILK_MODEL_LSF_S1[usize::from(wb)][usize::from(voiced)]);
        let mut lsf_i2 = [0i32; 16];
        for i in 0..order {
            let idx = if wb {
                SILK_LSF_S2_MODEL_SEL_WB[lsf_i1][i] as usize
            } else {
                SILK_LSF_S2_MODEL_SEL_NBMB[lsf_i1][i] as usize
            };
            let mut v = rc.dec_cdf(&SILK_MODEL_LSF_S2[idx]) as i32 - 4;
            if v == -4 {
                v -= rc.dec_cdf(SILK_MODEL_LSF_S2_EXT) as i32;
            } else if v == 4 {
                v += rc.dec_cdf(SILK_MODEL_LSF_S2_EXT) as i32;
            }
            lsf_i2[i] = v;
        }

        let mut lsf_res = [0i32; 16];
        let qstep = if wb { 9830 } else { 11796 };
        for i in (0..order).rev() {
            let mut r = lsf_i2[i] * 1024;
            if lsf_i2[i] < 0 {
                r += 102;
            } else if lsf_i2[i] > 0 {
                r -= 102;
            }
            r = (r * qstep) >> 16;
            if i + 1 < order {
                let weight = if wb {
                    SILK_LSF_PRED_WEIGHTS_WB[SILK_LSF_WEIGHT_SEL_WB[lsf_i1][i] as usize][i] as i32
                } else {
                    SILK_LSF_PRED_WEIGHTS_NBMB[SILK_LSF_WEIGHT_SEL_NBMB[lsf_i1][i] as usize][i]
                        as i32
                };
                r += (lsf_res[i + 1] * weight) >> 8;
            }
            lsf_res[i] = r;
        }

        let mut nlsf = [0i16; 16];
        for i in 0..order {
            let (cur, weight) = if wb {
                (
                    SILK_LSF_CODEBOOK_WB[lsf_i1][i] as i32,
                    SILK_MODEL_LSF_WEIGHT_WB[lsf_i1][i] as i32,
                )
            } else {
                (
                    SILK_LSF_CODEBOOK_NBMB[lsf_i1][i] as i32,
                    SILK_MODEL_LSF_WEIGHT_NBMB[lsf_i1][i] as i32,
                )
            };
            let value = cur * 128 + (lsf_res[i] * 16384) / weight;
            nlsf[i] = value.clamp(0, 32767) as i16;
        }

        let min_delta = if wb {
            SILK_LSF_MIN_SPACING_WB
        } else {
            SILK_LSF_MIN_SPACING_NBMB
        };
        silk_stabilize_lsf(&mut nlsf, order, min_delta);

        let mut has_leadin = false;
        if self.subframes == 4 {
            let mut offset = rc.dec_cdf(SILK_MODEL_LSF_INTERPOLATION_OFFSET);
            if offset != 4 && self.frame[channel].coded {
                has_leadin = true;
                if offset != 0 {
                    let mut nlsf_leadin = [0i16; 16];
                    for i in 0..order {
                        let prev = self.frame[channel].nlsf[i] as i32;
                        nlsf_leadin[i] =
                            (prev + (((nlsf[i] as i32 - prev) * offset as i32) >> 2)) as i16;
                    }
                    silk_lsf2lpc(&nlsf_leadin, lpc_leadin, order);
                } else {
                    *lpc_leadin = self.frame[channel].lpc;
                }
            } else {
                offset = 4;
            }
            self.nlsf_interp_factor = offset;
            silk_lsf2lpc(&nlsf, lpc_body, order);
        } else {
            self.nlsf_interp_factor = 4;
            silk_lsf2lpc(&nlsf, lpc_body, order);
        }

        self.frame[channel].nlsf[..order].copy_from_slice(&nlsf[..order]);
        self.frame[channel].lpc[..order].copy_from_slice(&lpc_body[..order]);
        (order, has_leadin)
    }

    fn decode_excitation(
        &self,
        rc: &mut RangeDecoder<'_>,
        out: &mut [f32],
        qoffset_high: usize,
        active: bool,
        voiced: bool,
    ) {
        let mut seed = rc.dec_cdf(SILK_MODEL_LCG_SEED) as u32;
        let shellblocks = SILK_SHELL_BLOCKS[self.bandwidth][self.subframes >> 2] as usize;
        let ratelevel = rc.dec_cdf(&SILK_MODEL_EXC_RATE[usize::from(voiced)]);

        let mut pulsecount = [0usize; 20];
        let mut lsbcount = [0usize; 20];
        let mut exc = [0i32; 320];

        for i in 0..shellblocks {
            pulsecount[i] = rc.dec_cdf(&SILK_MODEL_PULSE_COUNT[ratelevel]);
            if pulsecount[i] == 17 {
                while pulsecount[i] == 17 {
                    lsbcount[i] += 1;
                    if lsbcount[i] == 10 {
                        break;
                    }
                    pulsecount[i] = rc.dec_cdf(&SILK_MODEL_PULSE_COUNT[9]);
                }
                if lsbcount[i] == 10 {
                    pulsecount[i] = rc.dec_cdf(&SILK_MODEL_PULSE_COUNT[10]);
                }
            }
        }

        for (i, &pc) in pulsecount.iter().enumerate().take(shellblocks) {
            if pc != 0 {
                let mut pos = 16 * i;
                let mut b1 = [0i32; 2];
                let mut b2 = [0i32; 2];
                let mut b3 = [0i32; 2];
                silk_count_children(rc, 0, pc as i32, &mut b1);
                for &v1 in &b1 {
                    silk_count_children(rc, 1, v1, &mut b2);
                    for &v2 in &b2 {
                        silk_count_children(rc, 2, v2, &mut b3);
                        for &v3 in &b3 {
                            let mut leaf = [0i32; 2];
                            silk_count_children(rc, 3, v3, &mut leaf);
                            exc[pos] = leaf[0];
                            exc[pos + 1] = leaf[1];
                            pos += 2;
                        }
                    }
                }
            }
        }

        for (b, &lsbs) in lsbcount.iter().enumerate().take(shellblocks) {
            if lsbs > 0 {
                let base = b << 4;
                for slot in &mut exc[base..base + 16] {
                    for _ in 0..lsbs {
                        *slot = (*slot << 1) | rc.dec_cdf(SILK_MODEL_EXCITATION_LSB) as i32;
                    }
                }
            }
        }

        let act_v = usize::from(active) + usize::from(voiced);
        let qoff = SILK_QUANT_OFFSET[usize::from(voiced)][qoffset_high] as i32;
        const INV_EXCIT: f32 = 1.0 / 8_388_608.0;
        for b in 0..shellblocks {
            let base = b << 4;
            let pc = pulsecount[b];
            if pc > 0 || lsbcount[b] > 0 {
                let sign_cdf = &SILK_MODEL_EXCITATION_SIGN[act_v][qoffset_high][pc.min(6)];
                for i in base..base + 16 {
                    let mut value = exc[i];
                    if value != 0 && rc.dec_cdf(sign_cdf) == 0 {
                        value = -value;
                    }
                    let mut e = (value * 256) | qoff;
                    if value < 0 {
                        e += 20;
                    } else if value > 0 {
                        e -= 20;
                    }
                    seed = seed.wrapping_mul(196_314_165).wrapping_add(907_633_515);
                    if (seed & 0x8000_0000) != 0 {
                        e = -e;
                    }
                    seed = seed.wrapping_add(value as u32);
                    out[i] = e as f32 * INV_EXCIT;
                }
            } else {
                // Entire 16-sample shellblock is zero: skip sign range decoding completely.
                for dst in &mut out[base..base + 16] {
                    seed = seed.wrapping_mul(196_314_165).wrapping_add(907_633_515);
                    let e = if (seed & 0x8000_0000) != 0 {
                        -qoff
                    } else {
                        qoff
                    };
                    *dst = e as f32 * INV_EXCIT;
                }
            }
        }
    }

    fn unmix_ms(&mut self, l: &mut [f32], r: &mut [f32]) {
        let base = SILK_HISTORY - self.flength;
        let mid = &self.frame[0].output;
        let side = &self.frame[1].output;
        let w0_prev = self.prev_stereo_weights[0];
        let w1_prev = self.prev_stereo_weights[1];
        let w0 = self.stereo_weights[0];
        let w1 = self.stereo_weights[1];
        let n1 = SILK_STEREO_INTERP_LEN[self.bandwidth] as usize;

        for i in 0..n1.min(self.flength) {
            let frac = i as f32 / n1 as f32;
            let interp0 = w0_prev + frac * (w0 - w0_prev);
            let interp1 = w1_prev + frac * (w1 - w1_prev);
            let p0 = 0.25 * (mid[base + i - 2] + 2.0 * mid[base + i - 1] + mid[base + i]);
            l[i] = ((1.0 + interp1) * mid[base + i - 1] + side[base + i - 1] + interp0 * p0)
                .clamp(-1.0, 1.0);
            r[i] = ((1.0 - interp1) * mid[base + i - 1] - side[base + i - 1] - interp0 * p0)
                .clamp(-1.0, 1.0);
        }
        for i in n1.min(self.flength)..self.flength {
            let p0 = 0.25 * (mid[base + i - 2] + 2.0 * mid[base + i - 1] + mid[base + i]);
            l[i] = ((1.0 + w1) * mid[base + i - 1] + side[base + i - 1] + w0 * p0).clamp(-1.0, 1.0);
            r[i] = ((1.0 - w1) * mid[base + i - 1] - side[base + i - 1] - w0 * p0).clamp(-1.0, 1.0);
        }
        self.prev_stereo_weights = self.stereo_weights;
    }
}

#[inline]
fn silk_count_children(rc: &mut RangeDecoder<'_>, model: usize, total: i32, child: &mut [i32; 2]) {
    if total != 0 {
        let off = (((total - 1 + 5) * (total - 1)) >> 1) as usize;
        child[0] = rc.dec_cdf(&SILK_MODEL_PULSE_LOCATION[model][off..]) as i32;
        child[1] = total - child[0];
    } else {
        child[0] = 0;
        child[1] = 0;
    }
}

fn silk_stabilize_lsf(nlsf: &mut [i16; 16], order: usize, min_delta: &[u16]) {
    for _pass in 0..20 {
        let mut k = 0usize;
        let mut min_diff = 0i32;
        for i in 0..=order {
            let low = if i != 0 { nlsf[i - 1] as i32 } else { 0 };
            let high = if i != order { nlsf[i] as i32 } else { 32768 };
            let diff = (high - low) - min_delta[i] as i32;
            if diff < min_diff {
                min_diff = diff;
                k = i;
            }
        }
        if min_diff == 0 {
            return;
        }
        if k == 0 {
            nlsf[0] = min_delta[0] as i16;
        } else if k == order {
            nlsf[order - 1] = (32768 - min_delta[order] as i32) as i16;
        } else {
            let mut min_center = 0i32;
            for &d in &min_delta[..k] {
                min_center += d as i32;
            }
            min_center += (min_delta[k] as i32) >> 1;

            let mut max_center = 32768i32;
            for i in (k + 1..=order).rev() {
                max_center -= min_delta[i] as i32;
            }
            max_center -= (min_delta[k] as i32) >> 1;

            let mut cv = nlsf[k - 1] as i32 + nlsf[k] as i32;
            cv = (cv >> 1) + (cv & 1);
            cv = cv.clamp(min_center, max_center);
            nlsf[k - 1] = (cv - ((min_delta[k] as i32) >> 1)) as i16;
            nlsf[k] = (nlsf[k - 1] as i32 + min_delta[k] as i32) as i16;
        }
    }

    // Fallback insertion sort + bidirectional push.
    for i in 1..order {
        let val = nlsf[i];
        let mut j = i;
        while j > 0 && nlsf[j - 1] > val {
            nlsf[j] = nlsf[j - 1];
            j -= 1;
        }
        nlsf[j] = val;
    }
    if (nlsf[0] as i32) < min_delta[0] as i32 {
        nlsf[0] = min_delta[0] as i16;
    }
    for i in 1..order {
        nlsf[i] =
            (nlsf[i] as i32).max((nlsf[i - 1] as i32 + min_delta[i] as i32).min(32767)) as i16;
    }
    if (nlsf[order - 1] as i32) > 32768 - min_delta[order] as i32 {
        nlsf[order - 1] = (32768 - min_delta[order] as i32) as i16;
    }
    for i in (0..order - 1).rev() {
        let lim = nlsf[i + 1] as i32 - min_delta[i + 1] as i32;
        if (nlsf[i] as i32) > lim {
            nlsf[i] = lim as i16;
        }
    }
}

fn silk_is_lpc_stable(lpc: &[i16; 16], order: usize) -> bool {
    let mut dc_resp = 0i32;
    let mut lpc32 = [[0i32; 16]; 2];
    let mut totalinvgain = 1i32 << 30;
    for k in 0..order {
        dc_resp += lpc[k] as i32;
        lpc32[0][k] = lpc[k] as i32 * 4096;
    }
    if dc_resp >= 4096 {
        return false;
    }
    let mut row_idx = 0usize;
    for k in (0..order).rev() {
        if lpc32[row_idx][k].abs() > 16_773_022 {
            return false;
        }
        let rc = -(lpc32[row_idx][k].wrapping_mul(128));
        let gaindiv = (1i32 << 30) - mulh(rc, rc);
        totalinvgain = mulh(totalinvgain, gaindiv) << 2;
        if k == 0 {
            return totalinvgain >= 107_374;
        }
        if gaindiv <= 0 {
            return false;
        }
        let fbits = opus_ilog(gaindiv as u32);
        if fbits < 15 {
            return false;
        }
        let gain_init = ((1i32 << 29) - 1) / (gaindiv >> (fbits + 1 - 16));
        let error = (1i32 << 29) - mull(gaindiv << (15 + 16 - fbits), gain_init, 16);
        let gain = (gain_init << 16) + (((error as i64 * gain_init as i64) >> 13) as i32);

        let next_idx = k & 1;
        for j in 0..k {
            let x = lpc32[row_idx][j].saturating_sub(round_mull(lpc32[row_idx][k - j - 1], rc, 31));
            let tmp = (((x as i64 * gain as i64) >> (fbits - 1)) + 1) >> 1;
            if tmp < i32::MIN as i64 || tmp > i32::MAX as i64 {
                return false;
            }
            lpc32[next_idx][j] = tmp as i32;
        }
        row_idx = next_idx;
    }
    true
}

fn silk_lsp2poly(lsp: &[i32], pol: &mut [i32; 9], half_order: usize) {
    pol[0] = 65536;
    pol[1] = -lsp[0];
    for i in 1..half_order {
        pol[i + 1] = pol[i - 1] * 2 - round_mull(lsp[2 * i], pol[i], 16);
        for j in (2..=i).rev() {
            pol[j] += pol[j - 2] - round_mull(lsp[2 * i], pol[j - 1], 16);
        }
        pol[1] -= lsp[2 * i];
    }
}

fn silk_lsf2lpc(nlsf: &[i16; 16], lpcf: &mut [f32; 16], order: usize) {
    let mut lsp = [0i32; 16];
    let mut p = [0i32; 9];
    let mut q = [0i32; 9];
    let mut lpc32 = [0i32; 16];
    let mut lpc = [0i16; 16];

    for k in 0..order {
        let index = (nlsf[k] as usize) >> 8;
        let offset = (nlsf[k] as i32) & 255;
        let k2 = if order == 10 {
            SILK_LSF_ORDERING_NBMB[k] as usize
        } else {
            SILK_LSF_ORDERING_WB[k] as usize
        };
        let c0 = SILK_COSINE[index] as i32;
        let c1 = SILK_COSINE[index + 1] as i32;
        lsp[k2] = ((c0 * 256) + (c1 - c0) * offset + 4) >> 3;
    }

    silk_lsp2poly(&lsp[0..], &mut p, order >> 1);
    silk_lsp2poly(&lsp[1..], &mut q, order >> 1);

    for k in 0..(order >> 1) {
        let p_tmp = p[k + 1] + p[k];
        let q_tmp = q[k + 1] - q[k];
        lpc32[k] = -q_tmp - p_tmp;
        lpc32[order - k - 1] = q_tmp - p_tmp;
    }

    let mut iter = 0usize;
    while iter < 10 {
        let mut maxabs = 0u32;
        let mut max_k = 0usize;
        for (j, &v) in lpc32.iter().enumerate().take(order) {
            let x = v.unsigned_abs();
            if x > maxabs {
                maxabs = x;
                max_k = j;
            }
        }
        maxabs = (maxabs + 16) >> 5;
        if maxabs > 32767 {
            let m = maxabs.min(163_838);
            let denom = ((m * (max_k as u32 + 1)) >> 2).max(1);
            let chirp_base = 65470u32.saturating_sub(((m - 32767) << 14) / denom);
            let mut chirp = chirp_base;
            for v in lpc32[..order].iter_mut() {
                *v = round_mull(*v, chirp as i32, 16);
                chirp = (((chirp_base as u64 * chirp as u64) + 32768) >> 16) as u32;
            }
            iter += 1;
        } else {
            break;
        }
    }

    if iter == 10 {
        for k in 0..order {
            let x = (lpc32[k] + 16) >> 5;
            lpc[k] = x.clamp(-32768, 32767) as i16;
            lpc32[k] = (lpc[k] as i32) << 5;
        }
    } else {
        for k in 0..order {
            lpc[k] = ((lpc32[k] + 16) >> 5) as i16;
        }
    }

    let mut i = 1u32;
    while i <= 16 && !silk_is_lpc_stable(&lpc, order) {
        let chirp_base = 65536u32 - (1u32 << i);
        let mut chirp = chirp_base;
        for k in 0..order {
            lpc32[k] = round_mull(lpc32[k], chirp as i32, 16);
            lpc[k] = ((lpc32[k] + 16) >> 5) as i16;
            chirp = (((chirp_base as u64 * chirp as u64) + 32768) >> 16) as u32;
        }
        i += 1;
    }

    for k in 0..order {
        lpcf[k] = lpc[k] as f32 / 4096.0;
    }
}
