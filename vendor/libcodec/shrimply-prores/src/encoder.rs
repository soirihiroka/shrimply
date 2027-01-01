// SPDX-License-Identifier: LGPL-3.0-or-later

mod bits;
mod math;
mod profile;

use bits::Bits;
use math::{Block, Levels};
pub use profile::Profile;
use rayon::prelude::*;
use wide::u16x8;

const MB: usize = 16;
const SLICE_LOG2: u8 = 3;
const MAX_BLOCKS: usize = 4 << SLICE_LOG2;

/// A planar 10-bit component. Stride is measured in samples.
#[derive(Clone, Copy)]
pub struct Plane<'a> {
    pub data: &'a [u16],
    pub stride: usize,
}

struct Image<'a> {
    plane: Plane<'a>,
    width: usize,
    height: usize,
}

impl Image<'_> {
    // Repeat edge samples to fill the last macroblock.
    #[inline]
    fn row(&self, y: usize) -> &[u16] {
        let start = y.min(self.height - 1) * self.plane.stride;
        &self.plane.data[start..start + self.width]
    }

    fn transform(&self, x: usize, y: usize, weights: &Block) -> Levels {
        let rows = std::array::from_fn(|i| {
            let row = self.row(y + i);
            u16x8::from_array(if x + 8 <= self.width {
                row[x..x + 8].try_into().unwrap()
            } else {
                std::array::from_fn(|j| row[(x + j).min(self.width - 1)])
            })
        });
        math::transform(rows, weights)
    }
}

struct Slice {
    x: usize,
    y: usize,
    count: usize,
    bytes: Vec<u8>,
}

impl Slice {
    fn color(&mut self, images: &[Image], weights: &[Block; 2], q: u8) -> usize {
        let alpha = images.len() == 4;
        let header = if alpha { 8 } else { 6 };
        self.bytes.clear();
        self.bytes.resize(header, 0);
        self.bytes[0] = (header * 8) as u8;
        self.bytes[1] = q;
        for (p, image) in images[..3].iter().enumerate() {
            let subsampled = p != 0 && !alpha;
            let x = self.x >> usize::from(subsampled);
            let count = (self.count * 4) >> usize::from(subsampled);
            let mut blocks = [[wide::i16x8::ZERO; 8]; MAX_BLOCKS];
            for (i, block) in blocks[..count].iter_mut().enumerate() {
                // Luma is raster ordered within each MB, chroma is column first.
                let (bx, by) = if p == 0 {
                    ((i / 4) * 2 + i % 2, i / 2 % 2)
                } else {
                    (i / 2, i % 2)
                };
                *block = image.transform(x + bx * 8, self.y + by * 8, &weights[p.min(1)]);
            }
            let start = self.bytes.len();
            Bits::new(&mut self.bytes).color(&blocks[..count]);
            if p < header / 2 - 1 {
                let size = (self.bytes.len() - start) as u16;
                self.bytes[2 + 2 * p..4 + 2 * p].copy_from_slice(&size.to_be_bytes());
            }
        }
        self.bytes.len()
    }

    fn alpha(&mut self, image: &Image) {
        let samples = (self.y..self.y + MB).flat_map(|y| {
            let row = image.row(y);
            (self.x..self.x + self.count * MB).map(move |x| row[x.min(row.len() - 1)])
        });
        Bits::new(&mut self.bytes).alpha(samples);
    }
}

/// A reusable progressive ProRes encoder. Each packet contains one complete frame.
pub struct Encoder {
    profile: Profile,
    width: u16,
    height: u16,
    weights: [Block; 2],
    budget: usize,
    slices: Box<[Slice]>,
    packet: Vec<u8>,
}

impl Encoder {
    pub fn new(profile: Profile, width: u32, height: u32) -> Result<Self, &'static str> {
        let width = u16::try_from(width).map_err(|_| "ProRes width exceeds 65535")?;
        let height = u16::try_from(height).map_err(|_| "ProRes height exceeds 65535")?;
        if width == 0 || height == 0 {
            return Err("Empty ProRes frame");
        }
        let cols = usize::from(width).div_ceil(MB);
        let rows = usize::from(height).div_ceil(MB);
        let bits_per_mb = profile.bits_per_mb(cols * rows);
        let mut slices = Vec::new();
        for row in 0..rows {
            let mut col = 0;
            while col < cols {
                if slices.len() == usize::from(u16::MAX) {
                    return Err("Too many ProRes slices");
                }
                let count = crate::slice_width((cols - col) as u32, 1 << SLICE_LOG2) as usize;
                slices.push(Slice {
                    x: col * MB,
                    y: row * MB,
                    count,
                    bytes: Vec::new(),
                });
                col += count;
            }
        }
        Ok(Self {
            profile,
            width,
            height,
            weights: profile.matrices.map(math::weights),
            budget: bits_per_mb * cols * rows / 8,
            slices: slices.into_boxed_slice(),
            packet: Vec::new(),
        })
    }

    /// Supply Y, Cb, Cr (4:2:2), or Y, Cb, Cr, A (4:4:4:4), and the
    /// CICP primaries, transfer characteristic and matrix coefficients.
    pub fn encode(&mut self, planes: &[Plane<'_>], color: [u8; 3]) -> Result<&[u8], &'static str> {
        let alpha = self.profile.alpha();
        if planes.len() != 3 + usize::from(alpha) {
            return Err("Incorrect ProRes plane count");
        }
        let height = usize::from(self.height);
        let images = planes
            .iter()
            .enumerate()
            .map(|(i, &plane)| {
                let mut width = usize::from(self.width);
                if !alpha && i != 0 {
                    width = width.div_ceil(2);
                }
                if plane.stride < width || plane.stride > plane.data.len() / height {
                    return Err("Invalid ProRes plane stride or length");
                }
                Ok(Image {
                    plane,
                    width,
                    height,
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        // Estimate the frame-wide scale from a spread of slices. Pooling the
        // budget lets detailed areas use the space saved by flat backgrounds.
        const MAX_STEP: usize = 32;
        let step = (self.slices.len() / MAX_STEP).clamp(1, MAX_STEP);
        let min_q = if self.profile.id == 0 { 4 } else { 1 };
        let scaled = |q: u8| {
            self.weights
                .map(|block| block.map(|w| w * (1.0 / f32::from(q))))
        };
        let weights = scaled(min_q);
        let sample = self
            .slices
            .par_chunks_mut(step)
            .enumerate()
            .map(|(i, group)| {
                let index = group.len() - 1 - i % group.len();
                group[index].color(&images, &weights, min_q) * group.len()
            })
            .sum::<usize>();
        let (mut low, mut high) = (min_q, 128);
        let mut q = math::quantizer(min_q, sample, self.budget).clamp(low, high);
        loop {
            let weights = scaled(q);
            let size = self
                .slices
                .par_iter_mut()
                .map(|s| s.color(&images, &weights, q))
                .sum::<usize>();
            // Correct an unrepresentative sample in either direction. Narrow
            // the interval each pass so adjacent scales cannot oscillate.
            if size > self.budget + self.budget / 8 && q < high {
                low = q + 1;
            } else if size < self.budget * 3 / 4 && q > low {
                high = q - 1;
            } else {
                break;
            }
            q = math::quantizer(q, size, self.budget).clamp(low, high);
        }
        if let Some(image) = images.get(3) {
            self.slices.par_iter_mut().for_each(|s| s.alpha(image));
        }

        let out = &mut self.packet;
        out.clear();
        out.extend_from_slice(&[0; 4]);
        out.extend_from_slice(b"icpf");
        const HEADER: u16 = 20 + 2 * 64;
        out.extend_from_slice(&HEADER.to_be_bytes());
        out.extend_from_slice(&u16::from(alpha).to_be_bytes());
        out.extend_from_slice(b"Shrm");
        out.extend_from_slice(&self.width.to_be_bytes());
        out.extend_from_slice(&self.height.to_be_bytes());
        out.extend_from_slice(&[if alpha { 0xc0 } else { 0x80 }, 0]);
        out.extend_from_slice(&color);
        out.extend_from_slice(&[if alpha { 2 } else { 0 }, 0, 3]);
        for matrix in self.profile.matrices {
            out.extend_from_slice(matrix);
        }
        let picture = out.len();
        out.push(8 << 3);
        out.extend_from_slice(&[0; 4]);
        out.extend_from_slice(&(self.slices.len() as u16).to_be_bytes());
        out.push(SLICE_LOG2 << 4);
        for s in &self.slices {
            let size = u16::try_from(s.bytes.len()).map_err(|_| "ProRes slice too large")?;
            out.extend_from_slice(&size.to_be_bytes());
        }
        for s in &self.slices {
            out.extend_from_slice(&s.bytes);
        }
        let total = u32::try_from(out.len()).map_err(|_| "ProRes frame too large")?;
        out[0..4].copy_from_slice(&total.to_be_bytes());
        out[picture + 1..picture + 5].copy_from_slice(&(total - picture as u32).to_be_bytes());
        Ok(out)
    }
}
