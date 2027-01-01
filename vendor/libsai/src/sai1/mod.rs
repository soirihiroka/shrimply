//! PaintTool SAI 1.x (`.sai`) parser.

pub mod keys;
pub mod vfs;

use std::collections::HashMap;

use crate::io::{Cursor, decode_sai1_str};
use crate::pixel::{CHANNEL_MAX, MaskGrid, MaskTile, RgbaImage, RgbaTile, TILE_PIXELS, TileGrid};
use crate::{
    BlendMode, CanvasInfo, ColorMixMode, ColorModel, Document, Error, FloatingPixels, Format,
    FringeEffect, FringeKind, Layer, LayerEffects, LayerFlags, LayerKind, LayerMask, LineworkPoint,
    LineworkStroke, PaperTexture, ResolutionUnit, SizeUnit, Thumbnail,
};
use vfs::Vfs;

/// SAI 1.x stores layer coordinates with an 8-pixel top-left guard offset.
const SAI1_COORD_OFFSET: i32 = 8;

/// Parse a PaintTool SAI 1.x `.sai` file from raw bytes.
pub fn parse(data: &[u8]) -> Result<Document, Error> {
    let mut vfs = Vfs::open(data)?;
    let vfs_version = vfs.version();

    // 1. /canvas
    let canvas_bytes = vfs.read_file("/canvas")?;
    let (canvas, active_layer_id, selection_source_layer_id) = parse_canvas(&canvas_bytes)?;

    // 2. /laytbl and optional /subtbl
    let laytbl_bytes = vfs.read_file("/laytbl")?;
    let layer_ids = parse_id_table(&laytbl_bytes)?;
    let sub_ids = match vfs.read_file_optional("/subtbl")? {
        Some(bytes) => parse_id_table(&bytes)?,
        None => Vec::new(),
    };

    // 3. Parse all /layers/%08x in file order (bottom-to-top) and reorder to
    //    SAI2 top-to-bottom UI stacking order using parent folder IDs (`pfid`).
    let mut raw_layers: Vec<(Layer, Option<u32>)> = Vec::with_capacity(layer_ids.len());
    let mut selection_mask: Option<MaskGrid> = None;
    for id in layer_ids {
        let path = format!("/layers/{id:08x}");
        let bytes = vfs.read_file(&path)?;
        let parsed = parse_layer_stream(&bytes)?;
        if parsed.layer.kind == LayerKind::SelectionMask {
            selection_mask = parsed.mask_pixels;
        } else {
            raw_layers.push((parsed.layer, parsed.parent_folder_id));
        }
    }

    // Reconstruct exact SAI2 ordering (FUN_140137fb0 lines 134..144 + FUN_1400391d0):
    // - pfid == 0: insert at head of layer list
    // - pfid != 0: insert immediately after parent folder, with depth = parent.depth + 1
    let mut layers: Vec<Layer> = Vec::with_capacity(raw_layers.len());
    for (mut layer, pfid) in raw_layers {
        match pfid {
            None | Some(0) => {
                layer.folder_depth = 0;
                layer.parent_id = None;
                layers.insert(0, layer);
            }
            Some(parent_id) => {
                if let Some(pos) = layers.iter().position(|l| l.id == parent_id) {
                    layer.folder_depth = layers[pos].folder_depth.saturating_add(1);
                    layer.parent_id = Some(parent_id);
                    layers.insert(pos + 1, layer);
                } else {
                    layer.folder_depth = 0;
                    layer.parent_id = None;
                    layers.insert(0, layer);
                }
            }
        }
    }

    // 4. Parse optional /sublayers/%08x (layer masks and floating pixel buffers)
    let layer_index_by_id: HashMap<u32, usize> = layers
        .iter()
        .enumerate()
        .map(|(idx, l)| (l.id, idx))
        .collect();
    let mut mask_owner: HashMap<u32, usize> = HashMap::new();

    for id in sub_ids {
        let path = format!("/sublayers/{id:08x}");
        let bytes = vfs.read_file(&path)?;
        let parsed = parse_layer_stream(&bytes)?;
        let plid = parsed.parent_layer_id.unwrap_or(0);
        match parsed.layer.kind {
            LayerKind::LayerMask => {
                if let Some(&owner_idx) = mask_owner.get(&plid) {
                    // Floating mask attached to an existing layer mask (`FUN_140040470`)
                    if let Some(mask) = layers[owner_idx].mask.as_mut() {
                        mask.floating = Some(parsed.mask_pixels.unwrap_or_default());
                    }
                } else if let Some(&owner_idx) = layer_index_by_id.get(&plid) {
                    let mask_id = parsed.layer.id;
                    layers[owner_idx].mask = Some(LayerMask {
                        id: mask_id,
                        origin_x: parsed.layer.origin_x,
                        origin_y: parsed.layer.origin_y,
                        enabled: parsed.mask_enabled,
                        linked: parsed.mask_linked,
                        default_filled: false,
                        pixels: parsed.mask_pixels.unwrap_or_default(),
                        floating: None,
                    });
                    mask_owner.insert(mask_id, owner_idx);
                }
            }
            LayerKind::SelectionMask => {
                selection_mask = parsed.mask_pixels;
            }
            LayerKind::Normal => {
                // Floating pixels attached to a layer
                if let Some(&owner_idx) = layer_index_by_id.get(&plid) {
                    layers[owner_idx].floating = Some(FloatingPixels {
                        id: parsed.layer.id,
                        origin_x: parsed.layer.origin_x,
                        origin_y: parsed.layer.origin_y,
                        pixels: parsed.layer.pixels.unwrap_or_default(),
                    });
                }
            }
            _ => {}
        }
    }

    // 5. Optional /thumbnail
    let thumbnail = match vfs.read_file_optional("/thumbnail")? {
        Some(bytes) => parse_thumbnail(&bytes).ok(),
        None => None,
    };

    Ok(Document {
        format: Format::Sai1(vfs_version),
        canvas,
        active_layer_id,
        selection_source_layer_id,
        layers,
        selection_mask,
        thumbnail,
        integrated: None,
        history: None,
    })
}

fn parse_canvas(bytes: &[u8]) -> Result<(CanvasInfo, u32, u32), Error> {
    let mut cur = Cursor::new(bytes);
    let _version = cur.read_u32_le()?;
    let width = cur.read_u32_le()?;
    let height = cur.read_u32_le()?;
    if width == 0 || height == 0 || width > 100_000 || height > 100_000 {
        return Err(Error::InvalidCanvasDimensions { width, height });
    }

    let mut dpi = 72.0_f64;
    let mut size_unit = SizeUnit::Pixels;
    let mut resolution_unit = ResolutionUnit::PixelsPerInch;
    let mut active_layer_id = 0u32;
    let mut selection_source_layer_id = 0u32;

    while let Some((tag_bytes, payload)) = cur.read_tlv()? {
        match u32::from_le_bytes(tag_bytes) {
            // 'layr'
            0x6c617972 if payload.len() >= 4 => {
                active_layer_id = u32::from_le_bytes(payload[0..4].try_into().unwrap());
            }
            // 'wsrc'
            0x77737263 if payload.len() >= 4 => {
                selection_source_layer_id = u32::from_le_bytes(payload[0..4].try_into().unwrap());
            }
            // 'reso'
            0x7265736f if payload.len() >= 8 => {
                let raw_res = u32::from_le_bytes(payload[0..4].try_into().unwrap());
                let raw_size_unit = u16::from_le_bytes(payload[4..6].try_into().unwrap());
                let raw_res_unit = u16::from_le_bytes(payload[6..8].try_into().unwrap());
                let candidate = f64::from(raw_res) / 65536.0;
                if candidate > 0.0 && candidate <= 10_000.0 {
                    dpi = candidate;
                }
                size_unit = SizeUnit::from_u8(raw_size_unit as u8);
                resolution_unit = ResolutionUnit::from_u8(raw_res_unit as u8);
            }
            _ => {}
        }
    }

    Ok((
        CanvasInfo {
            width,
            height,
            dpi,
            size_unit,
            resolution_unit,
            color_model: ColorModel::Rgba,
            background_mode: 0,
            background_color: 0xff808080,
            color_mix_mode: ColorMixMode::Ver1,
        },
        active_layer_id,
        selection_source_layer_id,
    ))
}

fn parse_id_table(bytes: &[u8]) -> Result<Vec<u32>, Error> {
    let mut cur = Cursor::new(bytes);
    let count = cur.read_u32_le()? as usize;
    if count > 0x200 {
        return Err(Error::CorruptData(format!(
            "SAI1 layer table count {count} exceeds limit"
        )));
    }
    let mut ids = Vec::with_capacity(count);
    for _ in 0..count {
        let id = cur.read_u32_le()?;
        let _extra = cur.read_u32_le()?;
        ids.push(id);
    }
    Ok(ids)
}

struct ParsedSai1Layer {
    layer: Layer,
    parent_folder_id: Option<u32>,
    parent_layer_id: Option<u32>,
    mask_pixels: Option<MaskGrid>,
    mask_enabled: bool,
    mask_linked: bool,
}

fn parse_layer_stream(bytes: &[u8]) -> Result<ParsedSai1Layer, Error> {
    let mut cur = Cursor::new(bytes);
    let raw_type = cur.read_u32_le()?;
    let id = cur.read_u32_le()?;
    let bounds_x = cur.read_i32_le()?.wrapping_sub(SAI1_COORD_OFFSET);
    let bounds_y = cur.read_i32_le()?.wrapping_sub(SAI1_COORD_OFFSET);
    let bounds_w = cur.read_i32_le()?;
    let bounds_h = cur.read_i32_le()?;
    let link_group_id = cur.read_u32_le()?;
    let opacity = cur.read_u8()?.min(100);
    let visible = cur.read_u8()? != 0;
    let preserve_opacity = cur.read_u8()? != 0;
    let clipping = cur.read_u8()? != 0;
    let _pad = cur.read_u8()?;
    let blend_tag = cur.read_u32_le()?;

    let blend_mode = BlendMode::from_sai1_u32(blend_tag);
    let kind = match raw_type {
        3 => LayerKind::Normal,
        4 => LayerKind::SelectionMask,
        5 => LayerKind::Linework,
        6 => LayerKind::LayerMask,
        8 => LayerKind::Folder,
        _ => LayerKind::Normal,
    };

    let mut name = String::new();
    let mut origin_x = 0i32;
    let mut origin_y = 0i32;
    let mut parent_folder_id = None;
    let mut parent_layer_id = None;
    let mut folder_open = true;
    let mut selection_source = false;
    let mut mask_enabled = true;
    let mut mask_linked = true;
    let mut effects = LayerEffects::default();
    let mut paper_texture: Option<PaperTexture> = None;
    let mut tex_name: Option<String> = None;
    let mut tex_scale = 100u16;
    let mut tex_strength = 0u16;

    // Parse tagged metadata records until tag == 0
    while let Some((tag_bytes, payload)) = cur.read_tlv()? {
        match u32::from_le_bytes(tag_bytes) {
            // 'name' (256-byte NUL-terminated ANSI/Shift-JIS)
            0x6e616d65 => {
                name = decode_sai1_str(payload);
            }
            // 'pfid' (parent folder ID)
            0x70666964 if payload.len() >= 4 => {
                let v = u32::from_le_bytes(payload[0..4].try_into().unwrap());
                if v != 0 {
                    parent_folder_id = Some(v);
                }
            }
            // 'plid' (parent layer ID for sublayers)
            0x706c6964 if payload.len() >= 4 => {
                let v = u32::from_le_bytes(payload[0..4].try_into().unwrap());
                if v != 0 {
                    parent_layer_id = Some(v);
                }
            }
            // 'fopn' (folder open)
            0x666f706e if !payload.is_empty() => {
                folder_open = payload[0] != 0;
            }
            // 'lmfl' (layer mask flags: bit 0 = linked, bit 1 = enabled)
            0x6c6d666c if payload.len() >= 4 => {
                let flags = u32::from_le_bytes(payload[0..4].try_into().unwrap());
                mask_linked = (flags & 1) != 0;
                mask_enabled = ((flags >> 1) & 1) != 0;
            }
            // 'lorg' (layer origin with +8 offset)
            0x6c6f7267 if payload.len() >= 8 => {
                origin_x = i32::from_le_bytes(payload[0..4].try_into().unwrap())
                    .wrapping_sub(SAI1_COORD_OFFSET);
                origin_y = i32::from_le_bytes(payload[4..8].try_into().unwrap())
                    .wrapping_sub(SAI1_COORD_OFFSET);
            }
            // 'peff' (watercolor fringe effect)
            0x70656666 if payload.len() >= 3 => {
                if payload[0] == 1 {
                    effects.fringe = Some(FringeEffect {
                        kind: FringeKind::Watercolor,
                        width: u16::from(payload[2]),
                        strength: u16::from(payload[1]),
                    });
                }
            }
            // 'texn' (paper texture name, 64 bytes)
            0x7465786e => {
                let decoded = decode_sai1_str(payload);
                if !decoded.is_empty() {
                    tex_name = Some(decoded);
                }
            }
            // 'texp' (paper texture params: u16 scale, u8 strength)
            0x74657870 if payload.len() >= 3 => {
                tex_scale = u16::from_le_bytes([payload[0], payload[1]]);
                tex_strength = u16::from(payload[2]);
            }
            // 'vmrk' (selection source flag)
            0x766d726b if !payload.is_empty() => {
                selection_source = payload[0] != 0;
            }
            _ => {}
        }
    }

    if let Some(tname) = tex_name {
        paper_texture = Some(PaperTexture {
            name: tname,
            strength: tex_strength,
            scale: tex_scale,
            invert: false,
        });
    }

    let mut pixels = None;
    let mut mask_pixels = None;
    let mut linework = None;

    match kind {
        LayerKind::Normal => {
            if bounds_w > 0 && bounds_h > 0 {
                pixels = Some(decode_sai1_rgba_tiles(
                    &mut cur,
                    bounds_x,
                    bounds_y,
                    (bounds_w >> 5) as u32,
                    (bounds_h >> 5) as u32,
                )?);
            }
        }
        LayerKind::SelectionMask | LayerKind::LayerMask => {
            if bounds_w > 0 && bounds_h > 0 {
                mask_pixels = Some(decode_sai1_mask_tiles(
                    &mut cur,
                    bounds_x,
                    bounds_y,
                    (bounds_w >> 5) as u32,
                    (bounds_h >> 5) as u32,
                )?);
            }
        }
        LayerKind::Linework => {
            linework = Some(parse_sai1_linework(&mut cur)?);
        }
        _ => {}
    }

    let layer = Layer {
        id,
        name,
        name_number: 0,
        kind,
        parent_id: None,
        folder_depth: 0,
        link_group_id,
        blend_mode,
        opacity,
        origin_x,
        origin_y,
        flags: LayerFlags {
            visible,
            clipping,
            preserve_opacity,
            lock_pixels: false,
            lock_position: false,
            lock_all: false,
            selection_source,
            folder_open,
            selected: false,
        },
        effects,
        paper_texture,
        pixels,
        floating: None,
        mask: None,
        linework,
        vector_data: None,
        text: None,
        perspective_ruler: None,
        perspective_grid: None,
        symmetry_ruler: None,
        extra_records: Vec::new(),
    };

    Ok(ParsedSai1Layer {
        layer,
        parent_folder_id,
        parent_layer_id,
        mask_pixels,
        mask_enabled,
        mask_linked,
    })
}

/// Decode SAI1 PackBits RLE into strided byte lane (`FUN_14010b940`).
fn decode_packbits_strided(
    src: &[u8],
    dst: &mut [u8],
    pixel_count: usize,
    pixel_stride: usize,
    byte_offset: usize,
) -> Result<(), Error> {
    let mut si = 0usize;
    let mut px = 0usize;
    while px < pixel_count {
        if si >= src.len() {
            return Err(Error::CorruptData("SAI1 RLE truncated control byte".into()));
        }
        let ctrl = src[si] as i8;
        si += 1;
        if ctrl < 0 {
            let run = (-(ctrl as i32) + 1) as usize;
            if px + run > pixel_count || si >= src.len() {
                return Err(Error::CorruptData("SAI1 RLE run overrun".into()));
            }
            let val = src[si];
            si += 1;
            for _ in 0..run {
                dst[px * pixel_stride + byte_offset] = val;
                px += 1;
            }
        } else {
            let lit = (ctrl as usize) + 1;
            if px + lit > pixel_count || si + lit > src.len() {
                return Err(Error::CorruptData("SAI1 RLE literal overrun".into()));
            }
            for _ in 0..lit {
                dst[px * pixel_stride + byte_offset] = src[si];
                si += 1;
                px += 1;
            }
        }
    }
    Ok(())
}

/// Scale one SAI1 16-bit RGBA channel (`0..=0xFF00`) to SAI2 16-bit fixed point (`0..=0x4000`),
/// matching `FUN_14000e7f0`.
#[inline]
fn scale_sai1_rgba_channel(v: u16) -> u16 {
    ((u32::from(v) * 0x8041) >> 17).min(u32::from(CHANNEL_MAX)) as u16
}

fn decode_packbits_plane(
    cur: &mut Cursor<'_>,
    dst: &mut [u8],
    stride: usize,
    offset: usize,
) -> Result<(), Error> {
    let len = cur.read_u16_le()? as usize;
    if len > 0x800 {
        return Err(Error::CorruptData(format!(
            "SAI1 RLE plane chunk too large ({len})"
        )));
    }
    let src = cur.read_bytes(len)?;
    decode_packbits_strided(src, dst, TILE_PIXELS, stride, offset)
}

fn decode_sai1_rgba_tiles(
    cur: &mut Cursor<'_>,
    origin_x: i32,
    origin_y: i32,
    tiles_x: u32,
    tiles_y: u32,
) -> Result<TileGrid, Error> {
    let count = (tiles_x as usize)
        .checked_mul(tiles_y as usize)
        .ok_or(Error::CorruptData("SAI1 tile grid overflow".into()))?;
    let presence = cur.read_bytes(count)?;
    let mut grid = TileGrid::new(origin_x, origin_y, tiles_x, tiles_y);
    let mut raw_tile = vec![0u8; TILE_PIXELS * 8];

    for ty in 0..tiles_y {
        for tx in 0..tiles_x {
            if presence[ty as usize * tiles_x as usize + tx as usize] == 0 {
                continue;
            }
            raw_tile.fill(0);
            // Pass 1: high bytes (1, 3, 5, 7), Pass 2: low bytes (0, 2, 4, 6)
            for byte_off in [1usize, 3, 5, 7, 0, 2, 4, 6] {
                decode_packbits_plane(cur, &mut raw_tile, 8, byte_off)?;
            }

            let mut pixels = Box::new([[0u16; 4]; TILE_PIXELS]);
            for (dst, src) in pixels.iter_mut().zip(raw_tile.as_chunks::<8>().0) {
                let b = u16::from_le_bytes([src[0], src[1]]);
                let g = u16::from_le_bytes([src[2], src[3]]);
                let r = u16::from_le_bytes([src[4], src[5]]);
                let a = u16::from_le_bytes([src[6], src[7]]);
                let a_scaled = scale_sai1_rgba_channel(a);
                dst[0] = scale_sai1_rgba_channel(b).min(a_scaled);
                dst[1] = scale_sai1_rgba_channel(g).min(a_scaled);
                dst[2] = scale_sai1_rgba_channel(r).min(a_scaled);
                dst[3] = a_scaled;
            }
            grid.set_tile(tx, ty, RgbaTile::Pixels(pixels));
        }
    }
    Ok(grid)
}

fn decode_sai1_mask_tiles(
    cur: &mut Cursor<'_>,
    origin_x: i32,
    origin_y: i32,
    tiles_x: u32,
    tiles_y: u32,
) -> Result<MaskGrid, Error> {
    let count = (tiles_x as usize)
        .checked_mul(tiles_y as usize)
        .ok_or(Error::CorruptData("SAI1 mask grid overflow".into()))?;
    let presence = cur.read_bytes(count)?;
    let mut grid = MaskGrid::new(origin_x, origin_y, tiles_x, tiles_y, 0);
    let mut raw_tile = vec![0u8; TILE_PIXELS * 2];

    for ty in 0..tiles_y {
        for tx in 0..tiles_x {
            if presence[ty as usize * tiles_x as usize + tx as usize] == 0 {
                continue;
            }
            raw_tile.fill(0);
            // Pass 1 (1-channel Mask): low byte (offset 0), Pass 2: high byte (offset 1)
            for byte_off in [0usize, 1] {
                decode_packbits_plane(cur, &mut raw_tile, 2, byte_off)?;
            }

            let mut pixels = Box::new([0u16; TILE_PIXELS]);
            for (dst, src) in pixels.iter_mut().zip(raw_tile.as_chunks::<2>().0) {
                *dst = u16::from_le_bytes([src[0], src[1]]).min(CHANNEL_MAX);
            }
            grid.set_tile(tx, ty, MaskTile::Pixels(pixels));
        }
    }
    Ok(grid)
}

fn parse_sai1_linework(cur: &mut Cursor<'_>) -> Result<Vec<LineworkStroke>, Error> {
    let mut strokes = Vec::new();
    while cur.remaining() >= 4 {
        let stroke_tag = cur.read_u32_le()?;
        if stroke_tag == 0 {
            break;
        }
        let point_size = cur.read_u32_le()? as usize;
        let point_count = cur.read_u32_le()? as usize;
        // 0x1a-byte stroke header (`FUN_140137d60` -> `FUN_1400b9e50`):
        //   0x00..0x04: kind (0->0, 1->1, 2->3, 3+->4)
        //   0x04..0x08: width (i32 16.16 fixed-point px)
        //   0x08..0x0c: density (i32 24.8 fixed-point)
        //   0x11:       has_pressure
        //   0x12..0x1a: [B, G, R, A] u16 in SAI1 0..=0xff00
        let header = cur.read_array::<0x1a>()?;
        let raw_kind = u32::from_le_bytes(header[0..4].try_into().unwrap());
        let kind = match raw_kind {
            0 => 0,
            1 => 1,
            2 => 3,
            _ => 4,
        };
        let width = i32::from_le_bytes(header[4..8].try_into().unwrap()) as f32 / 65536.0;
        let density = i32::from_le_bytes(header[8..12].try_into().unwrap()) as f32 / 256.0;
        let has_pressure = header[0x11] != 0;
        let raw_a = u16::from_le_bytes([header[0x18], header[0x19]]);
        let color_bgra14 = if raw_a == 0 {
            [0, 0, 0, 0]
        } else {
            [
                scale_sai1_rgba_channel(u16::from_le_bytes([header[0x12], header[0x13]])),
                scale_sai1_rgba_channel(u16::from_le_bytes([header[0x14], header[0x15]])),
                scale_sai1_rgba_channel(u16::from_le_bytes([header[0x16], header[0x17]])),
                CHANNEL_MAX,
            ]
        };

        // Skip optional tagged sub-records on the stroke until tag == 0
        while cur.read_tlv()?.is_some() {}

        if point_size < 16 {
            return Err(Error::CorruptData("SAI1 linework point too small".into()));
        }
        let needed = point_count
            .checked_mul(point_size)
            .ok_or(Error::UnexpectedEof)?;
        if needed > cur.remaining() {
            return Err(Error::UnexpectedEof);
        }

        let mut points = Vec::with_capacity(point_count);
        for _ in 0..point_count {
            let raw = cur.read_bytes(point_size)?;
            let x = f64::from(i32::from_le_bytes(raw[0..4].try_into().unwrap())) / 65536.0;
            let y = f64::from(i32::from_le_bytes(raw[4..8].try_into().unwrap())) / 65536.0;
            let raw_pressure = if has_pressure {
                i32::from_le_bytes(raw[8..12].try_into().unwrap()).clamp(0, 0x1ffff)
            } else {
                0xffff
            };
            let pressure = f64::from(raw_pressure) / 65536.0;
            let curve_flag = i16::from_le_bytes(raw[12..14].try_into().unwrap());
            let flags = raw[14];
            points.push(LineworkPoint {
                x,
                y,
                pressure,
                sharp_corner: curve_flag == 0,
                flags,
            });
        }

        strokes.push(LineworkStroke {
            kind,
            width,
            density,
            color_bgra14,
            points,
        });
    }
    Ok(strokes)
}

fn parse_thumbnail(bytes: &[u8]) -> Result<Thumbnail, Error> {
    let mut cur = Cursor::new(bytes);
    let width = cur.read_u32_le()?;
    let height = cur.read_u32_le()?;
    let magic = cur.read_fourcc()?;
    if &magic != b"BM32" {
        return Err(Error::CorruptData(format!(
            "unexpected SAI1 thumbnail magic {magic:?}"
        )));
    }
    let pixel_bytes = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or(Error::CorruptData("SAI1 thumbnail size overflow".into()))?;
    let bgra = cur.read_bytes(pixel_bytes)?;
    let mut rgba = Vec::with_capacity(pixel_bytes);
    for px in bgra.as_chunks::<4>().0 {
        rgba.extend_from_slice(&[px[2], px[1], px[0], px[3]]);
    }
    Ok(Thumbnail::Rgba8(RgbaImage {
        width,
        height,
        data: rgba,
    }))
}
