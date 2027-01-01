use shrimply_layered_image_common::pixels::try_vec_zeroed;
mod decode;

use std::io::Cursor;
use std::sync::{Arc, Mutex};

use ika_compositing::layers::{LayerPixels, validate_canvas};
use shrimply_asset::ReadSeek;
pub use shrimply_layered_image_common::{BlendMode, Group, Node};
use tiff::decoder::{Decoder, Limits, ifd};
use tiff::tags::{ByteOrder, ExtraSamples, PhotometricInterpretation, Tag, Type};

use crate::decode::{IfdRaster, build_color_map};

const TAG_DOCUMENT_NAME: u16 = 269;
const TAG_PAGE_NAME: u16 = 285;
const TAG_X_POSITION: u16 = 286;
const TAG_Y_POSITION: u16 = 287;
const TAG_IMAGE_SOURCE_DATA: u16 = 37724;

const MAX_ADOBE_DATA_BYTES: usize = 512 * 1024 * 1024;
const MAX_ICC_BYTES: usize = 16 * 1024 * 1024;

pub type Document = shrimply_layered_image_common::Document<Raster>;
pub type Layer = shrimply_layered_image_common::Layer<Raster>;

pub struct Raster {
    kind: RasterKind,
}

enum RasterKind {
    Psd(shrimply_psd_parser::Raster),
    Ifd(IfdRaster),
}

impl Raster {
    pub fn decode(&self) -> Result<LayerPixels, String> {
        match &self.kind {
            RasterKind::Psd(r) => r.decode(),
            RasterKind::Ifd(r) => r.decode(),
        }
    }
}

fn decoder_limits() -> Limits {
    let mut limits = Limits::default();
    limits.decoding_buffer_size = 512 * 1024 * 1024;
    limits.intermediate_buffer_size = 256 * 1024 * 1024;
    limits.ifd_value_size = 16 * 1024 * 1024;
    limits
}

fn probe_adobe_layer_count(
    decoder: &mut Decoder<Box<dyn ReadSeek>>,
) -> Result<Option<u16>, String> {
    let little_endian = decoder.byte_order() == ByteOrder::LittleEndian;
    let adobe_tag = Tag::from_u16_exhaustive(TAG_IMAGE_SOURCE_DATA);
    let Some(entry) = decoder.image_ifd().find_entry(adobe_tag) else {
        return Ok(None);
    };
    let Some(total_len) = entry_byte_len(&entry) else {
        return Ok(None);
    };
    if total_len < 36 {
        return Ok(None);
    }
    let mut ifd = decoder.image_ifd();
    shrimply_psd_parser::probe_adobe_image_source_data_count(
        |offset, buf| {
            ifd.find_tag_bytes(adobe_tag, buf, offset)
                .map_err(|e| format!("could not read TIFF ImageSourceData header: {e}"))?
                .ok_or_else(|| "missing TIFF ImageSourceData tag".to_string())
        },
        total_len,
        little_endian,
    )
}

/// Fast header-only probe to determine whether a TIFF file contains multiple layers
/// (either via Adobe `ImageSourceData` tag 37724 or multiple full-resolution IFDs).
pub fn is_layered(reader: Box<dyn ReadSeek>) -> Result<bool, String> {
    let mut decoder =
        Decoder::new(reader).map_err(|e| format!("could not open TIFF header: {e}"))?;

    // Check IFD 0 for Adobe ImageSourceData (tag 37724) without reading pixel payloads.
    if let Some(count) = probe_adobe_layer_count(&mut decoder)?
        && count > 1
    {
        return Ok(true);
    }

    // Count full-resolution IFDs (skipping reduced-resolution thumbnails where bit 0 of
    // NewSubfileType is set).
    let mut full_res_count = 0usize;
    loop {
        let subfile = decoder
            .find_tag_unsigned::<u32>(Tag::NewSubfileType)
            .map_err(|e| format!("could not read TIFF NewSubfileType: {e}"))?
            .unwrap_or(0);
        if (subfile & 0x01) == 0 {
            full_res_count += 1;
            if full_res_count > 1 {
                return Ok(true);
            }
        }
        if !decoder.more_images() {
            break;
        }
        decoder
            .next_image()
            .map_err(|e| format!("could not advance TIFF IFD: {e}"))?;
    }

    Ok(false)
}

pub fn parse(bytes: &[u8]) -> Result<Document, String> {
    parse_reader(Box::new(Cursor::new(bytes.to_owned())))
}

pub fn parse_reader(reader: Box<dyn ReadSeek>) -> Result<Document, String> {
    let mut decoder = Decoder::new(reader)
        .map_err(|e| format!("could not open TIFF file: {e}"))?
        .with_limits(decoder_limits());

    // Path A: Adobe Layered TIFF (tag 37724 ImageSourceData with >= 1 layer record)
    if let Some(count) = probe_adobe_layer_count(&mut decoder)?
        && count >= 1
    {
        let little_endian = decoder.byte_order() == ByteOrder::LittleEndian;
        let (width, height) = decoder
            .dimensions()
            .map_err(|e| format!("could not read TIFF dimensions: {e}"))?;
        validate_canvas(width, height)?;
        let depth = decoder
            .find_tag_unsigned_vec::<u16>(Tag::BitsPerSample)
            .map_err(|e| format!("could not read TIFF BitsPerSample: {e}"))?
            .and_then(|v| v.first().copied())
            .unwrap_or(1);
        let photometric = decoder
            .find_tag_unsigned::<u16>(Tag::PhotometricInterpretation)
            .map_err(|e| format!("could not read TIFF PhotometricInterpretation: {e}"))?
            .ok_or_else(|| "TIFF is missing PhotometricInterpretation".to_string())?;
        let psd_color_mode = tiff_photometric_to_psd_mode(photometric, depth)?;
        let icc = read_tag_raw_bytes(&mut decoder, Tag::IccProfile, MAX_ICC_BYTES)?;
        let blob = read_tag_raw_bytes(
            &mut decoder,
            Tag::from_u16_exhaustive(TAG_IMAGE_SOURCE_DATA),
            MAX_ADOBE_DATA_BYTES,
        )?
        .ok_or_else(|| "missing TIFF ImageSourceData payload".to_string())?;

        let psd_doc = shrimply_psd_parser::parse_adobe_image_source_data(
            width,
            height,
            depth,
            psd_color_mode,
            icc.as_deref(),
            blob,
            little_endian,
        )?;
        return Ok(wrap_psd_document(psd_doc));
    }

    // Path B: Multi-IFD TIFF (e.g. GIMP multi-layer TIFF export; IFD 0 is topmost)
    struct PendingLayer {
        name: String,
        ifd_index: usize,
        width: u32,
        height: u32,
        x: i32,
        y: i32,
        color_type: tiff::ColorType,
        associated_alpha: bool,
        color_map: shrimply_layered_image_common::color::ColorMap,
        has_icc: bool,
    }

    let mut pending = Vec::new();
    let mut ifd_index = 0usize;
    let mut canvas_w = 0u32;
    let mut canvas_h = 0u32;

    loop {
        let subfile = decoder
            .find_tag_unsigned::<u32>(Tag::NewSubfileType)
            .map_err(|e| format!("could not read TIFF NewSubfileType: {e}"))?
            .unwrap_or(0);
        if (subfile & 0x01) == 0 {
            let (w, h) = decoder
                .dimensions()
                .map_err(|e| format!("could not read TIFF IFD {ifd_index} dimensions: {e}"))?;
            let color_type = decoder
                .colortype()
                .map_err(|e| format!("unsupported TIFF IFD {ifd_index} color type: {e}"))?;
            let extra_samples = decoder
                .find_tag_unsigned_vec::<u16>(Tag::ExtraSamples)
                .map_err(|e| format!("could not read TIFF ExtraSamples: {e}"))?
                .unwrap_or_default();
            let associated_alpha = extra_samples
                .first()
                .and_then(|&v| ExtraSamples::from_u16(v))
                == Some(ExtraSamples::AssociatedAlpha);

            let icc = read_tag_raw_bytes(&mut decoder, Tag::IccProfile, MAX_ICC_BYTES)?;
            let (color_map, has_icc) = build_color_map(color_type, icc.as_deref())?;

            let name = read_layer_name(&mut decoder, pending.len() + 1)?;
            let (x, y) = read_layer_position(&mut decoder)?;

            let right = (i64::from(x) + i64::from(w)).max(0);
            let bottom = (i64::from(y) + i64::from(h)).max(0);
            canvas_w = canvas_w.max(u32::try_from(right).unwrap_or(u32::MAX));
            canvas_h = canvas_h.max(u32::try_from(bottom).unwrap_or(u32::MAX));

            pending.push(PendingLayer {
                name,
                ifd_index,
                width: w,
                height: h,
                x,
                y,
                color_type,
                associated_alpha,
                color_map,
                has_icc,
            });
        }

        if !decoder.more_images() {
            break;
        }
        decoder
            .next_image()
            .map_err(|e| format!("could not advance TIFF IFD: {e}"))?;
        ifd_index += 1;
    }

    if pending.is_empty() {
        return Err("TIFF file contains no full-resolution images".into());
    }
    validate_canvas(canvas_w, canvas_h)?;

    let shared_decoder = Arc::new(Mutex::new(decoder));
    let mut output = Document::new(canvas_w, canvas_h);
    for item in pending {
        output.push_layer(Layer {
            name: item.name,
            parent: None,
            raster: Raster {
                kind: RasterKind::Ifd(IfdRaster {
                    decoder: Arc::clone(&shared_decoder),
                    ifd_index: item.ifd_index,
                    width: item.width,
                    height: item.height,
                    x: item.x,
                    y: item.y,
                    canvas_w,
                    canvas_h,
                    color_type: item.color_type,
                    associated_alpha: item.associated_alpha,
                    color_map: item.color_map,
                    has_icc: item.has_icc,
                }),
            },
            visible: true,
            opacity: u8::MAX,
            blend_mode: BlendMode::Normal,
            clipped: false,
        });
    }
    Ok(output)
}

fn wrap_psd_document(doc: shrimply_psd_parser::Document) -> Document {
    Document {
        width: doc.width,
        height: doc.height,
        layers: doc
            .layers
            .into_iter()
            .map(|l| Layer {
                name: l.name,
                parent: l.parent,
                raster: Raster {
                    kind: RasterKind::Psd(l.raster),
                },
                visible: l.visible,
                opacity: l.opacity,
                blend_mode: l.blend_mode,
                clipped: l.clipped,
            })
            .collect(),
        groups: doc.groups,
        nodes: doc.nodes,
        animation: doc.animation,
        retained_bytes: doc.retained_bytes,
    }
}

fn tiff_photometric_to_psd_mode(photometric: u16, depth: u16) -> Result<u16, String> {
    match PhotometricInterpretation::from_u16(photometric) {
        Some(PhotometricInterpretation::WhiteIsZero | PhotometricInterpretation::BlackIsZero) => {
            Ok(if depth == 1 { 0 } else { 1 })
        }
        Some(PhotometricInterpretation::RGB) => Ok(3),
        Some(PhotometricInterpretation::CMYK) => Ok(4),
        _ => Err(format!(
            "unsupported Adobe layered TIFF photometric interpretation {photometric}"
        )),
    }
}

fn entry_byte_len(entry: &ifd::Entry) -> Option<u64> {
    let elem_len: u64 = match entry.field_type() {
        Type::BYTE | Type::SBYTE | Type::ASCII | Type::UNDEFINED => 1,
        Type::SHORT | Type::SSHORT => 2,
        Type::LONG | Type::SLONG | Type::FLOAT | Type::IFD => 4,
        Type::LONG8
        | Type::SLONG8
        | Type::DOUBLE
        | Type::RATIONAL
        | Type::SRATIONAL
        | Type::IFD8 => 8,
        _ => return None,
    };
    entry.count().checked_mul(elem_len)
}

fn read_tag_raw_bytes(
    decoder: &mut Decoder<Box<dyn ReadSeek>>,
    tag: Tag,
    max_bytes: usize,
) -> Result<Option<Vec<u8>>, String> {
    let Some(entry) = decoder.image_ifd().find_entry(tag) else {
        return Ok(None);
    };
    let Some(byte_len) = entry_byte_len(&entry) else {
        return Err(format!("TIFF tag {tag:?} has invalid byte length"));
    };
    let len = usize::try_from(byte_len)
        .ok()
        .filter(|&n| n <= max_bytes)
        .ok_or_else(|| format!("TIFF tag {tag:?} exceeds byte limit ({byte_len} bytes)"))?;
    if len == 0 {
        return Ok(Some(Vec::new()));
    }
    let mut buf = try_vec_zeroed(len)?;
    let read = decoder
        .image_ifd()
        .find_tag_bytes(tag, &mut buf, 0)
        .map_err(|e| format!("could not read TIFF tag {tag:?}: {e}"))?
        .unwrap_or(0);
    buf.truncate(read);
    Ok(Some(buf))
}

fn read_layer_name(
    decoder: &mut Decoder<Box<dyn ReadSeek>>,
    fallback_index: usize,
) -> Result<String, String> {
    for tag in [
        Tag::from_u16_exhaustive(TAG_PAGE_NAME),
        Tag::from_u16_exhaustive(TAG_DOCUMENT_NAME),
    ] {
        if let Some(val) = decoder
            .find_tag(tag)
            .map_err(|e| format!("could not read TIFF layer name tag: {e}"))?
            && let Ok(s) = val.into_string()
        {
            let trimmed = s.trim_matches(char::from(0)).trim();
            if !trimmed.is_empty() {
                return Ok(trimmed.to_owned());
            }
        }
    }
    Ok(format!("Layer {fallback_index}"))
}

fn read_layer_position(decoder: &mut Decoder<Box<dyn ReadSeek>>) -> Result<(i32, i32), String> {
    let x_pos = read_tag_f64(decoder, Tag::from_u16_exhaustive(TAG_X_POSITION))?;
    let y_pos = read_tag_f64(decoder, Tag::from_u16_exhaustive(TAG_Y_POSITION))?;
    if x_pos.is_none() && y_pos.is_none() {
        return Ok((0, 0));
    }
    let default_res = match decoder
        .find_tag_unsigned::<u16>(Tag::ResolutionUnit)
        .unwrap_or(None)
    {
        Some(1) => 1.0,
        _ => 72.0,
    };
    let x_res = read_tag_f64(decoder, Tag::XResolution)?
        .filter(|&r| r > 0.0 && r.is_finite())
        .unwrap_or(default_res);
    let y_res = read_tag_f64(decoder, Tag::YResolution)?
        .filter(|&r| r > 0.0 && r.is_finite())
        .unwrap_or(default_res);
    let x = x_pos
        .filter(|p| p.is_finite())
        .map_or(0, |p| (p * x_res).round() as i32);
    let y = y_pos
        .filter(|p| p.is_finite())
        .map_or(0, |p| (p * y_res).round() as i32);
    Ok((x, y))
}

fn read_tag_f64(decoder: &mut Decoder<Box<dyn ReadSeek>>, tag: Tag) -> Result<Option<f64>, String> {
    let Some(val) = decoder
        .find_tag(tag)
        .map_err(|e| format!("could not read TIFF tag {tag:?}: {e}"))?
    else {
        return Ok(None);
    };
    let parsed = match val {
        ifd::Value::Rational(num, den) if den != 0 => Some(f64::from(num) / f64::from(den)),
        ifd::Value::SRational(num, den) if den != 0 => Some(f64::from(num) / f64::from(den)),
        ifd::Value::Float(v) => Some(f64::from(v)),
        ifd::Value::Double(v) => Some(v),
        ifd::Value::Byte(v) => Some(f64::from(v)),
        ifd::Value::Short(v) => Some(f64::from(v)),
        ifd::Value::SignedShort(v) => Some(f64::from(v)),
        ifd::Value::Unsigned(v) => Some(f64::from(v)),
        ifd::Value::Signed(v) => Some(f64::from(v)),
        ifd::Value::UnsignedBig(v) => Some(v as f64),
        ifd::Value::SignedBig(v) => Some(v as f64),
        _ => None,
    };
    Ok(parsed)
}

#[cfg(test)]
mod tests;
