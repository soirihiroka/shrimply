//! Portable image decoding, independent of presentation or GPU state.

use crate::Raster;

pub mod animation;
mod gif;
mod heif;
mod jxl;
mod raster;

pub const MAX_SOURCE_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_PIXELS: usize = 67_108_864;
const COLOR_WORKING_BYTES_PER_PIXEL: usize = 48;
const MAX_SOURCE_COPIES: usize = 4;

/// Conservative working-byte estimate when the caller only has encoded media and its size.
pub fn estimated_working_bytes([width, height]: [u32; 2], source_bytes: usize) -> Option<usize> {
    (width as usize)
        .checked_mul(height as usize)?
        .checked_mul(COLOR_WORKING_BYTES_PER_PIXEL)?
        .checked_add(source_bytes.checked_mul(MAX_SOURCE_COPIES)?)
}

#[derive(Clone, Copy)]
pub struct DecodeLimits {
    pub max_pixels: usize,
    pub max_dimension: u32,
    pub max_bytes: usize,
}

impl Default for DecodeLimits {
    fn default() -> Self {
        Self {
            max_pixels: MAX_PIXELS,
            max_dimension: u32::MAX,
            max_bytes: usize::MAX,
        }
    }
}

impl DecodeLimits {
    fn check_source(self, bytes: &[u8]) -> Result<(), String> {
        if bytes.len() > MAX_SOURCE_BYTES || bytes.len() > self.max_bytes {
            return Err("image source exceeds its byte budget".into());
        }
        Ok(())
    }

    fn pixel_budget(self, working_bytes_per_pixel: usize) -> usize {
        self.max_pixels
            .min(MAX_PIXELS)
            .min(self.max_bytes / working_bytes_per_pixel)
    }

    fn check_size(self, size: [u32; 2], working_bytes_per_pixel: usize) -> Result<(), String> {
        if size.into_iter().any(|side| side > self.max_dimension) {
            return Err("image dimensions exceed the maximum side length".into());
        }
        validate_size(size, self.max_pixels)?;
        let [width, height] = size.map(|side| side as usize);
        if width * height > self.max_bytes / working_bytes_per_pixel {
            return Err("decoded image exceeds the host byte budget".into());
        }
        Ok(())
    }

    fn reserve_source(self, bytes: &[u8], copies: usize) -> Result<Self, String> {
        let max_bytes = bytes
            .len()
            .checked_mul(copies)
            .and_then(|encoded| self.max_bytes.checked_sub(encoded))
            .filter(|remaining| *remaining > 0)
            .ok_or("image encoded decoder buffers exceed the host byte budget")?;
        Ok(Self { max_bytes, ..self })
    }
}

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
    decode_with_limits(
        bytes,
        DecodeLimits {
            max_pixels,
            ..Default::default()
        },
    )
}

/// Decode a still image or the default frame of a supported image sequence.
pub fn decode_with_limits(bytes: &[u8], limits: DecodeLimits) -> Result<Option<Raster>, String> {
    limits.check_source(bytes)?;
    if jxl::recognizes(bytes) {
        return jxl::JpegXl::open(bytes, limits.reserve_source(bytes, 1)?)?
            .frame(0)
            .map(Some);
    }
    if let Some(format) = raster::format(bytes) {
        return raster::decode(bytes, format, limits).map(Some);
    }
    if gif::recognizes(bytes) {
        return gif::Gif::first_frame(bytes, limits.reserve_source(bytes, 3)?).map(Some);
    }
    if bytes.get(4..8) == Some(b"ftyp") {
        return heif::decode(bytes, limits.reserve_source(bytes, 2)?).map(Some);
    }
    Ok(None)
}

/// Read raster dimensions for layout without allocating decoded pixel buffers.
/// Returns None if the source needs a full decode or is unrecognized.
pub fn probe_dimensions(bytes: &[u8], limits: DecodeLimits) -> Result<Option<[u32; 2]>, String> {
    limits.check_source(bytes)?;
    raster::format(bytes)
        .map(|format| raster::dimensions(bytes, format, limits))
        .transpose()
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
