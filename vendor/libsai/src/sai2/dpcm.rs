//! PaintTool SAI 2 DPCM variable-length bitstream and 2D predictor codecs.
//!
//! Reverse-engineered from `sai2.exe`:
//! - Bitstream unpacker: `0x140121050`
//! - 32x32 RGBA16 2D clamped-gradient predictor undo: `0x14017d181`
//! - 32x32 Mask16 2D clamped-gradient predictor undo: `0x140186245`
//! - 256x256 `intg` 8-bit 2D clamped-gradient predictor undo: `0x14019ac6c`
//! - Row-strip segment reader & sync recovery: `0x140124770`, `0x1401242c0`,
//!   `0x140123190`, `0x1401231d0`, `0x140121200`, `0x140121530`

use crate::Error;
use crate::io::Cursor;
use crate::pixel::{
    CHANNEL_MAX, MaskGrid, MaskTile, RgbaImage, RgbaTile, TILE_PIXELS, TILE_SIZE, TileGrid,
};

/// Tile segment sync byte stored at `0x14030b39f` (`0x130(ctx) + 0x3f`).
pub const SYNC_BYTE: u8 = 0xff;

/// Maximum clamped compressed size for a single 32x32 DPCM tile (`0x1401244e6`).
const MAX_DPCM_TILE_BYTES: usize = 0x3000;

/// Unpack a SAI2 DPCM variable-length bitstream into interleaved `i16` deltas.
///
/// Mirrors `FUN_140121050`: channels `0..in_channels` are decoded planarly into
/// `dst[px * out_channels + ch]`, and any remaining channels `in_channels..out_channels`
/// are zero-filled. Returns the exact number of input bytes consumed.
pub fn unpack_bitstream(
    src: &[u8],
    dst: &mut [i16],
    pixel_count: usize,
    out_channels: usize,
    in_channels: usize,
) -> Result<usize, Error> {
    if in_channels > out_channels || dst.len() < pixel_count.saturating_mul(out_channels) {
        return Err(Error::CorruptData("DPCM output buffer mismatch".into()));
    }

    let mut byte_pos = 0usize;
    let mut bitbuf = 0u64;
    let mut avail = 0u32;

    let refill = |byte_pos: &mut usize, bitbuf: &mut u64, avail: &mut u32| {
        if *avail < 32 && *byte_pos < src.len() {
            let take = (src.len() - *byte_pos).min(4);
            let mut tmp = [0u8; 4];
            tmp[..take].copy_from_slice(&src[*byte_pos..*byte_pos + take]);
            *bitbuf |= u64::from(u32::from_le_bytes(tmp)) << *avail;
            *avail += (take as u32) * 8;
            *byte_pos += take;
        }
    };

    for ch in 0..in_channels {
        let mut px = 0usize;
        while px < pixel_count {
            refill(&mut byte_pos, &mut bitbuf, &mut avail);
            if bitbuf == 0 {
                return Err(Error::CorruptData("DPCM unexpected zero bitstream".into()));
            }
            let tz = bitbuf.trailing_zeros();
            if tz + 2 > avail {
                return Err(Error::CorruptData("DPCM truncated opcode".into()));
            }
            bitbuf >>= tz + 1;
            let low_bit = (bitbuf & 1) as u32;
            bitbuf >>= 1;
            let op = (tz * 2) | low_bit;
            avail -= tz + 2;

            match op {
                0 => {
                    dst[px * out_channels + ch] = 0;
                    px += 1;
                }
                1..=14 => {
                    let need = op + 1;
                    if need > avail {
                        refill(&mut byte_pos, &mut bitbuf, &mut avail);
                        if need > avail {
                            return Err(Error::CorruptData("DPCM truncated value".into()));
                        }
                    }
                    let bit = 1u32 << op;
                    let mag = ((bitbuf as u32 & (bit - 1)) | bit) - 1;
                    let neg = (bitbuf & u64::from(bit)) != 0;
                    let val = if neg { -(mag as i32) } else { mag as i32 } as i16;
                    bitbuf >>= need;
                    avail -= need;
                    dst[px * out_channels + ch] = val;
                    px += 1;
                }
                15 => {
                    if 7 > avail {
                        refill(&mut byte_pos, &mut bitbuf, &mut avail);
                        if 7 > avail {
                            return Err(Error::CorruptData("DPCM truncated zero run".into()));
                        }
                    }
                    let run = ((bitbuf & 0x7f) as usize) + 8;
                    bitbuf >>= 7;
                    avail -= 7;
                    for _ in 0..run {
                        if px < pixel_count {
                            dst[px * out_channels + ch] = 0;
                        }
                        px += 1;
                    }
                }
                _ => {
                    return Err(Error::CorruptData(format!("DPCM invalid opcode {op}")));
                }
            }
        }
    }

    for ch in in_channels..out_channels {
        for px in 0..pixel_count {
            dst[px * out_channels + ch] = 0;
        }
    }

    Ok(byte_pos.saturating_sub((avail as usize) >> 3))
}

/// Undo the 32x32 16-bit premultiplied BGRA 2D clamped-gradient DPCM predictor (`0x14017d181`).
pub(crate) fn undo_dpcm_rgba16_tile(deltas: &[i16]) -> Box<[[u16; 4]; TILE_PIXELS]> {
    let mut out = Box::new([[0u16; 4]; TILE_PIXELS]);
    let mut prev_row = [[0u16; 4]; TILE_SIZE];

    for y in 0..TILE_SIZE {
        let mut left = [0u16; 4];
        let mut top_left = [0u16; 4];
        let row_base = y * TILE_SIZE;
        for x in 0..TILE_SIZE {
            let top = prev_row[x];
            let d_off = (row_base + x) * 4;
            let mut val = [0u16; 4];
            for c in 0..4 {
                let pred = left[c]
                    .wrapping_add(top[c])
                    .saturating_sub(top_left[c])
                    .min(CHANNEL_MAX);
                val[c] = pred.wrapping_add(deltas[d_off + c] as u16);
            }
            // Left carries the unclamped wrapping sum; stored pixel clamps RGB <= A <= 0x4000.
            left = val;
            top_left = top;

            let a = (val[3] as i16).clamp(0, CHANNEL_MAX as i16);
            let stored = [
                (val[0] as i16).min(a).max(0) as u16,
                (val[1] as i16).min(a).max(0) as u16,
                (val[2] as i16).min(a).max(0) as u16,
                a as u16,
            ];
            out[row_base + x] = stored;
        }
        prev_row.copy_from_slice(&out[row_base..row_base + TILE_SIZE]);
    }
    out
}

/// Undo the 32x32 16-bit Mask 2D clamped-gradient DPCM predictor (`0x140186245`).
pub(crate) fn undo_dpcm_mask16_tile(deltas: &[i16]) -> Box<[u16; TILE_PIXELS]> {
    let mut out = Box::new([0u16; TILE_PIXELS]);
    let mut prev_row = [0u16; TILE_SIZE];

    for y in 0..TILE_SIZE {
        let mut left = 0u16;
        let mut top_left = 0u16;
        let row_base = y * TILE_SIZE;
        for x in 0..TILE_SIZE {
            let top = prev_row[x];
            let pred = left
                .wrapping_add(top)
                .saturating_sub(top_left)
                .min(CHANNEL_MAX);
            let val = pred.wrapping_add(deltas[row_base + x] as u16);
            left = val;
            top_left = top;
            out[row_base + x] = (val as i16).clamp(0, CHANNEL_MAX as i16) as u16;
        }
        prev_row.copy_from_slice(&out[row_base..row_base + TILE_SIZE]);
    }
    out
}

/// Undo one row of the 8-bit 4-channel `intg` 2D clamped-gradient DPCM predictor (`0x14019ac6c`).
pub(crate) fn undo_dpcm_intg_row(
    prev_row: &[u8],
    deltas: &[i16],
    dst_row: &mut [u8],
    width: usize,
) {
    let mut left = [0u16; 4];
    let mut top_left = [0u16; 4];

    for x in 0..width {
        let p_off = x * 4;
        let top = [
            u16::from(prev_row[p_off]),
            u16::from(prev_row[p_off + 1]),
            u16::from(prev_row[p_off + 2]),
            u16::from(prev_row[p_off + 3]),
        ];
        for c in 0..4 {
            let pred = left[c]
                .wrapping_add(top[c])
                .saturating_sub(top_left[c])
                .min(255);
            let val = pred.wrapping_add(deltas[p_off + c] as u16);
            left[c] = val;
            dst_row[p_off + c] = (val as i16).clamp(0, 255) as u8;
        }
        top_left = top;
    }
}

/// Resolve the stream advance after unpacking a DPCM tile when `consumed != declared_len`,
/// mirroring `FUN_140121200` (handles the historic SAI2 dither-pattern byte-count bug).
fn resolve_dpcm_advance(
    tail: &[u8],
    declared_len: usize,
    consumed: usize,
    next_tile_x: i64,
) -> Result<usize, Error> {
    if consumed == declared_len {
        return Ok(declared_len);
    }
    let expected_low = (next_tile_x & 0x0f) as u8;
    let matches_at = |off: usize| -> bool {
        tail.get(off..off + 2)
            .is_some_and(|b| b[0] == SYNC_BYTE && (b[1] & 0x0f) == expected_low)
    };
    let at_declared = matches_at(declared_len);
    let at_consumed = consumed > 0 && matches_at(consumed);
    match (at_declared, at_consumed) {
        (true, _) => Ok(declared_len),
        (false, true) => Ok(consumed),
        (false, false) => Err(Error::CorruptData(format!(
            "SAI2 DPCM tile sync mismatch (declared={declared_len}, consumed={consumed})"
        ))),
    }
}

fn validate_segment_marker(marker: [u8; 2], tile_x: i64) -> Result<u8, Error> {
    if marker[0] != SYNC_BYTE || (marker[1] & 0x0f) != (tile_x & 0x0f) as u8 {
        return Err(Error::CorruptData(format!(
            "SAI2 invalid tile segment marker {:02x} {:02x} at tile_x={tile_x}",
            marker[0], marker[1]
        )));
    }
    let kind = marker[1] & 0xf0;
    if !matches!(kind, 0x00 | 0x50 | 0xa0) {
        return Err(Error::CorruptData(format!(
            "SAI2 unknown tile segment kind 0x{kind:02x}"
        )));
    }
    Ok(kind)
}

fn validate_row_end_marker(marker: [u8; 2], tile_x: i64, tile_x_end: i64) -> Result<(), Error> {
    if marker[0] != SYNC_BYTE
        || (marker[1] & 0xf0) != 0xf0
        || (marker[1] & 0x0f) != (tile_x_end & 0x0f) as u8
        || tile_x != tile_x_end
    {
        return Err(Error::CorruptData(format!(
            "SAI2 invalid row-end marker {:02x} {:02x} at tile_x={tile_x} (expected {tile_x_end})",
            marker[0], marker[1]
        )));
    }
    Ok(())
}

/// Pixel codec stored at the beginning of `lpix`, `mpix`, `fpix`, and `intg` chunks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PixelCodec {
    Empty,
    Raw,
    Dpcm,
    Jssf,
}

pub fn parse_pixel_codec(tag: u32) -> Result<PixelCodec, Error> {
    match tag {
        0 => Ok(PixelCodec::Empty),
        0x00776172 => Ok(PixelCodec::Raw),
        0x6d637064 => Ok(PixelCodec::Dpcm),
        0x6673736a => Ok(PixelCodec::Jssf),
        _ => Err(Error::CorruptData(format!(
            "unknown SAI2 pixel codec 0x{tag:08x}"
        ))),
    }
}

#[inline]
fn clamp_premul_bgra14(raw: &[u8; 8]) -> [u16; 4] {
    let a = u16::from_le_bytes([raw[6], raw[7]]).min(CHANNEL_MAX);
    [
        u16::from_le_bytes([raw[0], raw[1]]).min(a),
        u16::from_le_bytes([raw[2], raw[3]]).min(a),
        u16::from_le_bytes([raw[4], raw[5]]).min(a),
        a,
    ]
}

enum DecodedTileInput<'a, 'b> {
    Solid(&'a mut Cursor<'b>),
    Dpcm(&'a [i16]),
    Raw(&'a [u8]),
}

struct TileGridHeader<'a> {
    codec: PixelCodec,
    row_sizes: Vec<usize>,
    cur: Cursor<'a>,
}

fn read_tile_grid_header(
    data: &[u8],
    tiles_x: u32,
    tiles_y: u32,
) -> Result<Option<TileGridHeader<'_>>, Error> {
    if data.is_empty() || tiles_x == 0 || tiles_y == 0 {
        return Ok(None);
    }
    let mut cur = Cursor::new(data);
    let codec = parse_pixel_codec(cur.read_u32_le()?)?;
    match codec {
        PixelCodec::Empty => return Ok(None),
        PixelCodec::Raw | PixelCodec::Dpcm => {}
        PixelCodec::Jssf => {
            return Err(Error::CorruptData(
                "unexpected jssf codec in tile pixel chunk".into(),
            ));
        }
    }

    let table_bytes = (tiles_y as usize)
        .checked_mul(4)
        .ok_or(Error::UnexpectedEof)?;
    if table_bytes > cur.remaining() {
        return Err(Error::UnexpectedEof);
    }
    let mut row_sizes = Vec::with_capacity(tiles_y as usize);
    let mut total_row_bytes = 0usize;
    for _ in 0..tiles_y {
        let rs = cur.read_u32_le()? as usize;
        total_row_bytes = total_row_bytes
            .checked_add(rs)
            .ok_or(Error::UnexpectedEof)?;
        row_sizes.push(rs);
    }
    if total_row_bytes > cur.remaining() {
        return Err(Error::UnexpectedEof);
    }
    Ok(Some(TileGridHeader {
        codec,
        row_sizes,
        cur,
    }))
}

fn decode_tile_grid_rows(
    mut header: TileGridHeader<'_>,
    tile_x_start: i32,
    tiles_x: u32,
    channels: usize,
    mut on_tile: impl FnMut(u32, u32, DecodedTileInput<'_, '_>) -> Result<(), Error>,
) -> Result<(), Error> {
    let codec = header.codec;
    let row_sizes = header.row_sizes;
    let cur = &mut header.cur;

    let tile_x_start64 = i64::from(tile_x_start);
    let tile_x_end = tile_x_start64 + i64::from(tiles_x);
    let raw_tile_bytes = TILE_PIXELS * channels * 2;
    let mut deltas = vec![0i16; TILE_PIXELS * channels];

    for (ty, &row_size) in row_sizes.iter().enumerate() {
        let row_bytes = cur.read_bytes(row_size)?;
        if row_bytes.is_empty() {
            continue;
        }
        let mut row_cur = Cursor::new(row_bytes);
        let mut cur_tx = tile_x_start64;
        while cur_tx < tile_x_end {
            let marker = row_cur.read_array::<2>()?;
            match validate_segment_marker(marker, cur_tx)? {
                0x00 => {
                    let count = i64::from(row_cur.read_u16_le()?);
                    cur_tx += count + 1;
                }
                0x50 => {
                    on_tile(
                        (cur_tx - tile_x_start64) as u32,
                        ty as u32,
                        DecodedTileInput::Solid(&mut row_cur),
                    )?;
                    cur_tx += 1;
                }
                0xa0 => {
                    let gx = (cur_tx - tile_x_start64) as u32;
                    let gy = ty as u32;
                    if codec == PixelCodec::Dpcm {
                        let declared = (row_cur.read_u16_le()? as usize).min(MAX_DPCM_TILE_BYTES);
                        let tail = row_cur.rest();
                        let decode_slice = &tail[..declared.min(tail.len())];
                        let consumed = unpack_bitstream(
                            decode_slice,
                            &mut deltas,
                            TILE_PIXELS,
                            channels,
                            channels,
                        )?;
                        let advance = resolve_dpcm_advance(tail, declared, consumed, cur_tx + 1)?;
                        row_cur.skip(advance)?;
                        on_tile(gx, gy, DecodedTileInput::Dpcm(&deltas))?;
                    } else {
                        let raw = row_cur.read_bytes(raw_tile_bytes)?;
                        on_tile(gx, gy, DecodedTileInput::Raw(raw))?;
                    }
                    cur_tx += 1;
                }
                _ => unreachable!(),
            }
        }
        let end_marker = row_cur.read_array::<2>()?;
        validate_row_end_marker(end_marker, cur_tx, tile_x_end)?;
    }

    Ok(())
}

/// Decode a `lpix` or `fpix` 4-channel 16-bit RGBA tile grid (`FUN_140124770` + `FUN_1401242c0`).
pub fn decode_rgba16_grid(
    data: &[u8],
    tile_x_start: i32,
    tile_y_start: i32,
    tiles_x: u32,
    tiles_y: u32,
) -> Result<TileGrid, Error> {
    let origin_x = tile_x_start.saturating_mul(TILE_SIZE as i32);
    let origin_y = tile_y_start.saturating_mul(TILE_SIZE as i32);
    let Some(header) = read_tile_grid_header(data, tiles_x, tiles_y)? else {
        return Ok(TileGrid {
            origin_x,
            origin_y,
            tiles_x,
            tiles_y,
            tiles: Vec::new(),
        });
    };
    let mut grid = TileGrid::new(origin_x, origin_y, tiles_x, tiles_y);
    decode_tile_grid_rows(header, tile_x_start, tiles_x, 4, |gx, gy, input| {
        match input {
            DecodedTileInput::Solid(row_cur) => {
                let px = clamp_premul_bgra14(&row_cur.read_array::<8>()?);
                if px != [0, 0, 0, 0] {
                    grid.set_tile(gx, gy, RgbaTile::Solid(px));
                }
            }
            DecodedTileInput::Dpcm(deltas) => {
                grid.set_tile(gx, gy, RgbaTile::Pixels(undo_dpcm_rgba16_tile(deltas)));
            }
            DecodedTileInput::Raw(raw) => {
                let mut pixels = Box::new([[0u16; 4]; TILE_PIXELS]);
                for (dst, src) in pixels.iter_mut().zip(raw.as_chunks::<8>().0) {
                    *dst = clamp_premul_bgra14(src);
                }
                grid.set_tile(gx, gy, RgbaTile::Pixels(pixels));
            }
        }
        Ok(())
    })?;
    Ok(grid)
}

/// Decode an `mpix` or floating-mask `fpix` 1-channel 16-bit tile grid (`FUN_140124770` + `FUN_1401242c0`).
pub fn decode_mask16_grid(
    data: &[u8],
    tile_x_start: i32,
    tile_y_start: i32,
    tiles_x: u32,
    tiles_y: u32,
    default_value: u16,
) -> Result<MaskGrid, Error> {
    let origin_x = tile_x_start.saturating_mul(TILE_SIZE as i32);
    let origin_y = tile_y_start.saturating_mul(TILE_SIZE as i32);
    let Some(header) = read_tile_grid_header(data, tiles_x, tiles_y)? else {
        return Ok(MaskGrid {
            origin_x,
            origin_y,
            tiles_x,
            tiles_y,
            default_value,
            tiles: Vec::new(),
        });
    };
    let mut grid = MaskGrid::new(origin_x, origin_y, tiles_x, tiles_y, default_value);
    decode_tile_grid_rows(header, tile_x_start, tiles_x, 1, |gx, gy, input| {
        match input {
            DecodedTileInput::Solid(row_cur) => {
                let val = row_cur.read_u16_le()?.min(CHANNEL_MAX);
                if val != default_value {
                    grid.set_tile(gx, gy, MaskTile::Solid(val));
                }
            }
            DecodedTileInput::Dpcm(deltas) => {
                grid.set_tile(gx, gy, MaskTile::Pixels(undo_dpcm_mask16_tile(deltas)));
            }
            DecodedTileInput::Raw(raw) => {
                let mut pixels = Box::new([0u16; TILE_PIXELS]);
                for (dst, &src) in pixels.iter_mut().zip(raw.as_chunks::<2>().0) {
                    *dst = u16::from_le_bytes(src).min(CHANNEL_MAX);
                }
                grid.set_tile(gx, gy, MaskTile::Pixels(pixels));
            }
        }
        Ok(())
    })?;
    Ok(grid)
}

/// Decode a SAI2 `intg` integrated composite image (`FUN_140122e70` + `FUN_140122900`).
///
/// Returns `Ok(None)` if the chunk is empty, or an RGBA8 image (converting from
/// SAI2's internal BGRA8/BGR8 storage). For `jssf`, returns the raw JPEG bytes via
/// [`IntegratedImage`](crate::IntegratedImage).
pub fn decode_intg_dpcm_or_raw(
    data: &[u8],
    width: u32,
    height: u32,
    has_alpha: bool,
) -> Result<Option<crate::IntegratedImage>, Error> {
    if data.len() < 4 || width == 0 || height == 0 {
        return Ok(None);
    }
    let mut cur = Cursor::new(data);
    let codec = parse_pixel_codec(cur.read_u32_le()?)?;
    match codec {
        PixelCodec::Empty => return Ok(None),
        PixelCodec::Jssf => {
            return Ok(Some(crate::IntegratedImage::Jpeg(cur.rest().to_vec())));
        }
        PixelCodec::Raw | PixelCodec::Dpcm => {}
    }

    let tiles_x = width.div_ceil(256) as usize;
    let tiles_y = height.div_ceil(256) as usize;
    let tile_count = tiles_x
        .checked_mul(tiles_y)
        .ok_or(Error::CorruptData("SAI2 intg tile count overflow".into()))?;
    // Skip u32 tile-length table
    cur.skip(
        tile_count
            .checked_mul(4)
            .ok_or(Error::CorruptData("SAI2 intg table overflow".into()))?,
    )?;

    let min_sync_bytes = tiles_y
        .checked_mul(tiles_x.saturating_mul(2).saturating_add(2))
        .ok_or(Error::UnexpectedEof)?;
    if cur.remaining() < min_sync_bytes {
        return Err(Error::UnexpectedEof);
    }
    let in_channels = if has_alpha { 4usize } else { 3usize };
    let w = width as usize;
    let h = height as usize;
    let out_len = w
        .checked_mul(h)
        .and_then(|n| n.checked_mul(4))
        .ok_or(Error::CorruptData("SAI2 intg image size overflow".into()))?;
    let mut out = vec![0u8; out_len];
    let mut prev_row = vec![0u8; 256 * 4];
    let mut cur_row = vec![0u8; 256 * 4];
    let mut deltas = vec![0i16; 256 * 4];

    for ty in 0..tiles_y {
        let y0 = ty * 256;
        let tile_h = (h - y0).min(256);
        for tx in 0..tiles_x {
            let x0 = tx * 256;
            let tile_w = (w - x0).min(256);
            // Sync marker: [0xFF, tx & 0xFF] (`FUN_140121530`)
            let sync = cur.read_array::<2>()?;
            if sync[0] != SYNC_BYTE || sync[1] != (tx & 0xff) as u8 {
                return Err(Error::CorruptData(format!(
                    "SAI2 intg sync mismatch {:02x} {:02x} at tx={tx}",
                    sync[0], sync[1]
                )));
            }
            prev_row[..tile_w * 4].fill(0);
            for y in 0..tile_h {
                if codec == PixelCodec::Dpcm {
                    let consumed =
                        unpack_bitstream(cur.rest(), &mut deltas, tile_w, 4, in_channels)?;
                    cur.skip(consumed)?;
                    undo_dpcm_intg_row(&prev_row, &deltas, &mut cur_row, tile_w);
                    prev_row[..tile_w * 4].copy_from_slice(&cur_row[..tile_w * 4]);
                } else {
                    let raw = cur.read_bytes(tile_w * in_channels)?;
                    for x in 0..tile_w {
                        let s = x * in_channels;
                        let d = x * 4;
                        cur_row[d] = raw[s];
                        cur_row[d + 1] = raw[s + 1];
                        cur_row[d + 2] = raw[s + 2];
                        cur_row[d + 3] = if has_alpha { raw[s + 3] } else { 255 };
                    }
                }
                let dst_row = ((y0 + y) * w + x0) * 4;
                for x in 0..tile_w {
                    let s = x * 4;
                    let d = dst_row + x * 4;
                    // BGRA -> RGBA
                    out[d] = cur_row[s + 2];
                    out[d + 1] = cur_row[s + 1];
                    out[d + 2] = cur_row[s];
                    out[d + 3] = if has_alpha { cur_row[s + 3] } else { 255 };
                }
            }
        }
        // End-of-row sync marker: [0xFF, tiles_x & 0xFF]
        let row_end = cur.read_array::<2>()?;
        if row_end[0] != SYNC_BYTE || row_end[1] != (tiles_x & 0xff) as u8 {
            return Err(Error::CorruptData(format!(
                "SAI2 intg row-end sync mismatch {:02x} {:02x}",
                row_end[0], row_end[1]
            )));
        }
    }

    Ok(Some(crate::IntegratedImage::Rgba8(RgbaImage {
        width,
        height,
        data: out,
    })))
}
