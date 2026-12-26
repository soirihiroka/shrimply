//! Seeded gradient noise tables.

use crate::Vec2;

/// Integer mixer shared with Ika's Slang noise functions.
#[inline]
pub fn mix_bits(bits: u32) -> u32 {
    let bits = (bits ^ (bits >> 16)).wrapping_mul(0x7feb352d);
    let bits = (bits ^ (bits >> 15)).wrapping_mul(0x846ca68b);
    bits ^ (bits >> 16)
}

/// The SVG 1.1 Perlin lattice: 256 permutation entries followed by gradients.
/// Each cell stores the four channel x components, then the four y components.
pub fn svg_lattice(seed: i32) -> Vec<f32> {
    const CELLS: usize = 256;
    const MODULUS: i64 = i32::MAX as i64;
    let mut state = if seed <= 0 {
        1 - (i64::from(seed) % (MODULUS - 1))
    } else {
        i64::from(seed).min(MODULUS - 1)
    };
    let mut next = || {
        state = (state * 16_807) % MODULUS;
        state as usize
    };
    let mut table = vec![0.; CELLS + CELLS * 8];
    for channel in 0..4 {
        for cell in 0..CELLS {
            let value = Vec2::from_array(std::array::from_fn(|_| {
                (next() % (2 * CELLS)) as f32 - CELLS as f32
            }))
            .normalize_or_zero();
            table[CELLS + cell * 8 + channel] = value.x;
            table[CELLS + cell * 8 + 4 + channel] = value.y;
        }
    }
    for (index, entry) in table[..CELLS].iter_mut().enumerate() {
        *entry = index as f32;
    }
    for index in (1..CELLS).rev() {
        table.swap(index, next() % CELLS);
    }
    table
}
