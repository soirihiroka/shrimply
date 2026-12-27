mod decode;
mod io;

use std::io::{Cursor, Read, Seek};
use std::sync::{Arc, Mutex};

use ika_compositing::layers::{LayerPixels, validate_canvas};
use shrimply_asset::ReadSeek;
pub use shrimply_layered_image_common::{BlendMode, Group, Node};

use crate::decode::{ChannelLoc, ColorMode, DocInfo, MaskSpec, RasterSource, Rect, decode_raster};
use crate::io::{
    Endian, align_tagged_block, checked_end, is_tagged_sig, is_wide_tagged_block, read_array,
    read_u8, read_vec, seek_to, stream_len, stream_pos, tagged_key,
};

const ADOBE_DATA_BLOCK_V1: &[u8; 36] = b"Adobe Photoshop Document Data Block\0";
const ADOBE_DATA_BLOCK_V2: &[u8; 36] = b"Adobe Photoshop Document Data V0002\0";
const MAX_ICC_BYTES: usize = 16 * 1024 * 1024;
const MAX_LAYER_COUNT: usize = 16_384;

pub type Document = shrimply_layered_image_common::Document<Raster>;
pub type Layer = shrimply_layered_image_common::Layer<Raster>;

pub struct Raster {
    doc: Arc<DocInfo>,
    source: RasterSource,
}

impl Raster {
    pub fn decode(&self) -> Result<LayerPixels, String> {
        decode_raster(&self.doc, &self.source)
    }
}

pub fn parse(bytes: &[u8]) -> Result<Document, String> {
    parse_reader(Box::new(Cursor::new(bytes.to_owned())))
}

pub fn parse_reader(mut reader: Box<dyn ReadSeek>) -> Result<Document, String> {
    let total_len = stream_len(&mut reader)?;
    seek_to(&mut reader, 0)?;

    // Section 1: File Header (26 bytes, Big-Endian)
    let sig = read_array::<4>(&mut reader)?;
    if &sig != b"8BPS" {
        return Err("not a PSD/PSB file (invalid signature)".into());
    }
    let version = Endian::Big.read_u16(&mut reader)?;
    let is_psb = match version {
        1 => false,
        2 => true,
        other => return Err(format!("unsupported PSD version {other}")),
    };
    let _reserved = read_array::<6>(&mut reader)?;
    let channel_count = Endian::Big.read_u16(&mut reader)?;
    if channel_count == 0 {
        return Err("PSD header declares zero channels".into());
    }
    let height = Endian::Big.read_u32(&mut reader)?;
    let width = Endian::Big.read_u32(&mut reader)?;
    validate_canvas(width, height)?;
    let depth = Endian::Big.read_u16(&mut reader)?;
    let color_mode_id = Endian::Big.read_u16(&mut reader)?;
    let color_mode = ColorMode::from_u16(color_mode_id, depth)?;

    // Section 2: Color Mode Data
    let color_data_len = u64::from(Endian::Big.read_u32(&mut reader)?);
    let color_data_start = stream_pos(&mut reader)?;
    let color_data_end = checked_end(color_data_start, color_data_len, total_len)?;
    let palette = if color_mode == ColorMode::Indexed {
        if color_data_len < 768 {
            return Err("indexed PSD has truncated color mode palette".into());
        }
        let mut table = [0u8; 768];
        reader
            .read_exact(&mut table)
            .map_err(|e| format!("failed to read PSD palette: {e}"))?;
        Some(Arc::new(table))
    } else {
        None
    };
    seek_to(&mut reader, color_data_end)?;

    // Section 3: Image Resources (ICC profile 1039, Indexed transparency 1047)
    let res_len = u64::from(Endian::Big.read_u32(&mut reader)?);
    let res_start = stream_pos(&mut reader)?;
    let res_end = checked_end(res_start, res_len, total_len)?;
    let (icc_profile, transparent_index) = parse_image_resources(&mut reader, res_end)?;
    seek_to(&mut reader, res_end)?;

    // Section 4: Layer and Mask Information
    let lm_len = Endian::Big.read_len(&mut reader, is_psb)?;
    let lm_start = stream_pos(&mut reader)?;
    let lm_end = checked_end(lm_start, lm_len, total_len)?;

    let mut parsed_records: Vec<LayerRecord> = Vec::new();
    let mut has_merged_alpha = false;

    if lm_len >= if is_psb { 8 } else { 4 } {
        let layer_info_len = Endian::Big.read_len(&mut reader, is_psb)?;
        let layer_info_start = stream_pos(&mut reader)?;
        let layer_info_end = checked_end(layer_info_start, layer_info_len, lm_end)?;

        if layer_info_len > 0 {
            let (records, merged_alpha) = parse_layer_info(
                &mut reader,
                Endian::Big,
                is_psb,
                layer_info_start,
                layer_info_end,
            )?;
            parsed_records = records;
            has_merged_alpha |= merged_alpha;
        }
        seek_to(&mut reader, layer_info_end)?;

        // Global Layer Mask Info (4-byte length in both PSD and PSB)
        let pos = stream_pos(&mut reader)?;
        if pos + 4 <= lm_end {
            let global_mask_len = u64::from(Endian::Big.read_u32(&mut reader)?);
            let global_mask_end = checked_end(pos + 4, global_mask_len, lm_end)?;
            seek_to(&mut reader, global_mask_end)?;
        }

        // Global Additional Layer Information (Lr16, Lr32, Layr, Mtrn, Mt16, Mt32)
        let mut block_pos = stream_pos(&mut reader)?;
        while block_pos + 12 <= lm_end {
            let sig = read_array::<4>(&mut reader)?;
            if !is_tagged_sig(sig) {
                break;
            }
            let key = tagged_key(sig, read_array(&mut reader)?);
            let wide = is_wide_tagged_block(sig, key, is_psb);
            if stream_pos(&mut reader)? + if wide { 8 } else { 4 } > lm_end {
                break;
            }
            let block_len = Endian::Big.read_len(&mut reader, wide)?;
            let block_start = stream_pos(&mut reader)?;
            let block_end = checked_end(block_start, block_len, lm_end)?;

            if matches!(&key, b"Mtrn" | b"Mt16" | b"Mt32") {
                has_merged_alpha = true;
            } else if parsed_records.is_empty() && matches!(&key, b"Lr16" | b"Lr32" | b"Layr") {
                let (records, merged_alpha) =
                    parse_layer_info(&mut reader, Endian::Big, is_psb, block_start, block_end)?;
                parsed_records = records;
                has_merged_alpha |= merged_alpha;
            }

            block_pos = align_tagged_block(&mut reader, block_end, block_len, lm_end, true)?;
        }
    }
    seek_to(&mut reader, lm_end)?;

    // Section 5 starts at `lm_end` (Merged Image Data).
    let (color_map, linear_f32_to_srgb) =
        DocInfo::build_color_map(color_mode, depth, icc_profile.as_deref())?;
    let doc_info = Arc::new(DocInfo {
        reader: Arc::new(Mutex::new(reader)),
        width,
        height,
        depth,
        color_mode,
        is_psb,
        endian: Endian::Big,
        sample_endian: Endian::Big,
        color_map,
        linear_f32_to_srgb,
        palette,
        transparent_index,
    });

    if parsed_records.is_empty() {
        let raster = Raster {
            doc: doc_info,
            source: RasterSource::Merged {
                offset: lm_end,
                channel_count,
                has_alpha: has_merged_alpha,
                white_matted: has_merged_alpha,
            },
        };
        return Ok(Document {
            width,
            height,
            animation: None,
            retained_bytes: 0,
            layers: vec![Layer {
                name: "Background".into(),
                parent: None,
                raster,
                visible: true,
                opacity: u8::MAX,
                blend_mode: BlendMode::Normal,
                clipped: false,
            }],
            groups: Vec::new(),
            nodes: vec![Node::Layer(0)],
        });
    }

    build_document(doc_info, parsed_records)
}

fn adobe_header_is_psb(prefix: &[u8]) -> Option<bool> {
    let head = prefix.get(..36)?;
    if head == ADOBE_DATA_BLOCK_V1 {
        Some(false)
    } else if head == ADOBE_DATA_BLOCK_V2 {
        Some(true)
    } else {
        None
    }
}

struct AdobeLayerBlock {
    is_psb: bool,
    endian: Endian,
    key: [u8; 4],
    layer_count: u16,
    reversed_codes: bool,
    payload_start: u64,
    payload_end: u64,
}

fn find_adobe_layer_block(
    mut read_at: impl FnMut(u64, &mut [u8]) -> Result<usize, String>,
    total_len: u64,
    little_endian: bool,
) -> Result<Option<AdobeLayerBlock>, String> {
    if total_len < 36 {
        return Ok(None);
    }
    let mut header = [0u8; 36];
    if read_at(0, &mut header)? < 36 {
        return Ok(None);
    }
    let Some(is_psb) = adobe_header_is_psb(&header) else {
        return Ok(None);
    };

    let mut endian = if little_endian {
        Endian::Little
    } else {
        Endian::Big
    };
    let mut endian_checked = false;
    let mut pos = 36u64;

    while pos + 12 <= total_len {
        let mut head = [0u8; 16];
        let to_read = (total_len - pos).min(16) as usize;
        let got = read_at(pos, &mut head[..to_read])?;
        if got < 12 {
            break;
        }
        let sig = [head[0], head[1], head[2], head[3]];
        if !is_tagged_sig(sig) {
            break;
        }
        let key = tagged_key(sig, [head[4], head[5], head[6], head[7]]);
        if matches!(&sig, b"MIB8" | b"46B8") {
            endian = Endian::Little;
        }
        let wide = is_wide_tagged_block(sig, key, is_psb);
        let hdr_len = if wide { 16usize } else { 12usize };
        if got < hdr_len {
            break;
        }
        let mut block_len = if wide {
            endian.u64_from_bytes(head[8..16].try_into().unwrap())
        } else {
            u64::from(endian.u32_from_bytes(head[8..12].try_into().unwrap()))
        };
        let payload_start = pos + hdr_len as u64;
        if !endian_checked && block_len != 0 {
            endian_checked = true;
            if payload_start
                .checked_add(block_len)
                .is_none_or(|e| e > total_len)
            {
                let flipped = endian.flip();
                let alt_len = if wide {
                    flipped.u64_from_bytes(head[8..16].try_into().unwrap())
                } else {
                    u64::from(flipped.u32_from_bytes(head[8..12].try_into().unwrap()))
                };
                if payload_start
                    .checked_add(alt_len)
                    .is_some_and(|e| e <= total_len)
                {
                    endian = flipped;
                    block_len = alt_len;
                }
            }
        }
        let Some(block_end) = payload_start.checked_add(block_len) else {
            break;
        };
        if block_end > total_len {
            break;
        }
        if matches!(&key, b"Layr" | b"Lr16" | b"Lr32") && block_len >= 2 {
            let mut count_bytes = [0u8; 2];
            if read_at(payload_start, &mut count_bytes)? == 2 {
                let layer_count = endian.i16_from_bytes(count_bytes).unsigned_abs();
                if layer_count > 0 {
                    return Ok(Some(AdobeLayerBlock {
                        is_psb,
                        endian,
                        key,
                        layer_count,
                        reversed_codes: matches!(&sig, b"MIB8" | b"46B8"),
                        payload_start,
                        payload_end: block_end,
                    }));
                }
            }
        }

        // Advance past block with 4-byte, 2-byte, or 0-byte padding.
        let pad4 = (4 - (block_len & 3)) & 3;
        let pad2 = block_len & 1;
        let mut advanced = None;
        for pad in [pad4, pad2, 0] {
            let Some(next) = block_end.checked_add(pad) else {
                continue;
            };
            if next == total_len {
                advanced = Some(next);
                break;
            }
            if next + 4 <= total_len {
                let mut peek = [0u8; 4];
                if read_at(next, &mut peek)? == 4 && is_tagged_sig(peek) {
                    advanced = Some(next);
                    break;
                }
            }
        }
        pos = match advanced {
            Some(next) => next,
            None => match block_end.checked_add(pad4) {
                Some(next) => next,
                None => break,
            },
        };
    }

    Ok(None)
}

/// Fast, allocation-minimal probe of Adobe TIFF `ImageSourceData` (tag 37724).
/// Returns `Ok(Some(record_count))` if a valid Adobe `Layr`/`Lr16`/`Lr32` block is present,
/// or `Ok(None)` if not.
pub fn probe_adobe_image_source_data_count(
    mut read_at: impl FnMut(u64, &mut [u8]) -> Result<usize, String>,
    total_len: u64,
    little_endian: bool,
) -> Result<Option<u16>, String> {
    Ok(find_adobe_layer_block(&mut read_at, total_len, little_endian)?.map(|b| b.layer_count))
}

/// Parse Adobe TIFF `ImageSourceData` (tag 37724) containing embedded `Layr`/`Lr16`/`Lr32` data.
pub fn parse_adobe_image_source_data(
    width: u32,
    height: u32,
    depth: u16,
    color_mode: u16,
    icc: Option<&[u8]>,
    data: Vec<u8>,
    little_endian: bool,
) -> Result<Document, String> {
    validate_canvas(width, height)?;
    let total_len = data.len() as u64;
    let Some(block) = find_adobe_layer_block(
        |offset, buf| {
            let start = usize::try_from(offset).unwrap_or(data.len());
            if start >= data.len() {
                return Ok(0);
            }
            let n = buf.len().min(data.len() - start);
            buf[..n].copy_from_slice(&data[start..start + n]);
            Ok(n)
        },
        total_len,
        little_endian,
    )?
    else {
        return Err("Adobe ImageSourceData contains no layers".into());
    };

    let effective_depth = match &block.key {
        b"Lr16" => 16,
        b"Lr32" => 32,
        _ => depth,
    };
    let parsed_mode = ColorMode::from_u16(color_mode, effective_depth)?;

    let retained_bytes = data.capacity();
    let mut cursor = Cursor::new(data);
    let (records, _) = parse_layer_info(
        &mut cursor,
        block.endian,
        block.is_psb,
        block.payload_start,
        block.payload_end,
    )?;
    if records.is_empty() {
        return Err("Adobe ImageSourceData contains no layers".into());
    }

    let (color_map, linear_f32_to_srgb) =
        DocInfo::build_color_map(parsed_mode, effective_depth, icc)?;
    let reader: Box<dyn ReadSeek> = Box::new(cursor);
    let doc_info = Arc::new(DocInfo {
        reader: Arc::new(Mutex::new(reader)),
        width,
        height,
        depth: effective_depth,
        color_mode: parsed_mode,
        is_psb: block.is_psb,
        endian: block.endian,
        // Reversed Photoshop metadata still carries big-endian pixel samples.
        sample_endian: if block.reversed_codes {
            Endian::Big
        } else {
            block.endian
        },
        color_map,
        linear_f32_to_srgb,
        palette: None,
        transparent_index: None,
    });

    let mut doc = build_document(doc_info, records)?;
    doc.retained_bytes = retained_bytes;
    Ok(doc)
}

fn parse_image_resources(
    r: &mut (impl Read + Seek),
    end: u64,
) -> Result<(Option<Vec<u8>>, Option<u8>), String> {
    let mut icc: Option<Vec<u8>> = None;
    let mut transparent_index: Option<u8> = None;

    while stream_pos(r)? + 12 <= end {
        let sig = read_array::<4>(r)?;
        if &sig != b"8BIM" {
            break;
        }
        let res_id = Endian::Big.read_u16(r)?;
        let name_len = u64::from(read_u8(r)?);
        let name_skip = if name_len.is_multiple_of(2) {
            name_len + 1
        } else {
            name_len
        };
        let after_name = checked_end(stream_pos(r)?, name_skip, end)?;
        seek_to(r, after_name)?;
        if after_name + 4 > end {
            break;
        }
        let data_len = u64::from(Endian::Big.read_u32(r)?);
        let data_start = stream_pos(r)?;
        let data_end = checked_end(data_start, data_len, end)?;

        match res_id {
            1039 if data_len > 0 && data_len <= MAX_ICC_BYTES as u64 => {
                icc = Some(read_vec(r, data_len as usize)?);
            }
            1047 if data_len >= 2 => {
                let idx = Endian::Big.read_u16(r)?;
                if idx <= u16::from(u8::MAX) {
                    transparent_index = Some(idx as u8);
                }
            }
            _ => {}
        }

        let padded_end = data_end.saturating_add(data_len & 1).min(end);
        seek_to(r, padded_end)?;
    }

    Ok((icc, transparent_index))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum SectionDivider {
    None,
    OpenFolder,
    ClosedFolder,
    BoundingDivider,
}

struct LayerRecord {
    rect: Rect,
    channels: Vec<ChannelLoc>,
    blend_key: [u8; 4],
    opacity: u8,
    clipped: bool,
    visible: bool,
    name: String,
    divider: SectionDivider,
    mask: Option<MaskSpec>,
}

fn parse_layer_info(
    r: &mut (impl Read + Seek),
    endian: Endian,
    is_psb: bool,
    start: u64,
    end: u64,
) -> Result<(Vec<LayerRecord>, bool), String> {
    seek_to(r, start)?;
    if end.saturating_sub(start) < 2 {
        return Ok((Vec::new(), false));
    }
    let raw_count = endian.read_i16(r)?;
    let has_merged_alpha = raw_count < 0;
    let count = usize::from(raw_count.unsigned_abs());
    if count == 0 {
        return Ok((Vec::new(), has_merged_alpha));
    }
    if count > MAX_LAYER_COUNT {
        return Err(format!("PSD layer count {count} exceeds limit"));
    }

    let mut records = Vec::with_capacity(count);
    let mut channel_specs: Vec<Vec<(i16, u64)>> = Vec::with_capacity(count);

    for _ in 0..count {
        let top = endian.read_i32(r)?;
        let left = endian.read_i32(r)?;
        let bottom = endian.read_i32(r)?;
        let right = endian.read_i32(r)?;
        let rect = Rect {
            top,
            left,
            bottom,
            right,
        };

        let ch_count = usize::from(endian.read_u16(r)?);
        let mut chs = Vec::with_capacity(ch_count);
        for _ in 0..ch_count {
            let id = endian.read_i16(r)?;
            let len = endian.read_len(r, is_psb)?;
            chs.push((id, len));
        }

        let blend_sig = read_array::<4>(r)?;
        if !matches!(&blend_sig, b"8BIM" | b"MIB8") {
            return Err("invalid PSD layer blend signature".into());
        }
        let mut blend_key = tagged_key(blend_sig, read_array(r)?);
        let opacity = read_u8(r)?;
        let clipping = read_u8(r)?;
        let flags = read_u8(r)?;
        let _filler = read_u8(r)?;

        let extra_len = u64::from(endian.read_u32(r)?);
        let extra_start = stream_pos(r)?;
        let extra_end = checked_end(extra_start, extra_len, end)?;
        if extra_len < 12 {
            return Err("truncated PSD layer extra data".into());
        }

        // 1. Layer mask / adjustment layer data
        let mask_len = u64::from(endian.read_u32(r)?);
        let mask_start = stream_pos(r)?;
        let mask_end = checked_end(mask_start, mask_len, extra_end)?;
        let (user_mask, real_mask) = parse_mask_data(r, endian, mask_len)?;
        seek_to(r, mask_end)?;

        // 2. Layer blending ranges
        if stream_pos(r)? + 4 > extra_end {
            return Err("truncated PSD layer blending ranges".into());
        }
        let ranges_len = u64::from(endian.read_u32(r)?);
        let ranges_end = checked_end(stream_pos(r)?, ranges_len, extra_end)?;
        seek_to(r, ranges_end)?;

        // 3. Layer name (Pascal string padded to a multiple of 4)
        if stream_pos(r)? + 1 > extra_end {
            return Err("truncated PSD layer name".into());
        }
        let name_len = usize::from(read_u8(r)?);
        let pad = (4 - ((1 + name_len) % 4)) % 4;
        let after_name = checked_end(stream_pos(r)?, (name_len + pad) as u64, extra_end)?;
        let name_bytes = read_vec(r, name_len)?;
        let mut name = decode_pascal_name(&name_bytes);
        seek_to(r, after_name)?;

        // 4. Additional Layer Information tagged blocks (`luni`, `lsct`, `lsdk`)
        let mut divider = SectionDivider::None;
        let mut blk_pos = stream_pos(r)?;
        while blk_pos + 12 <= extra_end {
            let sig = read_array::<4>(r)?;
            if !is_tagged_sig(sig) {
                break;
            }
            let key = tagged_key(sig, read_array(r)?);
            let wide = is_wide_tagged_block(sig, key, is_psb);
            if stream_pos(r)? + if wide { 8 } else { 4 } > extra_end {
                break;
            }
            let blk_len = endian.read_len(r, wide)?;
            let blk_start = stream_pos(r)?;
            let blk_end = checked_end(blk_start, blk_len, extra_end)?;

            match &key {
                b"luni" if blk_len >= 4 => {
                    let char_count = usize::try_from(endian.read_u32(r)?).unwrap_or(0);
                    let avail_units = ((blk_end - stream_pos(r)?) / 2) as usize;
                    let n = char_count.min(avail_units);
                    let raw = read_vec(r, n * 2)?;
                    let mut units: Vec<u16> = raw
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|c| endian.u16_from_bytes(*c))
                        .collect();
                    while units.last() == Some(&0) {
                        units.pop();
                    }
                    name = String::from_utf16_lossy(&units);
                }
                b"lsct" | b"lsdk" if blk_len >= 4 => {
                    let next = match endian.read_u32(r)? {
                        1 => SectionDivider::OpenFolder,
                        2 => SectionDivider::ClosedFolder,
                        3 => SectionDivider::BoundingDivider,
                        _ => SectionDivider::None,
                    };
                    if next != SectionDivider::None {
                        divider = next;
                        if blk_len >= 12 {
                            let sig = read_array(r)?;
                            if is_tagged_sig(sig) {
                                blend_key = tagged_key(sig, read_array(r)?);
                            }
                        }
                    }
                }
                _ => {}
            }

            blk_pos = align_tagged_block(r, blk_end, blk_len, extra_end, false)?;
        }
        seek_to(r, extra_end)?;

        // Channel -2 holds the effective rendered mask (combined raster+vector when both exist);
        // channel -3 holds the uncombined raster mask as fallback if -2 is absent.
        let has_user = chs.iter().any(|&(id, _)| id == -2);
        let has_real = chs.iter().any(|&(id, _)| id == -3);
        let mask = if has_user {
            user_mask
        } else if has_real && real_mask.is_some() {
            real_mask
        } else {
            user_mask
        };

        records.push(LayerRecord {
            rect,
            channels: Vec::with_capacity(chs.len()),
            blend_key,
            opacity,
            clipped: clipping != 0,
            visible: (flags & 0x02) == 0,
            name,
            divider,
            mask,
        });
        channel_specs.push(chs);
    }

    // Record exact file offsets for each channel payload without reading pixel bytes.
    let mut pos = stream_pos(r)?;
    for (record, chs) in records.iter_mut().zip(channel_specs) {
        for (id, length) in chs {
            let next = checked_end(pos, length, end)?;
            record.channels.push(ChannelLoc {
                id,
                offset: pos,
                length,
            });
            pos = next;
        }
    }
    seek_to(r, pos)?;

    Ok((records, has_merged_alpha))
}

fn parse_mask_data(
    r: &mut (impl Read + Seek),
    endian: Endian,
    mask_len: u64,
) -> Result<(Option<MaskSpec>, Option<MaskSpec>), String> {
    if mask_len < 20 {
        return Ok((None, None));
    }
    let top = endian.read_i32(r)?;
    let left = endian.read_i32(r)?;
    let bottom = endian.read_i32(r)?;
    let right = endian.read_i32(r)?;
    let default_color = read_u8(r)?;
    let flags = read_u8(r)?;
    let user_mask = MaskSpec {
        rect: Rect {
            top,
            left,
            bottom,
            right,
        },
        default_color,
        flags,
        channel_id: -2,
    };

    // In Photoshop files with both user and vector masks (mask_len >= 36), the 18-byte real mask
    // header immediately follows byte 18 (before optional mask parameters).
    let real_mask = if mask_len >= 36 {
        let real_flags = read_u8(r)?;
        let real_default_color = read_u8(r)?;
        let real_top = endian.read_i32(r)?;
        let real_left = endian.read_i32(r)?;
        let real_bottom = endian.read_i32(r)?;
        let real_right = endian.read_i32(r)?;
        Some(MaskSpec {
            rect: Rect {
                top: real_top,
                left: real_left,
                bottom: real_bottom,
                right: real_right,
            },
            default_color: real_default_color,
            flags: real_flags,
            channel_id: -3,
        })
    } else {
        None
    };

    Ok((Some(user_mask), real_mask))
}

fn decode_pascal_name(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_owned(),
        Err(_) => bytes.iter().map(|&b| char::from(b)).collect(),
    }
}

fn parse_psd_blend_mode(key: [u8; 4]) -> Result<BlendMode, String> {
    let name =
        std::str::from_utf8(&key).map_err(|_| format!("invalid PSD blend mode key {key:?}"))?;
    // ImageMagick also writes reversed blend keys inside big-endian Adobe TIFFs.
    let parse = |name: &str| shrimply_layered_image_common::parse_blend_mode(name, "PSD");
    parse(name).or_else(|error| {
        let mut reversed = key;
        reversed.reverse();
        std::str::from_utf8(&reversed)
            .ok()
            .and_then(|s| parse(s).ok())
            .ok_or(error)
    })
}

fn build_document(doc_info: Arc<DocInfo>, records: Vec<LayerRecord>) -> Result<Document, String> {
    let mut output = Document::new(doc_info.width, doc_info.height);
    let mut group_stack: Vec<u32> = Vec::new();

    // PSD stores layer records bottom-to-top: BoundingDivider first, then children, then Open/ClosedFolder.
    // Reversing yields top-to-bottom order with each Group before its children.
    for rec in records.into_iter().rev() {
        match rec.divider {
            SectionDivider::OpenFolder | SectionDivider::ClosedFolder => {
                if rec.mask.is_some_and(|m| {
                    m.flags & 2 == 0 && rec.channels.iter().any(|ch| ch.id == m.channel_id)
                }) {
                    return Err(format!(
                        "Unsupported PSD group mask on {:?}. Merge the masked group before importing.",
                        rec.name
                    ));
                }
                let id = output.push_group(Group {
                    blend_mode: parse_psd_blend_mode(rec.blend_key)?,
                    clipped: rec.clipped,
                    name: rec.name,
                    parent: group_stack.last().copied(),
                    visible: rec.visible,
                    opacity: rec.opacity,
                });

                group_stack.push(id);
            }
            SectionDivider::BoundingDivider => {
                group_stack.pop();
            }
            SectionDivider::None => {
                let parent = group_stack.last().copied();
                let blend_mode = parse_psd_blend_mode(rec.blend_key)?;

                output.push_layer(Layer {
                    name: rec.name,
                    parent,
                    raster: Raster {
                        doc: Arc::clone(&doc_info),
                        source: RasterSource::Layer {
                            rect: rec.rect,
                            channels: rec.channels,
                            mask: rec.mask,
                        },
                    },
                    visible: rec.visible,
                    opacity: rec.opacity,
                    blend_mode,
                    clipped: rec.clipped,
                });
            }
        }
    }

    Ok(output)
}

#[cfg(test)]
mod tests;
