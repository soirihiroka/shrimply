// SPDX-License-Identifier: LGPL-3.0-or-later

//! Progressive Apple ProRes frame encoding and WebGPU decoding.

#[cfg(feature = "decode")]
mod decoder;
#[cfg(feature = "decode")]
mod packet;
#[cfg(feature = "decode")]
pub use decoder::Decoder;

#[cfg(not(target_arch = "wasm32"))]
mod encoder;
#[cfg(not(target_arch = "wasm32"))]
pub use encoder::{Encoder, Plane, Profile};

fn slice_width(remaining: u32, maximum: u32) -> u32 {
    1 << remaining.min(maximum).ilog2()
}
