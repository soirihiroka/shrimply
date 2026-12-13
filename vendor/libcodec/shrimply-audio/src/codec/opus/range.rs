// SPDX-License-Identifier: LGPL-3.0-or-later

//! RFC 6716 Section 4.1 Opus Range Decoder (forward range stream + backward raw bits).

const RC_SYM: u32 = 8;
const RC_CEIL: u32 = (1 << RC_SYM) - 1;
const RC_TOP: u32 = 1u32 << 31;
const RC_BOT: u32 = RC_TOP >> RC_SYM;

/// Exact unsigned division `(x / d)` reciprocal table for all `x <= 2^31` and `d in 1..=256`.
/// Stores `(multiplier, shift)` such that `((x as u64 * multiplier) >> shift) as u32 == x / d`.
const RECIP_DIV: [(u64, u32); 257] = {
    let mut t = [(0u64, 0u32); 257];
    t[1] = (1, 0);
    let mut d = 2usize;
    while d <= 256 {
        if d.is_power_of_two() {
            t[d] = (1, d.trailing_zeros());
        } else {
            let s = 32 - ((d - 1) as u32).leading_zeros();
            let shift = 32 + s;
            let m = ((1u64 << shift) / (d as u64)) + 1;
            t[d] = (m, shift);
        }
        d += 1;
    }
    t
};

#[inline(always)]
fn div_range_small(range: u32, total: u32) -> u32 {
    if total <= 256 {
        let (m, shift) = RECIP_DIV[total as usize];
        ((range as u64 * m) >> shift) as u32
    } else {
        range / total
    }
}

#[inline(always)]
pub fn opus_ilog(v: u32) -> u32 {
    if v == 0 { 0 } else { 32 - v.leading_zeros() }
}

pub struct RangeDecoder<'a> {
    data: &'a [u8],
    fwd_byte_pos: usize,
    prev_byte: u8,
    /// Backward raw-bit reader state (CELT raw bits at end of frame).
    raw_pos: usize,
    raw_bytes_left: usize,
    raw_cache_val: u64,
    raw_cache_len: u32,
    pub range: u32,
    pub value: u32,
    pub total_bits: u32,
}

impl<'a> RangeDecoder<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        let (b0, fwd_byte_pos) = if let Some(&first) = data.first() {
            (first, 1usize)
        } else {
            (0u8, 0usize)
        };
        let mut rc = Self {
            data,
            fwd_byte_pos,
            prev_byte: b0,
            raw_pos: data.len(),
            raw_bytes_left: data.len(),
            raw_cache_val: 0,
            raw_cache_len: 0,
            range: 128,
            value: 127 - ((b0 >> 1) as u32),
            total_bits: 9,
        };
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
    fn normalize(&mut self) {
        while self.range <= RC_BOT {
            let next = if self.fwd_byte_pos < self.data.len() {
                let b = self.data[self.fwd_byte_pos];
                self.fwd_byte_pos += 1;
                b
            } else {
                0
            };
            let sym = ((((self.prev_byte as u32) << 7) | ((next as u32) >> 1)) & 0xFF) ^ RC_CEIL;
            self.prev_byte = next;
            self.value = ((self.value << RC_SYM) | sym) & (RC_TOP - 1);
            self.range <<= RC_SYM;
            self.total_bits += RC_SYM;
        }
    }

    #[inline(always)]
    fn update(&mut self, scale: u32, low: u32, high: u32, total: u32) {
        let s_hi = scale.wrapping_mul(total - high);
        self.value = self.value.wrapping_sub(s_hi);
        self.range = if low != 0 {
            scale.wrapping_mul(high - low)
        } else {
            self.range.wrapping_sub(s_hi)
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
        let scale = if total == 256 {
            let s = self.range >> 8;
            // Division-free fast path for 2-symbol CDFs (signs, LSBs, pulses == 1 shell splits).
            if cdf[2] == 256 {
                let split = s.wrapping_mul(256 - cdf[1] as u32);
                let k = if self.value >= split {
                    self.value = self.value.wrapping_sub(split);
                    self.range = self.range.wrapping_sub(split);
                    0
                } else {
                    self.range = split;
                    1
                };
                self.normalize();
                return k;
            }
            s
        } else {
            div_range_small(self.range, total)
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
        if self.raw_cache_len < count {
            if self.raw_bytes_left >= 4 && self.raw_cache_len <= 32 {
                self.raw_pos -= 4;
                self.raw_bytes_left -= 4;
                let word = u32::from_be_bytes([
                    self.data[self.raw_pos],
                    self.data[self.raw_pos + 1],
                    self.data[self.raw_pos + 2],
                    self.data[self.raw_pos + 3],
                ]) as u64;
                self.raw_cache_val |= word << self.raw_cache_len;
                self.raw_cache_len += 32;
            } else {
                while self.raw_bytes_left > 0 && self.raw_cache_len < count {
                    self.raw_pos -= 1;
                    self.raw_bytes_left -= 1;
                    self.raw_cache_val |= (self.data[self.raw_pos] as u64) << self.raw_cache_len;
                    self.raw_cache_len += 8;
                }
            }
        }
        let mask = if count >= 32 {
            u32::MAX as u64
        } else {
            (1u64 << count) - 1
        };
        let val = (self.raw_cache_val & mask) as u32;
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
        let scale = div_range_small(self.range, total);
        let k = if total == 2 {
            if self.value >= scale { 0 } else { 1 }
        } else if total <= 4 {
            let mut q = 0u32;
            let mut v = self.value;
            let s2 = scale << 1;
            if v >= s2 {
                v -= s2;
                q = 2;
            }
            if v >= scale {
                q += 1;
            }
            total - (q + 1).min(total)
        } else {
            total - (self.value / scale + 1).min(total)
        };
        let s_hi = scale.wrapping_mul(total - (k + 1));
        self.value = self.value.wrapping_sub(s_hi);
        self.range = if k != 0 {
            scale
        } else {
            self.range.wrapping_sub(s_hi)
        };
        self.normalize();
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
        let scale = div_range_small(self.range, total);
        let symbol = total - (self.value / scale + 1).min(total);
        let k = if symbol < (k0 + 1) * 3 {
            ((symbol as u64 * 0x5555_5556) >> 32) as u32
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
        let scale = div_range_small(self.range, total);
        let center = total - (self.value / scale + 1).min(total);
        let (k, low, sym) = if center < (total >> 1) {
            let k = ((((8 * center + 1) as f64).sqrt() as u32) - 1) >> 1;
            (k, (k * (k + 1)) >> 1, k + 1)
        } else {
            let k = (2 * (qn + 1) - (((8 * (total - center - 1) + 1) as f64).sqrt() as u32)) >> 1;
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
