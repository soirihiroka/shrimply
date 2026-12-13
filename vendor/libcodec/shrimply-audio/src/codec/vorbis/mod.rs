// SPDX-License-Identifier: LGPL-3.0-or-later

//! Pure-Rust Ogg Vorbis I decoder (LSB-first 2-level Huffman LUTs, FFT IMDCT, 1-packet seek preroll).

use std::sync::Arc;

use crate::bits::LsbBitReader;
use crate::codec::PacketDecoder;
use crate::container::{Error, Result};
use crate::math::{Imdct, vorbis_window};

/// Exact Vorbis I Floor 1 inverse dB lookup table (Section 7.2.4, 256 entries).
#[allow(clippy::excessive_precision)]
const FLOOR1_INVERSE_DB_TABLE: [f32; 256] = [
    1.0649863e-07,
    1.1341951e-07,
    1.2079015e-07,
    1.2863978e-07,
    1.3699951e-07,
    1.4590251e-07,
    1.5538408e-07,
    1.6548181e-07,
    1.7623575e-07,
    1.8768855e-07,
    1.9988561e-07,
    2.1287530e-07,
    2.2670913e-07,
    2.4144197e-07,
    2.5713223e-07,
    2.7384213e-07,
    2.9163793e-07,
    3.1059021e-07,
    3.3077411e-07,
    3.5226968e-07,
    3.7516214e-07,
    3.9954229e-07,
    4.2550680e-07,
    4.5315863e-07,
    4.8260743e-07,
    5.1396998e-07,
    5.4737065e-07,
    5.8294187e-07,
    6.2082472e-07,
    6.6116941e-07,
    7.0413592e-07,
    7.4989464e-07,
    7.9862701e-07,
    8.5052630e-07,
    9.0579828e-07,
    9.6466216e-07,
    1.0273513e-06,
    1.0941144e-06,
    1.1652161e-06,
    1.2409384e-06,
    1.3215816e-06,
    1.4074654e-06,
    1.4989305e-06,
    1.5963394e-06,
    1.7000785e-06,
    1.8105592e-06,
    1.9282195e-06,
    2.0535261e-06,
    2.1869758e-06,
    2.3290978e-06,
    2.4804557e-06,
    2.6416497e-06,
    2.8133190e-06,
    2.9961443e-06,
    3.1908506e-06,
    3.3982101e-06,
    3.6190449e-06,
    3.8542308e-06,
    4.1047004e-06,
    4.3714470e-06,
    4.6555282e-06,
    4.9580707e-06,
    5.2802740e-06,
    5.6234160e-06,
    5.9888572e-06,
    6.3780469e-06,
    6.7925283e-06,
    7.2339451e-06,
    7.7040476e-06,
    8.2047000e-06,
    8.7378876e-06,
    9.3057248e-06,
    9.9104632e-06,
    1.0554501e-05,
    1.1240392e-05,
    1.1970856e-05,
    1.2748789e-05,
    1.3577278e-05,
    1.4459606e-05,
    1.5399272e-05,
    1.6400004e-05,
    1.7465768e-05,
    1.8600792e-05,
    1.9809576e-05,
    2.1096914e-05,
    2.2467911e-05,
    2.3928002e-05,
    2.5482978e-05,
    2.7139006e-05,
    2.8902651e-05,
    3.0780908e-05,
    3.2781225e-05,
    3.4911534e-05,
    3.7180282e-05,
    3.9596466e-05,
    4.2169667e-05,
    4.4910090e-05,
    4.7828601e-05,
    5.0936773e-05,
    5.4246931e-05,
    5.7772202e-05,
    6.1526565e-05,
    6.5524908e-05,
    6.9783085e-05,
    7.4317983e-05,
    7.9147585e-05,
    8.4291040e-05,
    8.9768747e-05,
    9.5602426e-05,
    1.0181521e-04,
    1.0843174e-04,
    1.1547824e-04,
    1.2298267e-04,
    1.3097477e-04,
    1.3948625e-04,
    1.4855085e-04,
    1.5820453e-04,
    1.6848555e-04,
    1.7943469e-04,
    1.9109536e-04,
    2.0351382e-04,
    2.1673929e-04,
    2.3082423e-04,
    2.4582449e-04,
    2.6179955e-04,
    2.7881276e-04,
    2.9693158e-04,
    3.1622787e-04,
    3.3677814e-04,
    3.5866388e-04,
    3.8197188e-04,
    4.0679456e-04,
    4.3323036e-04,
    4.6138411e-04,
    4.9136745e-04,
    5.2329927e-04,
    5.5730621e-04,
    5.9352311e-04,
    6.3209358e-04,
    6.7317058e-04,
    7.1691700e-04,
    7.6350630e-04,
    8.1312324e-04,
    8.6596457e-04,
    9.2223983e-04,
    9.8217216e-04,
    1.0459992e-03,
    1.1139742e-03,
    1.1863665e-03,
    1.2634633e-03,
    1.3455702e-03,
    1.4330129e-03,
    1.5261382e-03,
    1.6253153e-03,
    1.7309374e-03,
    1.8434235e-03,
    1.9632195e-03,
    2.0908006e-03,
    2.2266726e-03,
    2.3713743e-03,
    2.5254795e-03,
    2.6895994e-03,
    2.8643847e-03,
    3.0505286e-03,
    3.2487691e-03,
    3.4598925e-03,
    3.6847358e-03,
    3.9241906e-03,
    4.1792066e-03,
    4.4507950e-03,
    4.7400328e-03,
    5.0480668e-03,
    5.3761186e-03,
    5.7254891e-03,
    6.0975636e-03,
    6.4938176e-03,
    6.9158225e-03,
    7.3652516e-03,
    7.8438871e-03,
    8.3536271e-03,
    8.8964928e-03,
    9.4746370e-03,
    1.0090352e-02,
    1.0746080e-02,
    1.1444421e-02,
    1.2188144e-02,
    1.2980198e-02,
    1.3823725e-02,
    1.4722068e-02,
    1.5678791e-02,
    1.6697687e-02,
    1.7782797e-02,
    1.8938423e-02,
    2.0169149e-02,
    2.1479854e-02,
    2.2875735e-02,
    2.4362330e-02,
    2.5945531e-02,
    2.7631618e-02,
    2.9427276e-02,
    3.1339626e-02,
    3.3376252e-02,
    3.5545228e-02,
    3.7855157e-02,
    4.0315199e-02,
    4.2935108e-02,
    4.5725273e-02,
    4.8696758e-02,
    5.1861348e-02,
    5.5231591e-02,
    5.8820850e-02,
    6.2643361e-02,
    6.6714279e-02,
    7.1049749e-02,
    7.5666962e-02,
    8.0584227e-02,
    8.5821044e-02,
    9.1398179e-02,
    9.7337747e-02,
    1.0366330e-01,
    1.1039993e-01,
    1.1757434e-01,
    1.2521498e-01,
    1.3335215e-01,
    1.4201813e-01,
    1.5124727e-01,
    1.6107617e-01,
    1.7154380e-01,
    1.8269168e-01,
    1.9456402e-01,
    2.0720788e-01,
    2.2067342e-01,
    2.3501402e-01,
    2.5028656e-01,
    2.6655159e-01,
    2.8387361e-01,
    3.0232132e-01,
    3.2196786e-01,
    3.4289114e-01,
    3.6517414e-01,
    3.8890521e-01,
    4.1417847e-01,
    4.4109412e-01,
    4.6975890e-01,
    5.0028648e-01,
    5.3279791e-01,
    5.6742212e-01,
    6.0429640e-01,
    6.4356699e-01,
    6.8538959e-01,
    7.2993007e-01,
    7.7736504e-01,
    8.2788260e-01,
    8.8168307e-01,
    9.3897980e-01,
    1.0000000e+00,
];

#[inline]
fn ilog(v: u32) -> u32 {
    if v == 0 { 0 } else { 32 - v.leading_zeros() }
}

/// Vorbis 32-bit float unpack (Section 9.2.2).
fn float32_unpack(x: u32) -> f32 {
    let mant = (x & 0x1F_FFFF) as i64;
    let sign = (x & 0x8000_0000) != 0;
    let exp = ((x & 0x7FE0_0000) >> 21) as i32;
    let m = if sign { -mant } else { mant } as f64;
    (m * 2.0f64.powi(exp - 788)) as f32
}

fn lookup1_values(entries: usize, dim: usize) -> usize {
    if dim == 0 {
        return 0;
    }
    let mut r = ((entries as f64).powf(1.0 / dim as f64)).floor() as usize;
    while (r + 1).saturating_pow(dim as u32) <= entries {
        r += 1;
    }
    while r.saturating_pow(dim as u32) > entries {
        r -= 1;
    }
    r
}

/// Fast 2-level LSB-first Huffman lookup table entry packed into 4 bytes (2x L1 cache density).
/// Layout: upper 24 bits = `sym` (or `sub_offset`), low 8 bits = `bits as i8`.
#[derive(Clone, Copy)]
#[repr(transparent)]
struct LsbHuffEntry(u32);

impl LsbHuffEntry {
    #[inline(always)]
    const fn new(sym: u32, bits: i8) -> Self {
        Self((sym << 8) | (bits as u8 as u32))
    }

    #[inline(always)]
    const fn sym(self) -> u32 {
        self.0 >> 8
    }

    #[inline(always)]
    const fn bits(self) -> i8 {
        self.0 as i8
    }
}

struct Codebook {
    dimensions: usize,
    root_bits: u32,
    root_mask: u32,
    table: Vec<LsbHuffEntry>,
    /// Pre-expanded VQ float vectors (`entries * dimensions`) when `lookup_type > 0`.
    vq: Vec<f32>,
}

impl Codebook {
    fn parse(r: &mut LsbBitReader<'_>) -> Result<Self> {
        let sync = r
            .read(24)
            .ok_or_else(|| Error::InvalidData("truncated codebook".into()))?;
        if sync != 0x56_43_42 {
            return Err(Error::InvalidData("invalid Vorbis codebook sync".into()));
        }
        let dimensions =
            r.read(16)
                .ok_or_else(|| Error::InvalidData("truncated cb dim".into()))? as usize;
        let entries = r
            .read(24)
            .ok_or_else(|| Error::InvalidData("truncated cb entries".into()))?
            as usize;
        let ordered = r
            .read_bit()
            .ok_or_else(|| Error::InvalidData("truncated cb ordered".into()))?
            != 0;

        let mut lengths = vec![0u8; entries];
        if !ordered {
            let sparse = r
                .read_bit()
                .ok_or_else(|| Error::InvalidData("truncated cb sparse".into()))?
                != 0;
            for len in &mut lengths {
                if sparse {
                    let used = r
                        .read_bit()
                        .ok_or_else(|| Error::InvalidData("truncated cb flag".into()))?
                        != 0;
                    if used {
                        *len = r
                            .read(5)
                            .ok_or_else(|| Error::InvalidData("truncated cb len".into()))?
                            as u8
                            + 1;
                    }
                } else {
                    *len = r
                        .read(5)
                        .ok_or_else(|| Error::InvalidData("truncated cb len".into()))?
                        as u8
                        + 1;
                }
            }
        } else {
            let mut cur_len = r
                .read(5)
                .ok_or_else(|| Error::InvalidData("truncated cb cur_len".into()))?
                as u8
                + 1;
            let mut cur_entry = 0usize;
            while cur_entry < entries {
                let bits = ilog((entries - cur_entry) as u32);
                let num = r
                    .read(bits)
                    .ok_or_else(|| Error::InvalidData("truncated cb run".into()))?
                    as usize;
                if cur_entry + num > entries {
                    return Err(Error::InvalidData(
                        "Vorbis ordered codebook overflow".into(),
                    ));
                }
                lengths[cur_entry..cur_entry + num].fill(cur_len);
                cur_entry += num;
                cur_len += 1;
            }
        }

        // Build Vorbis canonical Huffman codes (MSB-first tree allocation, reversed for LSB-first reader).
        let (table, root_bits) = build_vorbis_huff(&lengths)?;

        let lookup_type = r
            .read(4)
            .ok_or_else(|| Error::InvalidData("truncated cb lookup".into()))?;
        let mut vq = Vec::new();
        if lookup_type == 1 || lookup_type == 2 {
            let min_val = float32_unpack(
                r.read(32)
                    .ok_or_else(|| Error::InvalidData("truncated cb min".into()))?,
            );
            let delta_val = float32_unpack(
                r.read(32)
                    .ok_or_else(|| Error::InvalidData("truncated cb delta".into()))?,
            );
            let value_bits = r
                .read(4)
                .ok_or_else(|| Error::InvalidData("truncated cb vbits".into()))?
                + 1;
            let sequence_p = r
                .read_bit()
                .ok_or_else(|| Error::InvalidData("truncated cb seqp".into()))?
                != 0;
            let lookup_values = if lookup_type == 1 {
                lookup1_values(entries, dimensions)
            } else {
                entries * dimensions
            };
            let mut mults = Vec::with_capacity(lookup_values);
            for _ in 0..lookup_values {
                mults.push(
                    r.read(value_bits)
                        .ok_or_else(|| Error::InvalidData("truncated cb mults".into()))?,
                );
            }

            vq.resize(entries * dimensions, 0.0);
            for (e, &clen) in lengths.iter().enumerate() {
                if clen == 0 {
                    continue;
                }
                let out = &mut vq[e * dimensions..(e + 1) * dimensions];
                let mut last = 0.0f32;
                if lookup_type == 1 {
                    let mut idx_div = 1usize;
                    for slot in out.iter_mut() {
                        let m_idx = (e / idx_div) % lookup_values;
                        let val = mults[m_idx] as f32 * delta_val + min_val + last;
                        *slot = val;
                        if sequence_p {
                            last = val;
                        }
                        idx_div = idx_div.saturating_mul(lookup_values);
                    }
                } else {
                    let base = e * dimensions;
                    for (d, slot) in out.iter_mut().enumerate() {
                        let val = mults[base + d] as f32 * delta_val + min_val + last;
                        *slot = val;
                        if sequence_p {
                            last = val;
                        }
                    }
                }
            }
        } else if lookup_type != 0 {
            return Err(Error::InvalidData(
                "invalid Vorbis codebook lookup_type".into(),
            ));
        }

        let root_mask = if root_bits == 0 {
            0
        } else {
            (1u32 << root_bits) - 1
        };
        Ok(Self {
            dimensions,
            root_bits,
            root_mask,
            table,
            vq,
        })
    }

    #[inline(always)]
    fn decode_scalar(&self, r: &mut LsbBitReader<'_>) -> Option<usize> {
        let root_bits = self.root_bits;
        if r.bits_buffered() < root_bits {
            r.refill();
            if r.bits_buffered() < root_bits {
                return self.decode_scalar_eof(r);
            }
        }
        let idx = (r.buf_raw() as u32 & self.root_mask) as usize;
        let e = self.table[idx];
        let eb = e.bits();
        if eb > 0 {
            r.consume_buffered(eb as u32);
            return Some(e.sym() as usize);
        }
        self.decode_scalar_slow(r, e)
    }

    #[cold]
    #[inline(never)]
    fn decode_scalar_eof(&self, r: &mut LsbBitReader<'_>) -> Option<usize> {
        let idx = (r.buf_raw() as u32 & self.root_mask) as usize;
        let e = self.table[idx];
        let eb = e.bits();
        if eb > 0 {
            let need = eb as u32;
            if r.bits_buffered() < need {
                return None;
            }
            r.consume_buffered(need);
            return Some(e.sym() as usize);
        }
        self.decode_scalar_slow(r, e)
    }

    #[cold]
    #[inline(never)]
    fn decode_scalar_slow(&self, r: &mut LsbBitReader<'_>, mut e: LsbHuffEntry) -> Option<usize> {
        if self.root_bits == 0 {
            return Some(self.table[0].sym() as usize);
        }
        let mut bits = self.root_bits;
        loop {
            let eb = e.bits();
            if eb > 0 {
                let need = eb as u32;
                if r.bits_buffered() < need {
                    return None;
                }
                r.consume_buffered(need);
                return Some(e.sym() as usize);
            }
            if eb == 0 || r.bits_buffered() < bits {
                return None;
            }
            r.consume_buffered(bits);
            let base = e.sym() as usize;
            bits = (-eb) as u32;
            let idx = r.peek_buffered(bits) as usize;
            e = self.table[base + idx];
        }
    }
}

/// Assign canonical Vorbis Huffman codes (Section 3.2.1) and construct a 2-level LSB-first LUT.
fn build_vorbis_huff(lengths: &[u8]) -> Result<(Vec<LsbHuffEntry>, u32)> {
    // Vorbis tree construction using `marker[1..=32]` per spec Section 3.2.1.
    let mut marker = [0u32; 33];
    let mut codes: Vec<(u32, u8, u32)> = Vec::new();
    let mut single_used: Option<u32> = None;
    let mut used_count = 0usize;

    for (sym, &len) in lengths.iter().enumerate() {
        if len == 0 {
            continue;
        }
        if len > 32 {
            return Err(Error::InvalidData("Vorbis codeword length > 32".into()));
        }
        used_count += 1;
        single_used = Some(sym as u32);
        let l = len as usize;
        let entry = marker[l];
        if l < 32 && (entry >> l) != 0 {
            return Err(Error::InvalidData(
                "overspecified Vorbis Huffman tree".into(),
            ));
        }
        // Reverse bottom `l` bits so bit 0 of `rev` is the FIRST bit read from LSB stream.
        let rev = entry.reverse_bits() >> (32 - l as u32);
        codes.push((rev, len, sym as u32));

        // Update markers for lengths l..=1 and l+1..=32.
        for i in (1..=l).rev() {
            if (marker[i] & 1) != 0 {
                if i == 1 {
                    marker[1] = marker[1].wrapping_add(1);
                } else {
                    marker[i] = marker[i - 1] << 1;
                }
                break;
            }
            marker[i] += 1;
        }
        let mut prev = entry;
        for i in (l + 1)..=32 {
            if (marker[i] >> 1) == prev {
                prev = marker[i];
                marker[i] = marker[i - 1] << 1;
            } else {
                break;
            }
        }
    }

    if used_count == 0 {
        return Ok((vec![LsbHuffEntry::new(0, 0)], 0));
    }
    if used_count == 1 && codes[0].1 == 1 {
        // Single-entry codebook (Vorbis allows a 1-entry tree with length 1).
        let s = single_used.unwrap();
        return Ok((vec![LsbHuffEntry::new(s, 1), LsbHuffEntry::new(s, 1)], 1));
    }

    let max_len = codes.iter().map(|c| c.1).max().unwrap_or(1) as u32;
    let root_bits = max_len.min(10);
    let mut table = vec![LsbHuffEntry::new(0, 0); 1 << root_bits];
    fill_lsb_level(&mut table, 0, root_bits, 0, &codes);
    Ok((table, root_bits))
}

fn fill_lsb_level(
    table: &mut Vec<LsbHuffEntry>,
    base: usize,
    level_bits: u32,
    consumed: u32,
    codes: &[(u32, u8, u32)],
) {
    let size = 1usize << level_bits;
    let mask = (1u32 << level_bits) - 1;
    let mut max_overflow = vec![0u32; size];

    for &(rev_code, len, sym) in codes {
        let rem = (len as u32).saturating_sub(consumed);
        let sub = rev_code >> consumed;
        if rem <= level_bits {
            let step = 1usize << rem;
            let mut idx = (sub & ((1u32 << rem) - 1)) as usize;
            while idx < size {
                table[base + idx] = LsbHuffEntry::new(sym, rem as i8);
                idx += step;
            }
        } else {
            let idx = (sub & mask) as usize;
            max_overflow[idx] = max_overflow[idx].max(rem - level_bits);
        }
    }

    for (idx, &ov) in max_overflow.iter().enumerate() {
        if ov == 0 {
            continue;
        }
        let sub_bits = ov.min(8);
        let sub_base = table.len();
        table.resize(sub_base + (1usize << sub_bits), LsbHuffEntry::new(0, 0));
        table[base + idx] = LsbHuffEntry::new(sub_base as u32, -(sub_bits as i8));
        let sub_codes: Vec<(u32, u8, u32)> = codes
            .iter()
            .copied()
            .filter(|&(rev, len, _)| {
                (len as u32) > consumed + level_bits && (((rev >> consumed) & mask) as usize == idx)
            })
            .collect();
        fill_lsb_level(table, sub_base, sub_bits, consumed + level_bits, &sub_codes);
    }
}

enum Floor {
    Floor0 {
        order: usize,
        rate: u32,
        bark_map_size: usize,
        amp_bits: u32,
        amp_offset: u32,
        books: Vec<usize>,
    },
    Floor1 {
        multiplier: i32,
        partition_classes: Vec<usize>,
        class_dim: Vec<usize>,
        class_subclass: Vec<u32>,
        class_masterbooks: Vec<usize>,
        subclass_books: Vec<Vec<i32>>,
        x_list: Vec<u32>,
        sorted_order: Vec<usize>,
        /// `(lo_idx, hi_idx, fixed_point_ratio_q32)` where `((ady * ratio) >> 32) == (ady * (x - x_lo)) / (x_hi - x_lo)`.
        neighbors: Vec<(usize, usize, u64)>,
    },
}

struct Residue {
    res_type: u16,
    begin: usize,
    end: usize,
    partition_size: usize,
    classifications: usize,
    classbook: usize,
    books: Vec<[i32; 8]>,
    max_pass: usize,
    /// Pre-expanded classification tuples (`sym * classwords + i`) to avoid per-partition div/mod.
    class_dec: Vec<u8>,
}

struct Mapping {
    coupling_mag: Vec<usize>,
    coupling_ang: Vec<usize>,
    mux: Vec<usize>,
    submap_floor: Vec<usize>,
    submap_residue: Vec<usize>,
}

struct Mode {
    blockflag: bool,
    mapping: usize,
}

pub struct SetupData {
    channels: usize,
    blocksize: [usize; 2],
    codebooks: Vec<Codebook>,
    floors: Vec<Floor>,
    residues: Vec<Residue>,
    mappings: Vec<Mapping>,
    modes: Vec<Mode>,
}

impl std::fmt::Debug for SetupData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VorbisSetup")
            .field("channels", &self.channels)
            .field("blocksize", &self.blocksize)
            .field("modes", &self.modes.len())
            .finish()
    }
}

impl SetupData {
    pub(crate) fn mode_blockflags(&self) -> Vec<bool> {
        self.modes.iter().map(|m| m.blockflag).collect()
    }
}

pub(crate) fn parse_setup(ident: &[u8], setup: &[u8]) -> Result<SetupData> {
    if ident.len() < 30 || &ident[0..7] != b"\x01vorbis" {
        return Err(Error::InvalidData("invalid Vorbis ident header".into()));
    }
    let channels = ident[11] as usize;
    let bs_byte = ident[28];
    let bs0 = 1usize << (bs_byte & 0x0F);
    let bs1 = 1usize << (bs_byte >> 4);
    if channels == 0 || bs0 < 64 || bs1 > 8192 || bs0 > bs1 {
        return Err(Error::InvalidData(
            "invalid Vorbis blocksize/channels".into(),
        ));
    }
    if channels > 16 {
        return Err(Error::Unsupported(format!(
            "Vorbis channel count {channels} exceeds supported limit (16)"
        )));
    }
    if setup.len() < 8 || &setup[0..7] != b"\x05vorbis" {
        return Err(Error::InvalidData("invalid Vorbis setup header".into()));
    }
    let mut r = LsbBitReader::new(&setup[7..]);

    // 1. Codebooks
    let cb_count =
        r.read(8)
            .ok_or_else(|| Error::InvalidData("truncated cb count".into()))? as usize
            + 1;
    let mut codebooks = Vec::with_capacity(cb_count);
    for _ in 0..cb_count {
        codebooks.push(Codebook::parse(&mut r)?);
    }

    // 2. Time domain transforms (always zero in Vorbis I)
    let time_count =
        r.read(6)
            .ok_or_else(|| Error::InvalidData("truncated time count".into()))? as usize
            + 1;
    for _ in 0..time_count {
        if r.read(16) != Some(0) {
            return Err(Error::InvalidData(
                "non-zero Vorbis time domain transform".into(),
            ));
        }
    }

    // 3. Floors
    let floor_count =
        r.read(6)
            .ok_or_else(|| Error::InvalidData("truncated floor count".into()))? as usize
            + 1;
    let mut floors = Vec::with_capacity(floor_count);
    for _ in 0..floor_count {
        let ftype = r
            .read(16)
            .ok_or_else(|| Error::InvalidData("truncated floor type".into()))?;
        match ftype {
            0 => {
                let order = r.read(8).ok_or_else(|| Error::InvalidData("f0".into()))? as usize;
                let rate = r.read(16).ok_or_else(|| Error::InvalidData("f0".into()))?;
                let bark_map_size =
                    r.read(16).ok_or_else(|| Error::InvalidData("f0".into()))? as usize;
                let amp_bits = r.read(6).ok_or_else(|| Error::InvalidData("f0".into()))?;
                let amp_offset = r.read(8).ok_or_else(|| Error::InvalidData("f0".into()))?;
                let num_books =
                    r.read(4).ok_or_else(|| Error::InvalidData("f0".into()))? as usize + 1;
                let mut books = Vec::with_capacity(num_books);
                for _ in 0..num_books {
                    let b = r.read(8).ok_or_else(|| Error::InvalidData("f0".into()))? as usize;
                    if b >= codebooks.len() {
                        return Err(Error::InvalidData("Vorbis floor0 codebook OOB".into()));
                    }
                    books.push(b);
                }
                if bark_map_size == 0 {
                    return Err(Error::InvalidData(
                        "Vorbis floor0 bark_map_size == 0".into(),
                    ));
                }
                floors.push(Floor::Floor0 {
                    order,
                    rate,
                    bark_map_size,
                    amp_bits,
                    amp_offset,
                    books,
                });
            }
            1 => {
                let partitions = r.read(5).ok_or_else(|| Error::InvalidData("f1".into()))? as usize;
                let mut partition_classes = Vec::with_capacity(partitions);
                let mut max_class = 0usize;
                for _ in 0..partitions {
                    let c = r.read(4).ok_or_else(|| Error::InvalidData("f1".into()))? as usize;
                    max_class = max_class.max(c);
                    partition_classes.push(c);
                }
                let n_classes = max_class + 1;
                let mut class_dim = Vec::with_capacity(n_classes);
                let mut class_subclass = Vec::with_capacity(n_classes);
                let mut class_masterbooks = Vec::with_capacity(n_classes);
                let mut subclass_books = Vec::with_capacity(n_classes);
                for _ in 0..n_classes {
                    let dim =
                        r.read(3).ok_or_else(|| Error::InvalidData("f1".into()))? as usize + 1;
                    let sub = r.read(2).ok_or_else(|| Error::InvalidData("f1".into()))?;
                    let master = if sub != 0 {
                        let m = r.read(8).ok_or_else(|| Error::InvalidData("f1".into()))? as usize;
                        if m >= codebooks.len() {
                            return Err(Error::InvalidData("Vorbis floor1 masterbook OOB".into()));
                        }
                        m
                    } else {
                        0
                    };
                    let nsub = 1usize << sub;
                    let mut sbooks = Vec::with_capacity(nsub);
                    for _ in 0..nsub {
                        let sb =
                            r.read(8).ok_or_else(|| Error::InvalidData("f1".into()))? as i32 - 1;
                        if sb >= codebooks.len() as i32 {
                            return Err(Error::InvalidData(
                                "Vorbis floor1 subclass book OOB".into(),
                            ));
                        }
                        sbooks.push(sb);
                    }
                    class_dim.push(dim);
                    class_subclass.push(sub);
                    class_masterbooks.push(master);
                    subclass_books.push(sbooks);
                }
                let multiplier =
                    r.read(2).ok_or_else(|| Error::InvalidData("f1".into()))? as i32 + 1;
                let rangebits = r.read(4).ok_or_else(|| Error::InvalidData("f1".into()))?;
                let mut x_list = Vec::with_capacity(65);
                x_list.push(0);
                x_list.push(1u32 << rangebits);
                for &cls in &partition_classes {
                    for _ in 0..class_dim[cls] {
                        x_list.push(
                            r.read(rangebits)
                                .ok_or_else(|| Error::InvalidData("f1".into()))?,
                        );
                    }
                }
                if x_list.len() > 66 {
                    return Err(Error::InvalidData("Vorbis floor1 too many posts".into()));
                }
                let mut sorted_order: Vec<usize> = (0..x_list.len()).collect();
                sorted_order.sort_by_key(|&i| x_list[i]);

                // Precompute low/high neighbors + exact Q32 ratio for division-free `render_point`.
                let mut neighbors = vec![(0usize, 0usize, 0u64); x_list.len()];
                for i in 2..x_list.len() {
                    let x = x_list[i];
                    let mut lo = 0usize;
                    let mut hi = 1usize;
                    for j in 0..i {
                        let xj = x_list[j];
                        if xj < x && xj > x_list[lo] {
                            lo = j;
                        }
                        if xj > x && xj < x_list[hi] {
                            hi = j;
                        }
                    }
                    let dx = (x - x_list[lo]) as u64;
                    let adx = (x_list[hi] - x_list[lo]).max(1) as u64;
                    let num = dx << 32;
                    let ratio = num.div_ceil(adx);
                    neighbors[i] = (lo, hi, ratio);
                }
                floors.push(Floor::Floor1 {
                    multiplier,
                    partition_classes,
                    class_dim,
                    class_subclass,
                    class_masterbooks,
                    subclass_books,
                    x_list,
                    sorted_order,
                    neighbors,
                });
            }
            _ => return Err(Error::InvalidData("invalid Vorbis floor type".into())),
        }
    }

    // 4. Residues
    let res_count = r
        .read(6)
        .ok_or_else(|| Error::InvalidData("res count".into()))? as usize
        + 1;
    let mut residues = Vec::with_capacity(res_count);
    for _ in 0..res_count {
        let res_type = r
            .read(16)
            .ok_or_else(|| Error::InvalidData("res type".into()))? as u16;
        if res_type > 2 {
            return Err(Error::InvalidData("invalid Vorbis residue type".into()));
        }
        let begin = r
            .read(24)
            .ok_or_else(|| Error::InvalidData("res begin".into()))? as usize;
        let end = r
            .read(24)
            .ok_or_else(|| Error::InvalidData("res end".into()))? as usize;
        let partition_size =
            r.read(24)
                .ok_or_else(|| Error::InvalidData("res psize".into()))? as usize
                + 1;
        let classifications =
            r.read(6)
                .ok_or_else(|| Error::InvalidData("res cls".into()))? as usize
                + 1;
        let classbook =
            r.read(8)
                .ok_or_else(|| Error::InvalidData("res cbook".into()))? as usize;
        if classbook >= codebooks.len() {
            return Err(Error::InvalidData("Vorbis residue classbook OOB".into()));
        }

        let mut cascades = Vec::with_capacity(classifications);
        for _ in 0..classifications {
            let lo = r
                .read(3)
                .ok_or_else(|| Error::InvalidData("res lo".into()))?;
            let hi = if r.read_bit() == Some(1) {
                r.read(5)
                    .ok_or_else(|| Error::InvalidData("res hi".into()))?
            } else {
                0
            };
            cascades.push((hi << 3) | lo);
        }
        let mut books = vec![[-1i32; 8]; classifications];
        for (c, &casc) in cascades.iter().enumerate() {
            for (b, slot) in books[c].iter_mut().enumerate() {
                if (casc & (1 << b)) != 0 {
                    let book = r
                        .read(8)
                        .ok_or_else(|| Error::InvalidData("res book".into()))?
                        as i32;
                    if book >= codebooks.len() as i32 {
                        return Err(Error::InvalidData("Vorbis residue book OOB".into()));
                    }
                    *slot = book;
                }
            }
        }
        let mut max_pass = 0usize;
        for row in &books {
            for (pass, &b) in row.iter().enumerate() {
                if b >= 0 {
                    max_pass = max_pass.max(pass + 1);
                }
            }
        }
        let classwords = codebooks[classbook].dimensions.max(1);
        let max_syms = classifications
            .checked_pow(classwords as u32)
            .unwrap_or(0)
            .min(4096);
        let mut class_dec = Vec::new();
        if max_syms > 0 && classifications <= 255 {
            class_dec.resize(max_syms * classwords, 0);
            for sym in 0..max_syms {
                let mut tmp = sym;
                for i in (0..classwords).rev() {
                    class_dec[sym * classwords + i] = (tmp % classifications) as u8;
                    tmp /= classifications;
                }
            }
        }
        residues.push(Residue {
            res_type,
            begin,
            end,
            partition_size,
            classifications,
            classbook,
            books,
            max_pass,
            class_dec,
        });
    }

    // 5. Mappings
    let map_count = r
        .read(6)
        .ok_or_else(|| Error::InvalidData("map count".into()))? as usize
        + 1;
    let mut mappings = Vec::with_capacity(map_count);
    for _ in 0..map_count {
        if r.read(16) != Some(0) {
            return Err(Error::InvalidData("invalid Vorbis mapping type".into()));
        }
        let submaps = if r.read_bit() == Some(1) {
            r.read(4)
                .ok_or_else(|| Error::InvalidData("map sub".into()))? as usize
                + 1
        } else {
            1
        };
        let mut coupling_mag = Vec::new();
        let mut coupling_ang = Vec::new();
        if r.read_bit() == Some(1) {
            let steps =
                r.read(8)
                    .ok_or_else(|| Error::InvalidData("map coup".into()))? as usize
                    + 1;
            let ch_bits = ilog((channels - 1) as u32);
            for _ in 0..steps {
                let mag = r
                    .read(ch_bits)
                    .ok_or_else(|| Error::InvalidData("mag".into()))?
                    as usize;
                let ang = r
                    .read(ch_bits)
                    .ok_or_else(|| Error::InvalidData("ang".into()))?
                    as usize;
                if mag >= channels || ang >= channels || mag == ang {
                    return Err(Error::InvalidData("Vorbis coupling channel OOB".into()));
                }
                coupling_mag.push(mag);
                coupling_ang.push(ang);
            }
        }
        if r.read(2) != Some(0) {
            return Err(Error::InvalidData(
                "non-zero Vorbis mapping reserved".into(),
            ));
        }
        let mut mux = vec![0usize; channels];
        if submaps > 1 {
            for slot in &mut mux {
                let m = r.read(4).ok_or_else(|| Error::InvalidData("mux".into()))? as usize;
                if m >= submaps {
                    return Err(Error::InvalidData("Vorbis mapping mux OOB".into()));
                }
                *slot = m;
            }
        }
        let mut submap_floor = Vec::with_capacity(submaps);
        let mut submap_residue = Vec::with_capacity(submaps);
        for _ in 0..submaps {
            let _time = r.read(8);
            let fl = r
                .read(8)
                .ok_or_else(|| Error::InvalidData("sfloor".into()))? as usize;
            let rs = r.read(8).ok_or_else(|| Error::InvalidData("sres".into()))? as usize;
            if fl >= floors.len() || rs >= residues.len() {
                return Err(Error::InvalidData("Vorbis submap index OOB".into()));
            }
            submap_floor.push(fl);
            submap_residue.push(rs);
        }
        mappings.push(Mapping {
            coupling_mag,
            coupling_ang,
            mux,
            submap_floor,
            submap_residue,
        });
    }

    // 6. Modes
    let mode_count = r
        .read(6)
        .ok_or_else(|| Error::InvalidData("mode count".into()))? as usize
        + 1;
    let mut modes = Vec::with_capacity(mode_count);
    for _ in 0..mode_count {
        let blockflag = r
            .read_bit()
            .ok_or_else(|| Error::InvalidData("mode bf".into()))?
            != 0;
        let windowtype = r
            .read(16)
            .ok_or_else(|| Error::InvalidData("mode wt".into()))?;
        let transformtype = r
            .read(16)
            .ok_or_else(|| Error::InvalidData("mode tt".into()))?;
        let mapping = r
            .read(8)
            .ok_or_else(|| Error::InvalidData("mode map".into()))? as usize;
        if windowtype != 0 || transformtype != 0 || mapping >= mappings.len() {
            return Err(Error::InvalidData("invalid Vorbis mode".into()));
        }
        modes.push(Mode { blockflag, mapping });
    }

    Ok(SetupData {
        channels,
        blocksize: [bs0, bs1],
        codebooks,
        floors,
        residues,
        mappings,
        modes,
    })
}

pub struct VorbisDecoder {
    setup: Arc<SetupData>,
    mode_bits: u32,
    imdct: [Imdct; 2],
    win: [Vec<f32>; 2],
    /// Previous packet's right half (windowed) for overlap-add (`[ch][0..prev_bs/2]`).
    prev_right: Vec<Vec<f32>>,
    prev_bs: Option<usize>,
    /// Reusable per-packet scratch buffers (zero allocations during decode!).
    floor_buf: Vec<Vec<f32>>,
    res_buf: Vec<Vec<f32>>,
    imdct_tmp: Vec<f32>,
    planes: Vec<Vec<f32>>,
    classifications_tmp: Vec<usize>,
}

impl VorbisDecoder {
    pub(crate) fn from_setup(setup: Arc<SetupData>) -> Self {
        let bs0 = setup.blocksize[0];
        let bs1 = setup.blocksize[1];
        let ch = setup.channels;
        let mode_bits = if setup.modes.len() <= 1 {
            0
        } else {
            ilog((setup.modes.len() - 1) as u32)
        };
        let imdct = [Imdct::new(bs0, 1.0), Imdct::new(bs1, 1.0)];
        let win = [vorbis_window(bs0), vorbis_window(bs1)];

        Self {
            setup,
            mode_bits,
            imdct,
            win,
            prev_right: (0..ch).map(|_| vec![0.0f32; bs1]).collect(),
            prev_bs: None,
            floor_buf: (0..ch).map(|_| vec![0.0f32; bs1 / 2]).collect(),
            res_buf: (0..ch).map(|_| vec![0.0f32; bs1 / 2]).collect(),
            imdct_tmp: vec![0.0f32; bs1],
            planes: (0..ch).map(|_| vec![0.0f32; bs1]).collect(),
            classifications_tmp: Vec::with_capacity(2048),
        }
    }
}

impl PacketDecoder for VorbisDecoder {
    fn decode_packet(&mut self, packet: &[u8]) -> Result<usize> {
        if packet.is_empty() {
            return Ok(0);
        }
        let mut r = LsbBitReader::new(packet);
        if r.read_bit() != Some(0) {
            return Ok(0); // non-audio header packet
        }
        let mode_idx = r.read(self.mode_bits).unwrap_or(0) as usize;
        if mode_idx >= self.setup.modes.len() {
            return Err(Error::InvalidData("Vorbis mode index out of bounds".into()));
        }
        let blockflag = self.setup.modes[mode_idx].blockflag;
        let mapping_idx = self.setup.modes[mode_idx].mapping;
        let bs = self.setup.blocksize[usize::from(blockflag)];
        let n2 = bs / 2;

        let (prev_win_flag, next_win_flag) = if blockflag {
            (
                r.read_bit().unwrap_or(0) != 0,
                r.read_bit().unwrap_or(0) != 0,
            )
        } else {
            (false, false)
        };

        let ch_count = self.setup.channels;
        let mapping = &self.setup.mappings[mapping_idx];
        let mut no_residue = [false; 16];

        // 1. Decode Floors
        for ch in 0..ch_count {
            let submap = mapping.mux[ch];
            let floor_idx = mapping.submap_floor[submap];
            let floor_out = &mut self.floor_buf[ch][..n2];
            let nonzero = decode_floor(
                &mut r,
                &self.setup.floors[floor_idx],
                &self.setup.codebooks,
                floor_out,
            );
            no_residue[ch] = !nonzero;
        }

        // 2. Nonzero vector propagate across coupled channels
        for i in 0..mapping.coupling_mag.len() {
            let m = mapping.coupling_mag[i];
            let a = mapping.coupling_ang[i];
            if !no_residue[m] || !no_residue[a] {
                no_residue[m] = false;
                no_residue[a] = false;
            }
        }

        // 3. Decode Residues per submap
        let zero_all = ch_count > 2 && !mapping.coupling_mag.is_empty();
        for (ch, buf) in self.res_buf.iter_mut().enumerate().take(ch_count) {
            if zero_all || !no_residue[ch] {
                buf[..n2].fill(0.0);
            }
        }
        for s in 0..mapping.submap_residue.len() {
            let mut sub_chs = [0usize; 16];
            let mut do_not_decode = [false; 16];
            let mut sub_n = 0usize;
            for ch in 0..ch_count {
                if mapping.mux[ch] == s {
                    sub_chs[sub_n] = ch;
                    do_not_decode[sub_n] = no_residue[ch];
                    sub_n += 1;
                }
            }
            if sub_n > 0 {
                let res = &self.setup.residues[mapping.submap_residue[s]];
                decode_residue(
                    &mut r,
                    res,
                    &self.setup.codebooks,
                    &mut self.res_buf,
                    &sub_chs[..sub_n],
                    &do_not_decode[..sub_n],
                    n2,
                    &mut self.classifications_tmp,
                );
            }
        }

        // 4. Inverse polar channel coupling (reverse order)
        for i in (0..mapping.coupling_mag.len()).rev() {
            let m_ch = mapping.coupling_mag[i];
            let a_ch = mapping.coupling_ang[i];
            if m_ch == a_ch {
                continue;
            }
            let (first, second) = if m_ch < a_ch {
                let (lo, hi) = self.res_buf.split_at_mut(a_ch);
                (&mut lo[m_ch][..n2], &mut hi[0][..n2])
            } else {
                let (lo, hi) = self.res_buf.split_at_mut(m_ch);
                (&mut hi[0][..n2], &mut lo[a_ch][..n2])
            };
            for k in 0..n2 {
                let m = first[k];
                let a = second[k];
                let sign = if m > 0.0 { 1.0f32 } else { -1.0f32 };
                let a_pos = a.max(0.0);
                let a_neg = a.min(0.0);
                first[k] = m + sign * a_neg;
                second[k] = m - sign * a_pos;
            }
        }

        // 5. Dot product (floor * residue) + IMDCT + windowing + overlap-add
        let bs0 = self.setup.blocksize[0];
        let (left_start, left_end, left_win_idx) = if blockflag && !prev_win_flag {
            (bs / 4 - bs0 / 4, bs / 4 + bs0 / 4, 0usize)
        } else {
            (0, bs / 2, usize::from(blockflag))
        };
        let (right_start, right_end, right_win_idx) = if blockflag && !next_win_flag {
            (3 * bs / 4 - bs0 / 4, 3 * bs / 4 + bs0 / 4, 0usize)
        } else {
            (bs / 2, bs, usize::from(blockflag))
        };

        let out_samples = match self.prev_bs {
            None => 0,
            Some(prev) => (prev + bs) / 4,
        };
        let bs_idx = usize::from(blockflag);
        let can_fuse = self.prev_bs == Some(bs) && (!blockflag || (prev_win_flag && next_win_flag));

        for ch in 0..ch_count {
            let floor = &mut self.floor_buf[ch][..n2];
            let res = &self.res_buf[ch][..n2];

            if can_fuse {
                let out = &mut self.planes[ch][..n2];
                let prev_buf = &mut self.prev_right[ch][..n2];
                if no_residue[ch] {
                    out.copy_from_slice(prev_buf);
                    prev_buf.fill(0.0);
                } else {
                    let w = &self.win[bs_idx];
                    self.imdct[bs_idx].process_windowed_overlap_mul(
                        floor,
                        res,
                        prev_buf,
                        Some(out),
                        &w[..n2],
                        &w[n2..bs],
                    );
                }
                continue;
            }

            if no_residue[ch] {
                self.imdct_tmp[..bs].fill(0.0);
            } else {
                for (f, &rv) in floor.iter_mut().zip(res.iter()) {
                    *f *= rv;
                }
                self.imdct[bs_idx].process(floor, &mut self.imdct_tmp[..bs]);
            }

            // Apply left window slope onto `imdct_tmp[0..n2]`.
            let lw = &self.win[left_win_idx];
            let l_len = left_end - left_start;
            self.imdct_tmp[..left_start].fill(0.0);
            for i in 0..l_len {
                self.imdct_tmp[left_start + i] *= lw[i];
            }

            // Apply right window slope onto `imdct_tmp[n2..bs]`.
            let rw = &self.win[right_win_idx];
            let r_len = right_end - right_start;
            for i in 0..r_len {
                self.imdct_tmp[right_start + i] *= rw[r_len + i];
            }
            self.imdct_tmp[right_end..bs].fill(0.0);

            // Overlap-add previous packet's right half with current packet's left half.
            if let Some(prev) = self.prev_bs {
                let out = &mut self.planes[ch][..out_samples];
                let prev_buf = &self.prev_right[ch];
                let cur_left = &self.imdct_tmp[..n2];
                if prev == bs {
                    for i in 0..out_samples {
                        out[i] = prev_buf[i] + cur_left[i];
                    }
                } else if prev < bs {
                    // Short -> Long: `prev/2` samples overlap with `cur_left[left_start..left_end]`,
                    // followed by `(bs - prev)/4` un-overlapped samples.
                    let pad = (bs - prev) / 4;
                    let ov = prev / 2;
                    for i in 0..ov {
                        out[i] = prev_buf[i] + cur_left[pad + i];
                    }
                    out[ov..out_samples].copy_from_slice(&cur_left[pad + ov..n2]);
                } else {
                    // Long -> Short: `(prev - bs)/4` un-overlapped from prev, then `bs/2` overlap.
                    let pad = (prev - bs) / 4;
                    let ov = bs / 2;
                    out[..pad].copy_from_slice(&prev_buf[..pad]);
                    for i in 0..ov {
                        out[pad + i] = prev_buf[pad + i] + cur_left[i];
                    }
                }
            }

            // Save current right half (`imdct_tmp[n2..bs]`) for the next packet.
            self.prev_right[ch][..n2].copy_from_slice(&self.imdct_tmp[n2..bs]);
        }

        self.prev_bs = Some(bs);
        // Remap Vorbis I Section 4.3.9 multichannel order to SMPTE/WAVE order in-place.
        if out_samples > 0 {
            if ch_count == 3 {
                // Vorbis: FL, FC, FR -> FL, FR, FC
                self.planes.swap(1, 2);
            } else if ch_count == 6 {
                // Vorbis: FL, FC, FR, BL, BR, LFE -> FL, FR, FC, LFE, BL, BR
                self.planes.swap(1, 2);
                self.planes.swap(3, 5);
                self.planes.swap(4, 5);
            }
        }
        Ok(out_samples)
    }

    fn channels(&self) -> &[Vec<f32>] {
        &self.planes
    }

    fn reset(&mut self) {
        self.prev_bs = None;
        for b in &mut self.prev_right {
            b.fill(0.0);
        }
    }

    fn preroll_packets(&self, _packet_bytes: &[u8]) -> usize {
        // Vorbis overlap-add depends ONLY on the immediately preceding packet.
        1
    }
}

fn decode_floor(
    r: &mut LsbBitReader<'_>,
    floor: &Floor,
    codebooks: &[Codebook],
    out: &mut [f32],
) -> bool {
    match floor {
        Floor::Floor0 {
            order,
            rate,
            bark_map_size,
            amp_bits,
            amp_offset,
            books,
        } => {
            let amp = r.read(*amp_bits).unwrap_or(0);
            if amp == 0 {
                out.fill(0.0);
                return false;
            }
            let b_idx_bits = ilog(books.len() as u32);
            let b_sel = r.read(b_idx_bits).unwrap_or(0) as usize;
            if b_sel >= books.len() {
                out.fill(0.0);
                return false;
            }
            let cb = &codebooks[books[b_sel]];
            let mut coefs = vec![0.0f32; *order];
            let mut last = 0.0f32;
            let mut idx = 0usize;
            while idx < *order {
                let Some(sym) = cb.decode_scalar(r) else {
                    break;
                };
                let base = sym * cb.dimensions;
                for d in 0..cb.dimensions {
                    if idx < *order {
                        coefs[idx] = cb.vq.get(base + d).copied().unwrap_or(0.0) + last;
                        idx += 1;
                    }
                }
                if idx > 0 {
                    last = coefs[idx - 1];
                }
            }
            // Synthesize Bark LSP floor curve (Section 6.2.3).
            let bark = |f: f64| -> f64 {
                13.1 * (0.00074 * f).atan() + 2.24 * (0.0000000185 * f * f).atan() + 0.0001 * f
            };
            let n = out.len();
            let b_max = bark(0.5 * *rate as f64);
            let max_amp = ((1u64 << *amp_bits) - 1) as f64;
            let amp_db = (amp as f64 * *amp_offset as f64) / max_amp;
            for (i, slot) in out.iter_mut().enumerate() {
                let freq = 0.5 * *rate as f64 * (i as f64 + 0.5) / n as f64;
                let map_i = ((bark(freq) * *bark_map_size as f64 / b_max).floor() as usize)
                    .min(bark_map_size.saturating_sub(1));
                let omega = std::f64::consts::PI * map_i as f64 / (*bark_map_size as f64);
                let cos_w = omega.cos();
                let mut p = 1.0f64;
                let mut q = 1.0f64;
                for j in (0..*order).step_by(2) {
                    if j + 1 < *order {
                        q *= 2.0 * ((coefs[j] as f64).cos() - cos_w);
                        p *= 2.0 * ((coefs[j + 1] as f64).cos() - cos_w);
                    }
                }
                let val = if *order % 2 == 1 {
                    q *= 2.0 * ((coefs[*order - 1] as f64).cos() - cos_w);
                    p = p * p * (1.0 - cos_w * cos_w);
                    q = q * q;
                    p + q
                } else {
                    p = p * p * (1.0 - cos_w) * 0.5;
                    q = q * q * (1.0 + cos_w) * 0.5;
                    p + q
                };
                let linear_floor =
                    (amp_db / val.max(1e-30).sqrt() - *amp_offset as f64) * 0.115_129_25;
                *slot = linear_floor.exp() as f32;
            }
            true
        }
        Floor::Floor1 {
            multiplier,
            partition_classes,
            class_dim,
            class_subclass,
            class_masterbooks,
            subclass_books,
            x_list,
            sorted_order,
            neighbors,
        } => {
            if r.read_bit() != Some(1) {
                out.fill(0.0);
                return false;
            }
            const RANGE_TABLE: [i32; 4] = [256, 128, 86, 64];
            let range = RANGE_TABLE[(*multiplier as usize - 1).min(3)];
            let v_bits = ilog((range - 1) as u32);
            let mut y = [0i32; 66];
            let mut step2 = [false; 66];
            y[0] = r.read(v_bits).unwrap_or(0) as i32;
            y[1] = r.read(v_bits).unwrap_or(0) as i32;
            step2[0] = true;
            step2[1] = true;

            let mut offset = 2usize;
            for &cls in partition_classes {
                let cdim = class_dim[cls];
                let cbits = class_subclass[cls];
                let csub = (1u32 << cbits) - 1;
                let mut cval = if cbits > 0 {
                    codebooks[class_masterbooks[cls]]
                        .decode_scalar(r)
                        .unwrap_or(0) as u32
                } else {
                    0
                };
                for _ in 0..cdim {
                    let book = subclass_books[cls][(cval & csub) as usize];
                    cval >>= cbits;
                    if book >= 0 {
                        y[offset] = codebooks[book as usize].decode_scalar(r).unwrap_or(0) as i32;
                    } else {
                        y[offset] = 0;
                    }
                    offset += 1;
                }
            }

            // Step 2: Amplitude value synthesis (Section 7.2.3, division-free via precomputed Q32 ratio).
            let values = x_list.len();
            for i in 2..values {
                let (lo, hi, ratio) = neighbors[i];
                let y0 = y[lo];
                let dy = y[hi] - y0;
                let ady = dy.unsigned_abs() as u64;
                let off = ((ady * ratio) >> 32) as i32;
                let pred = if dy < 0 { y0 - off } else { y0 + off };
                let val = y[i];
                let highroom = range - pred;
                let lowroom = pred;
                let room = highroom.min(lowroom) * 2;
                if val != 0 {
                    step2[lo] = true;
                    step2[hi] = true;
                    step2[i] = true;
                    y[i] = if val >= room {
                        if highroom > lowroom {
                            val - lowroom + pred
                        } else {
                            pred - val + highroom - 1
                        }
                    } else if (val & 1) != 0 {
                        pred - ((val + 1) >> 1)
                    } else {
                        pred + (val >> 1)
                    };
                } else {
                    step2[i] = false;
                    y[i] = pred;
                }
            }

            // Step 3: Curve synthesis with piecewise linear interpolation + inverse dB LUT.
            let n = out.len();
            let mut hx = 0usize;
            let mut lx = 0usize;
            let mut ly = y[sorted_order[0]] * multiplier;
            for &idx in &sorted_order[1..] {
                if step2[idx] {
                    let hy = y[idx] * multiplier;
                    hx = (x_list[idx] as usize).min(n);
                    render_line(lx, ly, hx, hy, out);
                    lx = hx;
                    ly = hy;
                }
            }
            if hx < n {
                let val = FLOOR1_INVERSE_DB_TABLE[ly.clamp(0, 255) as usize];
                out[hx..n].fill(val);
            }
            true
        }
    }
}

#[inline]
fn render_line(x0: usize, y0: i32, x1: usize, y1: i32, out: &mut [f32]) {
    let n = out.len();
    if x0 >= n {
        return;
    }
    let end = x1.min(n);
    if end <= x0 {
        return;
    }
    let dy = y1 - y0;
    if dy == 0 {
        out[x0..end].fill(FLOOR1_INVERSE_DB_TABLE[y0.clamp(0, 255) as usize]);
        return;
    }
    let adx = (x1 - x0) as i32;
    let base = dy / adx;
    let ady = dy.abs() - base.abs() * adx;
    let sy = if dy < 0 { base - 1 } else { base + 1 };
    let mut err = 0i32;
    let mut y = y0;
    if (0..=255).contains(&y0) && (0..=255).contains(&y1) {
        out[x0] = FLOOR1_INVERSE_DB_TABLE[y as usize];
        for slot in &mut out[(x0 + 1)..end] {
            err += ady;
            if err >= adx {
                err -= adx;
                y += sy;
            } else {
                y += base;
            }
            *slot = FLOOR1_INVERSE_DB_TABLE[(y as usize) & 255];
        }
    } else {
        out[x0] = FLOOR1_INVERSE_DB_TABLE[y.clamp(0, 255) as usize];
        for slot in &mut out[(x0 + 1)..end] {
            err += ady;
            if err >= adx {
                err -= adx;
                y += sy;
            } else {
                y += base;
            }
            *slot = FLOOR1_INVERSE_DB_TABLE[y.clamp(0, 255) as usize];
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn decode_residue(
    r: &mut LsbBitReader<'_>,
    res: &Residue,
    codebooks: &[Codebook],
    res_buf: &mut [Vec<f32>],
    sub_chs: &[usize],
    do_not_decode: &[bool],
    n: usize,
    classifications: &mut Vec<usize>,
) {
    let ch_count = sub_chs.len();
    if do_not_decode.iter().all(|&skip| skip) {
        return;
    }
    let max_n = if res.res_type == 2 { n * ch_count } else { n };
    let actual_begin = res.begin.min(max_n);
    let actual_end = res.end.min(max_n);
    if actual_begin >= actual_end {
        return;
    }
    let class_cb = &codebooks[res.classbook];
    let classwords = class_cb.dimensions.max(1);
    let n_to_read = actual_end - actual_begin;
    let part_size = res.partition_size;
    let partitions_to_read = n_to_read / part_size;
    if partitions_to_read == 0 {
        return;
    }

    if res.res_type == 2 {
        // Interleaved multichannel residue (most common for stereo Vorbis!).
        classifications.clear();
        classifications.resize(partitions_to_read + classwords, 0);
        if ch_count == 2 {
            // Hoist stereo channel slice split once and keep bit reader in a local value so
            // LLVM keeps `buf`/`bits`/`byte_pos` in CPU registers across `c0`/`c1` stores!
            let (lo, hi) = res_buf.split_at_mut(sub_chs[1].max(sub_chs[0]));
            let (c0, c1): (&mut [f32], &mut [f32]) = if sub_chs[0] < sub_chs[1] {
                (&mut lo[sub_chs[0]], &mut hi[0])
            } else {
                (&mut hi[0], &mut lo[sub_chs[1]])
            };
            let mut lr = r.clone();
            'stereo_res: for pass in 0..res.max_pass {
                let mut p = 0usize;
                while p < partitions_to_read {
                    if pass == 0 {
                        let Some(mut temp) = class_cb.decode_scalar(&mut lr) else {
                            break 'stereo_res;
                        };
                        let dec_base = temp.saturating_mul(classwords);
                        if dec_base + classwords <= res.class_dec.len() {
                            for i in 0..classwords {
                                classifications[p + i] = res.class_dec[dec_base + i] as usize;
                            }
                        } else {
                            for i in (0..classwords).rev() {
                                classifications[p + i] = temp % res.classifications;
                                temp /= res.classifications;
                            }
                        }
                    }
                    for _ in 0..classwords {
                        if p >= partitions_to_read {
                            break;
                        }
                        let vqbook = res.books[classifications[p]][pass];
                        if vqbook >= 0 {
                            let cb = &codebooks[vqbook as usize];
                            let offset = actual_begin + p * part_size;
                            let dim = cb.dimensions;
                            if dim == 0 || cb.vq.is_empty() {
                                break 'stereo_res;
                            }
                            if (offset & 1) == 0 && (dim & 1) == 0 && part_size.is_multiple_of(dim)
                            {
                                let start_half = offset >> 1;
                                let end_half = (offset + part_size) >> 1;
                                let c0_part = &mut c0[start_half..end_half];
                                let c1_part = &mut c1[start_half..end_half];
                                let vq_all = &cb.vq;
                                if dim == 2 {
                                    for (s0, s1) in c0_part.iter_mut().zip(c1_part.iter_mut()) {
                                        let Some(sym) = cb.decode_scalar(&mut lr) else {
                                            break 'stereo_res;
                                        };
                                        let base = sym * 2;
                                        if base + 2 > vq_all.len() {
                                            break 'stereo_res;
                                        }
                                        *s0 += vq_all[base];
                                        *s1 += vq_all[base + 1];
                                    }
                                } else if dim == 4 {
                                    let (ch0, _) = c0_part.as_chunks_mut::<2>();
                                    let (ch1, _) = c1_part.as_chunks_mut::<2>();
                                    for (s0, s1) in ch0.iter_mut().zip(ch1.iter_mut()) {
                                        let Some(sym) = cb.decode_scalar(&mut lr) else {
                                            break 'stereo_res;
                                        };
                                        let base = sym * 4;
                                        if base + 4 > vq_all.len() {
                                            break 'stereo_res;
                                        }
                                        s0[0] += vq_all[base];
                                        s1[0] += vq_all[base + 1];
                                        s0[1] += vq_all[base + 2];
                                        s1[1] += vq_all[base + 3];
                                    }
                                } else if dim == 8 {
                                    let (ch0, _) = c0_part.as_chunks_mut::<4>();
                                    let (ch1, _) = c1_part.as_chunks_mut::<4>();
                                    for (s0, s1) in ch0.iter_mut().zip(ch1.iter_mut()) {
                                        let Some(sym) = cb.decode_scalar(&mut lr) else {
                                            break 'stereo_res;
                                        };
                                        let base = sym * 8;
                                        if base + 8 > vq_all.len() {
                                            break 'stereo_res;
                                        }
                                        s0[0] += vq_all[base];
                                        s1[0] += vq_all[base + 1];
                                        s0[1] += vq_all[base + 2];
                                        s1[1] += vq_all[base + 3];
                                        s0[2] += vq_all[base + 4];
                                        s1[2] += vq_all[base + 5];
                                        s0[3] += vq_all[base + 6];
                                        s1[3] += vq_all[base + 7];
                                    }
                                } else {
                                    let half_dim = dim >> 1;
                                    let mut idx = 0usize;
                                    let part_half = c0_part.len();
                                    while idx < part_half {
                                        let Some(sym) = cb.decode_scalar(&mut lr) else {
                                            break 'stereo_res;
                                        };
                                        let Some(vq) = vq_all.get(sym * dim..sym * dim + dim)
                                        else {
                                            break 'stereo_res;
                                        };
                                        for d in 0..half_dim {
                                            c0_part[idx + d] += vq[d * 2];
                                            c1_part[idx + d] += vq[d * 2 + 1];
                                        }
                                        idx += half_dim;
                                    }
                                }
                            } else {
                                let mut i = 0usize;
                                while i < part_size {
                                    let Some(sym) = cb.decode_scalar(&mut lr) else {
                                        break 'stereo_res;
                                    };
                                    let Some(vq) = cb.vq.get(sym * dim..sym * dim + dim) else {
                                        break 'stereo_res;
                                    };
                                    let base = offset + i;
                                    for (d, &val) in vq.iter().enumerate() {
                                        let idx = base + d;
                                        if (idx & 1) == 0 {
                                            c0[idx >> 1] += val;
                                        } else {
                                            c1[idx >> 1] += val;
                                        }
                                    }
                                    i += dim;
                                }
                            }
                        }
                        p += 1;
                    }
                }
            }
            *r = lr;
            return;
        }
        for pass in 0..8 {
            let mut p = 0usize;
            while p < partitions_to_read {
                if pass == 0 {
                    let Some(mut temp) = class_cb.decode_scalar(r) else {
                        return;
                    };
                    for i in (0..classwords).rev() {
                        classifications[p + i] = temp % res.classifications;
                        temp /= res.classifications;
                    }
                }
                for _ in 0..classwords {
                    if p >= partitions_to_read {
                        break;
                    }
                    let vqclass = classifications[p];
                    let vqbook = res.books[vqclass][pass];
                    if vqbook >= 0 {
                        let cb = &codebooks[vqbook as usize];
                        let offset = actual_begin + p * part_size;
                        let dim = cb.dimensions;
                        if dim == 0 || cb.vq.is_empty() {
                            return;
                        }
                        let mut i = 0usize;
                        while i < part_size {
                            let Some(sym) = cb.decode_scalar(r) else {
                                return;
                            };
                            let Some(vq) = cb.vq.get(sym * dim..sym * dim + dim) else {
                                return;
                            };
                            for (d, &val) in vq.iter().enumerate() {
                                let idx = offset + i + d;
                                let ch = sub_chs[idx % ch_count];
                                res_buf[ch][idx / ch_count] += val;
                            }
                            i += dim;
                        }
                    }
                    p += 1;
                }
            }
        }
        return;
    }

    // Residue type 0 or 1 (per-channel).
    let stride = partitions_to_read + classwords;
    classifications.clear();
    classifications.resize(ch_count * stride, 0);
    for pass in 0..8 {
        let mut p = 0usize;
        while p < partitions_to_read {
            if pass == 0 {
                for (j, &skip) in do_not_decode.iter().enumerate() {
                    if skip {
                        continue;
                    }
                    let Some(mut temp) = class_cb.decode_scalar(r) else {
                        return;
                    };
                    for i in (0..classwords).rev() {
                        classifications[j * stride + p + i] = temp % res.classifications;
                        temp /= res.classifications;
                    }
                }
            }
            for _ in 0..classwords {
                if p >= partitions_to_read {
                    break;
                }
                for (j, &ch) in sub_chs.iter().enumerate() {
                    if do_not_decode[j] {
                        continue;
                    }
                    let vqclass = classifications[j * stride + p];
                    let vqbook = res.books[vqclass][pass];
                    if vqbook >= 0 {
                        let cb = &codebooks[vqbook as usize];
                        let offset = actual_begin + p * part_size;
                        let dim = cb.dimensions;
                        if dim == 0 || cb.vq.is_empty() {
                            return;
                        }
                        let dst = &mut res_buf[ch];
                        if res.res_type == 0 {
                            let step = part_size / dim;
                            for i in 0..step {
                                let Some(sym) = cb.decode_scalar(r) else {
                                    return;
                                };
                                let Some(vq) = cb.vq.get(sym * dim..sym * dim + dim) else {
                                    return;
                                };
                                for (d, &val) in vq.iter().enumerate() {
                                    dst[offset + i + d * step] += val;
                                }
                            }
                        } else {
                            let mut i = 0usize;
                            while i < part_size {
                                let Some(sym) = cb.decode_scalar(r) else {
                                    return;
                                };
                                let Some(vq) = cb.vq.get(sym * dim..sym * dim + dim) else {
                                    return;
                                };
                                for (d, &val) in vq.iter().enumerate() {
                                    dst[offset + i + d] += val;
                                }
                                i += dim;
                            }
                        }
                    }
                }
                p += 1;
            }
        }
    }
}
