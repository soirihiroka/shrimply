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

/// Encode tightly packed RGBA as JPEG, preserving RGB channels regardless of alpha.
pub fn encode_opaque_jpeg(
    [width, height]: [u32; 2],
    rgba: &[u8],
    quality: u8,
) -> Result<Vec<u8>, String> {
    validate_size([width, height], MAX_PIXELS)?;
    if rgba.len() != width as usize * height as usize * 4 {
        return Err("invalid RGBA frame length".into());
    }
    let image = image::ImageBuffer::<image::Rgba<u8>, _>::from_raw(width, height, rgba)
        .ok_or("invalid RGBA frame dimensions")?;
    let mut bytes = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, quality)
        .encode_image(&image)
        .map_err(|error| format!("Encode JPEG: {error}"))?;
    Ok(bytes)
}
