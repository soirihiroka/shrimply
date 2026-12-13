// SPDX-License-Identifier: LGPL-3.0-or-later

//! RFC 6716 Section 4.1 Opus Range Decoder (forward range stream + backward raw bits).

const RC_SYM: u32 = 8;
const RC_CEIL: u32 = (1 << RC_SYM) - 1;
const RC_TOP: u32 = 1u32 << 31;
const RC_BOT: u32 = RC_TOP >> RC_SYM;

#[inline(always)]
pub fn opus_ilog(v: u32) -> u32 {
    if v == 0 { 0 } else { 32 - v.leading_zeros() }
}

pub struct RangeDecoder<'a> {
    data: &'a [u8],
    fwd_bit_pos: usize,
    /// Backward raw-bit reader state (CELT raw bits at end of frame).
    raw_pos: usize,
    raw_bytes_left: usize,
    raw_cache_val: u32,
    raw_cache_len: u32,
    pub range: u32,
    pub value: u32,
    pub total_bits: u32,
}

impl<'a> RangeDecoder<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        let mut rc = Self {
            data,
            fwd_bit_pos: 0,
            raw_pos: data.len(),
            raw_bytes_left: data.len(),
            raw_cache_val: 0,
            raw_cache_len: 0,
            range: 128,
            value: 0,
            total_bits: 9,
        };
        let init7 = rc.read_fwd_bits(7);
        rc.value = 127 - init7;
        rc.normalize();
        rc
    }

    #[inline]
    pub fn init_raw_end(&mut self, slice_end: usize, bytes: usize) {
        self.raw_pos = slice_end;
        self.raw_bytes_left = bytes;
        self.raw_cache_val = 0;
        self.raw_cache_len = 0;
    }

    #[inline(always)]
    fn read_fwd_bits(&mut self, count: u32) -> u32 {
        let mut out = 0u32;
        for _ in 0..count {
            let byte_idx = self.fwd_bit_pos >> 3;
            let bit_in_byte = 7 - (self.fwd_bit_pos & 7);
            let b = if byte_idx < self.data.len() {
                ((self.data[byte_idx] >> bit_in_byte) & 1) as u32
            } else {
                0
            };
            out = (out << 1) | b;
            self.fwd_bit_pos += 1;
        }
        out
    }

    #[inline(always)]
    fn read_fwd_byte_unaligned(&mut self) -> u32 {
        let byte_idx = self.fwd_bit_pos >> 3;
        let bit_off = self.fwd_bit_pos & 7;
        self.fwd_bit_pos += 8;
        if byte_idx >= self.data.len() {
            return 0;
        }
        if bit_off == 0 {
            return self.data[byte_idx] as u32;
        }
        let hi = (self.data[byte_idx] as u32) << bit_off;
        let lo = if byte_idx + 1 < self.data.len() {
            (self.data[byte_idx + 1] as u32) >> (8 - bit_off)
        } else {
            0
        };
        (hi | lo) & 0xFF
    }

    #[inline(always)]
    fn normalize(&mut self) {
        while self.range <= RC_BOT {
            let sym = self.read_fwd_byte_unaligned() ^ RC_CEIL;
            self.value = ((self.value << RC_SYM) | sym) & (RC_TOP - 1);
            self.range <<= RC_SYM;
            self.total_bits += RC_SYM;
        }
    }

    #[inline(always)]
    fn update(&mut self, scale: u32, low: u32, high: u32, total: u32) {
        self.value = self.value.wrapping_sub(scale.wrapping_mul(total - high));
        self.range = if low != 0 {
            scale.wrapping_mul(high - low)
        } else {
            self.range.wrapping_sub(scale.wrapping_mul(total - high))
        };
        self.normalize();
    }

    #[inline(always)]
    pub fn tell(&self) -> u32 {
        self.total_bits - opus_ilog(self.range)
    }

    #[inline(always)]
    pub fn tell_frac(&self) -> u32 {
        let total = self.total_bits << 3;
        let mut rcbuffer = opus_ilog(self.range);
        let mut r = self.range >> (rcbuffer - 16);
        for _ in 0..3 {
            r = (r * r) >> 15;
            let bit = r >> 16;
            rcbuffer = (rcbuffer << 1) | bit;
            r >>= bit;
        }
        total - rcbuffer
    }

    #[inline]
    pub fn dec_cdf(&mut self, cdf: &[u16]) -> usize {
        let total = cdf[0] as u32;
        // All Opus SILK CDF tables have `total == 256`; shift avoids an expensive division on WASM.
        let scale = if total == 256 {
            self.range >> 8
        } else {
            self.range / total
        };
        let sym = total - (self.value / scale + 1).min(total);
        let mut k = 0usize;
        while (cdf[k + 1] as u32) <= sym {
            k += 1;
        }
        let high = cdf[k + 1] as u32;
        let low = if k > 0 { cdf[k] as u32 } else { 0 };
        self.update(scale, low, high, total);
        k
    }

    #[inline]
    pub fn dec_log(&mut self, bits: u32) -> u32 {
        let scale = self.range >> bits;
        let k = if self.value >= scale {
            self.value -= scale;
            self.range -= scale;
            0
        } else {
            self.range = scale;
            1
        };
        self.normalize();
        k
    }

    #[inline]
    pub fn get_raw(&mut self, count: u32) -> u32 {
        if count == 0 {
            return 0;
        }
        while self.raw_bytes_left > 0 && self.raw_cache_len < count {
            self.raw_pos -= 1;
            self.raw_bytes_left -= 1;
            self.raw_cache_val |= (self.data[self.raw_pos] as u32) << self.raw_cache_len;
            self.raw_cache_len += 8;
        }
        let mask = if count >= 32 {
            u32::MAX
        } else {
            (1u32 << count) - 1
        };
        let val = self.raw_cache_val & mask;
        self.raw_cache_val >>= count;
        self.raw_cache_len = self.raw_cache_len.saturating_sub(count);
        self.total_bits += count;
        val
    }

    #[inline]
    pub fn dec_uint(&mut self, size: u32) -> u32 {
        let bits = opus_ilog(size - 1);
        let total = if bits > 8 {
            ((size - 1) >> (bits - 8)) + 1
        } else {
            size
        };
        let scale = if total.is_power_of_two() {
            self.range >> total.trailing_zeros()
        } else {
            self.range / total
        };
        let k = total - (self.value / scale + 1).min(total);
        self.update(scale, k, k + 1, total);
        if bits > 8 {
            let v = (k << (bits - 8)) | self.get_raw(bits - 8);
            v.min(size - 1)
        } else {
            k
        }
    }

    #[inline]
    pub fn dec_uint_step(&mut self, k0: u32) -> u32 {
        let total = (k0 + 1) * 3 + k0;
        let scale = self.range / total;
        let symbol = total - (self.value / scale + 1).min(total);
        let k = if symbol < (k0 + 1) * 3 {
            symbol / 3
        } else {
            symbol - (k0 + 1) * 2
        };
        let (low, high) = if k <= k0 {
            (3 * k, 3 * (k + 1))
        } else {
            (k - 1 - k0 + 3 * (k0 + 1), k - k0 + 3 * (k0 + 1))
        };
        self.update(scale, low, high, total);
        k
    }

    #[inline]
    pub fn dec_uint_tri(&mut self, qn: u32) -> u32 {
        let half = (qn >> 1) + 1;
        let total = half * half;
        let scale = self.range / total;
        let center = total - (self.value / scale + 1).min(total);
        let (k, low, sym) = if center < (total >> 1) {
            let k = ((8 * center + 1).isqrt() - 1) >> 1;
            (k, (k * (k + 1)) >> 1, k + 1)
        } else {
            let k = (2 * (qn + 1) - (8 * (total - center - 1) + 1).isqrt()) >> 1;
            let low = total - (((qn + 1 - k) * (qn + 2 - k)) >> 1);
            (k, low, qn + 1 - k)
        };
        self.update(scale, low, low + sym, total);
        k
    }

    #[inline]
    pub fn dec_laplace(&mut self, mut symbol: u32, decay: u32) -> i32 {
        let mut value = 0i32;
        let scale = self.range >> 15;
        let center = (1u32 << 15) - (self.value / scale + 1).min(1u32 << 15);
        let mut low = 0u32;

        if center >= symbol {
            value += 1;
            low = symbol;
            symbol = 1 + (((32768 - 32 - symbol) * (16384 - decay)) >> 15);

            while symbol > 1 && center >= low + 2 * symbol {
                value += 1;
                symbol *= 2;
                low += symbol;
                symbol = (((symbol - 2) * decay) >> 15) + 1;
            }
            if symbol <= 1 {
                let dist = (center - low) >> 1;
                value += dist as i32;
                low += 2 * dist;
            }
            if center < low + symbol {
                value = -value;
            } else {
                low += symbol;
            }
        }
        self.update(scale, low, (low + symbol).min(32768), 32768);
        value
    }
}
