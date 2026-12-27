use std::sync::{Arc, Mutex};

use ika_compositing::layers::LayerPixels;
use shrimply_asset::ReadSeek;
use shrimply_layered_image_common::color::{
    ColorMap, ColorModel, apply_mask_alpha, color_transform, convert_to_rgba,
    fill_and_convert_rgba, srgb_u8_from_f32,
};
use shrimply_layered_image_common::io::zlib_decompress_exact;
use shrimply_layered_image_common::pixels::{empty_pixels, pack_canvas_rgba_owned, try_vec_zeroed};

use crate::io::{Endian, read_vec, seek_to, stream_len};

const MAX_LAYER_PIXELS: usize = 268_435_456;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ColorMode {
    Bitmap,
    Grayscale,
    Indexed,
    Rgb,
    Cmyk,
}

impl ColorMode {
    pub(crate) fn from_u16(mode: u16, depth: u16) -> Result<Self, String> {
        let parsed = match mode {
            0 => Self::Bitmap,
            1 => Self::Grayscale,
            2 => Self::Indexed,
            3 => Self::Rgb,
            4 => Self::Cmyk,
            7 => return Err("unsupported PSD color mode: Multichannel".into()),
            8 => return Err("unsupported PSD color mode: Duotone".into()),
            9 => return Err("unsupported PSD color mode: Lab".into()),
            other => return Err(format!("unsupported PSD color mode: {other}")),
        };
        let valid_depth = match parsed {
            Self::Bitmap => depth == 1,
            Self::Indexed => depth == 8,
            Self::Grayscale | Self::Rgb | Self::Cmyk => matches!(depth, 8 | 16 | 32),
        };
        if !valid_depth {
            return Err(format!(
                "unsupported PSD bit depth {depth} for {parsed:?} color mode"
            ));
        }
        Ok(parsed)
    }

    pub(crate) fn color_channels(self) -> usize {
        match self {
            Self::Bitmap | Self::Grayscale | Self::Indexed => 1,
            Self::Rgb => 3,
            Self::Cmyk => 4,
        }
    }

    pub(crate) fn to_color_model(self) -> ColorModel {
        match self {
            Self::Bitmap | Self::Grayscale => ColorModel::Gray,
            Self::Indexed | Self::Rgb => ColorModel::Rgb,
            Self::Cmyk => ColorModel::Cmyk,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Rect {
    pub(crate) top: i32,
    pub(crate) left: i32,
    pub(crate) bottom: i32,
    pub(crate) right: i32,
}

impl Rect {
    pub(crate) fn dimensions(self) -> Result<(u32, u32), String> {
        let w = i64::from(self.right) - i64::from(self.left);
        let h = i64::from(self.bottom) - i64::from(self.top);
        if w <= 0 || h <= 0 {
            return Ok((0, 0));
        }
        let w = u32::try_from(w).map_err(|_| "PSD layer width overflow".to_string())?;
        let h = u32::try_from(h).map_err(|_| "PSD layer height overflow".to_string())?;
        let pixels = (w as usize)
            .checked_mul(h as usize)
            .ok_or_else(|| "PSD layer dimensions overflow".to_string())?;
        if pixels > MAX_LAYER_PIXELS {
            return Err(format!("PSD layer exceeds pixel limit ({w}x{h})"));
        }
        Ok((w, h))
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct ChannelLoc {
    pub(crate) id: i16,
    pub(crate) offset: u64,
    pub(crate) length: u64,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct MaskSpec {
    pub(crate) rect: Rect,
    pub(crate) default_color: u8,
    pub(crate) flags: u8,
    pub(crate) channel_id: i16,
}

pub(crate) struct DocInfo {
    pub(crate) reader: Arc<Mutex<Box<dyn ReadSeek>>>,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) depth: u16,
    pub(crate) color_mode: ColorMode,
    pub(crate) is_psb: bool,
    pub(crate) endian: Endian,
    pub(crate) sample_endian: Endian,
    pub(crate) color_map: ColorMap,
    pub(crate) linear_f32_to_srgb: bool,
    pub(crate) palette: Option<Arc<[u8; 768]>>,
    pub(crate) transparent_index: Option<u8>,
}

impl DocInfo {
    pub(crate) fn build_color_map(
        color_mode: ColorMode,
        depth: u16,
        icc: Option<&[u8]>,
    ) -> Result<(ColorMap, bool), String> {
        // Photoshop 32-bit float RGB/Grayscale layers are stored in linear light (gamma 1.0)
        // even when a gamma-encoded working ICC profile (e.g. sRGB) is embedded.
        let linear_f32_to_srgb =
            depth == 32 && matches!(color_mode, ColorMode::Rgb | ColorMode::Grayscale);
        let map = color_transform(color_mode.to_color_model(), icc, None, true)?;
        Ok((map, linear_f32_to_srgb))
    }
}

pub(crate) enum RasterSource {
    Layer {
        rect: Rect,
        channels: Vec<ChannelLoc>,
        mask: Option<MaskSpec>,
    },
    Merged {
        offset: u64,
        channel_count: u16,
        has_alpha: bool,
        white_matted: bool,
    },
}

pub(crate) fn decode_raster(doc: &DocInfo, source: &RasterSource) -> Result<LayerPixels, String> {
    match source {
        RasterSource::Layer {
            rect,
            channels,
            mask,
        } => decode_layer_raster(doc, *rect, channels, *mask),
        RasterSource::Merged {
            offset,
            channel_count,
            has_alpha,
            white_matted,
        } => decode_merged_raster(doc, *offset, *channel_count, *has_alpha, *white_matted),
    }
}

fn decode_layer_raster(
    doc: &DocInfo,
    rect: Rect,
    channels: &[ChannelLoc],
    mask: Option<MaskSpec>,
) -> Result<LayerPixels, String> {
    let (w, h) = rect.dimensions()?;
    if w == 0 || h == 0 {
        return Ok(empty_pixels());
    }

    let color_count = doc.color_mode.color_channels();
    let mut color_planes: Vec<Option<Vec<u8>>> = vec![None; color_count];
    let mut alpha_plane: Option<Vec<u8>> = None;

    for ch in channels {
        if ch.id == -1 {
            alpha_plane = Some(decode_single_channel(doc, *ch, w, h, false)?);
        } else if ch.id >= 0 && (ch.id as usize) < color_count {
            color_planes[ch.id as usize] = Some(decode_single_channel(
                doc,
                *ch,
                w,
                h,
                doc.linear_f32_to_srgb,
            )?);
        }
    }

    let mut rgba = compose_rgba(doc, w, h, &color_planes, alpha_plane.as_deref())?;

    if let Some(mask_spec) = mask
        && (mask_spec.flags & 0x02) == 0
    {
        apply_layer_mask(doc, rect, w, h, channels, mask_spec, &mut rgba)?;
    }

    pack_canvas_rgba_owned(doc.width, doc.height, rect.left, rect.top, w, h, rgba)
}

fn apply_layer_mask(
    doc: &DocInfo,
    layer_rect: Rect,
    w: u32,
    h: u32,
    channels: &[ChannelLoc],
    mask: MaskSpec,
    rgba: &mut [u8],
) -> Result<(), String> {
    let invert = (mask.flags & 0x04) != 0;
    let default_val = if invert {
        255 - mask.default_color
    } else {
        mask.default_color
    };
    let (mw, mh) = mask.rect.dimensions()?;

    if mw == 0 || mh == 0 {
        if default_val == 255 {
            return Ok(());
        }
        for px in rgba.as_chunks_mut::<4>().0 {
            px[3] = ((u16::from(px[3]) * u16::from(default_val) + 127) / 255) as u8;
        }
        return Ok(());
    }

    let Some(mask_ch) = channels.iter().find(|c| c.id == mask.channel_id).copied() else {
        return Ok(());
    };
    let mut mask_pixels = decode_single_channel(doc, mask_ch, mw, mh, false)?;
    if invert {
        for b in &mut mask_pixels {
            *b = 255 - *b;
        }
    }

    let layer_pixels = (w as usize) * (h as usize);
    let mut aligned_mask = Vec::new();
    aligned_mask
        .try_reserve_exact(layer_pixels)
        .map_err(|e| e.to_string())?;
    aligned_mask.resize(layer_pixels, default_val);

    let relative = (mask.flags & 0x01) != 0;
    let mask_left = if relative {
        i64::from(layer_rect.left) + i64::from(mask.rect.left)
    } else {
        i64::from(mask.rect.left)
    };
    let mask_top = if relative {
        i64::from(layer_rect.top) + i64::from(mask.rect.top)
    } else {
        i64::from(mask.rect.top)
    };
    let mask_right = mask_left + i64::from(mw);
    let mask_bottom = mask_top + i64::from(mh);

    let x0 = i64::from(layer_rect.left).max(mask_left);
    let y0 = i64::from(layer_rect.top).max(mask_top);
    let x1 = i64::from(layer_rect.right).min(mask_right);
    let y1 = i64::from(layer_rect.bottom).min(mask_bottom);

    if x1 > x0 && y1 > y0 {
        let copy_w = (x1 - x0) as usize;
        let copy_h = (y1 - y0) as usize;
        let src_x = (x0 - mask_left) as usize;
        let src_y = (y0 - mask_top) as usize;
        let dst_x = (x0 - i64::from(layer_rect.left)) as usize;
        let dst_y = (y0 - i64::from(layer_rect.top)) as usize;
        let mw_us = mw as usize;
        let lw_us = w as usize;
        for row in 0..copy_h {
            let src_start = (src_y + row) * mw_us + src_x;
            let dst_start = (dst_y + row) * lw_us + dst_x;
            aligned_mask[dst_start..dst_start + copy_w]
                .copy_from_slice(&mask_pixels[src_start..src_start + copy_w]);
        }
    }

    apply_mask_alpha(rgba, &aligned_mask);
    Ok(())
}

fn decode_merged_raster(
    doc: &DocInfo,
    offset: u64,
    channel_count: u16,
    has_alpha: bool,
    white_matted: bool,
) -> Result<LayerPixels, String> {
    let w = doc.width;
    let h = doc.height;
    let row_bytes = channel_row_bytes(w, doc.depth)?;
    let plane_bytes = row_bytes
        .checked_mul(h as usize)
        .ok_or_else(|| "PSD image plane size overflow".to_string())?;
    let color_count = doc.color_mode.color_channels();
    let total_channels = usize::from(channel_count);
    let want_alpha = has_alpha && total_channels > color_count;
    let needed = (color_count + usize::from(want_alpha)).min(total_channels);

    let raw_planes = {
        let mut guard = doc
            .reader
            .lock()
            .map_err(|_| "PSD reader lock poisoned".to_string())?;
        let r = &mut *guard;
        let total_file_len = stream_len(r)?;
        seek_to(r, offset)?;
        let compression = doc.endian.read_u16(r)?;
        match compression {
            0 => {
                let bytes_to_read = plane_bytes
                    .checked_mul(needed)
                    .ok_or_else(|| "PSD merged image size overflow".to_string())?;
                if (bytes_to_read as u64) > total_file_len.saturating_sub(offset + 2) {
                    return Err("truncated raw PSD merged image data".into());
                }
                read_vec(r, bytes_to_read)?
            }
            1 => {
                let entry_size = if doc.is_psb { 4 } else { 2 };
                let count_entries = total_channels
                    .checked_mul(h as usize)
                    .ok_or_else(|| "PSD RLE row count overflow".to_string())?;
                let count_bytes = count_entries
                    .checked_mul(entry_size)
                    .ok_or_else(|| "PSD RLE table overflow".to_string())?;
                let remaining = total_file_len.saturating_sub(offset + 2);
                if (count_bytes as u64) > remaining {
                    return Err("truncated PSD merged RLE byte-count table".into());
                }
                let table = read_vec(r, count_bytes)?;
                let needed_rows = needed * h as usize;
                let compressed_total =
                    sum_rle_row_counts(&table, needed_rows, doc.is_psb, doc.endian)?;
                if (compressed_total as u64) > remaining.saturating_sub(count_bytes as u64) {
                    return Err("truncated PSD merged RLE pixel data".into());
                }
                let compressed = read_vec(r, compressed_total)?;
                drop(guard);
                decode_rle_rows(
                    &table,
                    &compressed,
                    needed_rows,
                    row_bytes,
                    doc.is_psb,
                    doc.endian,
                )?
            }
            2 | 3 => {
                let remaining = total_file_len.saturating_sub(offset + 2);
                let compressed_len =
                    usize::try_from(remaining).map_err(|_| "PSD ZIP stream too large")?;
                let compressed = read_vec(r, compressed_len)?;
                drop(guard);
                if total_channels > 56 {
                    return Err(format!("invalid PSD channel count {total_channels}"));
                }
                let expected_total = plane_bytes
                    .checked_mul(total_channels)
                    .ok_or_else(|| "PSD ZIP output overflow".to_string())?;
                let mut decoded = zlib_decompress_exact(&compressed[..], expected_total)?;
                if compression == 3 {
                    for plane in decoded.chunks_exact_mut(plane_bytes).take(needed) {
                        undo_prediction(plane, w as usize, row_bytes, doc.depth, doc.endian)?;
                    }
                }
                decoded.truncate(plane_bytes * needed);
                decoded
            }
            other => return Err(format!("unsupported PSD image data compression {other}")),
        }
    };

    let mut color_planes: Vec<Option<Vec<u8>>> = vec![None; color_count];
    for (idx, slot) in color_planes.iter_mut().enumerate() {
        if idx < needed {
            let slice = &raw_planes[idx * plane_bytes..(idx + 1) * plane_bytes];
            *slot = Some(convert_plane_to_u8(
                slice,
                w,
                h,
                doc.depth,
                doc.endian,
                doc.linear_f32_to_srgb,
            )?);
        }
    }
    let alpha_plane = if want_alpha && color_count < needed {
        let slice = &raw_planes[color_count * plane_bytes..(color_count + 1) * plane_bytes];
        Some(convert_plane_to_u8(
            slice, w, h, doc.depth, doc.endian, false,
        )?)
    } else {
        None
    };

    let mut rgba = compose_rgba(doc, w, h, &color_planes, alpha_plane.as_deref())?;
    if white_matted && alpha_plane.is_some() {
        unmatte_white_rgba_in_place(&mut rgba);
    }
    pack_canvas_rgba_owned(doc.width, doc.height, 0, 0, w, h, rgba)
}

fn decode_single_channel(
    doc: &DocInfo,
    ch: ChannelLoc,
    w: u32,
    h: u32,
    linear_f32_to_srgb: bool,
) -> Result<Vec<u8>, String> {
    let pixel_count = (w as usize) * (h as usize);
    if ch.length < 2 {
        return try_vec_zeroed(pixel_count);
    }
    let payload_len = usize::try_from(ch.length).map_err(|_| "PSD channel exceeds memory")?;
    let payload = {
        let mut guard = doc
            .reader
            .lock()
            .map_err(|_| "PSD reader lock poisoned".to_string())?;
        seek_to(&mut *guard, ch.offset)?;
        read_vec(&mut *guard, payload_len)?
    };
    let raw = decompress_channel(&payload, w, h, doc)?;
    if doc.depth == 8 {
        return Ok(raw);
    }
    convert_plane_to_u8(&raw, w, h, doc.depth, doc.sample_endian, linear_f32_to_srgb)
}

fn channel_row_bytes(w: u32, depth: u16) -> Result<usize, String> {
    let w = w as usize;
    match depth {
        1 => Ok(w.div_ceil(8)),
        8 => Ok(w),
        16 => w
            .checked_mul(2)
            .ok_or_else(|| "PSD row stride overflow".to_string()),
        32 => w
            .checked_mul(4)
            .ok_or_else(|| "PSD row stride overflow".to_string()),
        _ => Err(format!("unsupported PSD bit depth {depth}")),
    }
}

fn read_rle_row_count(table: &[u8], row: usize, is_psb: bool, endian: Endian) -> usize {
    if is_psb {
        let o = row * 4;
        endian.u32_from_bytes([table[o], table[o + 1], table[o + 2], table[o + 3]]) as usize
    } else {
        let o = row * 2;
        usize::from(endian.u16_from_bytes([table[o], table[o + 1]]))
    }
}

fn sum_rle_row_counts(
    table: &[u8],
    rows: usize,
    is_psb: bool,
    endian: Endian,
) -> Result<usize, String> {
    let mut total = 0usize;
    for row in 0..rows {
        let c = read_rle_row_count(table, row, is_psb, endian);
        total = total
            .checked_add(c)
            .ok_or_else(|| "PSD RLE payload size overflow".to_string())?;
    }
    Ok(total)
}

fn decode_rle_rows(
    table: &[u8],
    compressed: &[u8],
    rows: usize,
    row_bytes: usize,
    is_psb: bool,
    endian: Endian,
) -> Result<Vec<u8>, String> {
    let expected = rows
        .checked_mul(row_bytes)
        .ok_or_else(|| "PSD RLE output size overflow".to_string())?;
    let mut out = try_vec_zeroed(expected)?;
    let mut src_pos = 0usize;
    for row in 0..rows {
        let row_len = read_rle_row_count(table, row, is_psb, endian);
        let row_end = src_pos
            .checked_add(row_len)
            .filter(|&e| e <= compressed.len())
            .ok_or_else(|| "truncated PSD RLE scanline".to_string())?;
        let dst_start = row * row_bytes;
        decode_packbits_row(
            &compressed[src_pos..row_end],
            &mut out[dst_start..dst_start + row_bytes],
        )?;
        src_pos = row_end;
    }
    Ok(out)
}

fn decompress_channel(payload: &[u8], w: u32, h: u32, doc: &DocInfo) -> Result<Vec<u8>, String> {
    let (depth, is_psb, endian) = (doc.depth, doc.is_psb, doc.endian);
    if payload.len() < 2 {
        return Err("truncated PSD channel header".into());
    }
    let compression = endian.u16_from_bytes([payload[0], payload[1]]);
    let body = &payload[2..];
    let row_bytes = channel_row_bytes(w, depth)?;
    let expected = row_bytes
        .checked_mul(h as usize)
        .ok_or_else(|| "PSD channel size overflow".to_string())?;

    match compression {
        0 => {
            if body.len() < expected {
                return Err(format!(
                    "truncated raw PSD channel: got {}, expected {expected}",
                    body.len()
                ));
            }
            let mut out = Vec::new();
            out.try_reserve_exact(expected).map_err(|e| e.to_string())?;
            out.extend_from_slice(&body[..expected]);
            Ok(out)
        }
        1 => {
            let entry_size = if is_psb { 4 } else { 2 };
            let table_len = (h as usize)
                .checked_mul(entry_size)
                .ok_or_else(|| "PSD RLE row table overflow".to_string())?;
            if body.len() < table_len {
                return Err("truncated PSD RLE row byte-count table".into());
            }
            decode_rle_rows(
                &body[..table_len],
                &body[table_len..],
                h as usize,
                row_bytes,
                is_psb,
                endian,
            )
        }
        2 => zlib_decompress_exact(body, expected),
        3 => {
            let mut out = zlib_decompress_exact(body, expected)?;
            undo_prediction(&mut out, w as usize, row_bytes, depth, doc.sample_endian)?;
            Ok(out)
        }
        other => Err(format!("unsupported PSD channel compression {other}")),
    }
}

fn decode_packbits_row(src: &[u8], dst: &mut [u8]) -> Result<(), String> {
    let mut si = 0usize;
    let mut di = 0usize;
    while si < src.len() && di < dst.len() {
        let header = src[si] as i8;
        si += 1;
        if header >= 0 {
            let count = (header as usize) + 1;
            if si + count > src.len() {
                return Err("truncated PSD PackBits literal run".into());
            }
            let copy_len = count.min(dst.len() - di);
            dst[di..di + copy_len].copy_from_slice(&src[si..si + copy_len]);
            si += count;
            di += copy_len;
        } else if header != -128 {
            let count = (1 - i32::from(header)) as usize;
            if si >= src.len() {
                return Err("truncated PSD PackBits repeat run".into());
            }
            let val = src[si];
            si += 1;
            let fill_len = count.min(dst.len() - di);
            dst[di..di + fill_len].fill(val);
            di += fill_len;
        }
    }
    Ok(())
}

fn undo_prediction(
    data: &mut [u8],
    width: usize,
    row_bytes: usize,
    depth: u16,
    endian: Endian,
) -> Result<(), String> {
    if row_bytes == 0 {
        return Ok(());
    }
    match depth {
        1 | 8 => {
            for row in data.chunks_exact_mut(row_bytes) {
                for i in 1..row.len() {
                    row[i] = row[i].wrapping_add(row[i - 1]);
                }
            }
        }
        16 => {
            for row in data.chunks_exact_mut(row_bytes) {
                if row.len() < 4 {
                    continue;
                }
                let mut prev = endian.u16_from_bytes([row[0], row[1]]);
                for chunk in row[2..].as_chunks_mut::<2>().0 {
                    let delta = endian.u16_from_bytes(*chunk);
                    prev = prev.wrapping_add(delta);
                    *chunk = endian.u16_to_bytes(prev);
                }
            }
        }
        32 => {
            let mut scratch = vec![0u8; row_bytes];
            for row in data.chunks_exact_mut(row_bytes) {
                for i in 1..row.len() {
                    row[i] = row[i].wrapping_add(row[i - 1]);
                }
                // TIFF Technical Note #3 floating-point predictor: 4 byte planes ordered MSB..LSB.
                for x in 0..width {
                    let be_bits = u32::from_be_bytes([
                        row[x],
                        row[width + x],
                        row[width * 2 + x],
                        row[width * 3 + x],
                    ]);
                    scratch[x * 4..x * 4 + 4].copy_from_slice(&endian.u32_to_bytes(be_bits));
                }
                row.copy_from_slice(&scratch);
            }
        }
        _ => return Err(format!("unsupported PSD prediction bit depth {depth}")),
    }
    Ok(())
}

fn convert_plane_to_u8(
    raw: &[u8],
    w: u32,
    h: u32,
    depth: u16,
    endian: Endian,
    linear_f32_to_srgb: bool,
) -> Result<Vec<u8>, String> {
    let pixel_count = (w as usize) * (h as usize);
    let mut out = Vec::new();
    out.try_reserve_exact(pixel_count)
        .map_err(|e| e.to_string())?;
    match depth {
        1 => {
            let row_bytes = (w as usize).div_ceil(8);
            for y in 0..h as usize {
                let row = &raw[y * row_bytes..(y + 1) * row_bytes];
                for x in 0..w as usize {
                    let bit = (row[x >> 3] >> (7 - (x & 7))) & 1;
                    // PSD Bitmap mode: 0 = white, 1 = black.
                    out.push(if bit == 0 { 255 } else { 0 });
                }
            }
        }
        8 => out.extend_from_slice(raw),
        16 => {
            for chunk in raw.as_chunks::<2>().0 {
                let v = endian.u16_from_bytes(*chunk);
                out.push((v >> 8) as u8);
            }
        }
        32 => {
            for chunk in raw.as_chunks::<4>().0 {
                let v = endian.f32_from_bytes(*chunk);
                out.push(srgb_u8_from_f32(v, linear_f32_to_srgb));
            }
        }
        _ => return Err(format!("unsupported PSD bit depth {depth}")),
    }
    Ok(out)
}

fn compose_rgba(
    doc: &DocInfo,
    w: u32,
    h: u32,
    color_planes: &[Option<Vec<u8>>],
    alpha: Option<&[u8]>,
) -> Result<Vec<u8>, String> {
    let pixel_count = (w as usize) * (h as usize);
    let mut rgba = try_vec_zeroed(pixel_count * 4)?;

    match doc.color_mode {
        ColorMode::Bitmap => {
            let gray = color_planes.first().and_then(|p| p.as_deref());
            for (i, px) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let g = gray.map_or(255, |p| p[i]);
                let a = alpha.map_or(255, |p| p[i]);
                *px = [g, g, g, a];
            }
        }
        ColorMode::Grayscale => {
            let gray = color_planes.first().and_then(|p| p.as_deref());
            let mut ga = Vec::new();
            ga.try_reserve_exact(pixel_count * 2)
                .map_err(|e| e.to_string())?;
            for i in 0..pixel_count {
                ga.push(gray.map_or(0, |p| p[i]));
                ga.push(alpha.map_or(255, |p| p[i]));
            }
            convert_to_rgba(&doc.color_map, &ga, &mut rgba)?;
        }
        ColorMode::Indexed => {
            let indices = color_planes.first().and_then(|p| p.as_deref());
            let palette = doc
                .palette
                .as_deref()
                .ok_or_else(|| "indexed PSD is missing its 768-byte color table".to_string())?;
            fill_and_convert_rgba(&doc.color_map, &mut rgba, |dst| {
                for (i, px) in dst.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    let idx = indices.map_or(0, |p| p[i]);
                    let a = match alpha {
                        Some(a_plane) => a_plane[i],
                        None if doc.transparent_index == Some(idx) => 0,
                        None => 255,
                    };
                    let idx = usize::from(idx);
                    *px = [palette[idx], palette[256 + idx], palette[512 + idx], a];
                }
            })?;
        }
        ColorMode::Rgb => {
            let r = color_planes.first().and_then(|p| p.as_deref());
            let g = color_planes.get(1).and_then(|p| p.as_deref());
            let b = color_planes.get(2).and_then(|p| p.as_deref());
            fill_and_convert_rgba(&doc.color_map, &mut rgba, |dst| {
                for (i, px) in dst.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    *px = [
                        r.map_or(0, |p| p[i]),
                        g.map_or(0, |p| p[i]),
                        b.map_or(0, |p| p[i]),
                        alpha.map_or(255, |p| p[i]),
                    ];
                }
            })?;
        }
        ColorMode::Cmyk => {
            let c = color_planes.first().and_then(|p| p.as_deref());
            let m = color_planes.get(1).and_then(|p| p.as_deref());
            let y = color_planes.get(2).and_then(|p| p.as_deref());
            let k = color_planes.get(3).and_then(|p| p.as_deref());
            let mut cmyka = Vec::new();
            cmyka
                .try_reserve_exact(pixel_count * 5)
                .map_err(|e| e.to_string())?;
            for i in 0..pixel_count {
                // PSD stores CMYK channels inverted (0 = 100% ink, 255 = 0% ink).
                cmyka.push(255 - c.map_or(255, |p| p[i]));
                cmyka.push(255 - m.map_or(255, |p| p[i]));
                cmyka.push(255 - y.map_or(255, |p| p[i]));
                cmyka.push(255 - k.map_or(255, |p| p[i]));
                cmyka.push(alpha.map_or(255, |p| p[i]));
            }
            convert_to_rgba(&doc.color_map, &cmyka, &mut rgba)?;
        }
    }

    Ok(rgba)
}

fn unmatte_white_rgba_in_place(rgba: &mut [u8]) {
    for px in rgba.as_chunks_mut::<4>().0 {
        let a = px[3];
        if a == 0 {
            px[0] = 0;
            px[1] = 0;
            px[2] = 0;
        } else if a < 255 {
            let a_i = i32::from(a);
            let bg = 255 - a_i;
            for c in &mut px[..3] {
                let num = (i32::from(*c) - bg).max(0) * 255 + a_i / 2;
                *c = (num / a_i).clamp(0, 255) as u8;
            }
        }
    }
}
