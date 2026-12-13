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
        // Branchless 64-bit load: guarantees >= 57 bits in `buf` (half the refills of 32-bit).
        if self.bits <= 56 && self.byte_pos + 8 <= self.data.len() {
            let word = u64::from_be_bytes(
                self.data[self.byte_pos..self.byte_pos + 8]
                    .try_into()
                    .unwrap(),
            );
            let take_bytes = ((64 - self.bits) >> 3) as usize;
            let take_bits = (take_bytes as u32) << 3;
            let clean = word & (!0u64 << (64 - take_bits));
            self.buf |= clean >> self.bits;
            self.bits += take_bits;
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

    /// Ensure at least `n` bits (up to 32) are buffered in `self.buf`.
    #[inline(always)]
    pub fn ensure(&mut self, n: u32) {
        if self.bits < n {
            self.refill();
        }
    }

    /// Read 1 bit assuming `ensure` was recently called (still safe on EOF).
    #[inline(always)]
    pub fn read_bit_fast(&mut self) -> u32 {
        let v = (self.buf >> 63) as u32;
        self.buf <<= 1;
        self.bits = self.bits.saturating_sub(1);
        v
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
        self.buf <<= n;
        self.bits = self.bits.saturating_sub(n);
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

    /// Decode an entire FLAC Rice partition directly from register-cached bit state.
    #[inline]
    pub fn read_rice_partition(&mut self, dst: &mut [i32], param: u32) -> bool {
        let data = self.data;
        let len = data.len();
        let mut byte_pos = self.byte_pos;
        let mut buf = self.buf;
        let mut bits = self.bits;
        let shift_rem = 64 - param;

        for slot in dst.iter_mut() {
            if bits <= 32 {
                if byte_pos + 8 <= len {
                    let word = u64::from_be_bytes(data[byte_pos..byte_pos + 8].try_into().unwrap());
                    let take_bytes = ((64 - bits) >> 3) as usize;
                    let take_bits = (take_bytes as u32) << 3;
                    let clean = word & (!0u64 << (64 - take_bits));
                    buf |= clean >> bits;
                    bits += take_bits;
                    byte_pos += take_bytes;
                } else {
                    while bits <= 56 && byte_pos < len {
                        bits += 8;
                        buf |= (data[byte_pos] as u64) << (64 - bits);
                        byte_pos += 1;
                    }
                }
            }

            let lz = buf.leading_zeros();
            let folded = if param > 0 && lz + 1 + param < bits {
                // Fast path (>99% of FLAC samples): unary + stop bit + `param` LSBs all in `buf`.
                let rem = ((buf << (lz + 1)) >> shift_rem) as u32;
                let consume = lz + 1 + param;
                buf <<= consume;
                bits -= consume;
                (lz << param) | rem
            } else {
                let q = if lz < bits {
                    let consume = lz + 1;
                    if consume == 64 {
                        buf = 0;
                        bits = 0;
                    } else {
                        buf <<= consume;
                        bits -= consume;
                    }
                    lz
                } else {
                    let mut count = bits;
                    buf = 0;
                    bits = 0;
                    loop {
                        if byte_pos + 4 <= len {
                            let word = u32::from_be_bytes([
                                data[byte_pos],
                                data[byte_pos + 1],
                                data[byte_pos + 2],
                                data[byte_pos + 3],
                            ]) as u64;
                            buf = word << 32;
                            bits = 32;
                            byte_pos += 4;
                        } else {
                            while bits <= 56 && byte_pos < len {
                                bits += 8;
                                buf |= (data[byte_pos] as u64) << (64 - bits);
                                byte_pos += 1;
                            }
                            if bits == 0 {
                                self.byte_pos = byte_pos;
                                self.buf = 0;
                                self.bits = 0;
                                return false;
                            }
                        }
                        let lz2 = buf.leading_zeros();
                        if lz2 < bits {
                            let consume = lz2 + 1;
                            if consume == 64 {
                                buf = 0;
                                bits = 0;
                            } else {
                                buf <<= consume;
                                bits -= consume;
                            }
                            break count + lz2;
                        }
                        count += bits;
                        buf = 0;
                        bits = 0;
                    }
                };
                if param == 0 {
                    q
                } else {
                    if bits < param {
                        if bits <= 32 && byte_pos + 4 <= len {
                            let word = u32::from_be_bytes([
                                data[byte_pos],
                                data[byte_pos + 1],
                                data[byte_pos + 2],
                                data[byte_pos + 3],
                            ]) as u64;
                            buf |= word << (32 - bits);
                            bits += 32;
                            byte_pos += 4;
                        } else {
                            while bits <= 56 && byte_pos < len {
                                bits += 8;
                                buf |= (data[byte_pos] as u64) << (64 - bits);
                                byte_pos += 1;
                            }
                        }
                    }
                    let rem = (buf >> shift_rem) as u32;
                    buf <<= param;
                    bits = bits.saturating_sub(param);
                    (q << param) | rem
                }
            };
            *slot = crate::math::unzigzag_i32(folded);
        }

        self.byte_pos = byte_pos;
        self.buf = buf;
        self.bits = bits;
        true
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
        if self.bits <= 56 && self.byte_pos + 8 <= self.data.len() {
            let word = u64::from_le_bytes(
                self.data[self.byte_pos..self.byte_pos + 8]
                    .try_into()
                    .unwrap(),
            );
            let take_bytes = ((64 - self.bits) >> 3) as usize;
            let take_bits = (take_bytes as u32) << 3;
            let clean = word & (!0u64 >> (64 - take_bits));
            self.buf |= clean << self.bits;
            self.bits += take_bits;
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
    pub fn bits_buffered(&self) -> u32 {
        self.bits
    }

    #[inline(always)]
    pub fn buf_raw(&self) -> u64 {
        self.buf
    }

    #[inline(always)]
    pub fn peek_buffered(&mut self, n: u32) -> u32 {
        debug_assert!(n > 0 && n <= 32);
        if self.bits < n {
            self.refill();
        }
        (self.buf as u32) & ((1u32 << n) - 1)
    }

    #[inline(always)]
    pub fn consume_buffered(&mut self, n: u32) {
        debug_assert!(n <= self.bits && n < 64);
        self.buf >>= n;
        self.bits -= n;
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
    root_shift: u32,
}

impl HuffTable {
    pub fn empty() -> Self {
        Self {
            entries: vec![HuffEntry { sym: 0, bits: 1 }; 2],
            root_bits: 1,
            root_shift: 63,
        }
    }

    pub fn from_codes(codes: &[(u32, u8, u16)], root_bits: u32) -> Self {
        let mut entries = vec![HuffEntry { sym: 0, bits: 0 }; 1 << root_bits];
        Self::fill_level(&mut entries, 0, root_bits, 0, 0, codes);
        Self {
            entries,
            root_bits,
            root_shift: 64 - root_bits,
        }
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
            entries.resize(
                sub_base + (1usize << sub_bits),
                HuffEntry { sym: 0, bits: 0 },
            );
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
        let root_bits = self.root_bits;
        if r.bits < root_bits {
            r.refill();
        }
        let idx = (r.buf >> self.root_shift) as usize;
        let e = self.entries[idx];
        if e.bits > 0 {
            let n = e.bits as u32;
            r.buf <<= n;
            r.bits = r.bits.saturating_sub(n);
            return e.sym;
        }
        self.decode_slow(r, e, root_bits)
    }

    #[cold]
    fn decode_slow(&self, r: &mut BitReader<'_>, mut e: HuffEntry, mut bits: u32) -> u16 {
        loop {
            if e.bits > 0 {
                let n = e.bits as u32;
                r.buf <<= n;
                r.bits = r.bits.saturating_sub(n);
                return e.sym;
            }
            if e.bits == 0 {
                r.buf <<= 1;
                r.bits = r.bits.saturating_sub(1);
                return 0;
            }
            r.buf <<= bits;
            r.bits = r.bits.saturating_sub(bits);
            let base = e.sym as usize;
            bits = (-e.bits) as u32;
            if r.bits < bits {
                r.refill();
            }
            let idx = (r.buf >> (64 - bits)) as usize;
            e = self.entries[base + idx];
        }
    }
}
