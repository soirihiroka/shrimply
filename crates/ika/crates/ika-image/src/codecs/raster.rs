//! Rust raster codecs preserve orientation, color profiles, and source precision.
use super::{COLOR_WORKING_BYTES_PER_PIXEL, DecodeLimits, MAX_SOURCE_COPIES};
use crate::{PixelData, Raster, RgbProfile};
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, metadata::Orientation};
use std::io::Cursor;

const CUR_HEADER: &[u8] = b"\0\0\x02\0";

pub(super) fn format(bytes: &[u8]) -> Option<ImageFormat> {
    if bytes.starts_with(b"#?RGBE") {
        return Some(ImageFormat::Hdr);
    }
    if matches!(bytes.get(..4), Some(b"II+\0" | b"MM\0+")) {
        return Some(ImageFormat::Tiff);
    }
    if bytes.starts_with(CUR_HEADER)
        && let Some(count) = bytes.get(4..6).and_then(|count| count.try_into().ok())
    {
        let count = usize::from(u16::from_le_bytes(count));
        if count > 0 && bytes.len() > 6 + count * 16 {
            return Some(ImageFormat::Ico);
        }
    }
    match image::guess_format(bytes) {
        Ok(
            format @ (ImageFormat::Png
            | ImageFormat::Jpeg
            | ImageFormat::Ico
            | ImageFormat::Bmp
            | ImageFormat::Dds
            | ImageFormat::Farbfeld
            | ImageFormat::Pnm
            | ImageFormat::Tiff
            | ImageFormat::WebP
            | ImageFormat::Hdr
            | ImageFormat::OpenExr),
        ) => Some(format),
        Err(_) if tga_header(bytes) => Some(ImageFormat::Tga),
        _ => None,
    }
}

pub(super) fn extension(bytes: &[u8], format: ImageFormat) -> &'static str {
    match format {
        ImageFormat::Ico if bytes.starts_with(CUR_HEADER) => "cur",
        ImageFormat::Pnm => match bytes[1] {
            b'1' | b'4' => "pbm",
            b'2' | b'5' => "pgm",
            b'3' | b'6' => "ppm",
            _ => "pam",
        },
        _ => format.extensions_str()[0],
    }
}

fn tga_header(bytes: &[u8]) -> bool {
    if bytes.ends_with(b"TRUEVISION-XFILE.\0") {
        return true;
    }
    // Legacy TGA has no signature. Check the header structure before using the decoder.
    let Some(header) = bytes.first_chunk::<18>() else {
        return false;
    };
    let pixel_depth = header[16];
    let map_entries = u16::from_le_bytes([header[5], header[6]]);
    bytes.len() > header.len() + usize::from(header[0])
        && header[12..14] != [0, 0]
        && header[14..16] != [0, 0]
        && header[17] & 0xc0 == 0
        && match (header[1], header[2], pixel_depth) {
            (1, 1 | 9, 8 | 16) => map_entries != 0 && matches!(header[7], 15 | 16 | 24 | 32),
            (0, 2 | 10, 15 | 16 | 24 | 32) | (0, 3 | 11, 8 | 16) => map_entries == 0,
            _ => false,
        }
}

pub(super) fn dimensions(
    bytes: &[u8],
    format: ImageFormat,
    limits: DecodeLimits,
) -> Result<[u32; 2], String> {
    let mut decoder = open(bytes, format, limits, 4)?.decoder;
    let (width, height) = decoder.dimensions();
    let orientation = decoder
        .orientation()
        .map_err(|e| format!("Decode {format:?} orientation: {e}"))?;
    Ok(match orientation {
        Orientation::Rotate90
        | Orientation::Rotate270
        | Orientation::Rotate90FlipH
        | Orientation::Rotate270FlipH => [height, width],
        _ => [width, height],
    })
}

struct Opened<'a> {
    decoder: Box<dyn ImageDecoder + 'a>,
    limits: DecodeLimits,
    metadata_budget: usize,
}

fn open(
    bytes: &[u8],
    format: ImageFormat,
    limits: DecodeLimits,
    working_bytes_per_pixel: usize,
) -> Result<Opened<'_>, String> {
    let error = |e: image::ImageError| format!("Open {format:?} image: {e}");
    // JPEG copies its encoded stream while opening the decoder.
    let copies = if format == ImageFormat::Jpeg {
        MAX_SOURCE_COPIES
    } else {
        1
    };
    let limits = limits.reserve_source(bytes, copies)?;
    let mut decoder_limits = image::Limits::default();
    const PNG_IHDR: std::ops::Range<usize> = 12..24;
    let png_metadata_budget = if format == ImageFormat::Png {
        let header = bytes.get(PNG_IHDR).ok_or("Incomplete PNG header")?;
        if &header[..4] != b"IHDR" {
            return Err("PNG has no initial IHDR chunk".into());
        }
        let width = u32::from_be_bytes(header[4..8].try_into().expect("IHDR width"));
        let height = u32::from_be_bytes(header[8..12].try_into().expect("IHDR height"));
        limits.check_size([width, height], working_bytes_per_pixel)?;
        limits.max_bytes - width as usize * height as usize * working_bytes_per_pixel
    } else {
        limits.max_bytes
    };
    decoder_limits.max_alloc = decoder_limits
        .max_alloc
        .map(|default| default.min(png_metadata_budget as u64));
    let reader = Cursor::new(bytes);
    // Old RGBE uses an alternate signature for the same Radiance pixel format.
    let decoder: Box<dyn ImageDecoder + '_> =
        if format == ImageFormat::Hdr && bytes.starts_with(b"#?RGBE") {
            Box::new(image::codecs::hdr::HdrDecoder::new_nonstrict(reader).map_err(error)?)
        } else {
            let mut reader = ImageReader::with_format(reader, format);
            reader.limits(decoder_limits);
            Box::new(reader.into_decoder().map_err(error)?)
        };
    let (width, height) = decoder.dimensions();
    limits.check_size([width, height], working_bytes_per_pixel)?;
    Ok(Opened {
        decoder,
        limits,
        metadata_budget: png_metadata_budget,
    })
}

pub(super) fn decode(
    bytes: &[u8],
    format: ImageFormat,
    limits: DecodeLimits,
) -> Result<Raster, String> {
    let error = |e: image::ImageError| format!("Decode {format:?} image: {e}");
    const BASIC_WORKING_BYTES: usize = 16;
    let Opened {
        mut decoder,
        limits,
        metadata_budget,
    } = open(bytes, format, limits, BASIC_WORKING_BYTES)?;
    let (width, height) = decoder.dimensions();
    let mut narrow_depth = None;
    let color_space = if format == ImageFormat::Png {
        // image-rs stops at the decoded frame. Validate chunk framing and CRCs
        // through IEND; png's finish discards the compressed payload without decoding it.
        let mut options = png::DecodeOptions::default();
        options.set_skip_ancillary_crc_failures(false);
        let mut decoder = png::Decoder::new_with_options(Cursor::new(bytes), options);
        decoder.set_limits(png::Limits {
            bytes: png::Limits::default().bytes.min(metadata_budget),
        });
        let mut png = decoder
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
    let source_color = decoder.color_type();
    if color_space.is_some() || source_color.bytes_per_pixel() > source_color.channel_count() {
        limits.check_size([width, height], COLOR_WORKING_BYTES_PER_PIXEL)?;
    }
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
