// SPDX-License-Identifier: LGPL-3.0-or-later
// Entropy tables and scan order from SMPTE RDD 36 and FFmpeg proresdata.c
// Copyright (c) 2010–2011 Maxim Poliakovski

use super::math::Levels;
use wide::i16x8;

const DC: [u8; 7] = [4, 40, 40, 77, 77, 112, 112];
const RUN: [u8; 16] = [6, 6, 5, 5, 4, 41, 41, 41, 41, 40, 40, 40, 40, 40, 40, 76];
const LEVEL: [u8; 10] = [4, 10, 5, 6, 4, 40, 40, 40, 40, 76];
#[rustfmt::skip]
const SCAN: [usize; 64] = [
     0,  1,  8,  9,  2,  3, 10, 11,
    16, 17, 24, 25, 18, 19, 26, 27,
     4,  5, 12, 20, 13,  6,  7, 14,
    21, 28, 29, 22, 15, 23, 30, 31,
    32, 33, 40, 48, 41, 34, 35, 42,
    49, 56, 57, 50, 43, 36, 37, 44,
    51, 58, 59, 52, 45, 38, 39, 46,
    53, 60, 61, 54, 47, 55, 62, 63,
];

pub(super) struct Bits<'a> {
    out: &'a mut Vec<u8>,
    word: u64,
    used: u32,
}

impl<'a> Bits<'a> {
    pub fn new(out: &'a mut Vec<u8>) -> Self {
        Self {
            out,
            word: 0,
            used: 0,
        }
    }

    #[inline]
    fn put(&mut self, width: u32, value: u32) {
        self.word = (self.word << width) | u64::from(value);
        self.used += width;
        if self.used >= 32 {
            self.used -= 32;
            self.out
                .extend_from_slice(&((self.word >> self.used) as u32).to_be_bytes());
        }
    }

    fn finish(self) {
        let tail = ((self.word << (32 - self.used)) as u32).to_be_bytes();
        self.out
            .extend_from_slice(&tail[..self.used.div_ceil(8) as usize]);
    }

    // Hybrid Rice / exponential Golomb code. The leading zeros are
    // implicit in the difference between the bit count and payload.
    #[inline]
    fn vlc(&mut self, book: u8, value: u32) {
        let rice = u32::from(book >> 5);
        let exp = u32::from(book >> 2 & 7);
        let prefix = u32::from(book & 3) + 1;
        let split = prefix << rice;
        if value < split {
            self.put(
                (value >> rice) + rice + 1,
                (1 << rice) | (value & ((1 << rice) - 1)),
            );
        } else {
            let v = value - split + (1 << exp);
            self.put(2 * v.ilog2() + prefix + 1 - exp, v);
        }
    }

    pub fn color(mut self, levels: &[Levels]) {
        let mut active = [i16x8::ZERO; 8];
        let (mut prev, mut sign, mut book) = (0, 0, 0xb8);
        for (i, coefficients) in levels.iter().enumerate() {
            for j in 0..8 {
                active[j] |= coefficients[j];
            }
            let dc = i32::from(coefficients[0].as_array()[0]);
            let delta = dc - prev;
            let signed = (delta ^ sign) - sign;
            let code = ((signed << 1) ^ (signed >> 31)) as u32;
            self.vlc(book, code);
            prev = dc;
            sign = if i == 0 { 0 } else { delta >> 31 };
            book = DC[if i == 0 { 5 } else { code.min(6) as usize }];
        }
        let mut run = 0;
        let (mut run_book, mut level_book) = (RUN[4], LEVEL[2]);
        for &k in &SCAN[1..] {
            if active[k / 8].as_array()[k % 8] == 0 {
                run += levels.len() as u32;
                continue;
            }
            for block in levels.iter() {
                let value = block[k / 8].as_array()[k % 8];
                if value == 0 {
                    run += 1;
                    continue;
                }
                let level = u32::from(value.unsigned_abs());
                self.vlc(run_book, run);
                self.vlc(level_book, level - 1);
                self.put(1, u32::from(value < 0));
                run_book = RUN[run.min(15) as usize];
                level_book = LEVEL[level.min(9) as usize];
                run = 0;
            }
        }
        self.finish();
    }

    pub fn alpha(mut self, samples: impl Iterator<Item = u16>) {
        let mut prev = u16::MAX;
        let mut run = 0;
        for (i, sample) in samples.enumerate() {
            let opacity = (sample << 6) | (sample >> 4);
            if i != 0 {
                if opacity == prev {
                    run += 1;
                    continue;
                }
                self.run(run);
                run = 0;
            }
            let delta = opacity.wrapping_sub(prev) as i16;
            let magnitude = u32::from(delta.unsigned_abs());
            if (1..=64).contains(&magnitude) {
                self.put(8, (magnitude - 1) * 2 + u32::from(delta < 0));
            } else {
                self.put(17, 65536 | u32::from(delta as u16));
            }
            prev = opacity;
        }
        self.run(run);
        self.finish();
    }

    fn run(&mut self, count: u32) {
        match count {
            0 => self.put(1, 1),
            1..=15 => self.put(5, count),
            _ => self.put(16, count),
        }
    }
}
