// SPDX-License-Identifier: LGPL-3.0-or-later

//! Pure-Rust Apple Lossless (ALAC) decoder (zero allocations per frame, 0-preroll random seek).

use crate::bits::BitReader;
use crate::codec::PacketDecoder;
use crate::container::{Error, Result};
use crate::math::unzigzag_i32;

const RICE_THRESHOLD: u32 = 8;

/// ALAC element IDs (matches ISO 14496-3 / Apple ALAC framing).
const ID_SCE: u32 = 0;
const ID_CPE: u32 = 1;
const ID_CCE: u32 = 2;
const ID_LFE: u32 = 3;
const ID_DSE: u32 = 4;
const ID_PCE: u32 = 5;
const ID_FIL: u32 = 6;
const ID_END: u32 = 7;

pub struct AlacDecoder {
    max_samples_per_frame: usize,
    sample_size: u8,
    rice_history_mult: u32,
    rice_initial_history: u32,
    rice_limit: u32,
    channels: usize,
    // Reusable scratch buffers (zero allocation per packet).
    err_buf: [Vec<i32>; 2],
    out_buf: [Vec<i32>; 2],
    extra_buf: [Vec<u32>; 2],
    planes: Vec<Vec<f32>>,
}

impl AlacDecoder {
    pub fn new(cookie: &[u8]) -> Result<Self> {
        if cookie.len() < 24 {
            return Err(Error::InvalidData(
                "ALAC magic cookie must be >= 24 bytes".into(),
            ));
        }
        let max_samples_per_frame =
            u32::from_be_bytes([cookie[0], cookie[1], cookie[2], cookie[3]]) as usize;
        let compatible_version = cookie[4];
        if compatible_version != 0 {
            return Err(Error::Unsupported(format!(
                "unsupported ALAC version {compatible_version}"
            )));
        }
        let sample_size = cookie[5];
        if !matches!(sample_size, 16 | 20 | 24 | 32) {
            return Err(Error::Unsupported(format!(
                "unsupported ALAC sample size {sample_size}"
            )));
        }
        let rice_history_mult = cookie[6] as u32;
        let rice_initial_history = cookie[7] as u32;
        let rice_limit = cookie[8] as u32;
        let channels = cookie[9] as usize;
        if channels == 0 || channels > 8 || max_samples_per_frame == 0 {
            return Err(Error::InvalidData("invalid ALAC config".into()));
        }

        let cap = max_samples_per_frame;
        Ok(Self {
            max_samples_per_frame,
            sample_size,
            rice_history_mult,
            rice_initial_history,
            rice_limit,
            channels,
            err_buf: [vec![0i32; cap], vec![0i32; cap]],
            out_buf: [vec![0i32; cap], vec![0i32; cap]],
            extra_buf: [vec![0u32; cap], vec![0u32; cap]],
            planes: (0..channels).map(|_| vec![0.0f32; cap]).collect(),
        })
    }

    fn decode_element(
        &mut self,
        r: &mut BitReader<'_>,
        ch_index: usize,
        elem_channels: usize,
        nb_samples_out: &mut Option<usize>,
    ) -> Result<()> {
        if ch_index + elem_channels > self.channels {
            return Err(Error::InvalidData(
                "ALAC element exceeds channel count".into(),
            ));
        }
        r.consume(4); // element instance tag
        r.consume(12); // unused header bits

        let has_size = r.read_bool();
        let extra_bits = r.read(2) << 3;
        let is_uncompressed = r.read_bool();

        let bps = (self.sample_size as u32)
            .checked_sub(extra_bits)
            .and_then(|v| v.checked_add(elem_channels as u32 - 1))
            .ok_or_else(|| Error::InvalidData("invalid ALAC bps".into()))?;
        if bps == 0 || bps > 32 {
            return Err(Error::InvalidData("ALAC bps out of range".into()));
        }

        let output_samples = if has_size {
            r.read(32) as usize
        } else {
            self.max_samples_per_frame
        };
        if output_samples == 0 || output_samples > self.max_samples_per_frame {
            return Err(Error::InvalidData("invalid ALAC frame sample count".into()));
        }
        match *nb_samples_out {
            None => *nb_samples_out = Some(output_samples),
            Some(prev) if prev != output_samples => {
                return Err(Error::InvalidData(
                    "ALAC element sample count mismatch".into(),
                ));
            }
            _ => {}
        }

        let mut decorr_shift = 0u32;
        let mut decorr_left_weight = 0i32;
        let mut actual_extra_bits = extra_bits;

        if !is_uncompressed {
            if self.rice_limit == 0 {
                return Err(Error::Unsupported("ALAC rice_limit == 0".into()));
            }
            decorr_shift = r.read(8);
            decorr_left_weight = r.read(8) as i32;
            if elem_channels == 2 && decorr_left_weight != 0 && decorr_shift > 31 {
                return Err(Error::InvalidData("invalid ALAC decorr_shift".into()));
            }

            let mut pred_type = [0u32; 2];
            let mut lpc_quant = [0u32; 2];
            let mut hist_mult = [0u32; 2];
            let mut lpc_order = [0usize; 2];
            let mut lpc_coefs = [[0i16; 32]; 2];

            for ch in 0..elem_channels {
                pred_type[ch] = r.read(4);
                lpc_quant[ch] = r.read(4);
                hist_mult[ch] = r.read(3);
                lpc_order[ch] = r.read(5) as usize;
                if lpc_order[ch] >= self.max_samples_per_frame
                    || (lpc_order[ch] > 0 && lpc_order[ch] != 31 && lpc_quant[ch] == 0)
                {
                    return Err(Error::InvalidData("invalid ALAC LPC params".into()));
                }
                for i in (0..lpc_order[ch]).rev() {
                    lpc_coefs[ch][i] = r.read_signed(16) as i16;
                }
            }

            if actual_extra_bits > 0 {
                for i in 0..output_samples {
                    for extra in self.extra_buf.iter_mut().take(elem_channels) {
                        extra[i] = r.read(actual_extra_bits);
                    }
                }
            }

            for ch in 0..elem_channels {
                let mult = (hist_mult[ch] * self.rice_history_mult) >> 2;
                rice_decompress(
                    r,
                    &mut self.err_buf[ch][..output_samples],
                    bps,
                    mult,
                    self.rice_initial_history,
                    self.rice_limit,
                )?;

                if pred_type[ch] == 15 {
                    lpc_prediction_order31(&mut self.err_buf[ch][..output_samples], bps);
                }
                lpc_prediction(
                    &self.err_buf[ch][..output_samples],
                    &mut self.out_buf[ch][..output_samples],
                    bps,
                    &mut lpc_coefs[ch][..lpc_order[ch]],
                    lpc_quant[ch],
                );
            }
        } else {
            let ss = self.sample_size as u32;
            for i in 0..output_samples {
                for out_ch in self.out_buf.iter_mut().take(elem_channels) {
                    out_ch[i] = r.read_signed(ss);
                }
            }
            actual_extra_bits = 0;
        }

        if elem_channels == 2 && decorr_left_weight != 0 {
            let (left_slice, right_slice) = self.out_buf.split_at_mut(1);
            let b0 = &mut left_slice[0][..output_samples];
            let b1 = &mut right_slice[0][..output_samples];
            for i in 0..output_samples {
                let mut a = b0[i];
                let mut b = b1[i];
                a = a.wrapping_sub((b.wrapping_mul(decorr_left_weight)) >> decorr_shift);
                b = b.wrapping_add(a);
                b0[i] = b;
                b1[i] = a;
            }
        }

        if actual_extra_bits > 0 {
            for ch in 0..elem_channels {
                let dst = &mut self.out_buf[ch][..output_samples];
                let ext = &self.extra_buf[ch][..output_samples];
                for i in 0..output_samples {
                    dst[i] = ((dst[i] as u32) << actual_extra_bits | ext[i]) as i32;
                }
            }
        }

        // Convert decoded signed integers into normalized f32 planar buffers.
        let shift_sign = 32 - self.sample_size as u32;
        let scale = 1.0f32 / ((1u64 << (self.sample_size - 1)) as f32);
        for ch in 0..elem_channels {
            let src = &self.out_buf[ch][..output_samples];
            let dst = &mut self.planes[ch_index + ch][..output_samples];
            if shift_sign == 0 {
                for i in 0..output_samples {
                    dst[i] = src[i] as f32 * scale;
                }
            } else {
                for i in 0..output_samples {
                    let s = (src[i].wrapping_shl(shift_sign)) >> shift_sign;
                    dst[i] = s as f32 * scale;
                }
            }
        }
        Ok(())
    }
}

impl PacketDecoder for AlacDecoder {
    fn decode_packet(&mut self, packet: &[u8]) -> Result<usize> {
        let mut r = BitReader::new(packet);
        let mut ch_index = 0usize;
        let mut nb_samples = None;

        while r.bits_left() >= 3 {
            let tag = r.read(3);
            match tag {
                ID_SCE | ID_LFE => {
                    self.decode_element(&mut r, ch_index, 1, &mut nb_samples)?;
                    ch_index += 1;
                }
                ID_CPE => {
                    self.decode_element(&mut r, ch_index, 2, &mut nb_samples)?;
                    ch_index += 2;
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
                ID_END => break,
                ID_CCE | ID_PCE => {
                    return Err(Error::Unsupported(format!(
                        "unsupported ALAC element tag {tag}"
                    )));
                }
                _ => break,
            }
        }

        // Remap Apple ALAC multichannel order to standard SMPTE/WAVE order when channels >= 3.
        if let Some(samples) = nb_samples {
            if self.channels == 3 {
                // ALAC: C, L, R -> L, R, C
                self.planes.swap(0, 1);
                self.planes.swap(1, 2);
            } else if self.channels == 6 {
                // ALAC: C, L, R, Ls, Rs, LFE -> FL, FR, FC, LFE, BL, BR ([1, 2, 0, 5, 3, 4]) in-place.
                self.planes.swap(0, 1);
                self.planes.swap(1, 2);
                self.planes.swap(3, 5);
                self.planes.swap(4, 5);
            }
            Ok(samples)
        } else {
            Err(Error::InvalidData("ALAC packet produced no samples".into()))
        }
    }

    fn channels(&self) -> &[Vec<f32>] {
        &self.planes
    }

    fn reset(&mut self) {}
}

#[inline(always)]
fn sign_extend(v: i32, bits: u32) -> i32 {
    let shift = 32 - bits;
    v.wrapping_shl(shift) >> shift
}

#[inline(always)]
fn decode_scalar(r: &mut BitReader<'_>, k: u32, bps: u32) -> u32 {
    let x = r.read_unary_ones_capped(9);
    if x > RICE_THRESHOLD {
        r.read(bps)
    } else if k != 1 {
        let extra = r.peek(k);
        let mut val = (x << k) - x;
        if extra > 1 {
            val += extra - 1;
            r.consume(k);
        } else {
            r.consume(k - 1);
        }
        val
    } else {
        x
    }
}

fn rice_decompress(
    r: &mut BitReader<'_>,
    out: &mut [i32],
    bps: u32,
    history_mult: u32,
    initial_history: u32,
    rice_limit: u32,
) -> Result<()> {
    let nb_samples = out.len();
    let mut history = initial_history;
    let mut sign_modifier = 0u32;
    let mut i = 0usize;

    while i < nb_samples {
        if r.bits_left() == 0 {
            return Err(Error::InvalidData("truncated ALAC rice stream".into()));
        }
        let k = ((history >> 9) + 3).ilog2().min(rice_limit);
        let x = decode_scalar(r, k, bps).wrapping_add(sign_modifier);
        sign_modifier = 0;
        out[i] = unzigzag_i32(x);

        if x > 0xFFFF {
            history = 0xFFFF;
        } else {
            history = history
                .wrapping_add(x.wrapping_mul(history_mult))
                .wrapping_sub((history.wrapping_mul(history_mult)) >> 9);
        }

        if history < 128 && i + 1 < nb_samples {
            let k_zero = (7u32
                .saturating_sub(history.checked_ilog2().unwrap_or(0))
                .wrapping_add((history + 16) >> 6))
            .min(rice_limit);
            let block_size = decode_scalar(r, k_zero, 16) as usize;
            if block_size > 0 {
                let fill = block_size.min(nb_samples - i - 1);
                out[i + 1..i + 1 + fill].fill(0);
                i += fill;
            }
            if block_size <= 0xFFFF {
                sign_modifier = 1;
            }
            history = 0;
        }
        i += 1;
    }
    Ok(())
}

fn lpc_prediction_order31(buf: &mut [i32], bps: u32) {
    for i in 1..buf.len() {
        buf[i] = sign_extend(buf[i - 1].wrapping_add(buf[i]), bps);
    }
}

#[inline(always)]
fn lpc_predict_fixed<const ORDER: usize>(
    err: &[i32],
    out: &mut [i32],
    bps: u32,
    coefs: &mut [i16],
    lpc_quant: u32,
) {
    let n = err.len();
    let mut c = [0i32; ORDER];
    for j in 0..ORDER {
        c[j] = coefs[j] as i32;
    }
    let round = 1i64 << (lpc_quant - 1);
    for i in (ORDER + 1)..n {
        let base = i - ORDER - 1;
        let window = &out[base..=base + ORDER];
        let d = window[0];
        let mut acc = 0i32;
        for j in 0..ORDER {
            acc = acc.wrapping_add(window[1 + j].wrapping_sub(d).wrapping_mul(c[j]));
        }
        let pred = ((acc as i64 + round) >> lpc_quant) as i32;
        let mut error_val = err[i];
        out[i] = sign_extend(pred.wrapping_add(d).wrapping_add(error_val), bps);

        if error_val > 0 {
            for j in 0..ORDER {
                let diff = d.wrapping_sub(out[base + 1 + j]);
                if diff != 0 {
                    let sign = if diff > 0 { 1 } else { -1 };
                    c[j] = (c[j] as i16).wrapping_sub(sign as i16) as i32;
                    let val = if diff > 0 { diff } else { diff.wrapping_neg() };
                    error_val =
                        error_val.wrapping_sub((val >> lpc_quant).wrapping_mul(j as i32 + 1));
                    if error_val <= 0 {
                        break;
                    }
                }
            }
        } else if error_val < 0 {
            for j in 0..ORDER {
                let diff = d.wrapping_sub(out[base + 1 + j]);
                if diff != 0 {
                    let sign = if diff > 0 { -1 } else { 1 };
                    c[j] = (c[j] as i16).wrapping_sub(sign as i16) as i32;
                    let val = if diff > 0 { diff.wrapping_neg() } else { diff };
                    error_val =
                        error_val.wrapping_sub((val >> lpc_quant).wrapping_mul(j as i32 + 1));
                    if error_val >= 0 {
                        break;
                    }
                }
            }
        }
    }
    for j in 0..ORDER {
        coefs[j] = c[j] as i16;
    }
}

fn lpc_prediction(err: &[i32], out: &mut [i32], bps: u32, coefs: &mut [i16], lpc_quant: u32) {
    let n = err.len();
    if n == 0 {
        return;
    }
    out[0] = err[0];
    if n == 1 {
        return;
    }
    let order = coefs.len();
    if order == 0 {
        out[1..].copy_from_slice(&err[1..]);
        return;
    }
    if order == 31 {
        for i in 1..n {
            out[i] = sign_extend(out[i - 1].wrapping_add(err[i]), bps);
        }
        return;
    }

    let warmup = order.min(n - 1);
    for i in 1..=warmup {
        out[i] = sign_extend(out[i - 1].wrapping_add(err[i]), bps);
    }

    match order {
        4 => lpc_predict_fixed::<4>(err, out, bps, coefs, lpc_quant),
        6 => lpc_predict_fixed::<6>(err, out, bps, coefs, lpc_quant),
        8 => lpc_predict_fixed::<8>(err, out, bps, coefs, lpc_quant),
        12 => lpc_predict_fixed::<12>(err, out, bps, coefs, lpc_quant),
        _ => {
            let round = 1i64 << (lpc_quant - 1);
            for i in (order + 1)..n {
                let base = i - order - 1;
                let d = out[base];
                let mut acc = 0i32;
                for (j, &c) in coefs.iter().enumerate() {
                    acc =
                        acc.wrapping_add(out[base + 1 + j].wrapping_sub(d).wrapping_mul(c as i32));
                }
                let pred = ((acc as i64 + round) >> lpc_quant) as i32;
                let mut error_val = err[i];
                out[i] = sign_extend(pred.wrapping_add(d).wrapping_add(error_val), bps);

                if error_val > 0 {
                    for (j, c) in coefs.iter_mut().enumerate() {
                        let diff = d.wrapping_sub(out[base + 1 + j]);
                        if diff != 0 {
                            let sign = if diff > 0 { 1i16 } else { -1i16 };
                            *c = c.wrapping_sub(sign);
                            let val = if diff > 0 { diff } else { diff.wrapping_neg() };
                            error_val = error_val
                                .wrapping_sub((val >> lpc_quant).wrapping_mul(j as i32 + 1));
                            if error_val <= 0 {
                                break;
                            }
                        }
                    }
                } else if error_val < 0 {
                    for (j, c) in coefs.iter_mut().enumerate() {
                        let diff = d.wrapping_sub(out[base + 1 + j]);
                        if diff != 0 {
                            let sign = if diff > 0 { -1i16 } else { 1i16 };
                            *c = c.wrapping_sub(sign);
                            let val = if diff > 0 { diff.wrapping_neg() } else { diff };
                            error_val = error_val
                                .wrapping_sub((val >> lpc_quant).wrapping_mul(j as i32 + 1));
                            if error_val >= 0 {
                                break;
                            }
                        }
                    }
                }
            }
        }
    }
}
