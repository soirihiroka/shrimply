//! PaintTool SAI 2 (`.sai2`) parser.
//!
//! Supports both SAI 2 container format revisions accepted by `sai2.exe`:
//! - [`Sai2Version::Rev00`] (`SAI-CANVAS-REV00`, earlier Technical Preview format)
//! - [`Sai2Version::Type0`] (`SAI-CANVAS-TYPE0`, modern SAI 2 format)

pub mod dpcm;

use std::collections::HashMap;

use crate::io::{Cursor, decode_utf16le};
use crate::pixel::{CHANNEL_MAX, MaskGrid, TILE_SIZE};
use crate::{
    BlendMode, CanvasInfo, ColorBinaryEffect, ColorMixMode, ColorModel, Document, Error,
    FloatingPixels, Format, FringeEffect, FringeKind, HistoryInfo, Layer, LayerEffects, LayerFlags,
    LayerKind, LayerMask, PaperTexture, PerspectiveGridData, PerspectiveRulerData, ResolutionUnit,
    SizeUnit, SymmetryRulerData, TaggedRecord, TextLayerData, TextRun, TextStyle, Thumbnail,
    VectorChunkData, VectorControlPoint, VectorInk, VectorObject, VectorPath, VectorSubNode,
};
use dpcm::{
    PixelCodec, decode_intg_dpcm_or_raw, decode_mask16_grid, decode_rgba16_grid, parse_pixel_codec,
};

/// SAI 2 file format header revision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sai2Version {
    /// Legacy Technical Preview magic `SAI-CANVAS-REV00`.
    Rev00,
    /// Modern magic `SAI-CANVAS-TYPE0`.
    Type0,
}

/// Entry in a SAI 2 chunk directory table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChunkEntry {
    pub tag: [u8; 4],
    pub object_id: u32,
    pub offset: u64,
    pub size: u64,
}

/// Parsed 64-byte SAI 2 file header.
#[derive(Clone, Debug, PartialEq)]
pub struct Sai2Header {
    pub version: Sai2Version,
    pub canvas: CanvasInfo,
    pub chunk_count: u32,
    pub active_layer_id: u32,
    pub active_pers_ruler_id: u32,
    pub selection_source_layer_id: u32,
    pub active_pers_grid_id: u32,
    pub active_symm_ruler_id: u32,
}

/// Detect whether `data` starts with a recognized SAI 2 magic header.
pub fn detect_version(data: &[u8]) -> Option<Sai2Version> {
    match data.get(..16) {
        Some(b"SAI-CANVAS-TYPE0") => Some(Sai2Version::Type0),
        Some(b"SAI-CANVAS-REV00") => Some(Sai2Version::Rev00),
        _ => None,
    }
}

/// Parse only the 64-byte SAI 2 header (`FUN_140120790`).
pub fn parse_header(data: &[u8]) -> Result<Sai2Header, Error> {
    if data.len() < 0x40 {
        return Err(Error::UnexpectedEof);
    }
    let version = detect_version(data).ok_or(Error::InvalidMagic)?;
    let mut cur = Cursor::new(data);
    cur.skip(16)?;

    let subtype = cur.read_u8()?;
    if subtype != 0 {
        return Err(Error::CorruptData(format!(
            "unsupported SAI2 header subtype {subtype}"
        )));
    }
    let color_bg = cur.read_u8()?;
    let color_model = match color_bg & 7 {
        0 => ColorModel::Rgba,
        1 => ColorModel::Rgb,
        other => {
            return Err(Error::CorruptData(format!(
                "unsupported SAI2 color model {other}"
            )));
        }
    };
    let background_mode = color_bg >> 4;
    let max_bg = match color_model {
        ColorModel::Rgba => 4,
        ColorModel::Rgb => 2,
    };
    if background_mode > max_bg {
        return Err(Error::CorruptData(format!(
            "invalid SAI2 background mode {background_mode}"
        )));
    }

    let size_unit = SizeUnit::from_u8(cur.read_u8()?);
    let resolution_unit = ResolutionUnit::from_u8(cur.read_u8()?);
    let width = cur.read_u32_le()?;
    let height = cur.read_u32_le()?;
    if width == 0 || height == 0 || width > 100_000 || height > 100_000 {
        return Err(Error::InvalidCanvasDimensions { width, height });
    }
    let raw_res = cur.read_u32_le()?;
    let dpi = if raw_res == 0 || raw_res > 0x2710_0000 {
        72.0
    } else {
        f64::from(raw_res) / 65536.0
    };

    let chunk_count = cur.read_u32_le()?;
    let active_layer_id = cur.read_u32_le()?;
    let active_pers_ruler_id = cur.read_u32_le()?;
    let selection_source_layer_id = cur.read_u32_le()?;
    let active_pers_grid_id = cur.read_u32_le()?;
    let active_symm_ruler_id = cur.read_u32_le()?;
    let background_color = cur.read_u32_le()?;
    let mix_tag = cur.read_fourcc()?;
    let color_mix_mode = ColorMixMode::from_sai2_tag(mix_tag);

    Ok(Sai2Header {
        version,
        canvas: CanvasInfo {
            width,
            height,
            dpi,
            size_unit,
            resolution_unit,
            color_model,
            background_mode,
            background_color,
            color_mix_mode,
        },
        chunk_count,
        active_layer_id,
        active_pers_ruler_id,
        selection_source_layer_id,
        active_pers_grid_id,
        active_symm_ruler_id,
    })
}

/// Parse the SAI 2 chunk directory table immediately following the 64-byte header.
pub fn parse_chunk_table(data: &[u8], chunk_count: u32) -> Result<Vec<ChunkEntry>, Error> {
    let mut cur = Cursor::new(data);
    cur.seek(0x40)?;
    let count = chunk_count as usize;
    let table_bytes = count.checked_mul(16).ok_or(Error::UnexpectedEof)?;
    if table_bytes > cur.remaining() {
        return Err(Error::UnexpectedEof);
    }
    let file_len = data.len() as u64;
    let mut raw_entries = Vec::with_capacity(count);
    for _ in 0..count {
        let tag = cur.read_fourcc()?;
        let object_id = cur.read_u32_le()?;
        let offset = cur.read_u64_le()?;
        if offset >= file_len {
            return Err(Error::CorruptData(format!(
                "SAI2 chunk {tag:?} offset {offset} out of bounds (file_len={file_len})"
            )));
        }
        raw_entries.push((tag, object_id, offset));
    }

    let mut entries = Vec::with_capacity(count);
    for i in 0..count {
        let (tag, object_id, offset) = raw_entries[i];
        let end = raw_entries.get(i + 1).map_or(file_len, |e| e.2);
        if end < offset {
            return Err(Error::CorruptData(format!(
                "SAI2 chunk {tag:?} offsets not monotonic ({offset} > {end})"
            )));
        }
        entries.push(ChunkEntry {
            tag,
            object_id,
            offset,
            size: end - offset,
        });
    }
    Ok(entries)
}

/// Maximum number of 32x32 tiles along either axis and total tiles per grid
/// (covers up to 100,000px max SAI 2 axis and 4 gigapixels total).
const MAX_TILES_PER_AXIS: u32 = 16_384;
const MAX_TOTAL_TILES: u64 = 4_194_304;

#[derive(Clone, Copy)]
struct TileRect {
    x: i32,
    y: i32,
    w: u32,
    h: u32,
}

impl TileRect {
    fn read(cur: &mut Cursor<'_>) -> Result<Self, Error> {
        let x = cur.read_i32_le()?;
        let y = cur.read_i32_le()?;
        let w = cur.read_i32_le()?.max(0) as u32;
        let h = cur.read_i32_le()?.max(0) as u32;
        if w > MAX_TILES_PER_AXIS
            || h > MAX_TILES_PER_AXIS
            || u64::from(w) * u64::from(h) > MAX_TOTAL_TILES
        {
            return Err(Error::CorruptData(format!(
                "SAI2 tile rect dimensions out of range ({w}x{h})"
            )));
        }
        Ok(Self { x, y, w, h })
    }
}

#[derive(Clone, Copy)]
enum PixelTarget {
    Layer(usize),
    LayerFloater(usize),
    LayerMask(usize),
    LayerMaskFloater(usize),
    SelectionMask,
}

/// Parse a PaintTool SAI 2 `.sai2` file (both `REV00` and `TYPE0`) from raw bytes.
pub fn parse(data: &[u8]) -> Result<Document, Error> {
    let header = parse_header(data)?;
    let chunks = parse_chunk_table(data, header.chunk_count)?;

    let mut layers: Vec<Layer> = Vec::new();
    let mut layer_by_id: HashMap<u32, usize> = HashMap::new();
    let mut pixel_targets: HashMap<u32, (PixelTarget, TileRect, u16)> = HashMap::new();
    let mut selection_mask: Option<MaskGrid> = None;
    let mut thumbnail: Option<Thumbnail> = None;
    let mut integrated = None;
    let mut history: Option<HistoryInfo> = None;

    // Pass 1: metadata chunks (`hist`, `thum`, `intg`, `layr`, `mask`) so every
    // layer / mask / floater ID and tile rect is known before decoding pixel chunks.
    for entry in &chunks {
        let slice = &data[entry.offset as usize..(entry.offset + entry.size) as usize];
        match &entry.tag {
            b"hist" => {
                history = Some(parse_hist_chunk(slice)?);
            }
            b"thum" => {
                thumbnail = parse_thum_chunk(slice)?;
            }
            b"intg" => {
                let has_alpha = header.canvas.color_model == ColorModel::Rgba;
                integrated = decode_intg_dpcm_or_raw(
                    slice,
                    header.canvas.width,
                    header.canvas.height,
                    has_alpha,
                )?;
            }
            b"layr" => {
                let parsed = parse_layr_chunk(slice)?;
                let idx = layers.len();
                let id = parsed.layer.id;
                layer_by_id.insert(id, idx);
                pixel_targets.insert(id, (PixelTarget::Layer(idx), parsed.tile_rect, 0));
                if let Some((fid, rect)) = parsed.layer_floater {
                    pixel_targets.insert(fid, (PixelTarget::LayerFloater(idx), rect, 0));
                }
                if let Some((mid, rect, default_val)) = parsed.layer_mask {
                    pixel_targets.insert(mid, (PixelTarget::LayerMask(idx), rect, default_val));
                }
                if let Some((mfid, rect, default_val)) = parsed.mask_floater {
                    pixel_targets.insert(
                        mfid,
                        (PixelTarget::LayerMaskFloater(idx), rect, default_val),
                    );
                }
                layers.push(parsed.layer);
            }
            b"mask" => {
                let rect = parse_mask_chunk(slice)?;
                let mask_id = if entry.object_id != 0 {
                    entry.object_id
                } else {
                    1
                };
                selection_mask = Some(MaskGrid {
                    origin_x: rect.x.saturating_mul(TILE_SIZE as i32),
                    origin_y: rect.y.saturating_mul(TILE_SIZE as i32),
                    tiles_x: rect.w,
                    tiles_y: rect.h,
                    default_value: 0,
                    tiles: Vec::new(),
                });
                pixel_targets.insert(mask_id, (PixelTarget::SelectionMask, rect, 0));
            }
            _ => {}
        }
    }

    // Reconstruct parent folder IDs from SAI2's depth-based layer list.
    assign_folder_parents(&mut layers);

    // Pass 2: pixel and specialized payload chunks (`lpix`, `mpix`, `fpix`,
    // `liwk`, `shap`, `text`, `pers`, `grid`, `symm`).
    for entry in &chunks {
        let slice = &data[entry.offset as usize..(entry.offset + entry.size) as usize];
        match &entry.tag {
            b"lpix" | b"mpix" | b"fpix" => {
                let Some(&(target, rect, default_val)) = pixel_targets.get(&entry.object_id) else {
                    continue;
                };
                match target {
                    PixelTarget::Layer(idx) => {
                        let grid = decode_rgba16_grid(slice, rect.x, rect.y, rect.w, rect.h)?;
                        layers[idx].pixels = Some(grid);
                    }
                    PixelTarget::LayerFloater(idx) => {
                        let grid = decode_rgba16_grid(slice, rect.x, rect.y, rect.w, rect.h)?;
                        if let Some(floater) = layers[idx].floating.as_mut() {
                            floater.pixels = grid;
                        }
                    }
                    PixelTarget::LayerMask(idx) => {
                        let grid =
                            decode_mask16_grid(slice, rect.x, rect.y, rect.w, rect.h, default_val)?;
                        if let Some(mask) = layers[idx].mask.as_mut() {
                            mask.pixels = grid;
                        }
                    }
                    PixelTarget::LayerMaskFloater(idx) => {
                        let grid =
                            decode_mask16_grid(slice, rect.x, rect.y, rect.w, rect.h, default_val)?;
                        if let Some(mask) = layers[idx].mask.as_mut() {
                            mask.floating = Some(grid);
                        }
                    }
                    PixelTarget::SelectionMask => {
                        let grid =
                            decode_mask16_grid(slice, rect.x, rect.y, rect.w, rect.h, default_val)?;
                        selection_mask = Some(grid);
                    }
                }
            }
            b"liwk" | b"shap" => {
                if let Some(&idx) = layer_by_id.get(&entry.object_id) {
                    let expected = if &entry.tag == b"liwk" {
                        *b"strk"
                    } else {
                        *b"shap"
                    };
                    layers[idx].vector_data = Some(parse_vector_chunk(slice, expected)?);
                }
            }
            b"text" => {
                if let Some(&idx) = layer_by_id.get(&entry.object_id) {
                    layers[idx].text = Some(parse_text_chunk(slice)?);
                }
            }
            b"pers" => {
                if let Some(&idx) = layer_by_id.get(&entry.object_id) {
                    layers[idx].perspective_ruler = Some(parse_pers_chunk(slice)?);
                }
            }
            b"grid" => {
                if let Some(&idx) = layer_by_id.get(&entry.object_id) {
                    layers[idx].perspective_grid = Some(parse_grid_chunk(slice)?);
                }
            }
            b"symm" => {
                if let Some(&idx) = layer_by_id.get(&entry.object_id) {
                    layers[idx].symmetry_ruler = Some(parse_symm_chunk(slice)?);
                }
            }
            _ => {}
        }
    }

    Ok(Document {
        format: Format::Sai2(header.version),
        canvas: header.canvas,
        active_layer_id: header.active_layer_id,
        selection_source_layer_id: header.selection_source_layer_id,
        layers,
        selection_mask,
        thumbnail,
        integrated,
        history,
    })
}

fn assign_folder_parents(layers: &mut [Layer]) {
    let mut stack: Vec<(u8, u32)> = Vec::new();
    for layer in layers.iter_mut() {
        while let Some(&(depth, _)) = stack.last() {
            if depth >= layer.folder_depth {
                stack.pop();
            } else {
                break;
            }
        }
        layer.parent_id = stack.last().map(|&(_, id)| id);
        if layer.kind == LayerKind::Folder {
            stack.push((layer.folder_depth, layer.id));
        }
    }
}

fn parse_hist_chunk(data: &[u8]) -> Result<HistoryInfo, Error> {
    let mut cur = Cursor::new(data);
    let name_bytes = cur.read_bytes(0x40)?;
    let uuid_bytes = cur.read_array::<16>()?;
    let revision = cur.read_u64_le()?;
    Ok(HistoryInfo {
        key_name: decode_utf16le(name_bytes),
        uuid: uuid_bytes,
        revision,
    })
}

fn parse_thum_chunk(data: &[u8]) -> Result<Option<Thumbnail>, Error> {
    let mut cur = Cursor::new(data);
    let width = cur.read_u32_le()?;
    let height = cur.read_u32_le()?;
    if parse_pixel_codec(cur.read_u32_le()?).ok() == Some(PixelCodec::Jssf) {
        Ok(Some(Thumbnail::Jpeg {
            width,
            height,
            bytes: cur.rest().to_vec(),
        }))
    } else {
        Ok(None)
    }
}

struct ParsedSai2Layer {
    layer: Layer,
    tile_rect: TileRect,
    layer_floater: Option<(u32, TileRect)>,
    layer_mask: Option<(u32, TileRect, u16)>,
    mask_floater: Option<(u32, TileRect, u16)>,
}

fn parse_layr_chunk(data: &[u8]) -> Result<ParsedSai2Layer, Error> {
    let mut cur = Cursor::new(data);
    let magic = cur.read_fourcc()?;
    if &magic != b"layr" {
        return Err(Error::CorruptData(format!(
            "expected 'layr' descriptor magic, got {magic:?}"
        )));
    }
    let id = cur.read_u32_le()?;
    let link_group_id = cur.read_u32_le()?;
    let name_number = cur.read_u32_le()?;
    let kind_tag = cur.read_fourcc()?;
    let origin_x = cur.read_i32_le()?;
    let origin_y = cur.read_i32_le()?;
    let tile_rect = TileRect::read(&mut cur)?;
    let blend_tag = cur.read_fourcc()?;
    let opacity = cur.read_u32_le()?.min(100) as u8;
    let folder_depth = cur.read_u8()?;
    let lock_flags = cur.read_u8()?;
    let misc_flags = cur.read_u8()?;
    let state_flags = cur.read_u8()?;

    let kind = LayerKind::from_sai2_tag(kind_tag);
    let blend_mode = BlendMode::from_sai2_tag(blend_tag);

    let flags = LayerFlags {
        visible: (misc_flags & 0x01) != 0,
        selection_source: (misc_flags & 0x80) != 0,
        clipping: (state_flags & 0x01) != 0,
        folder_open: (state_flags & 0x40) != 0,
        selected: (state_flags & 0x80) != 0,
        preserve_opacity: (lock_flags & 0x01) != 0,
        lock_pixels: (lock_flags & 0x02) != 0,
        lock_position: (lock_flags & 0x04) != 0,
        lock_all: (lock_flags & 0x80) != 0,
    };

    let mut name = String::new();
    let mut effects = LayerEffects::default();
    let mut paper_texture: Option<PaperTexture> = None;
    let mut floating: Option<FloatingPixels> = None;
    let mut mask: Option<LayerMask> = None;
    let mut layer_floater = None;
    let mut layer_mask = None;
    let mut mask_floater = None;
    let mut extra_records = Vec::new();

    // Parse tagged TLV sub-records until 4-byte zero terminator (`FUN_140125b80`)
    while let Some((tag, payload)) = cur.read_tlv()? {
        match &tag {
            b"name" if payload.len() >= 2 => {
                let chars = usize::from(u16::from_le_bytes([payload[0], payload[1]]));
                let byte_end = (2 + chars * 2).min(payload.len());
                name = decode_utf16le(&payload[2..byte_end]);
            }
            b"lmsk" if payload.len() >= 24 => {
                let mut pc = Cursor::new(payload);
                let mask_id = pc.read_u32_le()?;
                let rect = TileRect::read(&mut pc)?;
                let mflags = pc.read_array::<4>()?;
                let default_filled = mflags[0] != 0;
                let enabled = mflags[1] != 0;
                let linked = mflags[2] != 0;
                let default_val = if default_filled { CHANNEL_MAX } else { 0 };
                layer_mask = Some((mask_id, rect, default_val));
                mask = Some(LayerMask {
                    id: mask_id,
                    origin_x: 0,
                    origin_y: 0,
                    enabled,
                    linked,
                    default_filled,
                    pixels: MaskGrid {
                        origin_x: rect.x.saturating_mul(TILE_SIZE as i32),
                        origin_y: rect.y.saturating_mul(TILE_SIZE as i32),
                        tiles_x: rect.w,
                        tiles_y: rect.h,
                        default_value: default_val,
                        tiles: Vec::new(),
                    },
                    floating: None,
                });
            }
            b"lmor" if payload.len() >= 8 => {
                if let Some(m) = mask.as_mut() {
                    m.origin_x = i32::from_le_bytes(payload[0..4].try_into().unwrap());
                    m.origin_y = i32::from_le_bytes(payload[4..8].try_into().unwrap());
                }
            }
            b"lflo" if payload.len() >= 20 => {
                let mut pc = Cursor::new(payload);
                let fid = pc.read_u32_le()?;
                let rect = TileRect::read(&mut pc)?;
                layer_floater = Some((fid, rect));
                floating = Some(FloatingPixels {
                    id: fid,
                    origin_x: 0,
                    origin_y: 0,
                    pixels: Default::default(),
                });
            }
            b"lfor" if payload.len() >= 8 => {
                if let Some(fl) = floating.as_mut() {
                    fl.origin_x = i32::from_le_bytes(payload[0..4].try_into().unwrap());
                    fl.origin_y = i32::from_le_bytes(payload[4..8].try_into().unwrap());
                }
            }
            b"mflo" if payload.len() >= 20 => {
                let mut pc = Cursor::new(payload);
                let mfid = pc.read_u32_le()?;
                let rect = TileRect::read(&mut pc)?;
                let default_val = mask
                    .as_ref()
                    .map_or(0, |m| if m.default_filled { CHANNEL_MAX } else { 0 });
                mask_floater = Some((mfid, rect, default_val));
            }
            b"frng" if payload.len() >= 8 => {
                let sub: [u8; 4] = payload[0..4].try_into().unwrap();
                let width = u16::from_le_bytes([payload[4], payload[5]]).clamp(1, 15);
                let strength = u16::from_le_bytes([payload[6], payload[7]]).min(100);
                let kind = match &sub {
                    b"watr" => Some(FringeKind::Watercolor),
                    b"vivd" => Some(FringeKind::Vivid),
                    _ => None,
                };
                if let Some(kind) = kind {
                    effects.fringe = Some(FringeEffect {
                        kind,
                        width,
                        strength,
                    });
                }
            }
            b"ceff" if payload.len() >= 8 => {
                let sub: [u8; 4] = payload[0..4].try_into().unwrap();
                let threshold = u32::from_le_bytes(payload[4..8].try_into().unwrap()).min(100);
                if &sub == b"cbin" {
                    effects.color_binary = Some(ColorBinaryEffect { threshold });
                }
            }
            b"ptex" if payload.len() >= 8 => {
                let strength = u16::from_le_bytes([payload[0], payload[1]]).min(100);
                let scale = u16::from_le_bytes([payload[2], payload[3]]).clamp(10, 500);
                let invert = u16::from_le_bytes([payload[4], payload[5]]) != 0;
                let chars = usize::from(u16::from_le_bytes([payload[6], payload[7]]));
                let byte_end = (8 + chars * 2).min(payload.len());
                let tex_name = decode_utf16le(&payload[8..byte_end]);
                paper_texture = Some(PaperTexture {
                    name: tex_name,
                    strength,
                    scale,
                    invert,
                });
            }
            _ => {
                extra_records.push(TaggedRecord {
                    tag,
                    data: payload.to_vec(),
                });
            }
        }
    }

    Ok(ParsedSai2Layer {
        layer: Layer {
            id,
            name,
            name_number,
            kind,
            parent_id: None,
            folder_depth,
            link_group_id,
            blend_mode,
            opacity,
            origin_x,
            origin_y,
            flags,
            effects,
            paper_texture,
            pixels: None,
            floating,
            mask,
            linework: None,
            vector_data: None,
            text: None,
            perspective_ruler: None,
            perspective_grid: None,
            symmetry_ruler: None,
            extra_records,
        },
        tile_rect,
        layer_floater,
        layer_mask,
        mask_floater,
    })
}

fn read_tlv_records(cur: &mut Cursor<'_>) -> Result<Vec<TaggedRecord>, Error> {
    let mut records = Vec::new();
    while let Some((tag, data)) = cur.read_tlv()? {
        records.push(TaggedRecord {
            tag,
            data: data.to_vec(),
        });
    }
    Ok(records)
}

fn parse_mask_chunk(data: &[u8]) -> Result<TileRect, Error> {
    let mut cur = Cursor::new(data);
    let _magic = cur.read_fourcc()?;
    TileRect::read(&mut cur)
}

fn parse_vector_object(tag: [u8; 4], payload: &[u8]) -> Result<VectorObject, Error> {
    let is_linework = &tag == b"strk";
    let mut cur = Cursor::new(payload);
    let id = cur.read_u32_le()?;
    let order_id = cur.read_u32_le()?;

    let mut color_bgra14 = [0u16; 4];
    let mut ink = is_linework.then_some(VectorInk {
        size: 1.0,
        density: 1.0,
        hardness: 0.5,
        brush_kind: 4,
        scale: 1.0,
        strength: 100,
        raw_inkd: [0u8; 24],
        raw_inko: Vec::new(),
    });
    let mut symmetry = None;
    let mut extra_records = Vec::new();

    // Header TLVs (`FUN_1400ac680` for `liwk`, `FUN_1400ac830` for `shap`)
    while let Some((sub_tag, sub_payload)) = cur.read_tlv()? {
        match &sub_tag {
            b"scol" | b"fcol" if sub_payload.len() == 8 => {
                color_bgra14 = [
                    u16::from_le_bytes([sub_payload[0], sub_payload[1]]).min(CHANNEL_MAX),
                    u16::from_le_bytes([sub_payload[2], sub_payload[3]]).min(CHANNEL_MAX),
                    u16::from_le_bytes([sub_payload[4], sub_payload[5]]).min(CHANNEL_MAX),
                    u16::from_le_bytes([sub_payload[6], sub_payload[7]]).min(CHANNEL_MAX),
                ];
            }
            b"inkd" if is_linework && sub_payload.len() == 24 => {
                if let Some(ink_data) = ink.as_mut() {
                    ink_data.raw_inkd.copy_from_slice(sub_payload);
                    ink_data.size = f32::from_le_bytes(sub_payload[0..4].try_into().unwrap());
                    ink_data.density = f32::from_le_bytes(sub_payload[4..8].try_into().unwrap());
                    ink_data.hardness = f32::from_le_bytes(sub_payload[16..20].try_into().unwrap());
                    ink_data.brush_kind =
                        u32::from_le_bytes(sub_payload[20..24].try_into().unwrap());
                }
            }
            b"inko" if is_linework => {
                if let Some(ink_data) = ink.as_mut() {
                    ink_data.raw_inko = sub_payload.to_vec();
                    if sub_payload.len() >= 4 {
                        ink_data.scale = f32::from_le_bytes(sub_payload[0..4].try_into().unwrap());
                    }
                    if sub_payload.len() >= 7 {
                        let legacy_flag = sub_payload[4];
                        let s = sub_payload[6];
                        ink_data.strength = if legacy_flag != 0 && s == 0 { 100 } else { s };
                    }
                }
            }
            b"symm" => {
                symmetry = Some(sub_payload.to_vec());
            }
            _ => {
                extra_records.push(TaggedRecord {
                    tag: sub_tag,
                    data: sub_payload.to_vec(),
                });
            }
        }
    }

    // Sub-paths (`FUN_1400acb70` + `FUN_1400ac370`) terminated by `path_id == 0`
    let mut paths = Vec::new();
    while cur.remaining() >= 4 {
        let path_id = cur.read_u32_le()?;
        if path_id == 0 {
            break;
        }
        let owner_id = cur.read_u32_le()?;
        let prev_id = cur.read_u32_le()?;
        let flags = cur.read_u32_le()?;
        let header = cur.read_array::<20>()?;

        // Control points (`0x3c` bytes each, `FUN_1400a6690`) until `cp_id == 0`
        let mut control_points = Vec::new();
        let mut cp_index_by_id: HashMap<u32, usize> = HashMap::new();
        while cur.remaining() >= 4 {
            let cp_id = cur.read_u32_le()?;
            if cp_id == 0 {
                break;
            }
            let pos_x = cur.read_f64_le()?;
            let pos_y = cur.read_f64_le()?;
            let in_x = cur.read_f64_le()?;
            let in_y = cur.read_f64_le()?;
            let out_x = cur.read_f64_le()?;
            let out_y = cur.read_f64_le()?;
            let pressure = f32::from_bits(cur.read_u32_le()?);
            let density = f32::from_bits(cur.read_u32_le()?);
            let cp_flags = cur.read_u32_le()?;
            cp_index_by_id.insert(cp_id, control_points.len());
            control_points.push(VectorControlPoint {
                id: cp_id,
                position: [pos_x, pos_y],
                handle_in: [in_x, in_y],
                handle_out: [out_x, out_y],
                pressure,
                density,
                flags: cp_flags,
                sub_nodes: Vec::new(),
            });
        }

        // Per-CP sub-node lists (`0x14` bytes each) until `target_cp_id == 0`
        while cur.remaining() >= 4 {
            let target_cp_id = cur.read_u32_le()?;
            if target_cp_id == 0 {
                break;
            }
            while cur.remaining() >= 4 {
                let node_id = cur.read_u32_le()?;
                if node_id == 0 {
                    break;
                }
                let node_data = cur.read_array::<20>()?;
                if let Some(&cp_idx) = cp_index_by_id.get(&target_cp_id) {
                    control_points[cp_idx].sub_nodes.push(VectorSubNode {
                        id: node_id,
                        data: node_data,
                    });
                }
            }
        }

        paths.push(VectorPath {
            id: path_id,
            owner_id,
            prev_id,
            flags,
            header,
            control_points,
        });
    }

    Ok(VectorObject {
        tag,
        id,
        order_id,
        color_bgra14,
        ink,
        symmetry,
        paths,
        extra_records,
    })
}

fn parse_vector_chunk(data: &[u8], expected_tag: [u8; 4]) -> Result<VectorChunkData, Error> {
    let mut cur = Cursor::new(data);
    let mut objects = Vec::new();
    let mut extra_records = Vec::new();
    while let Some((tag, payload)) = cur.read_tlv()? {
        if tag == expected_tag {
            objects.push(parse_vector_object(tag, payload)?);
        } else {
            extra_records.push(TaggedRecord {
                tag,
                data: payload.to_vec(),
            });
        }
    }
    Ok(VectorChunkData {
        objects,
        extra_records,
    })
}

fn parse_text_data_blob(blob: &[u8], out: &mut TextLayerData) -> Result<(), Error> {
    if blob.is_empty() {
        return Ok(());
    }
    let mut cur = Cursor::new(blob);
    let font_count = cur.read_u32_le()? as usize;
    if font_count
        .checked_mul(2)
        .is_none_or(|n| n > cur.remaining())
    {
        return Err(Error::UnexpectedEof);
    }
    out.fonts.reserve(font_count);
    for _ in 0..font_count {
        let len_chars = usize::from(cur.read_u16_le()?);
        let name_bytes = cur.read_bytes(len_chars * 2)?;
        out.fonts.push(decode_utf16le(name_bytes));
    }
    // 4-byte align after font table (`FUN_1401d9820(uVar12, 4)` in `FUN_140066ac0`)
    let font_table_bytes = blob.len() - cur.remaining();
    let pad = (4 - (font_table_bytes & 3)) & 3;
    if pad <= cur.remaining() {
        cur.skip(pad)?;
    }

    while let Some((sub_tag, sub_payload)) = cur.read_tlv()? {
        if &sub_tag != b"text" {
            out.extra_records.push(TaggedRecord {
                tag: sub_tag,
                data: sub_payload.to_vec(),
            });
            continue;
        }
        let mut style = TextStyle::default();
        let mut current = String::new();
        let mut current_style = style;

        for &chunk in sub_payload.as_chunks::<4>().0 {
            let token = u32::from_le_bytes(chunk);
            let op = token >> 24;
            let val = token & 0x00ff_ffff;
            match op {
                0x00 => {
                    if let Some(ch) = char::from_u32(val) {
                        if !current.is_empty() && current_style != style {
                            out.runs.push(TextRun {
                                style: current_style,
                                text: std::mem::take(&mut current),
                            });
                        }
                        if current.is_empty() {
                            current_style = style;
                        }
                        current.push(ch);
                        out.plain_text.push(ch);
                    }
                }
                0x01 => style.font_index = Some(val),
                0x02 => style.flags = val,
                0x03 => style.font_size = f64::from(val),
                0x04 => style.color = val,
                0x05 => style.font_size = f64::from(val) / 100.0,
                _ => {} // Ignore unknown future style opcodes cleanly
            }
        }
        if !current.is_empty() {
            out.runs.push(TextRun {
                style: current_style,
                text: current,
            });
        }
    }
    Ok(())
}

fn parse_text_chunk(data: &[u8]) -> Result<TextLayerData, Error> {
    let mut cur = Cursor::new(data);
    let _header_magic = cur.read_u32_le()?;
    let pos_x = cur.read_f64_le()?;
    let pos_y = cur.read_f64_le()?;
    let vertical = cur.read_u8()? != 0;
    let pixel_sized = cur.read_u8()? != 0;
    cur.skip(2)?;

    let mut out = TextLayerData {
        position: [pos_x, pos_y],
        vertical,
        pixel_sized,
        cursor_pos: None,
        transform: None,
        fonts: Vec::new(),
        runs: Vec::new(),
        plain_text: String::new(),
        extra_records: Vec::new(),
    };

    while let Some((tag, payload)) = cur.read_tlv()? {
        match &tag {
            b"cpos" if payload.len() == 8 => {
                out.cursor_pos = Some([
                    i32::from_le_bytes(payload[0..4].try_into().unwrap()),
                    i32::from_le_bytes(payload[4..8].try_into().unwrap()),
                ]);
            }
            b"tvec" if payload.len() == 32 => {
                let mut m = [0.0f64; 4];
                for (i, slot) in m.iter_mut().enumerate() {
                    *slot = f64::from_le_bytes(payload[i * 8..i * 8 + 8].try_into().unwrap());
                }
                out.transform = Some(m);
            }
            b"data" => {
                parse_text_data_blob(payload, &mut out)?;
            }
            _ => {
                out.extra_records.push(TaggedRecord {
                    tag,
                    data: payload.to_vec(),
                });
            }
        }
    }

    Ok(out)
}

fn parse_pers_chunk(data: &[u8]) -> Result<PerspectiveRulerData, Error> {
    let mut cur = Cursor::new(data);
    let _header_magic = cur.read_u32_le()?;
    let vanishing_point_count = cur.read_u32_le()?;
    let raw_header = cur.read_bytes(0x74 - 8)?.to_vec().into_boxed_slice();
    let extra = read_tlv_records(&mut cur)?;
    Ok(PerspectiveRulerData {
        vanishing_point_count,
        raw_header,
        extra,
    })
}

fn parse_grid_chunk(data: &[u8]) -> Result<PerspectiveGridData, Error> {
    let mut cur = Cursor::new(data);
    let _header_magic = cur.read_u32_le()?;
    let vanishing_point_count = cur.read_u32_le()?;
    let grid_kind = cur.read_u32_le()?.min(6);
    let raw_header = cur.read_bytes(0x9c - 12)?.to_vec().into_boxed_slice();
    let extra = read_tlv_records(&mut cur)?;
    Ok(PerspectiveGridData {
        vanishing_point_count,
        grid_kind,
        raw_header,
        extra,
    })
}

fn parse_symm_chunk(data: &[u8]) -> Result<SymmetryRulerData, Error> {
    let mut cur = Cursor::new(data);
    let _header_magic = cur.read_u32_le()?;
    let params = [
        cur.read_u32_le()?,
        cur.read_u32_le()?,
        cur.read_u32_le()?,
        cur.read_u32_le()?,
    ];
    let angle = cur.read_f64_le()?;
    let divisions = cur.read_u32_le()?;
    let mode = cur.read_u8()?;
    let mirror = cur.read_u8()? != 0;
    cur.skip(2)?;
    let extra = read_tlv_records(&mut cur)?;
    Ok(SymmetryRulerData {
        params,
        angle,
        divisions,
        mode,
        mirror,
        extra,
    })
}
