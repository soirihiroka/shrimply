// SPDX-License-Identifier: LGPL-3.0-or-later

//! High-throughput MSB-first and LSB-first bit readers with 64-bit refill buffers.

/// Fast MSB-first bit reader (FLAC, ALAC, MP3, AAC-LC).
#[derive(Clone)]
pub struct BitReader<'a> {
    data: &'a [u8],
    byte_pos: usize,
    buf: u64,
    bits: u32,
}

impl<'a> BitReader<'a> {
    #[inline(always)]
    pub fn new(data: &'a [u8]) -> Self {
        let mut r = Self {
            data,
            byte_pos: 0,
            buf: 0,
            bits: 0,
        };
        r.refill();
        r
    }

    #[inline(always)]
    pub fn refill(&mut self) {
        // Fast 8-byte unaligned load when at least 8 bytes remain.
        if self.bits <= 32 && self.byte_pos + 8 <= self.data.len() {
            let bytes: [u8; 8] = self.data[self.byte_pos..self.byte_pos + 8]
                .try_into()
                .unwrap();
            let word = u64::from_be_bytes(bytes);
            let free = 64 - self.bits;
            let take_bytes = (free >> 3) as usize;
            let shift = 64 - (take_bytes as u32) * 8;
            let shifted = if take_bytes == 8 {
                word
            } else {
                (word >> shift) << (64 - self.bits - (take_bytes as u32) * 8)
            };
            self.buf |= shifted;
            self.bits += (take_bytes as u32) * 8;
            self.byte_pos += take_bytes;
            return;
        }
        while self.bits <= 56 && self.byte_pos < self.data.len() {
            let b = self.data[self.byte_pos] as u64;
            self.byte_pos += 1;
            self.bits += 8;
            self.buf |= b << (64 - self.bits);
        }
    }

    #[inline(always)]
    pub fn bits_left(&self) -> usize {
        self.bits as usize + (self.data.len() - self.byte_pos) * 8
    }

    #[inline(always)]
    pub fn bit_pos(&self) -> usize {
        self.byte_pos * 8 - self.bits as usize
    }

    #[inline(always)]
    pub fn peek(&mut self, n: u32) -> u32 {
        debug_assert!(n <= 32);
        if n == 0 {
            return 0;
        }
        if self.bits < n {
            self.refill();
        }
        (self.buf >> (64 - n)) as u32
    }

    #[inline(always)]
    pub fn consume(&mut self, n: u32) {
        debug_assert!(n <= 32);
        if n == 0 {
            return;
        }
        if self.bits < n {
            self.refill();
        }
        if n == 64 {
            self.buf = 0;
            self.bits = 0;
        } else {
            self.buf <<= n;
            self.bits = self.bits.saturating_sub(n);
        }
    }

    #[inline(always)]
    pub fn read(&mut self, n: u32) -> u32 {
        debug_assert!(n <= 32);
        if n == 0 {
            return 0;
        }
        if self.bits < n {
            self.refill();
        }
        let v = (self.buf >> (64 - n)) as u32;
        self.buf <<= n;
        self.bits = self.bits.saturating_sub(n);
        v
    }

    #[inline(always)]
    pub fn read_u64(&mut self, n: u32) -> u64 {
        debug_assert!(n <= 64);
        if n <= 32 {
            self.read(n) as u64
        } else {
            let hi = self.read(n - 32) as u64;
            let lo = self.read(32) as u64;
            (hi << 32) | lo
        }
    }

    #[inline(always)]
    pub fn read_bit(&mut self) -> u32 {
        if self.bits == 0 {
            self.refill();
        }
        let v = (self.buf >> 63) as u32;
        self.buf <<= 1;
        self.bits = self.bits.saturating_sub(1);
        v
    }

    #[inline(always)]
    pub fn read_bool(&mut self) -> bool {
        self.read_bit() != 0
    }

    /// Sign-extended `n`-bit two's complement integer (`1 <= n <= 32`).
    #[inline(always)]
    pub fn read_signed(&mut self, n: u32) -> i32 {
        debug_assert!((1..=32).contains(&n));
        if self.bits < n {
            self.refill();
        }
        let v = (self.buf as i64) >> (64 - n);
        self.buf <<= n;
        self.bits = self.bits.saturating_sub(n);
        v as i32
    }

    /// Count leading zero bits until (and consuming) the terminating `1` bit.
    #[inline(always)]
    pub fn read_unary_zeros(&mut self) -> Option<u32> {
        let mut count = 0u32;
        loop {
            if self.bits == 0 {
                self.refill();
                if self.bits == 0 {
                    return None;
                }
            }
            let lz = self.buf.leading_zeros();
            if lz < self.bits {
                let consume = lz + 1;
                if consume == 64 {
                    self.buf = 0;
                    self.bits = 0;
                } else {
                    self.buf <<= consume;
                    self.bits -= consume;
                }
                return Some(count + lz);
            }
            count += self.bits;
            self.buf = 0;
            self.bits = 0;
        }
    }

    /// Count leading one bits up to `max_ones` (consumes terminating 0 if < `max_ones`).
    #[inline(always)]
    pub fn read_unary_ones_capped(&mut self, max_ones: u32) -> u32 {
        let mut count = 0u32;
        while count < max_ones {
            if self.bits == 0 {
                self.refill();
                if self.bits == 0 {
                    break;
                }
            }
            let lo = (!self.buf).leading_zeros().min(self.bits);
            let rem = max_ones - count;
            if lo >= rem {
                if rem == 64 {
                    self.buf = 0;
                    self.bits = 0;
                } else {
                    self.buf <<= rem;
                    self.bits -= rem;
                }
                return max_ones;
            }
            if lo < self.bits {
                // Terminating zero bit is present in `self.buf`.
                let consume = lo + 1;
                if consume == 64 {
                    self.buf = 0;
                    self.bits = 0;
                } else {
                    self.buf <<= consume;
                    self.bits -= consume;
                }
                return count + lo;
            }
            count += self.bits;
            self.buf = 0;
            self.bits = 0;
        }
        count
    }

    #[inline(always)]
    pub fn skip_bits(&mut self, mut n: usize) {
        if n <= self.bits as usize {
            if n == 64 {
                self.buf = 0;
                self.bits = 0;
            } else {
                self.buf <<= n;
                self.bits -= n as u32;
            }
            return;
        }
        n -= self.bits as usize;
        self.buf = 0;
        self.bits = 0;
        let skip_bytes = n >> 3;
        self.byte_pos = (self.byte_pos + skip_bytes).min(self.data.len());
        let rem = (n & 7) as u32;
        if rem > 0 {
            self.refill();
            self.consume(rem);
        }
    }

    #[inline(always)]
    pub fn align_to_byte(&mut self) {
        let rem = self.bits & 7;
        if rem > 0 {
            self.buf <<= rem;
            self.bits -= rem;
        }
    }

    #[inline(always)]
    pub fn read_aligned_slice(&mut self, len: usize) -> Option<&'a [u8]> {
        self.align_to_byte();
        let buffered_bytes = (self.bits >> 3) as usize;
        let start = self.byte_pos - buffered_bytes;
        let end = start.checked_add(len)?;
        if end > self.data.len() {
            return None;
        }
        self.byte_pos = end;
        self.buf = 0;
        self.bits = 0;
        Some(&self.data[start..end])
    }
}

/// Fast LSB-first bit reader (Ogg Vorbis I).
#[derive(Clone)]
pub struct LsbBitReader<'a> {
    data: &'a [u8],
    byte_pos: usize,
    buf: u64,
    bits: u32,
}

impl<'a> LsbBitReader<'a> {
    #[inline(always)]
    pub fn new(data: &'a [u8]) -> Self {
        let mut r = Self {
            data,
            byte_pos: 0,
            buf: 0,
            bits: 0,
        };
        r.refill();
        r
    }

    #[inline(always)]
    pub fn refill(&mut self) {
        if self.bits <= 32 && self.byte_pos + 8 <= self.data.len() {
            let bytes: [u8; 8] = self.data[self.byte_pos..self.byte_pos + 8]
                .try_into()
                .unwrap();
            let word = u64::from_le_bytes(bytes);
            let take_bytes = ((64 - self.bits) >> 3) as usize;
            let mask = if take_bytes == 8 {
                u64::MAX
            } else {
                (1u64 << (take_bytes * 8)) - 1
            };
            self.buf |= (word & mask) << self.bits;
            self.bits += (take_bytes as u32) * 8;
            self.byte_pos += take_bytes;
            return;
        }
        while self.bits <= 56 && self.byte_pos < self.data.len() {
            self.buf |= (self.data[self.byte_pos] as u64) << self.bits;
            self.byte_pos += 1;
            self.bits += 8;
        }
    }

    #[inline(always)]
    pub fn bits_left(&self) -> usize {
        self.bits as usize + (self.data.len() - self.byte_pos) * 8
    }

    #[inline(always)]
    pub fn peek(&mut self, n: u32) -> u32 {
        debug_assert!(n <= 32);
        if n == 0 {
            return 0;
        }
        if self.bits < n {
            self.refill();
        }
        let mask = if n == 32 { u32::MAX } else { (1u32 << n) - 1 };
        (self.buf as u32) & mask
    }

    #[inline(always)]
    pub fn consume(&mut self, n: u32) {
        debug_assert!(n <= 32);
        if n == 0 {
            return;
        }
        if self.bits < n {
            self.refill();
        }
        self.buf >>= n;
        self.bits = self.bits.saturating_sub(n);
    }

    #[inline(always)]
    pub fn read(&mut self, n: u32) -> Option<u32> {
        debug_assert!(n <= 32);
        if n == 0 {
            return Some(0);
        }
        if self.bits < n {
            self.refill();
            if self.bits < n {
                return None;
            }
        }
        let mask = if n == 32 { u32::MAX } else { (1u32 << n) - 1 };
        let v = (self.buf as u32) & mask;
        self.buf >>= n;
        self.bits -= n;
        Some(v)
    }

    #[inline(always)]
    pub fn read_bit(&mut self) -> Option<u32> {
        self.read(1)
    }

    #[inline(always)]
    pub fn read_bytes(&mut self, out: &mut [u8]) -> bool {
        for slot in out.iter_mut() {
            let Some(b) = self.read(8) else {
                return false;
            };
            *slot = b as u8;
        }
        true
    }
}

/// Fast 2-level MSB-first Huffman lookup table shared by MP3 and AAC-LC.
#[derive(Clone, Copy)]
pub struct HuffEntry {
    /// Positive `bits`: direct hit `(sym, len)`. Negative `bits`: `-sub_bits`, `sym = sub_offset`.
    pub sym: u16,
    pub bits: i8,
}

pub struct HuffTable {
    entries: Vec<HuffEntry>,
    root_bits: u32,
}

impl HuffTable {
    pub fn empty() -> Self {
        Self {
            entries: vec![HuffEntry { sym: 0, bits: 1 }],
            root_bits: 0,
        }
    }

    pub fn from_codes(codes: &[(u32, u8, u16)], root_bits: u32) -> Self {
        let mut entries = vec![HuffEntry { sym: 0, bits: 0 }; 1 << root_bits];
        Self::fill_level(&mut entries, 0, root_bits, 0, 0, codes);
        Self { entries, root_bits }
    }

    fn fill_level(
        entries: &mut Vec<HuffEntry>,
        base: usize,
        level_bits: u32,
        prefix: u32,
        prefix_len: u32,
        codes: &[(u32, u8, u16)],
    ) {
        let size = 1usize << level_bits;
        let mut max_overflow = vec![0u32; size];

        for &(code, len, sym) in codes {
            let len = len as u32;
            if len <= prefix_len {
                continue;
            }
            if prefix_len > 0 && (code >> (len - prefix_len)) != prefix {
                continue;
            }
            let rem = len - prefix_len;
            let suffix = code & ((1u32 << rem) - 1);
            if rem <= level_bits {
                let shift = level_bits - rem;
                let start = (suffix << shift) as usize;
                let count = 1usize << shift;
                for slot in &mut entries[base + start..base + start + count] {
                    *slot = HuffEntry {
                        sym,
                        bits: rem as i8,
                    };
                }
            } else {
                let idx = (suffix >> (rem - level_bits)) as usize;
                max_overflow[idx] = max_overflow[idx].max(rem - level_bits);
            }
        }

        for (idx, &ov) in max_overflow.iter().enumerate() {
            if ov == 0 {
                continue;
            }
            let sub_bits = ov.min(8);
            let sub_base = entries.len();
            entries.resize(sub_base + (1usize << sub_bits), HuffEntry { sym: 0, bits: 0 });
            entries[base + idx] = HuffEntry {
                sym: sub_base as u16,
                bits: -(sub_bits as i8),
            };
            let next_prefix = (prefix << level_bits) | (idx as u32);
            Self::fill_level(
                entries,
                sub_base,
                sub_bits,
                next_prefix,
                prefix_len + level_bits,
                codes,
            );
        }
    }

    #[inline(always)]
    pub fn decode(&self, r: &mut BitReader<'_>) -> u16 {
        let mut base = 0usize;
        let mut bits = self.root_bits;
        loop {
            let idx = r.peek(bits) as usize;
            let e = self.entries[base + idx];
            if e.bits > 0 {
                r.consume(e.bits as u32);
                return e.sym;
            }
            if e.bits == 0 {
                r.consume(1);
                return 0;
            }
            r.consume(bits);
            base = e.sym as usize;
            bits = (-e.bits) as u32;
        }
    }
}
