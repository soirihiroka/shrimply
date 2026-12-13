// SPDX-License-Identifier: LGPL-3.0-or-later

//! High-speed pure-Rust FLAC decoder (zero allocations per frame, 0-preroll random seek).

use crate::bits::BitReader;
use crate::codec::PacketDecoder;
use crate::container::flac::read_utf8_u64;
use crate::container::{Error, Result};

pub struct FlacDecoder {
    stream_bps: u8,
    channels: usize,
    raw: Vec<Vec<i32>>,
    planes: Vec<Vec<f32>>,
}

impl FlacDecoder {
    pub fn new(max_block_size: usize, channels: usize, bits_per_sample: u8) -> Self {
        let ch = channels.clamp(1, 8);
        let cap = max_block_size.max(4096);
        Self {
            stream_bps: bits_per_sample,
            channels: ch,
            raw: (0..ch).map(|_| vec![0i32; cap]).collect(),
            planes: (0..ch).map(|_| vec![0.0f32; cap]).collect(),
        }
    }
}

impl PacketDecoder for FlacDecoder {
    fn decode_packet(&mut self, packet: &[u8]) -> Result<usize> {
        if packet.len() < 8 {
            return Err(Error::InvalidData("FLAC frame too short".into()));
        }
        if packet[0] != 0xFF || (packet[1] & 0xFE) != 0xF8 {
            return Err(Error::InvalidData("FLAC frame sync mismatch".into()));
        }
        let bs_code = packet[2] >> 4;
        let sr_code = packet[2] & 0x0F;
        let ch_assign = packet[3] >> 4;
        let ss_code = (packet[3] >> 1) & 0x07;

        let (_, utf8_len) = read_utf8_u64(&packet[4..])
            .ok_or_else(|| Error::InvalidData("invalid FLAC UTF-8 frame number".into()))?;
        let mut idx = 4 + utf8_len;

        let block_size = match bs_code {
            1 => 192usize,
            2..=5 => 576usize << (bs_code - 2),
            6 => {
                if idx >= packet.len() {
                    return Err(Error::InvalidData("truncated FLAC blocksize8".into()));
                }
                let v = packet[idx] as usize + 1;
                idx += 1;
                v
            }
            7 => {
                if idx + 1 >= packet.len() {
                    return Err(Error::InvalidData("truncated FLAC blocksize16".into()));
                }
                let v = u16::from_be_bytes([packet[idx], packet[idx + 1]]) as usize + 1;
                idx += 2;
                v
            }
            8..=15 => 256usize << (bs_code - 8),
            _ => return Err(Error::InvalidData("reserved FLAC blocksize".into())),
        };

        match sr_code {
            12 => idx += 1,
            13 | 14 => idx += 2,
            15 => return Err(Error::InvalidData("invalid FLAC sample rate code".into())),
            _ => {}
        }
        // Skip 8-bit header CRC.
        idx += 1;
        if idx >= packet.len() {
            return Err(Error::InvalidData("truncated FLAC frame header".into()));
        }

        let channels = match ch_assign {
            0..=7 => (ch_assign + 1) as usize,
            8..=10 => 2,
            _ => {
                return Err(Error::InvalidData(
                    "reserved FLAC channel assignment".into(),
                ));
            }
        };
        let frame_bps = match ss_code {
            0 => self.stream_bps,
            1 => 8,
            2 => 12,
            4 => 16,
            5 => 20,
            6 => 24,
            _ => return Err(Error::InvalidData("reserved FLAC sample size".into())),
        };
        if channels > self.raw.len() {
            self.raw.resize_with(channels, || vec![0i32; block_size]);
            self.planes
                .resize_with(channels, || vec![0.0f32; block_size]);
            self.channels = channels;
        }
        for ch in 0..channels {
            if self.raw[ch].len() < block_size {
                self.raw[ch].resize(block_size, 0);
                self.planes[ch].resize(block_size, 0.0);
            }
        }

        let mut reader = BitReader::new(&packet[idx..]);
        for (ch, raw_ch) in self.raw.iter_mut().enumerate().take(channels) {
            // Side/difference channel in left-side (8), right-side (9), mid-side (10) has +1 bit.
            let extra_bit = matches!((ch_assign, ch), (8, 1) | (9, 0) | (10, 1));
            let sub_bps = frame_bps as u32 + u32::from(extra_bit);
            decode_subframe(&mut reader, &mut raw_ch[..block_size], sub_bps)?;
        }

        // Stereo decorrelation & float normalization into planar output.
        let scale = 1.0f32 / ((1u64 << (frame_bps - 1)) as f32);
        match ch_assign {
            8 => {
                // Left-side: right = left - side
                let (left_slice, rest) = self.raw.split_at_mut(1);
                let l_in = &left_slice[0][..block_size];
                let s_in = &rest[0][..block_size];
                let (pl_slice, pr_slice) = self.planes.split_at_mut(1);
                let pl = &mut pl_slice[0][..block_size];
                let pr = &mut pr_slice[0][..block_size];
                for i in 0..block_size {
                    let l = l_in[i];
                    let r = l.wrapping_sub(s_in[i]);
                    pl[i] = l as f32 * scale;
                    pr[i] = r as f32 * scale;
                }
            }
            9 => {
                // Right-side: left = right + side
                let (side_slice, rest) = self.raw.split_at_mut(1);
                let s_in = &side_slice[0][..block_size];
                let r_in = &rest[0][..block_size];
                let (pl_slice, pr_slice) = self.planes.split_at_mut(1);
                let pl = &mut pl_slice[0][..block_size];
                let pr = &mut pr_slice[0][..block_size];
                for i in 0..block_size {
                    let r = r_in[i];
                    let l = r.wrapping_add(s_in[i]);
                    pl[i] = l as f32 * scale;
                    pr[i] = r as f32 * scale;
                }
            }
            10 => {
                // Mid-side: mid = (mid << 1) | (side & 1); left = (mid + side) >> 1; right = (mid - side) >> 1
                let (mid_slice, rest) = self.raw.split_at_mut(1);
                let m_in = &mid_slice[0][..block_size];
                let s_in = &rest[0][..block_size];
                let (pl_slice, pr_slice) = self.planes.split_at_mut(1);
                let pl = &mut pl_slice[0][..block_size];
                let pr = &mut pr_slice[0][..block_size];
                for i in 0..block_size {
                    let s = s_in[i];
                    let m = (m_in[i].wrapping_shl(1)) | (s & 1);
                    pl[i] = (m.wrapping_add(s) >> 1) as f32 * scale;
                    pr[i] = (m.wrapping_sub(s) >> 1) as f32 * scale;
                }
            }
            _ => {
                for ch in 0..channels {
                    let src = &self.raw[ch][..block_size];
                    let dst = &mut self.planes[ch][..block_size];
                    for i in 0..block_size {
                        dst[i] = src[i] as f32 * scale;
                    }
                }
            }
        }
        Ok(block_size)
    }

    fn channels(&self) -> &[Vec<f32>] {
        &self.planes[..self.channels]
    }

    fn reset(&mut self) {}
}

fn decode_subframe(r: &mut BitReader<'_>, out: &mut [i32], mut bps: u32) -> Result<()> {
    if r.read_bit() != 0 {
        return Err(Error::InvalidData("FLAC subframe zero pad != 0".into()));
    }
    let sf_type = r.read(6);
    let wasted = if r.read_bit() != 0 {
        r.read_unary_zeros()
            .ok_or_else(|| Error::InvalidData("truncated FLAC wasted bits".into()))?
            + 1
    } else {
        0
    };
    if wasted >= bps {
        return Err(Error::InvalidData("FLAC wasted bits >= bps".into()));
    }
    bps -= wasted;

    match sf_type {
        0 => {
            // CONSTANT
            let v = r.read_signed(bps);
            out.fill(v);
        }
        1 => {
            // VERBATIM
            for slot in out.iter_mut() {
                *slot = r.read_signed(bps);
            }
        }
        8..=12 => {
            // FIXED predictor, order 0..=4
            let order = (sf_type - 8) as usize;
            if order > out.len() {
                return Err(Error::InvalidData("FLAC fixed order > blocksize".into()));
            }
            for slot in out[..order].iter_mut() {
                *slot = r.read_signed(bps);
            }
            decode_residual(r, out, order)?;
            restore_fixed(out, order);
        }
        32..=63 => {
            // LPC predictor, order 1..=32
            let order = ((sf_type & 31) + 1) as usize;
            if order > out.len() {
                return Err(Error::InvalidData("FLAC LPC order > blocksize".into()));
            }
            for slot in out[..order].iter_mut() {
                *slot = r.read_signed(bps);
            }
            let prec = r.read(4) + 1;
            if prec == 16 {
                return Err(Error::InvalidData("invalid FLAC LPC precision 16".into()));
            }
            let shift = r.read_signed(5);
            if shift < 0 {
                return Err(Error::InvalidData("negative FLAC LPC shift".into()));
            }
            let mut coeffs = [0i32; 32];
            for c in coeffs[..order].iter_mut() {
                *c = r.read_signed(prec);
            }
            decode_residual(r, out, order)?;
            // Use fast 32-bit accumulator whenever overflow is mathematically impossible.
            let coeff_l1: i64 = coeffs[..order].iter().map(|&c| (c as i64).abs()).sum();
            if bps <= 30 && coeff_l1 < (1i64 << (32 - bps)) {
                restore_lpc::<i32>(out, &coeffs[..order], shift as u32);
            } else {
                restore_lpc::<i64>(out, &coeffs[..order], shift as u32);
            }
        }
        _ => return Err(Error::InvalidData("reserved FLAC subframe type".into())),
    }

    if wasted > 0 {
        for s in out.iter_mut() {
            *s = s.wrapping_shl(wasted);
        }
    }
    Ok(())
}

#[inline]
fn decode_residual(r: &mut BitReader<'_>, out: &mut [i32], order: usize) -> Result<()> {
    let method = r.read(2);
    if method > 1 {
        return Err(Error::InvalidData("reserved FLAC residual method".into()));
    }
    let param_bits = if method == 0 { 4u32 } else { 5u32 };
    let escape_code = (1u32 << param_bits) - 1;
    let partition_order = r.read(4) as usize;
    let num_partitions = 1usize << partition_order;
    let block_size = out.len();
    if !block_size.is_multiple_of(num_partitions) {
        return Err(Error::InvalidData("FLAC partition order mismatch".into()));
    }
    let base_samples = block_size >> partition_order;
    if base_samples < order {
        return Err(Error::InvalidData(
            "FLAC partition smaller than LPC order".into(),
        ));
    }

    let mut pos = order;
    for p in 0..num_partitions {
        let count = if p == 0 {
            base_samples - order
        } else {
            base_samples
        };
        let param = r.read(param_bits);
        let dst = &mut out[pos..pos + count];
        if param == escape_code {
            let raw_bits = r.read(5);
            if raw_bits == 0 {
                dst.fill(0);
            } else {
                for slot in dst.iter_mut() {
                    *slot = r.read_signed(raw_bits);
                }
            }
        } else if !r.read_rice_partition(dst, param) {
            return Err(Error::InvalidData("truncated FLAC Rice".into()));
        }
        pos += count;
    }
    Ok(())
}

#[inline]
fn restore_fixed(out: &mut [i32], order: usize) {
    match order {
        0 => {}
        1 => {
            let mut s1 = out[0];
            for slot in &mut out[1..] {
                s1 = s1.wrapping_add(*slot);
                *slot = s1;
            }
        }
        2 => {
            let mut s2 = out[0] as i64;
            let mut s1 = out[1] as i64;
            for slot in &mut out[2..] {
                let v = (*slot as i64) + 2 * s1 - s2;
                *slot = v as i32;
                s2 = s1;
                s1 = v;
            }
        }
        3 => {
            let mut s3 = out[0] as i64;
            let mut s2 = out[1] as i64;
            let mut s1 = out[2] as i64;
            for slot in &mut out[3..] {
                let v = (*slot as i64) + 3 * (s1 - s2) + s3;
                *slot = v as i32;
                s3 = s2;
                s2 = s1;
                s1 = v;
            }
        }
        4 => {
            let mut s4 = out[0] as i64;
            let mut s3 = out[1] as i64;
            let mut s2 = out[2] as i64;
            let mut s1 = out[3] as i64;
            for slot in &mut out[4..] {
                let v = (*slot as i64) + 4 * (s1 + s3) - 6 * s2 - s4;
                *slot = v as i32;
                s4 = s3;
                s3 = s2;
                s2 = s1;
                s1 = v;
            }
        }
        _ => unreachable!(),
    }
}

trait LpcAcc: Copy {
    const ZERO: Self;
    fn from_i32(v: i32) -> Self;
    fn wrapping_add(self, rhs: Self) -> Self;
    fn wrapping_mul(self, rhs: Self) -> Self;
    fn shr_to_i32(self, shift: u32) -> i32;
}

impl LpcAcc for i32 {
    const ZERO: Self = 0;
    #[inline(always)]
    fn from_i32(v: i32) -> Self {
        v
    }
    #[inline(always)]
    fn wrapping_add(self, rhs: Self) -> Self {
        self.wrapping_add(rhs)
    }
    #[inline(always)]
    fn wrapping_mul(self, rhs: Self) -> Self {
        self.wrapping_mul(rhs)
    }
    #[inline(always)]
    fn shr_to_i32(self, shift: u32) -> i32 {
        self >> shift
    }
}

impl LpcAcc for i64 {
    const ZERO: Self = 0;
    #[inline(always)]
    fn from_i32(v: i32) -> Self {
        v as i64
    }
    #[inline(always)]
    fn wrapping_add(self, rhs: Self) -> Self {
        self.wrapping_add(rhs)
    }
    #[inline(always)]
    fn wrapping_mul(self, rhs: Self) -> Self {
        self.wrapping_mul(rhs)
    }
    #[inline(always)]
    fn shr_to_i32(self, shift: u32) -> i32 {
        (self >> shift) as i32
    }
}

#[inline(always)]
fn restore_lpc_fixed<A: LpcAcc, const ORDER: usize>(out: &mut [i32], coeffs: &[i32], shift: u32) {
    let mut c_rev = [A::ZERO; ORDER];
    for j in 0..ORDER {
        c_rev[j] = A::from_i32(coeffs[ORDER - 1 - j]);
    }
    let n = out.len();
    let mut i = ORDER;
    while i + 1 < n {
        let hist = &out[i - ORDER..i];
        let mut s0 = A::from_i32(hist[0]).wrapping_mul(c_rev[0]);
        let mut s1 = A::ZERO;
        for j in 1..ORDER {
            let h = A::from_i32(hist[j]);
            s0 = s0.wrapping_add(h.wrapping_mul(c_rev[j]));
            s1 = s1.wrapping_add(h.wrapping_mul(c_rev[j - 1]));
        }
        let y0 = out[i].wrapping_add(s0.shr_to_i32(shift));
        out[i] = y0;
        s1 = s1.wrapping_add(A::from_i32(y0).wrapping_mul(c_rev[ORDER - 1]));
        out[i + 1] = out[i + 1].wrapping_add(s1.shr_to_i32(shift));
        i += 2;
    }
    if i < n {
        let hist = &out[i - ORDER..i];
        let mut s0 = A::ZERO;
        for j in 0..ORDER {
            s0 = s0.wrapping_add(A::from_i32(hist[j]).wrapping_mul(c_rev[j]));
        }
        out[i] = out[i].wrapping_add(s0.shr_to_i32(shift));
    }
}

#[inline]
fn restore_lpc<A: LpcAcc>(out: &mut [i32], coeffs: &[i32], shift: u32) {
    match coeffs.len() {
        1 => restore_lpc_fixed::<A, 1>(out, coeffs, shift),
        2 => restore_lpc_fixed::<A, 2>(out, coeffs, shift),
        3 => restore_lpc_fixed::<A, 3>(out, coeffs, shift),
        4 => restore_lpc_fixed::<A, 4>(out, coeffs, shift),
        5 => restore_lpc_fixed::<A, 5>(out, coeffs, shift),
        6 => restore_lpc_fixed::<A, 6>(out, coeffs, shift),
        7 => restore_lpc_fixed::<A, 7>(out, coeffs, shift),
        8 => restore_lpc_fixed::<A, 8>(out, coeffs, shift),
        9 => restore_lpc_fixed::<A, 9>(out, coeffs, shift),
        10 => restore_lpc_fixed::<A, 10>(out, coeffs, shift),
        11 => restore_lpc_fixed::<A, 11>(out, coeffs, shift),
        12 => restore_lpc_fixed::<A, 12>(out, coeffs, shift),
        order => {
            let mut c_rev = [A::ZERO; 32];
            for j in 0..order {
                c_rev[j] = A::from_i32(coeffs[order - 1 - j]);
            }
            let c_slice = &c_rev[..order];
            for i in order..out.len() {
                let hist = &out[i - order..i];
                let mut sum = A::ZERO;
                for j in 0..order {
                    sum = sum.wrapping_add(A::from_i32(hist[j]).wrapping_mul(c_slice[j]));
                }
                out[i] = out[i].wrapping_add(sum.shr_to_i32(shift));
            }
        }
    }
}
