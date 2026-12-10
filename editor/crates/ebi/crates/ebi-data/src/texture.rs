//! Bounded decoding into the shared immutable Texture value.
use crate::Limits;
use ebi_core::math::texture::{MAX_TEXTURE_DIMENSION, Texture};
use ika::image::codecs::{DecodeLimits, decode_with_limits};
use std::sync::Arc;

pub fn decode(bytes: &[u8], limits: Limits) -> Result<Arc<Texture>, String> {
    decode_bitmap(bytes, limits)?.ok_or_else(|| "unsupported bitmap format for Texture".into())
}

pub(crate) fn decode_bitmap(bytes: &[u8], limits: Limits) -> Result<Option<Arc<Texture>>, String> {
    decode_with_limits(bytes, codec_limits(limits))?
        .map(|raster| {
            let [width, height] = raster.size();
            if raster.has_float_samples() {
                Texture::from_linear(width, height, &raster.linear_rgba()?)
            } else {
                Texture::new(width, height, raster.rgba8()?)
            }
            .map(Arc::new)
        })
        .transpose()
}

pub(crate) fn codec_limits(limits: Limits) -> DecodeLimits {
    DecodeLimits {
        max_pixels: limits.max_values,
        max_dimension: MAX_TEXTURE_DIMENSION,
        max_bytes: limits.max_bytes,
    }
}
