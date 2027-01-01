use std::collections::{HashMap, HashSet};
use std::io::SeekFrom;
use std::sync::{Arc, Mutex};

use ika_compositing::layers::{LayerPixels, validate_canvas};
use panko_core::Fraction;
use shrimply_asset::ReadSeek;
use shrimply_layered_image_common::io::{BytesReader, read_exact_vec, zlib_decompress_exact};
use shrimply_layered_image_common::pixels::{empty_pixels, pack_canvas_rgba_owned, try_vec_zeroed};
pub use shrimply_layered_image_common::{Animation, BlendMode, Group, Node};

const HEADER_SIZE: usize = 128;
const FRAME_HEADER_SIZE: usize = 16;
const CHUNK_HEADER_SIZE: usize = 6;
const HEADER_MAGIC: u16 = 0xA5E0;
const FRAME_MAGIC: u16 = 0xF1FA;

const CHUNK_OLD_PALETTE_4: u16 = 0x0004;
const CHUNK_OLD_PALETTE_11: u16 = 0x0011;
const CHUNK_LAYER: u16 = 0x2004;
const CHUNK_CEL: u16 = 0x2005;
const CHUNK_PALETTE: u16 = 0x2019;
const CHUNK_TILESET: u16 = 0x2023;

const MAX_PALETTE_ENTRIES: usize = 1 << 20;

pub type Document = shrimply_layered_image_common::Document<Raster>;
pub type Layer = shrimply_layered_image_common::Layer<Raster>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Cel(pub u32);

pub struct Raster {
    shared: Arc<Shared>,
    is_background: bool,
    tileset: Option<Arc<Tileset>>,
    frames: Vec<Option<Cel>>,
    cels: Vec<CelRecord>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ColorDepth {
    Indexed,
    Grayscale,
    Rgba,
}

impl ColorDepth {
    fn from_u16(bits: u16) -> Result<Self, String> {
        match bits {
            8 => Ok(Self::Indexed),
            16 => Ok(Self::Grayscale),
            32 => Ok(Self::Rgba),
            other => Err(format!("unsupported Aseprite color depth {other}")),
        }
    }

    fn bytes_per_pixel(self) -> usize {
        match self {
            Self::Indexed => 1,
            Self::Grayscale => 2,
            Self::Rgba => 4,
        }
    }
}

struct Shared {
    reader: Mutex<Box<dyn ReadSeek>>,
    canvas_w: u32,
    canvas_h: u32,
    color_depth: ColorDepth,
    transparent_index: u8,
}

impl Shared {
    fn read_slice(&self, offset: u64, len: usize) -> Result<Vec<u8>, String> {
        let mut reader = self
            .reader
            .lock()
            .map_err(|_| "Aseprite reader lock poisoned".to_string())?;
        reader
            .seek(SeekFrom::Start(offset))
            .map_err(|e| format!("failed to seek Aseprite stream: {e}"))?;
        read_exact_vec(&mut **reader, len)
    }
}

enum TilesetSource {
    External,
    Compressed { offset: u64, len: usize },
}

struct Tileset {
    tile_count: u32,
    tile_w: u16,
    tile_h: u16,
    empty_tile_zero: bool,
    source: TilesetSource,
    decoded_raw: Mutex<Option<Arc<[u8]>>>,
}

impl Tileset {
    fn decoded_len(&self, depth: ColorDepth) -> Result<usize, String> {
        (self.tile_w as usize)
            .checked_mul(self.tile_h as usize)
            .and_then(|n| n.checked_mul(self.tile_count as usize))
            .and_then(|n| n.checked_mul(depth.bytes_per_pixel()))
            .ok_or("Aseprite tileset dimensions overflow".into())
    }
    fn raw_pixels(&self, shared: &Shared) -> Result<Arc<[u8]>, String> {
        {
            let guard = self
                .decoded_raw
                .lock()
                .map_err(|_| "Aseprite tileset lock poisoned".to_string())?;
            if let Some(pixels) = guard.as_ref() {
                return Ok(Arc::clone(pixels));
            }
        }
        let (offset, len) = match self.source {
            TilesetSource::External => {
                return Err("external Aseprite tilesets are not supported".into());
            }
            TilesetSource::Compressed { offset, len } => (offset, len),
        };
        let expected = self.decoded_len(shared.color_depth)?;
        let compressed = shared.read_slice(offset, len)?;
        let raw: Arc<[u8]> = zlib_decompress_exact(compressed.as_slice(), expected)?.into();
        let mut guard = self
            .decoded_raw
            .lock()
            .map_err(|_| "Aseprite tileset lock poisoned".to_string())?;
        Ok(Arc::clone(guard.get_or_insert(raw)))
    }
}

#[derive(Clone)]
enum CelPayload {
    Image {
        width: u16,
        height: u16,
        compressed: bool,
        offset: u64,
        len: usize,
    },
    Tilemap {
        width_tiles: u16,
        height_tiles: u16,
        bits_per_tile: u16,
        tile_id_mask: u32,
        x_flip_mask: u32,
        y_flip_mask: u32,
        d_flip_mask: u32,
        offset: u64,
        len: usize,
    },
}

#[derive(Clone)]
struct CelRecord {
    x: i16,
    y: i16,
    opacity: u8,
    palette: Arc<[[u8; 4]]>,
    payload: CelPayload,
}

impl Raster {
    pub fn cel_at(&self, frame: u32) -> Option<Cel> {
        self.frames.get(frame as usize).copied().flatten()
    }

    pub fn decode(&self, cel: Cel) -> Result<LayerPixels, String> {
        let record = self
            .cels
            .get(cel.0 as usize)
            .ok_or_else(|| "Aseprite cel does not belong to this layer".to_string())?;
        let (out_w, out_h, mut rgba) = match &record.payload {
            CelPayload::Image {
                width,
                height,
                compressed,
                offset,
                len,
            } => {
                let w = u32::from(*width);
                let h = u32::from(*height);
                if w == 0 || h == 0 {
                    return Ok(empty_pixels());
                }
                let raw_bytes = self.shared.read_slice(*offset, *len)?;
                let bpp = self.shared.color_depth.bytes_per_pixel();
                let expected = (w as usize)
                    .checked_mul(h as usize)
                    .and_then(|n| n.checked_mul(bpp))
                    .ok_or("Aseprite cel dimensions overflow")?;
                let pixels = if *compressed {
                    zlib_decompress_exact(raw_bytes.as_slice(), expected)?
                } else {
                    if raw_bytes.len() != expected {
                        return Err(format!(
                            "Aseprite raw cel size mismatch: got {}, expected {expected}",
                            raw_bytes.len()
                        ));
                    }
                    raw_bytes
                };
                let rgba = pixels_to_rgba(
                    pixels,
                    self.shared.color_depth,
                    &record.palette,
                    self.shared.transparent_index,
                    self.is_background,
                )?;
                (w, h, rgba)
            }
            CelPayload::Tilemap {
                width_tiles,
                height_tiles,
                bits_per_tile,
                tile_id_mask,
                x_flip_mask,
                y_flip_mask,
                d_flip_mask,
                offset,
                len,
            } => {
                let tileset = self
                    .tileset
                    .as_ref()
                    .ok_or_else(|| "Aseprite tilemap layer is missing its tileset".to_string())?;
                let tw = u32::from(tileset.tile_w);
                let th = u32::from(tileset.tile_h);
                let wt = u32::from(*width_tiles);
                let ht = u32::from(*height_tiles);
                if wt == 0 || ht == 0 || tw == 0 || th == 0 {
                    return Ok(empty_pixels());
                }
                let out_w = wt
                    .checked_mul(tw)
                    .ok_or("Aseprite tilemap width overflow")?;
                let out_h = ht
                    .checked_mul(th)
                    .ok_or("Aseprite tilemap height overflow")?;
                validate_canvas(out_w, out_h)?;
                let tile_bytes = usize::from(*bits_per_tile / 8);
                let grid_len = (wt as usize)
                    .checked_mul(ht as usize)
                    .and_then(|n| n.checked_mul(tile_bytes))
                    .ok_or("Aseprite tilemap grid overflow")?;
                let compressed = self.shared.read_slice(*offset, *len)?;
                let grid = zlib_decompress_exact(compressed.as_slice(), grid_len)?;
                let tileset_raw = tileset.raw_pixels(&self.shared)?;

                let out_len = (out_w as usize)
                    .checked_mul(out_h as usize)
                    .and_then(|n| n.checked_mul(4))
                    .ok_or("Aseprite tilemap RGBA dimensions overflow")?;
                let mut rgba = try_vec_zeroed(out_len)?;

                let bpp = self.shared.color_depth.bytes_per_pixel();
                let tile_stride_bytes = (tw as usize) * (th as usize) * bpp;
                let id_shift = if *tile_id_mask == 0 {
                    0
                } else {
                    tile_id_mask.trailing_zeros()
                };
                let tw_us = tw as usize;
                let th_us = th as usize;
                let out_w_us = out_w as usize;

                for ty in 0..ht as usize {
                    for tx in 0..wt as usize {
                        let cell_off = (ty * wt as usize + tx) * tile_bytes;
                        let raw_tile = match *bits_per_tile {
                            8 => u32::from(grid[cell_off]),
                            16 => {
                                u32::from(u16::from_le_bytes([grid[cell_off], grid[cell_off + 1]]))
                            }
                            32 => u32::from_le_bytes([
                                grid[cell_off],
                                grid[cell_off + 1],
                                grid[cell_off + 2],
                                grid[cell_off + 3],
                            ]),
                            other => {
                                return Err(format!("unsupported Aseprite bits_per_tile {other}"));
                            }
                        };
                        let tile_id = if *tile_id_mask == 0 {
                            0
                        } else {
                            (raw_tile & *tile_id_mask) >> id_shift
                        };
                        if (tile_id == 0 && tileset.empty_tile_zero)
                            || tile_id >= tileset.tile_count
                        {
                            continue;
                        }
                        let flip_x = *x_flip_mask != 0 && (raw_tile & *x_flip_mask) != 0;
                        let flip_y = *y_flip_mask != 0 && (raw_tile & *y_flip_mask) != 0;
                        let flip_d = *d_flip_mask != 0 && (raw_tile & *d_flip_mask) != 0;
                        let tile_base = (tile_id as usize) * tile_stride_bytes;

                        for dy in 0..th_us {
                            for dx in 0..tw_us {
                                let mut sx = dx;
                                let mut sy = dy;
                                if flip_x {
                                    sx = tw_us - 1 - sx;
                                }
                                if flip_y {
                                    sy = th_us - 1 - sy;
                                }
                                if flip_d && tw_us == th_us {
                                    std::mem::swap(&mut sx, &mut sy);
                                }
                                let src_off = tile_base + (sy * tw_us + sx) * bpp;
                                let px = decode_pixel(
                                    &tileset_raw[src_off..src_off + bpp],
                                    self.shared.color_depth,
                                    &record.palette,
                                    self.shared.transparent_index,
                                    self.is_background,
                                );
                                let dst_off =
                                    ((ty * th_us + dy) * out_w_us + (tx * tw_us + dx)) * 4;
                                rgba[dst_off..dst_off + 4].copy_from_slice(&px);
                            }
                        }
                    }
                }
                (out_w, out_h, rgba)
            }
        };

        if record.opacity < u8::MAX {
            let op = u16::from(record.opacity);
            for px in rgba.as_chunks_mut::<4>().0 {
                px[3] = ((u16::from(px[3]) * op + 127) / 255) as u8;
            }
        }

        pack_canvas_rgba_owned(
            self.shared.canvas_w,
            self.shared.canvas_h,
            i32::from(record.x),
            i32::from(record.y),
            out_w,
            out_h,
            rgba,
        )
    }
}

#[inline]
fn indexed_rgba(
    idx: u8,
    palette: &[[u8; 4]],
    transparent_index: u8,
    is_background: bool,
) -> [u8; 4] {
    if !is_background && idx == transparent_index {
        [0, 0, 0, 0]
    } else {
        palette
            .get(usize::from(idx))
            .copied()
            .unwrap_or([0, 0, 0, 255])
    }
}

#[inline]
fn decode_pixel(
    src: &[u8],
    depth: ColorDepth,
    palette: &[[u8; 4]],
    transparent_index: u8,
    is_background: bool,
) -> [u8; 4] {
    match depth {
        ColorDepth::Rgba => [src[0], src[1], src[2], src[3]],
        ColorDepth::Grayscale => [src[0], src[0], src[0], src[1]],
        ColorDepth::Indexed => indexed_rgba(src[0], palette, transparent_index, is_background),
    }
}

fn pixels_to_rgba(
    pixels: Vec<u8>,
    depth: ColorDepth,
    palette: &[[u8; 4]],
    transparent_index: u8,
    is_background: bool,
) -> Result<Vec<u8>, String> {
    match depth {
        ColorDepth::Rgba => Ok(pixels),
        ColorDepth::Grayscale => {
            let out_len = pixels
                .len()
                .checked_mul(2)
                .ok_or("Aseprite grayscale buffer overflow")?;
            let mut out = Vec::new();
            out.try_reserve_exact(out_len).map_err(|e| e.to_string())?;
            for px in pixels.as_chunks::<2>().0 {
                out.extend_from_slice(&[px[0], px[0], px[0], px[1]]);
            }
            Ok(out)
        }
        ColorDepth::Indexed => {
            let out_len = pixels
                .len()
                .checked_mul(4)
                .ok_or("Aseprite indexed buffer overflow")?;
            let mut out = Vec::new();
            out.try_reserve_exact(out_len).map_err(|e| e.to_string())?;
            for &idx in &pixels {
                out.extend_from_slice(&indexed_rgba(
                    idx,
                    palette,
                    transparent_index,
                    is_background,
                ));
            }
            Ok(out)
        }
    }
}

fn parse_blend_mode(id: u16) -> Result<BlendMode, String> {
    use BlendMode::*;
    Ok(match id {
        0 => Normal,
        1 => Multiply,
        2 => Screen,
        3 => Overlay,
        4 => Darken,
        5 => Lighten,
        6 => ColorDodge,
        7 => ColorBurn,
        8 => HardLight,
        9 => SoftLight,
        10 => Difference,
        11 => Exclusion,
        12 => Hue,
        13 => Saturation,
        14 => Color,
        15 => Luminosity,
        16 => Add,
        17 => Subtract,
        18 => Divide,
        other => return Err(format!("unsupported Aseprite blend mode {other}")),
    })
}

fn read_ase_string(br: &mut BytesReader<'_>) -> Result<String, String> {
    let len = usize::from(br.read_u16_le()?);
    let bytes = br.read_bytes(len)?;
    Ok(String::from_utf8_lossy(bytes).into_owned())
}

enum RawLayerKind {
    Normal,
    Group,
    Tilemap { tileset_index: u32 },
}

struct RawLayer {
    name: String,
    kind: RawLayerKind,
    child_level: u16,
    visible: bool,
    is_background: bool,
    opacity: u8,
    blend_mode: BlendMode,
    frames: Vec<Option<Cel>>,
    cels: Vec<CelRecord>,
}

pub fn parse_reader(mut reader: Box<dyn ReadSeek>) -> Result<Document, String> {
    let file_len = reader
        .seek(SeekFrom::End(0))
        .map_err(|e| format!("failed to determine Aseprite file size: {e}"))?;
    reader
        .seek(SeekFrom::Start(0))
        .map_err(|e| format!("failed to seek Aseprite header: {e}"))?;

    if file_len < HEADER_SIZE as u64 {
        return Err("Aseprite file is truncated".into());
    }
    let mut header_bytes = [0u8; HEADER_SIZE];
    reader
        .read_exact(&mut header_bytes)
        .map_err(|e| format!("failed to read Aseprite header: {e}"))?;

    let mut hdr = BytesReader::new(&header_bytes);
    let _file_size = hdr.read_u32_le()?;
    let magic = hdr.read_u16_le()?;
    if magic != HEADER_MAGIC {
        return Err("not a valid Aseprite file".into());
    }
    let frame_count = hdr.read_u16_le()?;
    if frame_count == 0 {
        return Err("Aseprite file has no frames".into());
    }
    let width = u32::from(hdr.read_u16_le()?);
    let height = u32::from(hdr.read_u16_le()?);
    validate_canvas(width, height)?;
    let color_depth = ColorDepth::from_u16(hdr.read_u16_le()?)?;
    let header_flags = hdr.read_u32_le()?;
    let opacity_valid = (header_flags & 1) != 0;
    let composite_groups = (header_flags & 2) != 0;
    let fallback_speed = hdr.read_u16_le()?;
    hdr.skip(8)?;
    let transparent_index = hdr.read_u8()?;

    let mut raw_layers: Vec<RawLayer> = Vec::new();
    let mut tilesets: HashMap<u32, Arc<Tileset>> = HashMap::new();
    let mut palette: Vec<[u8; 4]> = Vec::new();
    let mut palette_arc: Arc<[[u8; 4]]> = Arc::from([]);
    let mut has_modern_palette = false;
    let mut has_old_palette_4 = false;
    let mut frame_ends = Vec::with_capacity(usize::from(frame_count));

    let mut elapsed_ms = 0u64;
    let mut pos = HEADER_SIZE as u64;
    for frame_idx in 0..usize::from(frame_count) {
        if pos + FRAME_HEADER_SIZE as u64 > file_len {
            return Err("unexpected end of Aseprite frame header".into());
        }
        reader
            .seek(SeekFrom::Start(pos))
            .map_err(|e| format!("failed to seek Aseprite frame: {e}"))?;
        let mut frame_hdr_bytes = [0u8; FRAME_HEADER_SIZE];
        reader
            .read_exact(&mut frame_hdr_bytes)
            .map_err(|e| format!("failed to read Aseprite frame header: {e}"))?;
        let mut fhdr = BytesReader::new(&frame_hdr_bytes);
        let bytes_in_frame = fhdr.read_u32_le()?;
        let frame_magic = fhdr.read_u16_le()?;
        if frame_magic != FRAME_MAGIC {
            return Err("invalid Aseprite frame magic".into());
        }
        let old_chunks = fhdr.read_u16_le()?;
        let duration_ms = fhdr.read_u16_le()?;
        fhdr.skip(2)?;
        let new_chunks = fhdr.read_u32_le()?;
        let chunk_count = if new_chunks == 0 {
            u32::from(old_chunks)
        } else {
            new_chunks
        };

        if bytes_in_frame < FRAME_HEADER_SIZE as u32 {
            return Err("invalid Aseprite frame size".into());
        }
        let frame_end = pos
            .checked_add(u64::from(bytes_in_frame))
            .ok_or("Aseprite frame offset overflow")?;
        if frame_end > file_len {
            return Err("Aseprite frame extends past end of file".into());
        }
        let duration = if duration_ms == 0 {
            fallback_speed
        } else {
            duration_ms
        };
        elapsed_ms += u64::from(duration.max(1));
        frame_ends.push(Fraction::new(elapsed_ms, 1000u64));

        let mut frame_new_cels: Vec<(usize, usize)> = Vec::new();
        let mut frame_linked_cels: Vec<(usize, usize, i16, i16, u8)> = Vec::new();
        let mut chunk_pos = pos + FRAME_HEADER_SIZE as u64;
        for _ in 0..chunk_count {
            if chunk_pos + CHUNK_HEADER_SIZE as u64 > frame_end {
                return Err("Aseprite chunk header extends past frame".into());
            }
            reader
                .seek(SeekFrom::Start(chunk_pos))
                .map_err(|e| format!("failed to seek Aseprite chunk: {e}"))?;
            let mut chdr_bytes = [0u8; CHUNK_HEADER_SIZE];
            reader
                .read_exact(&mut chdr_bytes)
                .map_err(|e| format!("failed to read Aseprite chunk header: {e}"))?;
            let mut chdr = BytesReader::new(&chdr_bytes);
            let chunk_size = chdr.read_u32_le()?;
            let chunk_type = chdr.read_u16_le()?;
            if chunk_size < CHUNK_HEADER_SIZE as u32 {
                return Err("invalid Aseprite chunk size".into());
            }
            let chunk_end = chunk_pos
                .checked_add(u64::from(chunk_size))
                .ok_or("Aseprite chunk offset overflow")?;
            if chunk_end > frame_end {
                return Err("Aseprite chunk extends past frame".into());
            }
            let payload_offset = chunk_pos + CHUNK_HEADER_SIZE as u64;
            let payload_len = (chunk_size - CHUNK_HEADER_SIZE as u32) as usize;

            match chunk_type {
                CHUNK_LAYER => {
                    let payload = read_exact_vec(&mut *reader, payload_len)?;
                    let mut br = BytesReader::new(&payload);
                    let flags = br.read_u16_le()?;
                    let layer_type = br.read_u16_le()?;
                    let child_level = br.read_u16_le()?;
                    br.skip(4)?; // default width/height (ignored)
                    let blend_mode_id = br.read_u16_le()?;
                    let raw_opacity = br.read_u8()?;
                    br.skip(3)?;
                    let name = read_ase_string(&mut br)?;
                    let kind = match layer_type {
                        0 => RawLayerKind::Normal,
                        1 => RawLayerKind::Group,
                        2 => RawLayerKind::Tilemap {
                            tileset_index: br.read_u32_le()?,
                        },
                        other => return Err(format!("unsupported Aseprite layer type {other}")),
                    };
                    let group = matches!(kind, RawLayerKind::Group);
                    let blend_mode = if group && !composite_groups {
                        BlendMode::PassThrough
                    } else {
                        parse_blend_mode(blend_mode_id)?
                    };
                    let use_opacity = if group {
                        composite_groups
                    } else {
                        opacity_valid
                    };
                    let opacity = if use_opacity { raw_opacity } else { u8::MAX };
                    raw_layers.push(RawLayer {
                        name,
                        kind,
                        child_level,
                        visible: (flags & 1) != 0,
                        is_background: (flags & 8) != 0,
                        opacity,
                        blend_mode,
                        frames: if group {
                            Vec::new()
                        } else {
                            vec![None; usize::from(frame_count)]
                        },
                        cels: Vec::new(),
                    });
                }
                CHUNK_PALETTE => {
                    let payload = read_exact_vec(&mut *reader, payload_len)?;
                    let mut br = BytesReader::new(&payload);
                    let new_size = br.read_u32_le()? as usize;
                    let first = br.read_u32_le()? as usize;
                    let last = br.read_u32_le()? as usize;
                    br.skip(8)?;
                    has_modern_palette = true;
                    let has_entries = payload_len > 20 && first <= last;
                    let required = new_size.max(if has_entries {
                        last.checked_add(1)
                            .ok_or("Aseprite palette size overflow")?
                    } else {
                        0
                    });
                    if required > MAX_PALETTE_ENTRIES {
                        return Err("Aseprite palette exceeds maximum supported size".into());
                    }
                    palette.resize(required, [0, 0, 0, 255]);
                    if has_entries {
                        for slot in &mut palette[first..=last] {
                            let entry_flags = br.read_u16_le()?;
                            let r = br.read_u8()?;
                            let g = br.read_u8()?;
                            let b = br.read_u8()?;
                            let a = br.read_u8()?;
                            if (entry_flags & 1) != 0 {
                                let _ = read_ase_string(&mut br)?;
                            }
                            *slot = [r, g, b, a];
                        }
                    }
                    palette_arc = Arc::from(palette.as_slice());
                }
                CHUNK_OLD_PALETTE_4 | CHUNK_OLD_PALETTE_11
                    if !has_modern_palette
                        && (chunk_type == CHUNK_OLD_PALETTE_4 || !has_old_palette_4) =>
                {
                    if chunk_type == CHUNK_OLD_PALETTE_4 {
                        has_old_palette_4 = true;
                    }
                    let payload = read_exact_vec(&mut *reader, payload_len)?;
                    let mut br = BytesReader::new(&payload);
                    let packet_count = br.read_u16_le()?;
                    let scale_6bit = chunk_type == CHUNK_OLD_PALETTE_11;
                    let mut idx = 0usize;
                    for _ in 0..packet_count {
                        let skip = usize::from(br.read_u8()?);
                        let count_raw = br.read_u8()?;
                        let count = if count_raw == 0 {
                            256
                        } else {
                            usize::from(count_raw)
                        };
                        idx = idx
                            .checked_add(skip)
                            .ok_or("Aseprite old palette index overflow")?;
                        let end = idx
                            .checked_add(count)
                            .ok_or("Aseprite old palette index overflow")?;
                        if end > MAX_PALETTE_ENTRIES {
                            return Err("Aseprite palette exceeds maximum supported size".into());
                        }
                        if palette.len() < end {
                            palette.resize(end, [0, 0, 0, 255]);
                        }
                        for slot in &mut palette[idx..end] {
                            let mut r = br.read_u8()?;
                            let mut g = br.read_u8()?;
                            let mut b = br.read_u8()?;
                            if scale_6bit {
                                r = ((r & 0x3F) << 2) | ((r & 0x3F) >> 4);
                                g = ((g & 0x3F) << 2) | ((g & 0x3F) >> 4);
                                b = ((b & 0x3F) << 2) | ((b & 0x3F) >> 4);
                            }
                            *slot = [r, g, b, 255];
                        }
                        idx = end;
                    }
                    palette_arc = Arc::from(palette.as_slice());
                }
                CHUNK_TILESET => {
                    // Read metadata prefix without loading compressed pixel payload into memory.
                    let header_read_len = payload_len.min(4096);
                    let prefix = read_exact_vec(&mut *reader, header_read_len)?;
                    let mut br = BytesReader::new(&prefix);
                    let id = br.read_u32_le()?;
                    let flags = br.read_u32_le()?;
                    let tile_count = br.read_u32_le()?;
                    let tile_w = br.read_u16_le()?;
                    let tile_h = br.read_u16_le()?;
                    let _base_index = br.read_i16_le()?;
                    br.skip(14)?;
                    let name_len = usize::from(br.read_u16_le()?);
                    let after_name = br
                        .pos()
                        .checked_add(name_len)
                        .ok_or("Aseprite tileset name overflow")?;
                    if after_name > payload_len {
                        return Err("Aseprite tileset name extends past chunk".into());
                    }
                    let mut cursor = after_name;
                    if (flags & 1) != 0 {
                        cursor = cursor
                            .checked_add(8)
                            .ok_or("Aseprite tileset external ref overflow")?;
                        if cursor > payload_len {
                            return Err("Aseprite tileset external ref extends past chunk".into());
                        }
                    }
                    let source = if (flags & 2) != 0 {
                        if cursor + 4 > payload_len {
                            return Err("Aseprite tileset compressed length missing".into());
                        }
                        reader
                            .seek(SeekFrom::Start(payload_offset + cursor as u64))
                            .map_err(|e| format!("failed to seek Aseprite tileset: {e}"))?;
                        let mut len_bytes = [0u8; 4];
                        reader
                            .read_exact(&mut len_bytes)
                            .map_err(|e| format!("failed to read Aseprite tileset length: {e}"))?;
                        let compressed_len = u32::from_le_bytes(len_bytes) as usize;
                        let data_start = cursor + 4;
                        if data_start
                            .checked_add(compressed_len)
                            .is_none_or(|end| end > payload_len)
                        {
                            return Err("Aseprite tileset pixel data extends past chunk".into());
                        }
                        TilesetSource::Compressed {
                            offset: payload_offset + data_start as u64,
                            len: compressed_len,
                        }
                    } else {
                        TilesetSource::External
                    };
                    tilesets.insert(
                        id,
                        Arc::new(Tileset {
                            tile_count,
                            tile_w,
                            tile_h,
                            empty_tile_zero: (flags & 4) != 0,
                            source,
                            decoded_raw: Mutex::new(None),
                        }),
                    );
                }
                CHUNK_CEL => {
                    if payload_len < 16 {
                        return Err("Aseprite cel chunk is truncated".into());
                    }
                    let meta_len = payload_len.min(48);
                    let meta = read_exact_vec(&mut *reader, meta_len)?;
                    let mut br = BytesReader::new(&meta);
                    let layer_index = usize::from(br.read_u16_le()?);
                    let x = br.read_i16_le()?;
                    let y = br.read_i16_le()?;
                    let opacity = br.read_u8()?;
                    let cel_type = br.read_u16_le()?;
                    let z_index = br.read_i16_le()?;
                    if z_index != 0 {
                        return Err(format!("unsupported Aseprite cel z-index {z_index}"));
                    }
                    br.skip(5)?;

                    let layer = raw_layers.get_mut(layer_index).ok_or_else(|| {
                        format!("Aseprite cel references unknown layer index {layer_index}")
                    })?;

                    if matches!(layer.kind, RawLayerKind::Group) {
                        return Err("Aseprite cel references a group".into());
                    }
                    match cel_type {
                        0 | 2 => {
                            if payload_len < 20 {
                                return Err("Aseprite image cel header is truncated".into());
                            }
                            let cel_w = br.read_u16_le()?;
                            let cel_h = br.read_u16_le()?;
                            let cel_idx = layer.cels.len();
                            let cel_id = Cel(cel_idx as u32);
                            layer.cels.push(CelRecord {
                                x,
                                y,
                                opacity,
                                palette: Arc::clone(&palette_arc),
                                payload: CelPayload::Image {
                                    width: cel_w,
                                    height: cel_h,
                                    compressed: cel_type == 2,
                                    offset: payload_offset + 20,
                                    len: payload_len - 20,
                                },
                            });
                            frame_new_cels.push((layer_index, cel_idx));
                            layer.frames[frame_idx] = Some(cel_id);
                        }
                        1 => {
                            if payload_len < 18 {
                                return Err("Aseprite linked cel is truncated".into());
                            }
                            let linked_frame = usize::from(br.read_u16_le()?);
                            if linked_frame >= frame_idx {
                                return Err(format!(
                                    "Aseprite linked cel references non-preceding frame {linked_frame}"
                                ));
                            }
                            frame_linked_cels.push((layer_index, linked_frame, x, y, opacity));
                        }
                        3 => {
                            if payload_len < 48 {
                                return Err("Aseprite tilemap cel header is truncated".into());
                            }
                            let width_tiles = br.read_u16_le()?;
                            let height_tiles = br.read_u16_le()?;
                            let bits_per_tile = br.read_u16_le()?;
                            if !matches!(bits_per_tile, 8 | 16 | 32) {
                                return Err(format!(
                                    "unsupported Aseprite tilemap bits_per_tile {bits_per_tile}"
                                ));
                            }
                            let tile_id_mask = br.read_u32_le()?;
                            let x_flip_mask = br.read_u32_le()?;
                            let y_flip_mask = br.read_u32_le()?;
                            let d_flip_mask = br.read_u32_le()?;
                            br.skip(10)?;
                            let cel_idx = layer.cels.len();
                            let cel_id = Cel(cel_idx as u32);
                            layer.cels.push(CelRecord {
                                x,
                                y,
                                opacity,
                                palette: Arc::clone(&palette_arc),
                                payload: CelPayload::Tilemap {
                                    width_tiles,
                                    height_tiles,
                                    bits_per_tile,
                                    tile_id_mask,
                                    x_flip_mask,
                                    y_flip_mask,
                                    d_flip_mask,
                                    offset: payload_offset + 48,
                                    len: payload_len - 48,
                                },
                            });
                            frame_new_cels.push((layer_index, cel_idx));
                            layer.frames[frame_idx] = Some(cel_id);
                        }
                        other => return Err(format!("unsupported Aseprite cel type {other}")),
                    }
                }
                _ => {}
            }

            chunk_pos = chunk_end;
        }
        for (layer_index, cel_idx) in frame_new_cels {
            raw_layers[layer_index].cels[cel_idx].palette = Arc::clone(&palette_arc);
        }
        for (layer_index, linked_frame, x, y, opacity) in frame_linked_cels {
            let layer = &mut raw_layers[layer_index];
            let Some(target_cel) = layer.frames.get(linked_frame).copied().flatten() else {
                return Err(format!(
                    "Aseprite linked cel references empty frame {linked_frame}"
                ));
            };
            let target = &layer.cels[target_cel.0 as usize];
            let same_palette =
                color_depth != ColorDepth::Indexed || Arc::ptr_eq(&target.palette, &palette_arc);
            if target.x == x && target.y == y && target.opacity == opacity && same_palette {
                layer.frames[frame_idx] = Some(target_cel);
            } else {
                let mut cloned = target.clone();
                cloned.x = x;
                cloned.y = y;
                cloned.opacity = opacity;
                cloned.palette = Arc::clone(&palette_arc);
                let cel_id = Cel(layer.cels.len() as u32);
                layer.cels.push(cloned);
                layer.frames[frame_idx] = Some(cel_id);
            }
        }
        pos = frame_end;
    }

    // Build parent-child tree from bottom-to-top Aseprite file order.
    let mut root_children: Vec<usize> = Vec::new();
    let mut group_children: Vec<Vec<usize>> = vec![Vec::new(); raw_layers.len()];
    let mut group_stack: Vec<(u16, usize)> = Vec::new();

    for (raw_idx, raw) in raw_layers.iter().enumerate() {
        while group_stack
            .last()
            .is_some_and(|&(lvl, _)| lvl >= raw.child_level)
        {
            group_stack.pop();
        }
        if let Some(&(_, parent_raw)) = group_stack.last() {
            group_children[parent_raw].push(raw_idx);
        } else {
            root_children.push(raw_idx);
        }
        if matches!(raw.kind, RawLayerKind::Group) {
            group_stack.push((raw.child_level, raw_idx));
        }
    }

    let shared = Arc::new(Shared {
        reader: Mutex::new(reader),
        canvas_w: width,
        canvas_h: height,
        color_depth,
        transparent_index,
    });

    struct TreeEmitter<'a> {
        raw_slots: Vec<Option<RawLayer>>,
        group_children: &'a [Vec<usize>],
        tilesets: &'a HashMap<u32, Arc<Tileset>>,
        shared: &'a Arc<Shared>,
        doc: Document,
    }

    impl TreeEmitter<'_> {
        fn emit(&mut self, children: &[usize], parent: Option<u32>) {
            for &raw_idx in children.iter().rev() {
                let Some(raw) = self.raw_slots[raw_idx].take() else {
                    continue;
                };
                match raw.kind {
                    RawLayerKind::Group => {
                        let id = self.doc.push_group(Group {
                            blend_mode: raw.blend_mode,
                            clipped: false,
                            name: raw.name,
                            parent,
                            visible: raw.visible,
                            opacity: raw.opacity,
                        });
                        self.emit(&self.group_children[raw_idx], Some(id));
                    }
                    RawLayerKind::Normal | RawLayerKind::Tilemap { .. } => {
                        let tileset = match raw.kind {
                            RawLayerKind::Tilemap { tileset_index } => {
                                self.tilesets.get(&tileset_index).cloned()
                            }
                            _ => None,
                        };
                        self.doc.push_layer(Layer {
                            clipped: false,
                            name: raw.name,
                            parent,
                            raster: Raster {
                                shared: Arc::clone(self.shared),
                                is_background: raw.is_background,
                                tileset,
                                frames: raw.frames,
                                cels: raw.cels,
                            },
                            visible: raw.visible,
                            opacity: raw.opacity,
                            blend_mode: raw.blend_mode,
                        });
                    }
                }
            }
        }
    }

    let mut emitter = TreeEmitter {
        raw_slots: raw_layers.into_iter().map(Some).collect(),
        group_children: &group_children,
        tilesets: &tilesets,
        shared: &shared,
        doc: Document::new(width, height),
    };
    emitter.emit(&root_children, None);
    let mut doc = emitter.doc;
    // Linked cels share palettes. Multiple tilemap layers can share a lazy tileset.
    let mut palettes = HashSet::new();
    let mut tiles = HashSet::new();
    for layer in &doc.layers {
        let raster = &layer.raster;
        let table_bytes = raster.frames.capacity() * size_of::<Option<Cel>>()
            + raster.cels.capacity() * size_of::<CelRecord>();
        doc.retained_bytes = doc.retained_bytes.saturating_add(table_bytes);
        for cel in &raster.cels {
            if palettes.insert(Arc::as_ptr(&cel.palette)) {
                doc.retained_bytes = doc
                    .retained_bytes
                    .saturating_add(std::mem::size_of_val(&*cel.palette));
            }
        }
        if let Some(set) = &raster.tileset
            && tiles.insert(Arc::as_ptr(set))
        {
            doc.retained_bytes = doc
                .retained_bytes
                .saturating_add(set.decoded_len(color_depth)?);
        }
    }
    if frame_ends.len() > 1 {
        doc.retained_bytes = doc
            .retained_bytes
            .saturating_add(std::mem::size_of_val(frame_ends.as_slice()));
        doc.animation = Some(Animation::Variable {
            frame_ends: frame_ends.into_boxed_slice(),
            current: 0,
        });
    }
    Ok(doc)
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::ZlibEncoder;
    use ika_compositing::layers::LayerLayout;
    use std::io::{Cursor, Write};

    fn parse_bytes(bytes: Vec<u8>) -> Result<Document, String> {
        parse_reader(Box::new(Cursor::new(bytes)))
    }

    fn zlib_compress(data: &[u8]) -> Vec<u8> {
        let mut enc = ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        enc.write_all(data).unwrap();
        enc.finish().unwrap()
    }

    fn chunk(chunk_type: u16, payload: &[u8]) -> Vec<u8> {
        let size = (CHUNK_HEADER_SIZE + payload.len()) as u32;
        let mut out = Vec::with_capacity(size as usize);
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&chunk_type.to_le_bytes());
        out.extend_from_slice(payload);
        out
    }

    fn push_ase_str(out: &mut Vec<u8>, s: &str) {
        out.extend_from_slice(&(s.len() as u16).to_le_bytes());
        out.extend_from_slice(s.as_bytes());
    }

    fn layer_chunk(
        flags: u16,
        layer_type: u16,
        child_level: u16,
        blend_mode: u16,
        opacity: u8,
        name: &str,
        tileset_index: Option<u32>,
    ) -> Vec<u8> {
        let mut p = Vec::new();
        p.extend_from_slice(&flags.to_le_bytes());
        p.extend_from_slice(&layer_type.to_le_bytes());
        p.extend_from_slice(&child_level.to_le_bytes());
        p.extend_from_slice(&0u16.to_le_bytes());
        p.extend_from_slice(&0u16.to_le_bytes());
        p.extend_from_slice(&blend_mode.to_le_bytes());
        p.push(opacity);
        p.extend_from_slice(&[0; 3]);
        push_ase_str(&mut p, name);
        if let Some(ts) = tileset_index {
            p.extend_from_slice(&ts.to_le_bytes());
        }
        chunk(CHUNK_LAYER, &p)
    }

    fn image_cel_chunk(
        layer_index: u16,
        x: i16,
        y: i16,
        opacity: u8,
        compressed: bool,
        z_index: i16,
        w: u16,
        h: u16,
        pixels: &[u8],
    ) -> Vec<u8> {
        let mut p = Vec::new();
        p.extend_from_slice(&layer_index.to_le_bytes());
        p.extend_from_slice(&x.to_le_bytes());
        p.extend_from_slice(&y.to_le_bytes());
        p.push(opacity);
        let cel_type: u16 = if compressed { 2 } else { 0 };
        p.extend_from_slice(&cel_type.to_le_bytes());
        p.extend_from_slice(&z_index.to_le_bytes());
        p.extend_from_slice(&[0; 5]);
        p.extend_from_slice(&w.to_le_bytes());
        p.extend_from_slice(&h.to_le_bytes());
        if compressed {
            p.extend_from_slice(&zlib_compress(pixels));
        } else {
            p.extend_from_slice(pixels);
        }
        chunk(CHUNK_CEL, &p)
    }

    fn linked_cel_chunk(
        layer_index: u16,
        x: i16,
        y: i16,
        opacity: u8,
        linked_frame: u16,
    ) -> Vec<u8> {
        let mut p = Vec::new();
        p.extend_from_slice(&layer_index.to_le_bytes());
        p.extend_from_slice(&x.to_le_bytes());
        p.extend_from_slice(&y.to_le_bytes());
        p.push(opacity);
        p.extend_from_slice(&1u16.to_le_bytes());
        p.extend_from_slice(&0i16.to_le_bytes());
        p.extend_from_slice(&[0; 5]);
        p.extend_from_slice(&linked_frame.to_le_bytes());
        chunk(CHUNK_CEL, &p)
    }

    fn palette_chunk(new_size: u32, first: u32, entries: &[([u8; 4], Option<&str>)]) -> Vec<u8> {
        let last = first + entries.len() as u32 - 1;
        let mut p = Vec::new();
        p.extend_from_slice(&new_size.to_le_bytes());
        p.extend_from_slice(&first.to_le_bytes());
        p.extend_from_slice(&last.to_le_bytes());
        p.extend_from_slice(&[0; 8]);
        for &(rgba, name) in entries {
            let flags: u16 = if name.is_some() { 1 } else { 0 };
            p.extend_from_slice(&flags.to_le_bytes());
            p.extend_from_slice(&rgba);
            if let Some(n) = name {
                push_ase_str(&mut p, n);
            }
        }
        chunk(CHUNK_PALETTE, &p)
    }

    fn old_palette_chunk(chunk_type: u16, colors: &[[u8; 3]]) -> Vec<u8> {
        let mut p = Vec::new();
        p.extend_from_slice(&1u16.to_le_bytes()); // 1 packet
        p.push(0); // skip 0
        p.push(if colors.len() == 256 {
            0
        } else {
            colors.len() as u8
        });
        for c in colors {
            p.extend_from_slice(c);
        }
        chunk(chunk_type, &p)
    }

    fn tileset_chunk(
        id: u32,
        flags: u32,
        tile_count: u32,
        tile_w: u16,
        tile_h: u16,
        raw_pixels: Option<&[u8]>,
    ) -> Vec<u8> {
        let mut p = Vec::new();
        p.extend_from_slice(&id.to_le_bytes());
        p.extend_from_slice(&flags.to_le_bytes());
        p.extend_from_slice(&tile_count.to_le_bytes());
        p.extend_from_slice(&tile_w.to_le_bytes());
        p.extend_from_slice(&tile_h.to_le_bytes());
        p.extend_from_slice(&1i16.to_le_bytes()); // base_index
        p.extend_from_slice(&[0; 14]);
        push_ase_str(&mut p, "Tiles");
        if (flags & 1) != 0 {
            p.extend_from_slice(&1u32.to_le_bytes()); // ext file id
            p.extend_from_slice(&0u32.to_le_bytes()); // ext tileset id
        }
        if (flags & 2) != 0 {
            let compressed = zlib_compress(raw_pixels.unwrap());
            p.extend_from_slice(&(compressed.len() as u32).to_le_bytes());
            p.extend_from_slice(&compressed);
        }
        chunk(CHUNK_TILESET, &p)
    }

    fn tilemap_cel_chunk(
        layer_index: u16,
        x: i16,
        y: i16,
        opacity: u8,
        wt: u16,
        ht: u16,
        bits_per_tile: u16,
        id_mask: u32,
        x_mask: u32,
        y_mask: u32,
        d_mask: u32,
        grid_bytes: &[u8],
    ) -> Vec<u8> {
        let mut p = Vec::new();
        p.extend_from_slice(&layer_index.to_le_bytes());
        p.extend_from_slice(&x.to_le_bytes());
        p.extend_from_slice(&y.to_le_bytes());
        p.push(opacity);
        p.extend_from_slice(&3u16.to_le_bytes());
        p.extend_from_slice(&0i16.to_le_bytes());
        p.extend_from_slice(&[0; 5]);
        p.extend_from_slice(&wt.to_le_bytes());
        p.extend_from_slice(&ht.to_le_bytes());
        p.extend_from_slice(&bits_per_tile.to_le_bytes());
        p.extend_from_slice(&id_mask.to_le_bytes());
        p.extend_from_slice(&x_mask.to_le_bytes());
        p.extend_from_slice(&y_mask.to_le_bytes());
        p.extend_from_slice(&d_mask.to_le_bytes());
        p.extend_from_slice(&[0; 10]);
        p.extend_from_slice(&zlib_compress(grid_bytes));
        chunk(CHUNK_CEL, &p)
    }

    fn build_ase(
        w: u16,
        h: u16,
        depth: u16,
        flags: u32,
        speed: u16,
        transparent_index: u8,
        frames: &[(u16, Vec<Vec<u8>>)],
    ) -> Vec<u8> {
        let mut body = Vec::new();
        for (dur, chunks) in frames {
            let chunk_bytes: usize = chunks.iter().map(Vec::len).sum();
            let frame_size = (FRAME_HEADER_SIZE + chunk_bytes) as u32;
            body.extend_from_slice(&frame_size.to_le_bytes());
            body.extend_from_slice(&FRAME_MAGIC.to_le_bytes());
            body.extend_from_slice(&(chunks.len().min(0xFFFF) as u16).to_le_bytes());
            body.extend_from_slice(&dur.to_le_bytes());
            body.extend_from_slice(&[0; 2]);
            body.extend_from_slice(&(chunks.len() as u32).to_le_bytes());
            for c in chunks {
                body.extend_from_slice(c);
            }
        }
        let file_size = (HEADER_SIZE + body.len()) as u32;
        let mut hdr = vec![0u8; HEADER_SIZE];
        hdr[0..4].copy_from_slice(&file_size.to_le_bytes());
        hdr[4..6].copy_from_slice(&HEADER_MAGIC.to_le_bytes());
        hdr[6..8].copy_from_slice(&(frames.len() as u16).to_le_bytes());
        hdr[8..10].copy_from_slice(&w.to_le_bytes());
        hdr[10..12].copy_from_slice(&h.to_le_bytes());
        hdr[12..14].copy_from_slice(&depth.to_le_bytes());
        hdr[14..18].copy_from_slice(&flags.to_le_bytes());
        hdr[18..20].copy_from_slice(&speed.to_le_bytes());
        hdr[28] = transparent_index;
        hdr.extend_from_slice(&body);
        hdr
    }

    fn unpack_rgba(pixels: LayerPixels) -> ([u32; 2], [u32; 2], Vec<u8>) {
        match pixels.layout {
            LayerLayout::Rgba { region, .. } => (region.origin, region.size, pixels.bytes),
            LayerLayout::Tiles => panic!("expected Rgba layout for ASE"),
        }
    }

    #[test]
    fn ase_rgba_nested_groups_reversal_blends_and_opacity_flags() {
        // Bottom-to-top in file:
        // 0: BG (level 0)
        // 1: OuterGroup (level 0, raw opacity 50 -> forced to 255)
        // 2: ChildBottom (level 1)
        // 3: InnerGroup (level 1)
        // 4: DeepLayer (level 2)
        // 5: EmptyGroup (level 1)
        // 6: ChildTop (level 1)
        // 7: TopLayer (level 0)
        let chunks = vec![
            layer_chunk(1, 0, 0, 0, 200, "BG", None),
            layer_chunk(1, 1, 0, 0, 50, "OuterGroup", None),
            layer_chunk(1, 0, 1, 1, 128, "ChildBottom", None), // Multiply
            layer_chunk(0, 1, 1, 0, 10, "InnerGroup", None),   // hidden group
            layer_chunk(1, 0, 2, 16, 255, "DeepLayer", None),  // Add
            layer_chunk(1, 1, 1, 0, 99, "EmptyGroup", None),
            layer_chunk(1, 0, 1, 18, 255, "ChildTop", None), // Divide
            layer_chunk(1, 0, 0, 11, 255, "TopLayer", None), // Exclusion
            // Raw cel on TopLayer (raw idx 7) with negative offset (-1, 0) and opacity 128
            image_cel_chunk(
                7,
                -1,
                0,
                128,
                false,
                0,
                2,
                1,
                &[10, 20, 30, 255, 40, 50, 60, 200],
            ),
        ];

        let ase = build_ase(4, 4, 32, 1, 100, 0, &[(100, chunks)]);
        let doc = parse_bytes(ase).unwrap();
        assert!(doc.animation.is_none());

        // Expected top-to-bottom:
        // Layer(0)=TopLayer, Group(0)=OuterGroup { Layer(1)=ChildTop, Group(1)=EmptyGroup,
        //   Group(2)=InnerGroup { Layer(2)=DeepLayer }, Layer(3)=ChildBottom }, Layer(4)=BG
        let layer_names: Vec<&str> = doc.layers.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(
            layer_names,
            vec!["TopLayer", "ChildTop", "DeepLayer", "ChildBottom", "BG"]
        );
        let group_names: Vec<&str> = doc.groups.iter().map(|g| g.name.as_str()).collect();
        assert_eq!(group_names, vec!["OuterGroup", "EmptyGroup", "InnerGroup"]);
        // All groups force opacity to 255.
        for g in &doc.groups {
            assert_eq!(g.opacity, 255);
        }
        assert_eq!(doc.groups[0].parent, None);
        assert_eq!(doc.groups[1].parent, Some(0));
        assert_eq!(doc.groups[2].parent, Some(0));
        assert!(!doc.groups[2].visible);

        assert_eq!(doc.layers[0].parent, None);
        assert_eq!(doc.layers[1].parent, Some(0));
        assert_eq!(doc.layers[2].parent, Some(2));
        assert_eq!(doc.layers[3].parent, Some(0));
        assert_eq!(doc.layers[4].parent, None);

        assert_eq!(
            doc.nodes,
            vec![
                Node::Layer(0),
                Node::Group(0),
                Node::Layer(1),
                Node::Group(1),
                Node::Group(2),
                Node::Layer(2),
                Node::Layer(3),
                Node::Layer(4),
            ]
        );

        assert_eq!(doc.layers[0].blend_mode, BlendMode::Exclusion);
        assert_eq!(doc.layers[1].blend_mode, BlendMode::Divide);
        assert_eq!(doc.layers[2].blend_mode, BlendMode::Add);
        assert_eq!(doc.layers[3].blend_mode, BlendMode::Multiply);
        assert_eq!(doc.layers[3].opacity, 128);
        assert_eq!(doc.layers[4].opacity, 200);

        // TopLayer cel clipped from x=-1, w=2 -> origin [0, 0], size [1, 1], alpha = (200 * 128 + 127)/255 = 100
        let cel = doc.layers[0].raster.cel_at(0).unwrap();
        let (origin, size, bytes) = unpack_rgba(doc.layers[0].raster.decode(cel).unwrap());
        assert_eq!(origin, [0, 0]);
        assert_eq!(size, [1, 1]);
        assert_eq!(bytes, vec![40, 50, 60, 100]);

        // Test header flags bit 0 == 0 (layer opacity ignored -> forced to 255)
        let ase_no_op = build_ase(
            2,
            2,
            32,
            0,
            100,
            0,
            &[(100, vec![layer_chunk(1, 0, 0, 0, 42, "L", None)])],
        );
        let doc_no_op = parse_bytes(ase_no_op).unwrap();
        assert_eq!(doc_no_op.layers[0].opacity, 255);
    }

    #[test]
    fn ase_grayscale_indexed_bg_vs_transparent_and_palettes() {
        // Grayscale 16-bit
        let ase_gray = build_ase(
            2,
            1,
            16,
            1,
            100,
            0,
            &[(
                100,
                vec![
                    layer_chunk(1, 0, 0, 0, 255, "Gray", None),
                    image_cel_chunk(0, 0, 0, 255, true, 0, 2, 1, &[50, 255, 200, 128]),
                ],
            )],
        );
        let doc_g = parse_bytes(ase_gray).unwrap();
        let cel_g = doc_g.layers[0].raster.cel_at(0).unwrap();
        assert_eq!(
            unpack_rgba(doc_g.layers[0].raster.decode(cel_g).unwrap()).2,
            vec![50, 50, 50, 255, 200, 200, 200, 128]
        );

        // Indexed 8-bit: transparent_index = 1, palette chunk AFTER cels in frame 0!
        let ase_idx = build_ase(
            2,
            1,
            8,
            1,
            100,
            1,
            &[(
                100,
                vec![
                    layer_chunk(1 | 8, 0, 0, 0, 255, "Background", None), // is_background = true
                    layer_chunk(1, 0, 0, 0, 255, "Foreground", None),     // is_background = false
                    image_cel_chunk(0, 0, 0, 255, false, 0, 2, 1, &[1, 2]),
                    image_cel_chunk(1, 0, 0, 255, false, 0, 2, 1, &[1, 2]),
                    palette_chunk(
                        3,
                        0,
                        &[
                            ([10, 10, 10, 255], Some("zero")),
                            ([255, 0, 0, 255], Some("red")),
                            ([0, 255, 0, 180], None),
                        ],
                    ),
                ],
            )],
        );
        let doc_i = parse_bytes(ase_idx).unwrap();
        // Top-to-bottom: layers[0]=Foreground, layers[1]=Background
        let fg_cel = doc_i.layers[0].raster.cel_at(0).unwrap();
        let bg_cel = doc_i.layers[1].raster.cel_at(0).unwrap();
        // Foreground: idx 1 is transparent_index -> [0,0,0,0]; idx 2 keeps palette alpha 180
        assert_eq!(
            unpack_rgba(doc_i.layers[0].raster.decode(fg_cel).unwrap()).2,
            vec![0, 0, 0, 0, 0, 255, 0, 180]
        );
        // Background: idx 1 is NOT made transparent -> [255,0,0,255]
        assert_eq!(
            unpack_rgba(doc_i.layers[1].raster.decode(bg_cel).unwrap()).2,
            vec![255, 0, 0, 255, 0, 255, 0, 180]
        );

        // Legacy 0x0011 (0..=63 scaled to 0..=255)
        let ase_old11 = build_ase(
            2,
            1,
            8,
            1,
            100,
            255,
            &[(
                100,
                vec![
                    old_palette_chunk(CHUNK_OLD_PALETTE_11, &[[63, 32, 0], [0, 63, 16]]),
                    layer_chunk(1, 0, 0, 0, 255, "L", None),
                    image_cel_chunk(0, 0, 0, 255, false, 0, 2, 1, &[0, 1]),
                ],
            )],
        );
        let doc_11 = parse_bytes(ase_old11).unwrap();
        let c11 = doc_11.layers[0].raster.cel_at(0).unwrap();
        assert_eq!(
            unpack_rgba(doc_11.layers[0].raster.decode(c11).unwrap()).2,
            vec![255, 130, 0, 255, 0, 255, 65, 255]
        );

        // Legacy 0x0004 (0..=255) takes precedence over 0x0011 if both exist without 0x2019
        let ase_old4 = build_ase(
            1,
            1,
            8,
            1,
            100,
            255,
            &[(
                100,
                vec![
                    old_palette_chunk(CHUNK_OLD_PALETTE_4, &[[200, 100, 50]]),
                    old_palette_chunk(CHUNK_OLD_PALETTE_11, &[[1, 1, 1]]),
                    layer_chunk(1, 0, 0, 0, 255, "L", None),
                    image_cel_chunk(0, 0, 0, 255, false, 0, 1, 1, &[0]),
                ],
            )],
        );
        let doc_4 = parse_bytes(ase_old4).unwrap();
        let c4 = doc_4.layers[0].raster.cel_at(0).unwrap();
        assert_eq!(
            unpack_rgba(doc_4.layers[0].raster.decode(c4).unwrap()).2,
            vec![200, 100, 50, 255]
        );
    }

    #[test]
    fn ase_linked_cels_distinct_offset_opacity_palette_change_and_animation() {
        let ase = build_ase(
            4,
            4,
            8,
            1,
            50, // fallback speed when frame duration == 0
            255,
            &[
                // Frame 0: 100ms, palette idx 0 = red, cel at (0, 0) opacity 255
                (
                    100,
                    vec![
                        palette_chunk(1, 0, &[([255, 0, 0, 255], None)]),
                        layer_chunk(1, 0, 0, 0, 255, "Anim", None),
                        image_cel_chunk(0, 0, 0, 255, true, 0, 1, 1, &[0]),
                    ],
                ),
                // Frame 1: 0ms (-> fallback 50ms), linked -> 0 with IDENTICAL (0, 0, 255) & palette
                (0, vec![linked_cel_chunk(0, 0, 0, 255, 0)]),
                // Frame 2: 250ms, chained linked -> 1 with DISTINCT (2, 3) & opacity 128
                (250, vec![linked_cel_chunk(0, 2, 3, 128, 1)]),
                // Frame 3: 125ms, linked -> 0 with same (0, 0, 255) BUT palette changes AFTER cel!
                (
                    125,
                    vec![
                        linked_cel_chunk(0, 0, 0, 255, 0),
                        palette_chunk(1, 0, &[([0, 0, 255, 255], None)]),
                    ],
                ),
            ],
        );

        let doc = parse_bytes(ase).unwrap();
        match doc.animation.as_ref().unwrap() {
            Animation::Variable {
                frame_ends,
                current,
            } => {
                assert_eq!(*current, 0);
                assert_eq!(
                    frame_ends.as_ref(),
                    &[
                        Fraction::new(100u64, 1000u64),
                        Fraction::new(150u64, 1000u64),
                        Fraction::new(400u64, 1000u64),
                        Fraction::new(525u64, 1000u64),
                    ]
                );
            }
            _ => panic!("expected Animation::Variable"),
        }

        let r = &doc.layers[0].raster;
        let c0 = r.cel_at(0).unwrap();
        let c1 = r.cel_at(1).unwrap();
        let c2 = r.cel_at(2).unwrap();
        let c3 = r.cel_at(3).unwrap();

        // Frame 1 shares exact Cel ID with Frame 0
        assert_eq!(c0, c1);
        // Frame 2 has distinct (x, y, opacity)
        assert_ne!(c0, c2);
        let (o2, s2, b2) = unpack_rgba(r.decode(c2).unwrap());
        assert_eq!(o2, [2, 3]);
        assert_eq!(s2, [1, 1]);
        assert_eq!(b2, vec![255, 0, 0, 128]);

        // Frame 3 has new palette (blue), so distinct Cel ID and renders blue!
        assert_ne!(c0, c3);
        let (o3, _, b3) = unpack_rgba(r.decode(c3).unwrap());
        assert_eq!(o3, [0, 0]);
        assert_eq!(b3, vec![0, 0, 255, 255]);
    }

    #[test]
    fn ase_tilemap_flips_empty_tile_zero_and_8_16_32bit() {
        // 2x2 RGBA tiles:
        // Tile 0 (garbage, ignored because empty_tile_zero flag 4 is set)
        // Tile 1:
        //   (0,0)=A=[1,0,0,255]  (1,0)=B=[2,0,0,255]
        //   (0,1)=C=[3,0,0,255]  (1,1)=D=[4,0,0,255]
        let a = [1u8, 0, 0, 255];
        let b = [2u8, 0, 0, 255];
        let c = [3u8, 0, 0, 255];
        let d = [4u8, 0, 0, 255];
        let mut tiles_raw = vec![99u8; 2 * 2 * 4]; // tile 0
        for px in [a, b, c, d] {
            tiles_raw.extend_from_slice(&px);
        }

        const ID_MASK: u32 = 0x1FFF_FFFF;
        const X_MASK: u32 = 0x8000_0000;
        const Y_MASK: u32 = 0x4000_0000;
        const D_MASK: u32 = 0x2000_0000;

        // 4x1 tiles grid: [0 (empty), 1 (normal), 1|X|D (90° CW), 1|Y|D (90° CCW)]
        let grid_32: [u32; 4] = [0, 1, 1 | X_MASK | D_MASK, 1 | Y_MASK | D_MASK];
        let mut grid_32_bytes = Vec::new();
        for t in grid_32 {
            grid_32_bytes.extend_from_slice(&t.to_le_bytes());
        }

        // Also test 8-bit and 16-bit tilemap cels on frames 1 & 2
        let grid_8: [u8; 2] = [0, 1];
        let grid_16: [u16; 2] = [1, 1 | 0x8000]; // 16-bit with x_flip at bit 15
        let mut grid_16_bytes = Vec::new();
        for t in grid_16 {
            grid_16_bytes.extend_from_slice(&t.to_le_bytes());
        }

        let ase = build_ase(
            8,
            2,
            32,
            1,
            100,
            0,
            &[
                (
                    100,
                    vec![
                        tileset_chunk(7, 2 | 4, 2, 2, 2, Some(&tiles_raw)),
                        layer_chunk(1, 2, 0, 0, 255, "Map", Some(7)),
                        tilemap_cel_chunk(
                            0,
                            0,
                            0,
                            255,
                            4,
                            1,
                            32,
                            ID_MASK,
                            X_MASK,
                            Y_MASK,
                            D_MASK,
                            &grid_32_bytes,
                        ),
                    ],
                ),
                (
                    100,
                    vec![tilemap_cel_chunk(
                        0, 0, 0, 255, 2, 1, 8, 0xFF, 0, 0, 0, &grid_8,
                    )],
                ),
                (
                    100,
                    vec![tilemap_cel_chunk(
                        0,
                        0,
                        0,
                        255,
                        2,
                        1,
                        16,
                        0x1FFF,
                        0x8000,
                        0x4000,
                        0x2000,
                        &grid_16_bytes,
                    )],
                ),
            ],
        );

        let doc = parse_bytes(ase).unwrap();
        let r = &doc.layers[0].raster;

        // Frame 0: 8x2 RGBA image
        let (_, size0, px0) = unpack_rgba(r.decode(r.cel_at(0).unwrap()).unwrap());
        assert_eq!(size0, [8, 2]);
        let at = |x: usize, y: usize| -> [u8; 4] {
            let off = (y * 8 + x) * 4;
            [px0[off], px0[off + 1], px0[off + 2], px0[off + 3]]
        };
        // Tile 0: empty -> transparent
        assert_eq!(at(0, 0), [0, 0, 0, 0]);
        assert_eq!(at(1, 1), [0, 0, 0, 0]);
        // Tile 1 (normal): A B / C D
        assert_eq!((at(2, 0), at(3, 0), at(2, 1), at(3, 1)), (a, b, c, d));
        // Tile 2 (X + D = 90° CW): C A / D B
        assert_eq!((at(4, 0), at(5, 0), at(4, 1), at(5, 1)), (c, a, d, b));
        // Tile 3 (Y + D = 90° CCW): B D / A C
        assert_eq!((at(6, 0), at(7, 0), at(6, 1), at(7, 1)), (b, d, a, c));

        // Frame 1: 8-bit grid (4x2)
        let (_, size1, px1) = unpack_rgba(r.decode(r.cel_at(1).unwrap()).unwrap());
        assert_eq!(size1, [4, 2]);
        assert_eq!(&px1[0..4], &[0, 0, 0, 0]);
        assert_eq!(&px1[8..12], &a);

        // Frame 2: 16-bit grid (4x2), second tile X-flipped (B A / D C)
        let (_, size2, px2) = unpack_rgba(r.decode(r.cel_at(2).unwrap()).unwrap());
        assert_eq!(size2, [4, 2]);
        assert_eq!(&px2[0..4], &a);
        assert_eq!(&px2[8..12], &b);
        assert_eq!(&px2[12..16], &a);
    }

    #[test]
    fn ase_error_cases_z_index_and_unsupported_blend() {
        let bad_z = build_ase(
            2,
            2,
            32,
            1,
            100,
            0,
            &[(
                100,
                vec![
                    layer_chunk(1, 0, 0, 0, 255, "L", None),
                    image_cel_chunk(0, 0, 0, 255, false, 1, 1, 1, &[1, 2, 3, 255]),
                ],
            )],
        );
        let err = parse_bytes(bad_z).err().unwrap();
        assert!(err.contains("z-index"), "unexpected err: {err}");

        let bad_blend = build_ase(
            2,
            2,
            32,
            1,
            100,
            0,
            &[(100, vec![layer_chunk(1, 0, 0, 99, 255, "L", None)])],
        );
        assert!(parse_bytes(bad_blend).is_err());
    }
}
