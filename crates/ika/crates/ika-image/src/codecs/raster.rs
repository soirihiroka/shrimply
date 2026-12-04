//! Rust raster codecs preserve orientation, color profiles, and source precision.
use crate::{PixelData, Raster, RgbProfile};
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader};
use std::io::Cursor;

pub(super) fn format(bytes: &[u8]) -> Option<ImageFormat> {
    if bytes.starts_with(b"#?RGBE") {
        return Some(ImageFormat::Hdr);
    }
    if matches!(bytes.get(..4), Some(b"II+\0" | b"MM\0+")) {
        return Some(ImageFormat::Tiff);
    }
    image::guess_format(bytes).ok().filter(|format| {
        matches!(
            format,
            ImageFormat::Png
                | ImageFormat::Jpeg
                | ImageFormat::Ico
                | ImageFormat::Bmp
                | ImageFormat::Tiff
                | ImageFormat::WebP
                | ImageFormat::Hdr
                | ImageFormat::OpenExr
        )
    })
}

pub(super) fn decode(
    bytes: &[u8],
    format: ImageFormat,
    max_pixels: usize,
) -> Result<Raster, String> {
    let error = |e: image::ImageError| format!("Decode {format:?} image: {e}");
    let reader = Cursor::new(bytes);
    // Old RGBE uses an alternate signature for the same Radiance pixel format.
    let mut decoder: Box<dyn ImageDecoder + '_> =
        if format == ImageFormat::Hdr && bytes.starts_with(b"#?RGBE") {
            Box::new(image::codecs::hdr::HdrDecoder::new_nonstrict(reader).map_err(error)?)
        } else {
            Box::new(
                ImageReader::with_format(reader, format)
                    .into_decoder()
                    .map_err(error)?,
            )
        };
    let (width, height) = decoder.dimensions();
    super::validate_size([width, height], max_pixels)?;
    let mut narrow_depth = None;
    let color_space = if format == ImageFormat::Png {
        // image-rs stops at the decoded frame. Validate chunk framing and CRCs
        // through IEND; png's finish discards the compressed payload without decoding it.
        let mut options = png::DecodeOptions::default();
        options.set_skip_ancillary_crc_failures(false);
        let mut png = png::Decoder::new_with_options(Cursor::new(bytes), options)
            .read_info()
            .map_err(|e| format!("Read PNG header: {e}"))?;
        let info = png.info();
        let color_space = info
            .coding_independent_code_points
            .filter(|c| c.matrix_coefficients == 0)
            .and_then(|c| {
                let space =
                    RgbProfile::from_cicp(c.color_primaries.into(), c.transfer_function.into())?;
                if !c.is_video_full_range_image {
                    // A palette's RGB entries are always 8-bit, regardless of index depth.
                    narrow_depth = Some(if info.color_type == png::ColorType::Indexed {
                        8
                    } else {
                        info.bit_depth as u8
                    });
                }
                Some(space)
            })
            .or_else(|| info.icc_profile.as_deref().and_then(RgbProfile::from_icc))
            .or_else(|| {
                if info.srgb.is_some() || (info.gama_chunk.is_none() && info.chrm_chunk.is_none()) {
                    return None;
                }
                Some(RgbProfile::from_png(
                    info.chrm_chunk,
                    info.gama_chunk.map(png::ScaledFloat::into_value),
                ))
            });
        png.finish()
            .map_err(|e| format!("Incomplete or corrupt PNG: {e}"))?;
        color_space
    } else {
        decoder
            .icc_profile()
            .map_err(error)?
            .as_deref()
            .and_then(RgbProfile::from_icc)
    };
    let orientation = decoder.orientation().map_err(error)?;
    let mut decoded = DynamicImage::from_decoder(decoder).map_err(error)?;
    decoded.apply_orientation(orientation);
    if let Some(depth) = narrow_depth {
        let expand = panko::expand_video_range(depth);
        let mut rgba = decoded.into_rgba32f();
        for pixel in rgba.pixels_mut() {
            for sample in &mut pixel.0[..3] {
                *sample = expand(*sample);
            }
        }
        decoded = DynamicImage::ImageRgba32F(rgba);
    }
    let size = [decoded.width(), decoded.height()];
    let pixels = match decoded.color() {
        image::ColorType::Rgb32F | image::ColorType::Rgba32F => {
            PixelData::Rgba32F(decoded.into_rgba32f().into_raw().into())
        }
        image::ColorType::L16
        | image::ColorType::La16
        | image::ColorType::Rgb16
        | image::ColorType::Rgba16 => PixelData::Rgba16(decoded.into_rgba16().into_raw().into()),
        _ => PixelData::Rgba8(decoded.into_rgba8().into_raw().into()),
    };
    let color_space = color_space.unwrap_or(match pixels {
        PixelData::Rgba32F(_) => RgbProfile::LinearSrgb,
        _ => RgbProfile::Srgb,
    });
    Raster::new(size, pixels, color_space)
}
