//! Renderer-independent raster images and lossless output for completed frames.

mod raster;
pub use raster::{PixelData, Raster, RgbProfile};

#[cfg(feature = "codecs")]
pub mod codecs;

pub(crate) fn rgba_len([width, height]: [u32; 2]) -> Option<usize> {
    (width as usize)
        .checked_mul(height as usize)?
        .checked_mul(4)
        .filter(|&len| len > 0)
}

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

/// Decode an embedded PNG such as a font's color glyph with a bounded allocation.
pub fn decode_png(bytes: &[u8], max_pixels: usize) -> Result<Raster, String> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_limits(png::Limits {
        bytes: max_pixels.saturating_mul(8).saturating_add(4096),
    });
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().map_err(|error| error.to_string())?;
    let info = reader.info();
    if (info.width as usize)
        .checked_mul(info.height as usize)
        .is_none_or(|pixels| pixels > max_pixels)
    {
        return Err("PNG exceeds its pixel budget".into());
    }
    let mut rows = vec![0; reader.output_buffer_size().ok_or("invalid PNG size")?];
    let frame = reader
        .next_frame(&mut rows)
        .map_err(|error| error.to_string())?;
    let used = frame.buffer_size();
    let rgba = if frame.color_type == png::ColorType::Rgba {
        rows.truncate(used);
        rows
    } else {
        let mut rgba = Vec::with_capacity(frame.width as usize * frame.height as usize * 4);
        for pixel in rows[..used].chunks_exact(frame.color_type.samples()) {
            let value = match pixel {
                [r, g, b] => [*r, *g, *b, 255],
                [gray, a] => [*gray, *gray, *gray, *a],
                [gray] => [*gray, *gray, *gray, 255],
                _ => return Err("unsupported PNG channel layout".into()),
            };
            rgba.extend_from_slice(&value);
        }
        rgba
    };
    Raster::from_rgba8([frame.width, frame.height], rgba)
}

/// Encode tightly packed straight-alpha RGBA pixels as an 8-bit PNG.
pub fn encode_png(width: u32, height: u32, pixels: &[u8]) -> Result<Vec<u8>, String> {
    if rgba_len([width, height]) != Some(pixels.len()) {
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

pub const RASTER_EXTENSIONS: &[&str] = &[
    "png", "avif", "bmp", "cur", "dds", "exr", "ff", "gif", "hdr", "heic", "heif", "hif", "ico",
    "jfif", "jpeg", "jpg", "jxl", "pam", "pbm", "pgm", "pnm", "ppm", "tga", "tif", "tiff", "webp",
];
