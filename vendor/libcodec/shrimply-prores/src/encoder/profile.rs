// SPDX-License-Identifier: LGPL-3.0-or-later
// Quantization matrices and macroblock bit budgets from FFmpeg proresenc_kostya_common.c
// Copyright (c) 2011 Anatoliy Wasserman, 2012 Konstantin Shishkov

#[rustfmt::skip]
const PROXY: [u8; 64] = [
     4,  7,  9, 11, 13, 14, 15, 63,
     7,  7, 11, 12, 14, 15, 63, 63,
     9, 11, 13, 14, 15, 63, 63, 63,
    11, 11, 13, 14, 63, 63, 63, 63,
    11, 13, 14, 63, 63, 63, 63, 63,
    13, 14, 63, 63, 63, 63, 63, 63,
    13, 63, 63, 63, 63, 63, 63, 63,
    63, 63, 63, 63, 63, 63, 63, 63,
];

#[rustfmt::skip]
const PROXY_CHROMA: [u8; 64] = [
     4,  7,  9, 11, 13, 14, 63, 63,
     7,  7, 11, 12, 14, 63, 63, 63,
     9, 11, 13, 14, 63, 63, 63, 63,
    11, 11, 13, 14, 63, 63, 63, 63,
    11, 13, 14, 63, 63, 63, 63, 63,
    13, 14, 63, 63, 63, 63, 63, 63,
    13, 63, 63, 63, 63, 63, 63, 63,
    63, 63, 63, 63, 63, 63, 63, 63,
];

#[rustfmt::skip]
const LT: [u8; 64] = [
     4,  5,  6,  7,  9, 11, 13, 15,
     5,  5,  7,  8, 11, 13, 15, 17,
     6,  7,  9, 11, 13, 15, 15, 17,
     7,  7,  9, 11, 13, 15, 17, 19,
     7,  9, 11, 13, 14, 16, 19, 23,
     9, 11, 13, 14, 16, 19, 23, 29,
     9, 11, 13, 15, 17, 21, 28, 35,
    11, 13, 16, 17, 21, 28, 35, 41,
];

#[rustfmt::skip]
const STANDARD: [u8; 64] = [
     4,  4,  5,  5,  6,  7,  7,  9,
     4,  4,  5,  6,  7,  7,  9,  9,
     5,  5,  6,  7,  7,  9,  9, 10,
     5,  5,  6,  7,  7,  9,  9, 10,
     5,  6,  7,  7,  8,  9, 10, 12,
     6,  7,  7,  8,  9, 10, 12, 15,
     6,  7,  7,  9, 10, 11, 14, 17,
     7,  7,  9, 10, 11, 14, 17, 21,
];

#[rustfmt::skip]
const HQ: [u8; 64] = [
     4,  4,  4,  4,  4,  4,  4,  4,
     4,  4,  4,  4,  4,  4,  4,  4,
     4,  4,  4,  4,  4,  4,  4,  4,
     4,  4,  4,  4,  4,  4,  4,  5,
     4,  4,  4,  4,  4,  4,  5,  5,
     4,  4,  4,  4,  4,  5,  5,  6,
     4,  4,  4,  4,  5,  5,  6,  7,
     4,  4,  4,  4,  5,  6,  7,  7,
];

#[rustfmt::skip]
const XQ: [u8; 64] = [
     2,  2,  2,  2,  2,  2,  2,  2,
     2,  2,  2,  2,  2,  2,  2,  2,
     2,  2,  2,  2,  2,  2,  2,  2,
     2,  2,  2,  2,  2,  2,  2,  3,
     2,  2,  2,  2,  2,  2,  3,  3,
     2,  2,  2,  2,  2,  3,  3,  3,
     2,  2,  2,  2,  3,  3,  3,  4,
     2,  2,  2,  2,  3,  3,  4,  4,
];

#[derive(Clone, Copy)]
pub struct Profile {
    pub id: i32,
    pub tag: [u8; 4],
    pub(super) matrices: [&'static [u8; 64]; 2],
    bits: [usize; 4],
}

impl Profile {
    pub fn named(name: &str) -> Option<Self> {
        let (id, tag, matrices, bits) = match name {
            "proxy" => (0, *b"apco", [&PROXY, &PROXY_CHROMA], [300, 242, 220, 194]),
            "lt" => (1, *b"apcs", [&LT; 2], [720, 560, 490, 440]),
            "standard" => (2, *b"apcn", [&STANDARD; 2], [1050, 808, 710, 632]),
            "hq" => (3, *b"apch", [&HQ; 2], [1566, 1216, 1070, 950]),
            "4444" => (4, *b"ap4h", [&HQ; 2], [2350, 1828, 1600, 1425]),
            "4444xq" => (5, *b"ap4x", [&XQ, &HQ], [3525, 2742, 2400, 2137]),
            _ => return None,
        };
        Some(Self {
            id,
            tag,
            matrices,
            bits,
        })
    }

    pub fn alpha(self) -> bool {
        self.id >= 4
    }

    pub(super) fn bits_per_mb(self, macroblocks: usize) -> usize {
        self.bits[[1620, 2700, 6075].partition_point(|&limit| limit < macroblocks)]
    }
}
