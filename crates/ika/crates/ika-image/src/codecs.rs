//! Native image decoding, independent of presentation or GPU state.

use crate::Raster;

pub mod animation;
mod gif;
mod heif;
mod jxl;
mod raster;

pub const MAX_SOURCE_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_PIXELS: usize = 67_108_864;

pub fn validate_size([width, height]: [u32; 2], max_pixels: usize) -> Result<(), String> {
    if width == 0
        || height == 0
        || (width as usize)
            .checked_mul(height as usize)
            .is_none_or(|pixels| pixels > max_pixels.min(MAX_PIXELS))
    {
        return Err("image dimensions exceed the pixel budget".into());
    }
    Ok(())
}

/// Decode recognized bitmap formats. Unknown sources can be passed to a vector decoder.
pub fn decode(bytes: &[u8], max_pixels: usize) -> Result<Option<Raster>, String> {
    if bytes.len() > MAX_SOURCE_BYTES {
        return Err("image source exceeds its byte budget".into());
    }
    if jxl::recognizes(bytes) {
        return jxl::JpegXl::open(bytes, max_pixels)?.frame(0).map(Some);
    }
    if let Some(format) = raster::format(bytes) {
        return raster::decode(bytes, format, max_pixels).map(Some);
    }
    if gif::recognizes(bytes) {
        return gif::Gif::first_frame(bytes, max_pixels).map(Some);
    }
    if bytes.get(4..8) == Some(b"ftyp") {
        return heif::decode(bytes, max_pixels).map(Some);
    }
    Ok(None)
}
