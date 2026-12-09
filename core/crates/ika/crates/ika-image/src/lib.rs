//! Renderer-independent raster images and lossless output for completed frames.

mod raster;
pub use raster::{PixelData, Raster, RgbProfile};

#[cfg(feature = "codecs")]
pub mod codecs;

/// Inspect a PNG header without decoding image pixels.
pub fn is_animated_png(input: impl std::io::BufRead + std::io::Seek) -> bool {
    let mut decoder = png::Decoder::new(input);
    decoder.set_limits(png::Limits {
        bytes: 4 * 1024 * 1024,
    });
    decoder
        .read_info()
        .is_ok_and(|reader| reader.info().animation_control.is_some())
}

/// Encode tightly packed straight-alpha RGBA pixels as an 8-bit PNG.
pub fn encode_png(width: u32, height: u32, pixels: &[u8]) -> Result<Vec<u8>, String> {
    let bytes = (width as usize)
        .checked_mul(height as usize)
        .and_then(|size| size.checked_mul(4));
    if width == 0 || height == 0 || bytes != Some(pixels.len()) {
        return Err("invalid RGBA frame dimensions or length".into());
    }

    let mut png = Vec::new();
    let mut encoder = png::Encoder::new(&mut png, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let error = |error| format!("encode frame PNG: {error}");
    let mut writer = encoder.write_header().map_err(error)?;
    writer.write_image_data(pixels).map_err(error)?;
    writer.finish().map_err(error)?;
    Ok(png)
}
