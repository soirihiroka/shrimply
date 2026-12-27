use std::io::Cursor;
use std::sync::Mutex;

use image_webp::WebPDecoder;

use crate::bytes::{BytesReader, deflate_decompress_exact, zlib_decompress_exact};
use crate::chunk::{ExternalBlock, read_block};
use crate::{DecodedLayer, ReadSeek};

const CHANNEL_ALPHA: u32 = 0x01;
const CHANNEL_GRAY: u32 = 0x10;
const CHANNEL_GRAY_ALPHA: u32 = 0x11;
const CHANNEL_RGB: u32 = 0x20;
const CHANNEL_RGB_ALPHA: u32 = 0x21;
const CHANNEL_CMYK: u32 = 0x40;
const CHANNEL_CMYK_ALPHA: u32 = 0x41;
const CHANNEL_MONO_DUAL: u32 = 0x100;

const MAX_TILE_DIM: u32 = 4096;
const MAX_TILE_BYTES: usize = 64 * 1024 * 1024;
const MAX_OFFSCREEN_DIM: u32 = 65_536;
const MAX_OFFSCREEN_PIXELS: u64 = 65_536 * 65_536;
const MAX_TILE_COUNT: u64 = 1_048_576;

pub struct DocInfo {
    pub width: u32,
    pub height: u32,
    pub reader: Mutex<Box<dyn ReadSeek>>,
}

pub struct OffscreenSpec {
    pub attribute: Vec<u8>,
    pub block: Option<ExternalBlock>,
    pub offset_x: i32,
    pub offset_y: i32,
}

#[derive(Clone, Copy)]
pub struct DrawColor {
    pub enabled: bool,
    pub main_rgb: [u8; 3],
    pub sub_rgb: [u8; 3],
}

pub enum RasterSource {
    Empty,
    SolidFill {
        rgb: [u8; 3],
        mask: Option<OffscreenSpec>,
    },
    Offscreen {
        image: OffscreenSpec,
        mask: Option<OffscreenSpec>,
        draw_color: DrawColor,
    },
}

struct InitColor {
    do_init: bool,
    alpha: u8,
    image_values: Vec<u8>,
}

struct OffscreenAttr {
    width: u32,
    height: u32,
    grid_w: u32,
    grid_h: u32,
    channel_order: u32,
    channel_bytes: u32,
    offset_image_block_bytes: usize,
    offset_image_pixel_bytes: usize,
    offset_image_row_bytes: usize,
    offset_alpha_pixel_bytes: usize,
    offset_alpha_row_bytes: usize,
    tile_w: u32,
    tile_h: u32,
    is_1bit: bool,
    init_color: InitColor,
}

#[derive(Clone, Copy)]
struct ClippedTileRect {
    x_start: usize,
    y_start: usize,
    x_end: usize,
    y_end: usize,
    src_x0: usize,
    src_y0: usize,
}

fn clip_tile_rect(
    tile_x0: i64,
    tile_y0: i64,
    tile_w: u32,
    tile_h: u32,
    canvas_w: u32,
    canvas_h: u32,
) -> Option<ClippedTileRect> {
    let x_start = tile_x0.max(0);
    let y_start = tile_y0.max(0);
    let x_end = tile_x0
        .checked_add(i64::from(tile_w))?
        .min(i64::from(canvas_w));
    let y_end = tile_y0
        .checked_add(i64::from(tile_h))?
        .min(i64::from(canvas_h));
    if x_end <= x_start || y_end <= y_start {
        return None;
    }
    Some(ClippedTileRect {
        x_start: x_start as usize,
        y_start: y_start as usize,
        x_end: x_end as usize,
        y_end: y_end as usize,
        src_x0: (x_start - tile_x0) as usize,
        src_y0: (y_start - tile_y0) as usize,
    })
}

fn read_utf16be_tag(r: &mut BytesReader<'_>) -> Result<String, String> {
    let char_count = r.read_u32_be()? as usize;
    if char_count > 128 {
        return Err(format!("invalid CLIP UTF-16BE tag length {char_count}"));
    }
    let raw = r.read_bytes(char_count * 2)?;
    let units: Vec<u16> = raw
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| u16::from_be_bytes(*b))
        .collect();
    String::from_utf16(&units).map_err(|_| "invalid UTF-16BE tag in CLIP data".into())
}

fn expect_utf16be_tag(r: &mut BytesReader<'_>, expected: &str) -> Result<(), String> {
    let tag = read_utf16be_tag(r)?;
    if tag != expected {
        return Err(format!(
            "unexpected CLIP tag {tag:?} (expected {expected:?})"
        ));
    }
    Ok(())
}

/// Parse CSP `Layer.MonochromeFillInfo` blob (Paper and Solid Color Fill layers).
pub fn parse_monochrome_fill_info(blob: &[u8]) -> Option<[u8; 3]> {
    let mut r = BytesReader::new(blob);
    let _header = r.read_u32_be().ok()?;
    let version = r.read_u32_be().ok()?;
    if version > 1 {
        return None;
    }
    let _tag = read_utf16be_tag(&mut r).ok()?;
    let red = r.read_u32_be().ok()?;
    let green = r.read_u32_be().ok()?;
    let blue = r.read_u32_be().ok()?;
    Some([(red >> 24) as u8, (green >> 24) as u8, (blue >> 24) as u8])
}

/// CSP 5.2.2 stores InitColor channels as 32-bit high-byte-aligned values (e.g. `0xff00_0000`
/// or `0xffff_ffff` for 255, `0x8000_0000` for 128), matching `PWColor`. Also accept raw `0..=255`.
fn init_color_u8(v: u32) -> u8 {
    if v <= 255 { v as u8 } else { (v >> 24) as u8 }
}

fn parse_attribute(blob: &[u8]) -> Result<OffscreenAttr, String> {
    let mut r = BytesReader::new(blob);
    let header_size = r.read_u32_be()? as usize;
    let param_size = r.read_u32_be()? as usize;
    let _init_color_size = r.read_u32_be()? as usize;
    let _block_size_size = r.read_u32_be()? as usize;

    if header_size < 16 {
        return Err(format!(
            "invalid CLIP Offscreen Attribute header size {header_size}"
        ));
    }
    r.seek(header_size)?;
    let param_start = r.pos();
    expect_utf16be_tag(&mut r, "Parameter")?;

    let width = r.read_u32_be()?;
    let height = r.read_u32_be()?;
    let grid_w = r.read_u32_be()?;
    let grid_h = r.read_u32_be()?;
    let channel_order = r.read_u32_be()?;
    let channel_bytes = r.read_u32_be()?;
    let _image_channel_count = r.read_u32_be()?;
    let _pixel_bytes = r.read_u32_be()?;
    let offset_image_block_bytes = r.read_u32_be()? as usize;
    let offset_image_pixel_bytes = r.read_u32_be()? as usize;
    let offset_image_row_bytes = r.read_u32_be()? as usize;
    let offset_alpha_pixel_bytes = r.read_u32_be()? as usize;
    let offset_alpha_row_bytes = r.read_u32_be()? as usize;
    let _offset_image_block = r.read_u32_be()?;
    let tile_w = r.read_u32_be()?;
    let tile_h = r.read_u32_be()?;
    let _tile_w_shift = r.read_u32_be()?;
    let _tile_h_shift = r.read_u32_be()?;

    let is_1bit = if r.pos().saturating_sub(param_start) + 4 <= param_size {
        r.read_u32_be()? != 0
    } else {
        false
    };

    if tile_w == 0 || tile_h == 0 || tile_w > MAX_TILE_DIM || tile_h > MAX_TILE_DIM {
        return Err(format!(
            "invalid CLIP Offscreen tile size {tile_w}x{tile_h}"
        ));
    }
    if width > MAX_OFFSCREEN_DIM
        || height > MAX_OFFSCREEN_DIM
        || u64::from(width) * u64::from(height) > MAX_OFFSCREEN_PIXELS
    {
        return Err(format!(
            "CLIP Offscreen dimensions {width}x{height} too large"
        ));
    }
    if grid_w > MAX_OFFSCREEN_DIM
        || grid_h > MAX_OFFSCREEN_DIM
        || u64::from(grid_w) * u64::from(grid_h) > MAX_TILE_COUNT
    {
        return Err(format!(
            "invalid CLIP Offscreen tile grid {grid_w}x{grid_h}"
        ));
    }
    if offset_image_block_bytes > MAX_TILE_BYTES
        || offset_image_row_bytes > MAX_TILE_BYTES
        || offset_alpha_row_bytes > MAX_TILE_BYTES
        || offset_image_pixel_bytes > 64
        || offset_alpha_pixel_bytes > 64
    {
        return Err("invalid CLIP Offscreen stride metadata".into());
    }

    let mut init_color = InitColor {
        do_init: false,
        alpha: 0,
        image_values: Vec::new(),
    };
    if let Some(init_pos) = header_size.checked_add(param_size)
        && init_pos < blob.len()
        && r.seek(init_pos).is_ok()
        && expect_utf16be_tag(&mut r, "InitColor").is_ok()
    {
        let section_start = r.pos();
        if let (Ok(sub_header), Ok(do_init), Ok(alpha_val), Ok(count), Ok(elem_bytes)) = (
            r.read_u32_be(),
            r.read_u32_be(),
            r.read_u32_be(),
            r.read_u32_be(),
            r.read_u32_be(),
        ) {
            let mut image_values = Vec::new();
            let count = (count as usize).min(16);
            if elem_bytes >= 4
                && let Some(values_pos) = section_start.checked_add(sub_header as usize)
                && r.seek(values_pos).is_ok()
            {
                for _ in 0..count {
                    if let Ok(v) = r.read_u32_be() {
                        image_values.push(init_color_u8(v));
                    }
                    let extra = (elem_bytes as usize).saturating_sub(4);
                    if extra > 0 && r.skip(extra).is_err() {
                        break;
                    }
                }
            }
            init_color = InitColor {
                do_init: do_init != 0,
                alpha: init_color_u8(alpha_val),
                image_values,
            };
        }
    }

    Ok(OffscreenAttr {
        width,
        height,
        grid_w,
        grid_h,
        channel_order,
        channel_bytes,
        offset_image_block_bytes,
        offset_image_pixel_bytes,
        offset_image_row_bytes,
        offset_alpha_pixel_bytes,
        offset_alpha_row_bytes,
        tile_w,
        tile_h,
        is_1bit,
        init_color,
    })
}

enum DecodedTile {
    RawPlanes(Vec<u8>),
    WebpRgba {
        width: u32,
        height: u32,
        rgba: Vec<u8>,
    },
}

fn is_webp(bytes: &[u8]) -> bool {
    bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP"
}

fn decode_webp_tile(payload: &[u8]) -> Result<DecodedTile, String> {
    let mut decoder = WebPDecoder::new(Cursor::new(payload))
        .map_err(|e| format!("failed to decode WebP CLIP tile: {e}"))?;
    let (width, height) = decoder.dimensions();
    if width == 0 || height == 0 || width > MAX_TILE_DIM || height > MAX_TILE_DIM {
        return Err(format!(
            "invalid WebP CLIP tile dimensions {width}x{height}"
        ));
    }
    let has_alpha = decoder.has_alpha();
    let buf_size = decoder
        .output_buffer_size()
        .ok_or("WebP CLIP tile dimensions overflow")?;
    if buf_size > MAX_TILE_BYTES {
        return Err("WebP CLIP tile exceeds size limit".into());
    }
    let mut buf = Vec::new();
    buf.try_reserve_exact(buf_size)
        .map_err(|e| format!("could not allocate WebP tile buffer: {e}"))?;
    buf.resize(buf_size, 0);
    decoder
        .read_image(&mut buf)
        .map_err(|e| format!("failed to read WebP CLIP tile pixels: {e}"))?;
    let rgba = if has_alpha {
        buf
    } else {
        let byte_len = (width as usize)
            .checked_mul(height as usize)
            .and_then(|n| n.checked_mul(4))
            .ok_or("WebP CLIP tile size overflow")?;
        let mut out = Vec::new();
        out.try_reserve_exact(byte_len)
            .map_err(|e| format!("could not allocate WebP RGBA buffer: {e}"))?;
        for rgb in buf.as_chunks::<3>().0 {
            out.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
        }
        out
    };
    Ok(DecodedTile::WebpRgba {
        width,
        height,
        rgba,
    })
}

fn decompress_tile(payload: &[u8], expected_len: usize) -> Result<DecodedTile, String> {
    if expected_len > MAX_TILE_BYTES {
        return Err(format!(
            "CLIP tile uncompressed size {expected_len} exceeds limit"
        ));
    }
    if is_webp(payload) {
        return decode_webp_tile(payload);
    }

    if payload.len() >= 4 {
        let le_len = u32::from_le_bytes([payload[0], payload[1], payload[2], payload[3]]) as usize;
        let be_len = u32::from_be_bytes([payload[0], payload[1], payload[2], payload[3]]) as usize;
        if le_len == payload.len() - 4 || be_len == payload.len() - 4 {
            let stream = &payload[4..];
            if is_webp(stream) {
                return decode_webp_tile(stream);
            }
            if let Ok(raw) = zlib_decompress_exact(stream, expected_len) {
                return Ok(DecodedTile::RawPlanes(raw));
            }
            if let Ok(raw) = deflate_decompress_exact(stream, expected_len) {
                return Ok(DecodedTile::RawPlanes(raw));
            }
        }
    }

    if let Ok(raw) = zlib_decompress_exact(payload, expected_len) {
        return Ok(DecodedTile::RawPlanes(raw));
    }
    if payload.len() == expected_len {
        return Ok(DecodedTile::RawPlanes(payload.to_vec()));
    }
    if let Ok(raw) = deflate_decompress_exact(payload, expected_len) {
        return Ok(DecodedTile::RawPlanes(raw));
    }
    Err(format!(
        "could not decompress CLIP tile ({} compressed bytes, expected {expected_len})",
        payload.len()
    ))
}

fn visit_block_tiles(
    doc: &DocInfo,
    spec: &OffscreenSpec,
    attr: &OffscreenAttr,
    mut on_tile: impl FnMut(i64, i64, u32, u32, DecodedTile) -> Result<(), String>,
) -> Result<(), String> {
    let Some(block) = spec.block else {
        return Ok(());
    };
    let grid_w = attr.grid_w as usize;
    let total_tiles = grid_w
        .checked_mul(attr.grid_h as usize)
        .ok_or("CLIP Offscreen tile grid overflow")?;
    if grid_w == 0 || total_tiles == 0 {
        return Ok(());
    }

    let bytes = read_block(&doc.reader, block)?;
    let mut r = BytesReader::new(&bytes);
    let ox = i64::from(spec.offset_x);
    let oy = i64::from(spec.offset_y);
    let off_end_x = ox + i64::from(attr.width);
    let off_end_y = oy + i64::from(attr.height);

    for expected_idx in 0..total_tiles {
        if r.remaining() == 0 {
            break;
        }
        // CSP 5.2.2 appends a trailing "BlockStatus" (and optionally "BlockCheckSum")
        // chunk immediately after the last BlockDataEndChunk.
        let mut peek = r;
        if let Ok(tag) = read_utf16be_tag(&mut peek)
            && (tag == "BlockStatus" || tag == "BlockCheckSum")
        {
            break;
        }
        let block_start = r.pos();
        let total_block_bytes = r.read_u32_be()? as usize;
        expect_utf16be_tag(&mut r, "BlockDataBeginChunk")?;
        let block_idx = r.read_u32_be()? as usize;
        let uncompressed_size = r.read_u32_be()? as usize;
        let tw = r.read_u32_be()?;
        let th = r.read_u32_be()?;
        if tw > MAX_TILE_DIM || th > MAX_TILE_DIM {
            return Err(format!("invalid CLIP block tile size {tw}x{th}"));
        }
        let has_data = r.read_u32_be()?;

        let decoded = if has_data != 0 {
            let compressed_size = r.read_u32_be()? as usize;
            let payload = r.read_bytes(compressed_size)?;
            Some(decompress_tile(payload, uncompressed_size)?)
        } else {
            None
        };

        expect_utf16be_tag(&mut r, "BlockDataEndChunk")?;
        if total_block_bytes > 0 {
            let expected_end = block_start
                .checked_add(total_block_bytes)
                .ok_or("CLIP BlockData block length overflow")?;
            if expected_end > r.pos() && expected_end <= r.len() {
                r.seek(expected_end)?;
            }
        }

        let Some(tile) = decoded else {
            continue;
        };
        let idx = if block_idx < total_tiles {
            block_idx
        } else {
            expected_idx
        };
        let tx = (idx % grid_w) as u32;
        let ty = (idx / grid_w) as u32;
        let tile_x0 = ox
            .checked_add(i64::from(tx) * i64::from(attr.tile_w))
            .ok_or("CLIP tile X offset overflow")?;
        let tile_y0 = oy
            .checked_add(i64::from(ty) * i64::from(attr.tile_h))
            .ok_or("CLIP tile Y offset overflow")?;
        let rem_w = (off_end_x - tile_x0).clamp(0, i64::from(u32::MAX)) as u32;
        let rem_h = (off_end_y - tile_y0).clamp(0, i64::from(u32::MAX)) as u32;
        let eff_w = tw.min(rem_w);
        let eff_h = th.min(rem_h);
        if eff_w > 0 && eff_h > 0 {
            on_tile(tile_x0, tile_y0, eff_w, eff_h, tile)?;
        }
    }

    Ok(())
}

fn cmyk_to_rgb_u8(c: u8, m: u8, y: u8, k: u8) -> [u8; 3] {
    let k_inv = 255u32 - u32::from(k);
    let r = ((255 - u32::from(c)) * k_inv + 127) / 255;
    let g = ((255 - u32::from(m)) * k_inv + 127) / 255;
    let b = ((255 - u32::from(y)) * k_inv + 127) / 255;
    [r as u8, g as u8, b as u8]
}

fn read_channel_u8(plane: &[u8], offset: Option<usize>, channel_bytes: u32) -> u8 {
    let Some(offset) = offset else {
        return 0;
    };
    match channel_bytes {
        1 => plane.get(offset).copied().unwrap_or(0),
        2 => offset
            .checked_add(2)
            .and_then(|end| plane.get(offset..end))
            .map(|b| (u16::from_le_bytes([b[0], b[1]]) >> 8) as u8)
            .unwrap_or(0),
        _ => 0,
    }
}

fn plane_offset(row_bytes: usize, pixel_bytes: usize, x: usize, y: usize) -> Option<usize> {
    y.checked_mul(row_bytes)?
        .checked_add(x.checked_mul(pixel_bytes)?)
}

fn read_plane_sample(
    plane: &[u8],
    row_bytes: usize,
    pixel_bytes: usize,
    channel_bytes: u32,
    is_1bit: bool,
    x: usize,
    y: usize,
) -> u8 {
    if is_1bit {
        let Some(byte_idx) = y.checked_mul(row_bytes).and_then(|r| r.checked_add(x >> 3)) else {
            return 0;
        };
        let bit = 7 - (x & 7);
        if plane.get(byte_idx).copied().unwrap_or(0) & (1 << bit) != 0 {
            255
        } else {
            0
        }
    } else {
        read_channel_u8(
            plane,
            plane_offset(row_bytes, pixel_bytes, x, y),
            channel_bytes,
        )
    }
}

fn read_alpha_sample(attr: &OffscreenAttr, tile: &[u8], x: usize, y: usize) -> u8 {
    read_plane_sample(
        tile,
        attr.offset_alpha_row_bytes,
        attr.offset_alpha_pixel_bytes,
        attr.channel_bytes,
        attr.is_1bit,
        x,
        y,
    )
}

fn tint_gray(gray: u8, alpha: u8, draw_color: DrawColor) -> [u8; 4] {
    if !draw_color.enabled {
        return [gray, gray, gray, alpha];
    }
    let t = u16::from(gray);
    let inv = 255 - t;
    let lerp = |a: u8, b: u8| ((u16::from(a) * inv + u16::from(b) * t + 127) / 255) as u8;
    [
        lerp(draw_color.main_rgb[0], draw_color.sub_rgb[0]),
        lerp(draw_color.main_rgb[1], draw_color.sub_rgb[1]),
        lerp(draw_color.main_rgb[2], draw_color.sub_rgb[2]),
        alpha,
    ]
}

fn alpha_only_pixel(alpha: u8, draw_color: DrawColor) -> [u8; 4] {
    if draw_color.enabled {
        [
            draw_color.main_rgb[0],
            draw_color.main_rgb[1],
            draw_color.main_rgb[2],
            alpha,
        ]
    } else {
        [0, 0, 0, alpha]
    }
}

fn tint_rgb(rgb: [u8; 3], alpha: u8, draw_color: DrawColor) -> [u8; 4] {
    if !draw_color.enabled {
        return [rgb[0], rgb[1], rgb[2], alpha];
    }
    let luma = ((u32::from(rgb[0]) * 77 + u32::from(rgb[1]) * 150 + u32::from(rgb[2]) * 29 + 128)
        >> 8) as u8;
    tint_gray(luma, alpha, draw_color)
}

fn mono_dual_pixel(black: u8, white: u8, draw_color: DrawColor) -> [u8; 4] {
    let sum = u16::from(black) + u16::from(white);
    let alpha = sum.min(255) as u8;
    let gray = if sum == 0 {
        0
    } else {
        ((u32::from(white) * 255 + u32::from(sum) / 2) / u32::from(sum)) as u8
    };
    tint_gray(gray, alpha, draw_color)
}

fn init_color_rgba(attr: &OffscreenAttr, draw_color: DrawColor) -> [u8; 4] {
    if !attr.init_color.do_init {
        return [0, 0, 0, 0];
    }
    let has_alpha = (attr.channel_order & CHANNEL_ALPHA) != 0;
    let a = if has_alpha {
        attr.init_color.alpha
    } else {
        255
    };
    let v = &attr.init_color.image_values;
    match attr.channel_order {
        CHANNEL_RGB | CHANNEL_RGB_ALPHA => tint_rgb(
            [
                v.get(2).copied().unwrap_or(0),
                v.get(1).copied().unwrap_or(0),
                v.first().copied().unwrap_or(0),
            ],
            a,
            draw_color,
        ),
        CHANNEL_CMYK | CHANNEL_CMYK_ALPHA => tint_rgb(
            cmyk_to_rgb_u8(
                v.first().copied().unwrap_or(0),
                v.get(1).copied().unwrap_or(0),
                v.get(2).copied().unwrap_or(0),
                v.get(3).copied().unwrap_or(0),
            ),
            a,
            draw_color,
        ),
        CHANNEL_GRAY | CHANNEL_GRAY_ALPHA => {
            tint_gray(v.first().copied().unwrap_or(0), a, draw_color)
        }
        CHANNEL_ALPHA => alpha_only_pixel(a, draw_color),
        CHANNEL_MONO_DUAL => mono_dual_pixel(
            v.first().copied().unwrap_or(0),
            v.get(1).copied().unwrap_or(0),
            draw_color,
        ),
        _ => [0, 0, 0, a],
    }
}

fn validate_channel_format(attr: &OffscreenAttr) -> Result<(), String> {
    if !attr.is_1bit && !matches!(attr.channel_bytes, 1 | 2) {
        return Err(format!(
            "unsupported CLIP Offscreen channel byte width {}",
            attr.channel_bytes
        ));
    }
    if attr.is_1bit
        && !matches!(
            attr.channel_order,
            CHANNEL_ALPHA | CHANNEL_GRAY | CHANNEL_GRAY_ALPHA
        )
    {
        return Err(format!(
            "unsupported 1-bit CLIP Offscreen channel order {:#x}",
            attr.channel_order
        ));
    }
    if !matches!(
        attr.channel_order,
        CHANNEL_ALPHA
            | CHANNEL_GRAY
            | CHANNEL_GRAY_ALPHA
            | CHANNEL_RGB
            | CHANNEL_RGB_ALPHA
            | CHANNEL_CMYK
            | CHANNEL_CMYK_ALPHA
            | CHANNEL_MONO_DUAL
    ) {
        return Err(format!(
            "unsupported CLIP Offscreen channel order {:#x}",
            attr.channel_order
        ));
    }
    Ok(())
}

fn blit_raw_tile_to_canvas(
    attr: &OffscreenAttr,
    tile: &[u8],
    rect: ClippedTileRect,
    canvas_w: usize,
    draw_color: DrawColor,
    out_rgba: &mut [u8],
) -> Result<(), String> {
    let img_plane = tile.get(attr.offset_image_block_bytes..).unwrap_or(&[]);
    let cb = attr.channel_bytes;
    let cbs = cb as usize;
    let has_alpha = (attr.channel_order & CHANNEL_ALPHA) != 0;

    for (dy, cy) in (rect.y_start..rect.y_end).enumerate() {
        let ty = rect.src_y0 + dy;
        let dst_row_start = (cy * canvas_w + rect.x_start) * 4;
        for (dx, _) in (rect.x_start..rect.x_end).enumerate() {
            let tx = rect.src_x0 + dx;
            let px = match attr.channel_order {
                CHANNEL_RGB | CHANNEL_RGB_ALPHA => {
                    let a = if has_alpha {
                        read_alpha_sample(attr, tile, tx, ty)
                    } else {
                        255
                    };
                    let ioff = plane_offset(
                        attr.offset_image_row_bytes,
                        attr.offset_image_pixel_bytes,
                        tx,
                        ty,
                    );
                    // Verified from CSP 5.2.2 WebPPictureImportBGRA copy loop: plane 1 is BGRX, straight alpha.
                    let b = read_channel_u8(img_plane, ioff, cb);
                    let g = read_channel_u8(img_plane, ioff.and_then(|o| o.checked_add(cbs)), cb);
                    let r =
                        read_channel_u8(img_plane, ioff.and_then(|o| o.checked_add(2 * cbs)), cb);
                    tint_rgb([r, g, b], a, draw_color)
                }
                CHANNEL_CMYK | CHANNEL_CMYK_ALPHA => {
                    let a = if has_alpha {
                        read_alpha_sample(attr, tile, tx, ty)
                    } else {
                        255
                    };
                    let ioff = plane_offset(
                        attr.offset_image_row_bytes,
                        attr.offset_image_pixel_bytes,
                        tx,
                        ty,
                    );
                    let c = read_channel_u8(img_plane, ioff, cb);
                    let m = read_channel_u8(img_plane, ioff.and_then(|o| o.checked_add(cbs)), cb);
                    let y =
                        read_channel_u8(img_plane, ioff.and_then(|o| o.checked_add(2 * cbs)), cb);
                    let k =
                        read_channel_u8(img_plane, ioff.and_then(|o| o.checked_add(3 * cbs)), cb);
                    tint_rgb(cmyk_to_rgb_u8(c, m, y, k), a, draw_color)
                }
                CHANNEL_GRAY | CHANNEL_GRAY_ALPHA => {
                    let a = if has_alpha {
                        read_alpha_sample(attr, tile, tx, ty)
                    } else {
                        255
                    };
                    let g = read_plane_sample(
                        img_plane,
                        attr.offset_image_row_bytes,
                        attr.offset_image_pixel_bytes,
                        cb,
                        attr.is_1bit,
                        tx,
                        ty,
                    );
                    tint_gray(g, a, draw_color)
                }
                CHANNEL_ALPHA => {
                    alpha_only_pixel(read_alpha_sample(attr, tile, tx, ty), draw_color)
                }
                CHANNEL_MONO_DUAL => {
                    let ioff = plane_offset(
                        attr.offset_image_row_bytes,
                        attr.offset_image_pixel_bytes,
                        tx,
                        ty,
                    );
                    let black = read_channel_u8(img_plane, ioff, cb);
                    let white =
                        read_channel_u8(img_plane, ioff.and_then(|o| o.checked_add(cbs)), cb);
                    mono_dual_pixel(black, white, draw_color)
                }
                other => {
                    return Err(format!(
                        "unsupported CLIP Offscreen channel order {other:#x}"
                    ));
                }
            };
            let dst = dst_row_start + dx * 4;
            out_rgba[dst..dst + 4].copy_from_slice(&px);
        }
    }
    Ok(())
}

fn alloc_canvas_rgba(width: u32, height: u32, fill: [u8; 4]) -> Result<Vec<u8>, String> {
    let byte_len = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or("CLIP canvas RGBA buffer overflow")?;
    let mut out = Vec::new();
    out.try_reserve_exact(byte_len)
        .map_err(|e| format!("could not allocate CLIP canvas buffer: {e}"))?;
    out.resize(byte_len, 0);
    if fill != [0, 0, 0, 0] {
        for dst in out.as_chunks_mut::<4>().0 {
            *dst = fill;
        }
    }
    Ok(out)
}

fn decode_offscreen_canvas_rgba(
    doc: &DocInfo,
    spec: &OffscreenSpec,
    draw_color: DrawColor,
) -> Result<Vec<u8>, String> {
    let attr = parse_attribute(&spec.attribute)?;
    validate_channel_format(&attr)?;
    let mut out = alloc_canvas_rgba(doc.width, doc.height, [0, 0, 0, 0])?;
    if attr.width == 0 || attr.height == 0 {
        return Ok(out);
    }

    let cw = doc.width;
    let ch = doc.height;
    let init_px = init_color_rgba(&attr, draw_color);
    if init_px != [0, 0, 0, 0]
        && let Some(rect) = clip_tile_rect(
            i64::from(spec.offset_x),
            i64::from(spec.offset_y),
            attr.width,
            attr.height,
            cw,
            ch,
        )
    {
        for cy in rect.y_start..rect.y_end {
            let start = (cy * cw as usize + rect.x_start) * 4;
            let end = (cy * cw as usize + rect.x_end) * 4;
            for px in out[start..end].as_chunks_mut::<4>().0 {
                *px = init_px;
            }
        }
    }

    visit_block_tiles(
        doc,
        spec,
        &attr,
        |tile_x0, tile_y0, eff_w, eff_h, decoded| {
            match decoded {
                DecodedTile::RawPlanes(raw) => {
                    if let Some(rect) = clip_tile_rect(tile_x0, tile_y0, eff_w, eff_h, cw, ch) {
                        blit_raw_tile_to_canvas(
                            &attr,
                            &raw,
                            rect,
                            cw as usize,
                            draw_color,
                            &mut out,
                        )?;
                    }
                }
                DecodedTile::WebpRgba {
                    width,
                    height,
                    rgba,
                } => {
                    if let Some(rect) = clip_tile_rect(
                        tile_x0,
                        tile_y0,
                        eff_w.min(width),
                        eff_h.min(height),
                        cw,
                        ch,
                    ) {
                        let span = (rect.x_end - rect.x_start) * 4;
                        for (dy, cy) in (rect.y_start..rect.y_end).enumerate() {
                            let sy = rect.src_y0 + dy;
                            let src_off = (sy * width as usize + rect.src_x0) * 4;
                            let dst_off = (cy * cw as usize + rect.x_start) * 4;
                            if !draw_color.enabled {
                                out[dst_off..dst_off + span]
                                    .copy_from_slice(&rgba[src_off..src_off + span]);
                            } else {
                                let src_row = &rgba[src_off..src_off + span];
                                let dst_row = &mut out[dst_off..dst_off + span];
                                for (s, d) in src_row
                                    .as_chunks::<4>()
                                    .0
                                    .iter()
                                    .zip(dst_row.as_chunks_mut::<4>().0)
                                {
                                    *d = tint_rgb([s[0], s[1], s[2]], s[3], draw_color);
                                }
                            }
                        }
                    }
                }
            }
            Ok(())
        },
    )?;

    Ok(out)
}

fn decode_mask_canvas_alpha(doc: &DocInfo, spec: &OffscreenSpec) -> Result<Vec<u8>, String> {
    let attr = parse_attribute(&spec.attribute)?;
    if !attr.is_1bit && !matches!(attr.channel_bytes, 1 | 2) {
        return Err(format!(
            "unsupported CLIP mask channel byte width {}",
            attr.channel_bytes
        ));
    }
    let default_alpha = if attr.init_color.do_init {
        if (attr.channel_order & CHANNEL_ALPHA) != 0 {
            attr.init_color.alpha
        } else {
            attr.init_color.image_values.first().copied().unwrap_or(0)
        }
    } else {
        0
    };
    let pixel_count = (doc.width as usize)
        .checked_mul(doc.height as usize)
        .ok_or("CLIP mask buffer overflow")?;
    let mut mask = Vec::new();
    mask.try_reserve_exact(pixel_count)
        .map_err(|e| format!("could not allocate CLIP mask buffer: {e}"))?;
    mask.resize(pixel_count, default_alpha);

    if attr.width == 0 || attr.height == 0 {
        return Ok(mask);
    }

    let cw = doc.width;
    let ch = doc.height;

    visit_block_tiles(
        doc,
        spec,
        &attr,
        |tile_x0, tile_y0, eff_w, eff_h, decoded| {
            match decoded {
                DecodedTile::RawPlanes(raw) => {
                    if let Some(rect) = clip_tile_rect(tile_x0, tile_y0, eff_w, eff_h, cw, ch) {
                        let has_alpha = (attr.channel_order & CHANNEL_ALPHA) != 0;
                        let img_plane = raw.get(attr.offset_image_block_bytes..).unwrap_or(&[]);
                        for (dy, cy) in (rect.y_start..rect.y_end).enumerate() {
                            let sy = rect.src_y0 + dy;
                            let row = cy * cw as usize;
                            for (dx, cx) in (rect.x_start..rect.x_end).enumerate() {
                                let sx = rect.src_x0 + dx;
                                mask[row + cx] = if has_alpha {
                                    read_alpha_sample(&attr, &raw, sx, sy)
                                } else {
                                    read_plane_sample(
                                        img_plane,
                                        attr.offset_image_row_bytes,
                                        attr.offset_image_pixel_bytes,
                                        attr.channel_bytes,
                                        attr.is_1bit,
                                        sx,
                                        sy,
                                    )
                                };
                            }
                        }
                    }
                }
                DecodedTile::WebpRgba {
                    width,
                    height,
                    rgba,
                } => {
                    if let Some(rect) = clip_tile_rect(
                        tile_x0,
                        tile_y0,
                        eff_w.min(width),
                        eff_h.min(height),
                        cw,
                        ch,
                    ) {
                        for (dy, cy) in (rect.y_start..rect.y_end).enumerate() {
                            let sy = rect.src_y0 + dy;
                            let row = cy * cw as usize;
                            for (dx, cx) in (rect.x_start..rect.x_end).enumerate() {
                                mask[row + cx] =
                                    rgba[(sy * width as usize + rect.src_x0 + dx) * 4 + 3];
                            }
                        }
                    }
                }
            }
            Ok(())
        },
    )?;

    Ok(mask)
}

fn apply_mask_alpha(rgba: &mut [u8], mask_alpha: &[u8]) {
    for (px, &m) in rgba
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(mask_alpha.iter())
    {
        px[3] = ((u16::from(px[3]) * u16::from(m) + 127) / 255) as u8;
    }
}

pub fn decode_raster(doc: &DocInfo, source: &RasterSource) -> Result<DecodedLayer, String> {
    let (mut rgba, mask) = match source {
        RasterSource::Empty => {
            return Ok(DecodedLayer {
                width: 0,
                height: 0,
                x: 0,
                y: 0,
                rgba: Vec::new(),
            });
        }
        RasterSource::SolidFill { rgb, mask } => (
            alloc_canvas_rgba(doc.width, doc.height, [rgb[0], rgb[1], rgb[2], 255])?,
            mask,
        ),
        RasterSource::Offscreen {
            image,
            mask,
            draw_color,
        } => (decode_offscreen_canvas_rgba(doc, image, *draw_color)?, mask),
    };
    if let Some(mask_spec) = mask {
        let mask_alpha = decode_mask_canvas_alpha(doc, mask_spec)?;
        apply_mask_alpha(&mut rgba, &mask_alpha);
    }
    Ok(DecodedLayer {
        width: doc.width,
        height: doc.height,
        x: 0,
        y: 0,
        rgba,
    })
}
