mod bplist;
mod lzo;

use bplist::{Dict, KeyedArchive};
use ika_compositing::layers::{LayerPixels, validate_canvas};
use shrimply_asset::ReadSeek;
use shrimply_layered_image_common::color::{
    ColorMap, ColorModel, apply_mask_alpha, color_transform, convert_rgba_owned, convert_to_rgba,
    unit_float_to_u8,
};
use shrimply_layered_image_common::io::{ZipArchiveReader, read_zip_entry};
use shrimply_layered_image_common::pixels::{
    empty_pixels, pack_canvas_rgba_owned, solid_canvas_rgba, try_vec_zeroed,
    unpremultiply_rgba_in_place,
};
pub use shrimply_layered_image_common::{BlendMode, Group, Node};
use std::collections::{HashMap, HashSet};
use std::io::BufReader;
use std::sync::{Arc, Mutex};
use zip::ZipArchive;

pub type Document = shrimply_layered_image_common::Document<Raster>;
pub type Layer = shrimply_layered_image_common::Layer<Raster>;

#[derive(Clone, Copy, Eq, PartialEq)]
enum Orientation {
    Rot0,
    Rot180,
    Rot90Ccw,
    Rot90Cw,
}

impl Orientation {
    fn from_code(code: i64) -> Result<Self, String> {
        match code {
            0 | 1 => Ok(Self::Rot0),
            2 => Ok(Self::Rot180),
            3 => Ok(Self::Rot90Ccw),
            4 => Ok(Self::Rot90Cw),
            other => Err(format!("unsupported Procreate orientation {other}")),
        }
    }

    fn output_size(self, raw_w: u32, raw_h: u32) -> (u32, u32) {
        match self {
            Self::Rot0 | Self::Rot180 => (raw_w, raw_h),
            Self::Rot90Ccw | Self::Rot90Cw => (raw_h, raw_w),
        }
    }
}

#[derive(Clone, Copy)]
enum TileCodec {
    Lz4,
    Chunk,
}

struct TileEntry {
    archive_name: String,
    col: u32,
    row: u32,
    codec: TileCodec,
}

struct CanvasSpec {
    raw_w: u32,
    raw_h: u32,
    out_w: u32,
    out_h: u32,
    tile_size: u32,
    orientation: Orientation,
    flipped_h: bool,
    flipped_v: bool,
    color_map: ColorMap,
}

enum RasterKind {
    Tiled {
        archive: Arc<Mutex<ZipArchiveReader>>,
        spec: Arc<CanvasSpec>,
        tiles: Vec<TileEntry>,
        mask_tiles: Option<Vec<TileEntry>>,
    },
    Solid {
        width: u32,
        height: u32,
        color: [u8; 4],
    },
}

pub struct Raster {
    kind: RasterKind,
}

impl Raster {
    pub fn decode(&self) -> Result<LayerPixels, String> {
        match &self.kind {
            RasterKind::Solid {
                width,
                height,
                color,
            } => {
                if color[3] == 0 {
                    return Ok(empty_pixels());
                }
                solid_canvas_rgba(*width, *height, *color)
            }
            RasterKind::Tiled {
                archive,
                spec,
                tiles,
                mask_tiles,
            } => decode_tiled_layer(archive, spec, tiles, mask_tiles.as_deref()),
        }
    }
}

pub fn parse_reader(reader: Box<dyn ReadSeek>) -> Result<Document, String> {
    let shared = Arc::new(Mutex::new(
        ZipArchive::new(BufReader::new(reader))
            .map_err(|e| format!("could not open Procreate archive: {e}"))?,
    ));
    let mut archive = shared.lock().expect("Procreate archive lock poisoned");
    let archive_bytes = read_zip_entry(&mut archive, "Document.archive")?;
    let keyed = KeyedArchive::parse(&archive_bytes)?;
    let root = keyed.root()?;

    let size_str = keyed
        .get_str(root, "size")
        .ok_or("Procreate Document.archive missing canvas size")?;
    let (raw_w, raw_h) = parse_size_string(size_str)?;
    validate_canvas(raw_w, raw_h)?;

    let tile_size_raw = keyed.get_i64(root, "tileSize").unwrap_or(256);
    let tile_size = u32::try_from(tile_size_raw)
        .ok()
        .filter(|&v| v > 0)
        .ok_or_else(|| format!("invalid Procreate tileSize {tile_size_raw}"))?;

    let orientation = Orientation::from_code(keyed.get_i64(root, "orientation").unwrap_or(1))?;
    let (out_w, out_h) = orientation.output_size(raw_w, raw_h);
    validate_canvas(out_w, out_h)?;

    let flipped_h = keyed.get_bool(root, "flippedHorizontally").unwrap_or(false);
    let flipped_v = keyed.get_bool(root, "flippedVertically").unwrap_or(false);

    let icc_data = keyed
        .get_dict(root, "colorProfile")
        .and_then(|cp| keyed.get_bytes(cp, "SiColorProfileArchiveICCData"))
        .filter(|icc| icc.len() >= 20 && &icc[16..20] == b"RGB ");
    let color_map = color_transform(ColorModel::Rgb, icc_data, None, true)?;

    let mut tile_index = index_archive_tiles(&archive);
    drop(archive);

    let spec = Arc::new(CanvasSpec {
        raw_w,
        raw_h,
        out_w,
        out_h,
        tile_size,
        orientation,
        flipped_h,
        flipped_v,
        color_map,
    });

    let mut output = Document::new(out_w, out_h);

    if let Some(items) = keyed.get_array(root, "layers") {
        let mut ctx = TreeBuilder {
            keyed: &keyed,
            archive: &shared,
            spec: &spec,
            tile_index: &mut tile_index,
            output: &mut output,
            visited_groups: HashSet::new(),
        };
        ctx.collect_items(&items, None)?;
    }

    let bg_hidden = keyed.get_bool(root, "backgroundHidden").unwrap_or(false);
    if !bg_hidden {
        let raw_bg = parse_background_color(keyed.get_bytes(root, "backgroundColor"))?;
        let mut color = [0u8; 4];
        convert_to_rgba(&spec.color_map, &raw_bg, &mut color)?;

        output.push_layer(Layer {
            name: "Background".into(),
            parent: None,
            raster: Raster {
                kind: RasterKind::Solid {
                    width: out_w,
                    height: out_h,
                    color,
                },
            },
            visible: true,
            opacity: u8::MAX,
            blend_mode: BlendMode::Normal,
            clipped: false,
        });
    }

    Ok(output)
}

struct TreeBuilder<'a> {
    keyed: &'a KeyedArchive,
    archive: &'a Arc<Mutex<ZipArchiveReader>>,
    spec: &'a Arc<CanvasSpec>,
    tile_index: &'a mut HashMap<String, Vec<TileEntry>>,
    output: &'a mut Document,
    visited_groups: HashSet<*const Dict>,
}

impl KeyedArchive {
    fn mask_uuid<'a>(&'a self, dict: &'a Dict) -> Option<&'a str> {
        self.get_dict(dict, "mask")
            .filter(|mask| !self.get_bool(mask, "hidden").unwrap_or(false))
            .and_then(|mask| self.get_str(mask, "UUID"))
    }
}

impl<'a> TreeBuilder<'a> {
    fn collect_items(
        &mut self,
        items: &[&bplist::PlistValue],
        parent: Option<u32>,
    ) -> Result<(), String> {
        for item in items {
            let Some(dict) = item.as_dict() else {
                continue;
            };
            let class_name = self.keyed.class_name(dict).unwrap_or("");
            if class_name == "SilicaGroup" || dict.contains_key("children") {
                self.collect_group(dict, parent)?;
            } else {
                self.collect_layer(dict, parent)?;
            }
        }
        Ok(())
    }

    fn collect_group(&mut self, dict: &Dict, parent: Option<u32>) -> Result<(), String> {
        let ptr = std::ptr::from_ref(dict);
        if !self.visited_groups.insert(ptr) {
            return Err("cyclic Procreate group hierarchy".into());
        }
        let name = self
            .keyed
            .get_str(dict, "name")
            .unwrap_or("Group")
            .to_owned();
        let hidden = self
            .keyed
            .get_bool(dict, "isHidden")
            .or_else(|| self.keyed.get_bool(dict, "hidden"))
            .unwrap_or(false);
        let opacity = self
            .keyed
            .get_f64(dict, "opacity")
            .map(|v| unit_float_to_u8(v as f32))
            .unwrap_or(u8::MAX);
        if self.keyed.mask_uuid(dict).is_some() {
            return Err(format!(
                "Unsupported Procreate group mask on {name:?}. Merge the masked group before importing."
            ));
        }
        let id = self.output.push_group(Group {
            blend_mode: self.blend_mode(dict, BlendMode::PassThrough)?,
            clipped: self.keyed.get_bool(dict, "clipped").unwrap_or(false),
            name,
            parent,
            visible: !hidden,
            opacity,
        });

        let res = if let Some(children) = self.keyed.get_array(dict, "children") {
            self.collect_items(&children, Some(id))
        } else {
            Ok(())
        };
        self.visited_groups.remove(&ptr);
        res
    }

    fn blend_mode(&self, dict: &Dict, default: BlendMode) -> Result<BlendMode, String> {
        self.keyed
            .get_i64(dict, "extendedBlend")
            .or_else(|| self.keyed.get_i64(dict, "blend"))
            .map_or(Ok(default), parse_procreate_blend_mode)
    }

    fn collect_layer(&mut self, dict: &Dict, parent: Option<u32>) -> Result<(), String> {
        let name = self
            .keyed
            .get_str(dict, "name")
            .unwrap_or("Layer")
            .to_owned();
        let visible = !self
            .keyed
            .get_bool(dict, "hidden")
            .or_else(|| self.keyed.get_bool(dict, "isHidden"))
            .unwrap_or(false);
        let opacity = self
            .keyed
            .get_f64(dict, "opacity")
            .map(|v| unit_float_to_u8(v as f32))
            .unwrap_or(u8::MAX);
        let blend_mode = self.blend_mode(dict, BlendMode::Normal)?;
        let clipped = self.keyed.get_bool(dict, "clipped").unwrap_or(false);

        let tiles = self
            .keyed
            .get_str(dict, "UUID")
            .and_then(|uuid| self.tile_index.remove(uuid))
            .unwrap_or_default();

        let mask_tiles = self
            .keyed
            .mask_uuid(dict)
            .map(|uuid| self.tile_index.remove(uuid).unwrap_or_default());

        self.output.push_layer(Layer {
            name,
            parent,
            raster: Raster {
                kind: RasterKind::Tiled {
                    archive: self.archive.clone(),
                    spec: self.spec.clone(),
                    tiles,
                    mask_tiles,
                },
            },
            visible,
            opacity,
            blend_mode,
            clipped,
        });

        Ok(())
    }
}

fn parse_size_string(s: &str) -> Result<(u32, u32), String> {
    let trimmed = s
        .trim()
        .strip_prefix('{')
        .and_then(|v| v.strip_suffix('}'))
        .ok_or_else(|| format!("invalid Procreate size string {s:?}"))?;
    let (w_str, h_str) = trimmed
        .split_once(',')
        .ok_or_else(|| format!("invalid Procreate size string {s:?}"))?;
    let parse_dim = |raw: &str| -> Result<u32, String> {
        let f: f64 = raw
            .trim()
            .parse()
            .map_err(|_| format!("invalid Procreate canvas dimension {raw:?}"))?;
        if !f.is_finite() || f < 1.0 || f > f64::from(u32::MAX) {
            return Err(format!("invalid Procreate canvas dimension {f}"));
        }
        Ok(f.round() as u32)
    };
    Ok((parse_dim(w_str)?, parse_dim(h_str)?))
}

fn parse_background_color(bytes: Option<&[u8]>) -> Result<[u8; 4], String> {
    let Some(bytes) = bytes else {
        return Ok([u8::MAX; 4]);
    };
    if bytes.len() != 16 {
        return Err(format!(
            "invalid Procreate backgroundColor byte length {} (expected 16)",
            bytes.len()
        ));
    }
    let ch = |i: usize| -> u8 {
        let f = f32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap());
        unit_float_to_u8(f)
    };
    Ok([ch(0), ch(1), ch(2), ch(3)])
}

fn parse_procreate_blend_mode(code: i64) -> Result<BlendMode, String> {
    use BlendMode::*;
    Ok(match code {
        0 => Normal,
        1 => Multiply,
        2 => Screen,
        3 => Add,
        4 => Lighten,
        5 => Exclusion,
        6 => Difference,
        7 => Subtract,
        8 => LinearBurn,
        9 => ColorDodge,
        10 => ColorBurn,
        11 => Overlay,
        12 => HardLight,
        13 => Color,
        14 => Luminosity,
        15 => Hue,
        16 => Saturation,
        17 => SoftLight,
        19 => Darken,
        20 => HardMix,
        21 => VividLight,
        22 => LinearLight,
        23 => PinLight,
        24 => LighterColor,
        25 => DarkerColor,
        26 => Divide,
        _ => return Err(format!("unsupported Procreate blend mode {code}")),
    })
}

fn index_archive_tiles(archive: &ZipArchiveReader) -> HashMap<String, Vec<TileEntry>> {
    let mut map: HashMap<String, Vec<TileEntry>> = HashMap::new();
    for name in archive.file_names() {
        let Ok(name) = name else {
            continue;
        };
        let normalized = name.trim_start_matches("./").trim_start_matches('/');
        let Some((uuid, filename)) = normalized.split_once('/') else {
            continue;
        };
        if uuid.is_empty() || filename.contains('/') {
            continue;
        }
        let (stem, codec) = if let Some(stem) = filename.strip_suffix(".lz4") {
            (stem, TileCodec::Lz4)
        } else if let Some(stem) = filename.strip_suffix(".chunk") {
            (stem, TileCodec::Chunk)
        } else {
            continue;
        };
        let Some((col_str, row_str)) = stem.split_once('~') else {
            continue;
        };
        let (Ok(col), Ok(row)) = (col_str.parse::<u32>(), row_str.parse::<u32>()) else {
            continue;
        };
        map.entry(uuid.to_owned()).or_default().push(TileEntry {
            archive_name: name.into_owned(),
            col,
            row,
            codec,
        });
    }
    map
}

fn decompress_tile(
    compressed: &[u8],
    codec: TileCodec,
    expected_len: usize,
    max_len: usize,
    raw_fallback_lens: &[usize],
) -> Result<Vec<u8>, String> {
    let try_lz4 = || -> Result<Vec<u8>, String> {
        let attempt = |limit: usize| -> Result<Vec<u8>, String> {
            let mut out = try_vec_zeroed(limit)?;
            let written = lz4_flex::block::decompress_into(compressed, &mut out)
                .map_err(|e| format!("LZ4 tile decompression failed: {e}"))?;
            out.truncate(written);
            Ok(out)
        };
        attempt(expected_len).or_else(|err| {
            if max_len > expected_len {
                attempt(max_len)
            } else {
                Err(err)
            }
        })
    };
    let try_lzo = || lzo::decompress(compressed, max_len);

    let decoded = match codec {
        TileCodec::Lz4 => try_lz4().or_else(|_| try_lzo()),
        TileCodec::Chunk => try_lzo().or_else(|_| try_lz4()),
    };
    decoded.or_else(|err| {
        if raw_fallback_lens.contains(&compressed.len()) {
            Ok(compressed.to_vec())
        } else {
            Err(err)
        }
    })
}

fn decode_tiled_layer(
    archive: &Arc<Mutex<ZipArchiveReader>>,
    spec: &CanvasSpec,
    tiles: &[TileEntry],
    mask_tiles: Option<&[TileEntry]>,
) -> Result<LayerPixels, String> {
    if tiles.is_empty() || mask_tiles.is_some_and(<[TileEntry]>::is_empty) {
        return Ok(empty_pixels());
    }

    let raw_w = spec.raw_w as usize;
    let raw_h = spec.raw_h as usize;
    let tile_size = spec.tile_size as usize;
    let pixel_count = raw_w
        .checked_mul(raw_h)
        .ok_or("Procreate canvas dimensions overflow")?;
    let rgba_len = pixel_count
        .checked_mul(4)
        .ok_or("Procreate RGBA buffer size overflow")?;
    let mut raw_rgba = try_vec_zeroed(rgba_len)?;

    let full_rgba_bytes = tile_size
        .checked_mul(tile_size)
        .and_then(|n| n.checked_mul(4))
        .ok_or("Procreate tile byte size overflow")?;

    let mut guard = archive.lock().expect("Procreate archive lock poisoned");
    for tile in tiles {
        let Some((x_start, y_gl_start, tw, th)) =
            tile_bounds(tile.col, tile.row, raw_w, raw_h, tile_size)
        else {
            continue;
        };
        let compressed = read_zip_entry(&mut guard, &tile.archive_name)?;
        let expected_rgba = tw * th * 4;
        let decoded = decompress_tile(
            &compressed,
            tile.codec,
            expected_rgba,
            full_rgba_bytes.max(expected_rgba),
            &[expected_rgba, full_rgba_bytes],
        )?;
        let src_stride = if decoded.len() == expected_rgba {
            tw * 4
        } else if decoded.len() == full_rgba_bytes {
            tile_size * 4
        } else {
            return Err(format!(
                "Procreate tile {} size mismatch: got {}, expected {expected_rgba}",
                tile.archive_name,
                decoded.len()
            ));
        };
        // Procreate tiles and rows within each tile are stored bottom-to-top.
        for ty in 0..th {
            let canvas_y = raw_h - 1 - (y_gl_start + ty);
            let dst_off = (canvas_y * raw_w + x_start) * 4;
            let src_off = ty * src_stride;
            raw_rgba[dst_off..dst_off + tw * 4]
                .copy_from_slice(&decoded[src_off..src_off + tw * 4]);
        }
    }

    // Procreate layer chunks store premultiplied RGBA; convert to straight alpha
    // before applying masks or non-linear ICC color transforms.
    unpremultiply_rgba_in_place(&mut raw_rgba);

    if let Some(mask_entries) = mask_tiles {
        let mut mask_alpha = try_vec_zeroed(pixel_count)?;
        let full_gray_bytes = tile_size * tile_size;
        for tile in mask_entries {
            let Some((x_start, y_gl_start, tw, th)) =
                tile_bounds(tile.col, tile.row, raw_w, raw_h, tile_size)
            else {
                continue;
            };
            let compressed = read_zip_entry(&mut guard, &tile.archive_name)?;
            let expected_rgba = tw * th * 4;
            let expected_gray = tw * th;
            let decoded = decompress_tile(
                &compressed,
                tile.codec,
                expected_rgba,
                full_rgba_bytes.max(expected_rgba),
                &[
                    expected_rgba,
                    full_rgba_bytes,
                    expected_gray,
                    full_gray_bytes,
                ],
            )?;
            let (is_rgba, src_pixel_stride) = if decoded.len() == expected_rgba {
                (true, tw)
            } else if decoded.len() == full_rgba_bytes {
                (true, tile_size)
            } else if decoded.len() == expected_gray {
                (false, tw)
            } else if decoded.len() == full_gray_bytes {
                (false, tile_size)
            } else {
                return Err(format!(
                    "Procreate mask tile {} size mismatch: got {}",
                    tile.archive_name,
                    decoded.len()
                ));
            };
            for ty in 0..th {
                let canvas_y = raw_h - 1 - (y_gl_start + ty);
                let dst_row = canvas_y * raw_w + x_start;
                if is_rgba {
                    let src_row = ty * src_pixel_stride * 4;
                    for tx in 0..tw {
                        let px = &decoded[src_row + tx * 4..src_row + tx * 4 + 4];
                        mask_alpha[dst_row + tx] = px[0].min(px[3]);
                    }
                } else {
                    let src_row = ty * src_pixel_stride;
                    mask_alpha[dst_row..dst_row + tw]
                        .copy_from_slice(&decoded[src_row..src_row + tw]);
                }
            }
        }
        apply_mask_alpha(&mut raw_rgba, &mask_alpha);
    }
    drop(guard);

    let colored = convert_rgba_owned(&spec.color_map, raw_rgba)?;

    let oriented = apply_orientation_and_flips(
        colored,
        raw_w,
        raw_h,
        spec.orientation,
        spec.flipped_h,
        spec.flipped_v,
    )?;

    pack_canvas_rgba_owned(
        spec.out_w, spec.out_h, 0, 0, spec.out_w, spec.out_h, oriented,
    )
}

fn tile_bounds(
    col: u32,
    row: u32,
    raw_w: usize,
    raw_h: usize,
    tile_size: usize,
) -> Option<(usize, usize, usize, usize)> {
    let x_start = (col as usize).checked_mul(tile_size)?;
    let y_gl_start = (row as usize).checked_mul(tile_size)?;
    if x_start >= raw_w || y_gl_start >= raw_h {
        return None;
    }
    let tw = (raw_w - x_start).min(tile_size);
    let th = (raw_h - y_gl_start).min(tile_size);
    Some((x_start, y_gl_start, tw, th))
}

fn apply_orientation_and_flips(
    src: Vec<u8>,
    raw_w: usize,
    raw_h: usize,
    orientation: Orientation,
    flipped_h: bool,
    flipped_v: bool,
) -> Result<Vec<u8>, String> {
    if orientation == Orientation::Rot0 && !flipped_h && !flipped_v {
        return Ok(src);
    }
    let (out_w, out_h) = match orientation {
        Orientation::Rot0 | Orientation::Rot180 => (raw_w, raw_h),
        Orientation::Rot90Ccw | Orientation::Rot90Cw => (raw_h, raw_w),
    };
    let mut dst = try_vec_zeroed(out_w * out_h * 4)?;
    for sy in 0..raw_h {
        let src_row = sy * raw_w * 4;
        for sx in 0..raw_w {
            let (mut dx, mut dy) = match orientation {
                Orientation::Rot0 => (sx, sy),
                Orientation::Rot180 => (raw_w - 1 - sx, raw_h - 1 - sy),
                Orientation::Rot90Ccw => (sy, raw_w - 1 - sx),
                Orientation::Rot90Cw => (raw_h - 1 - sy, sx),
            };
            if flipped_h {
                dx = out_w - 1 - dx;
            }
            if flipped_v {
                dy = out_h - 1 - dy;
            }
            let s_off = src_row + sx * 4;
            let d_off = (dy * out_w + dx) * 4;
            dst[d_off..d_off + 4].copy_from_slice(&src[s_off..s_off + 4]);
        }
    }
    Ok(dst)
}

#[cfg(test)]
mod tests {
    use super::bplist::test_support::encode_bplist;
    use super::bplist::{Dict, PlistValue};
    use super::*;
    use ika_compositing::layers::LayerLayout;
    use std::io::{Cursor, Write};
    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    struct ArchiveBuilder {
        objects: Vec<PlistValue>,
    }

    impl ArchiveBuilder {
        fn new() -> Self {
            Self {
                objects: vec![PlistValue::String("$null".into())],
            }
        }

        fn push(&mut self, val: PlistValue) -> PlistValue {
            let idx = self.objects.len() as u64;
            self.objects.push(val);
            PlistValue::Uid(idx)
        }

        fn push_class(&mut self, name: &str) -> PlistValue {
            let mut d = Dict::new();
            d.insert("$classname".into(), PlistValue::String(name.into()));
            self.push(PlistValue::Dict(d))
        }

        fn push_nsarray(&mut self, items: Vec<PlistValue>) -> PlistValue {
            let mut d = Dict::new();
            d.insert("NS.objects".into(), PlistValue::Array(items));
            self.push(PlistValue::Dict(d))
        }

        fn finish(self, root_uid: PlistValue) -> Vec<u8> {
            let mut top = Dict::new();
            top.insert("root".into(), root_uid);
            let mut outer = Dict::new();
            outer.insert("$top".into(), PlistValue::Dict(top));
            outer.insert("$objects".into(), PlistValue::Array(self.objects));
            encode_bplist(&PlistValue::Dict(outer))
        }
    }

    fn build_zip(doc_archive: &[u8], entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut cursor);
            let opts = SimpleFileOptions::default();
            zip.start_file("Document.archive", opts).unwrap();
            zip.write_all(doc_archive).unwrap();
            for (name, data) in entries {
                zip.start_file(*name, opts).unwrap();
                zip.write_all(data).unwrap();
            }
            zip.finish().unwrap();
        }
        cursor.into_inner()
    }

    fn lzo_literals(raw: &[u8]) -> Vec<u8> {
        assert!(raw.len() >= 4 && raw.len() <= 238);
        let mut out = Vec::with_capacity(raw.len() + 4);
        out.push((17 + raw.len()) as u8);
        out.extend_from_slice(raw);
        out.extend_from_slice(&[0x11, 0x00, 0x00]);
        out
    }

    fn rgba_pixels(pixels: &LayerPixels) -> (u32, u32, &[u8]) {
        match pixels.layout {
            LayerLayout::Rgba { region, .. } => {
                (region.size[0], region.size[1], pixels.bytes.as_slice())
            }
            LayerLayout::Tiles => panic!("expected Rgba layout"),
        }
    }

    fn make_layer(
        b: &mut ArchiveBuilder,
        name: &str,
        uuid: &str,
        blend: Option<i64>,
        ext_blend: Option<i64>,
        opacity: f64,
        hidden: bool,
        clipped: bool,
        mask: Option<PlistValue>,
    ) -> PlistValue {
        let cls = b.push_class("SilicaLayer");
        let name_uid = b.push(PlistValue::String(name.into()));
        let uuid_uid = b.push(PlistValue::String(uuid.into()));
        let mut d = Dict::new();
        d.insert("$class".into(), cls);
        d.insert("name".into(), name_uid);
        d.insert("UUID".into(), uuid_uid);
        if let Some(code) = blend {
            d.insert("blend".into(), PlistValue::Int(code));
        }
        if let Some(code) = ext_blend {
            d.insert("extendedBlend".into(), PlistValue::Int(code));
        }
        d.insert("opacity".into(), PlistValue::Real(opacity));
        d.insert("hidden".into(), PlistValue::Bool(hidden));
        d.insert("clipped".into(), PlistValue::Bool(clipped));
        if let Some(m) = mask {
            d.insert("mask".into(), m);
        }
        b.push(PlistValue::Dict(d))
    }

    #[test]
    fn decodes_lz4_and_lzo_tiles_unpremultiplies_and_applies_masks_and_bg() {
        let mut b = ArchiveBuilder::new();

        // Active RGBA mask (premultiplied white at ~50% alpha: [128, 128, 128, 128] on left, black on right)
        let active_mask = make_layer(
            &mut b, "Mask", "MASK-1", None, None, 1.0, false, false, None,
        );
        // Hidden mask (should be ignored even with empty tiles!)
        let hidden_mask = make_layer(
            &mut b,
            "HiddenMask",
            "MASK-2",
            None,
            None,
            1.0,
            true,
            false,
            None,
        );

        let l1 = make_layer(
            &mut b,
            "PaintLZ4",
            "UUID-1",
            Some(0),
            Some(19), // Darken via extendedBlend overriding blend=0
            0.5,
            false,
            true,
            Some(active_mask),
        );
        let l2 = make_layer(
            &mut b,
            "LegacyLZO",
            "UUID-2",
            Some(1), // Multiply via legacy blend fallback
            None,
            1.0,
            false,
            false,
            Some(hidden_mask),
        );

        let grp_cls = b.push_class("SilicaGroup");
        let grp_name = b.push(PlistValue::String("GroupA".into()));
        let grp_children = b.push_nsarray(vec![l1]);
        let mut grp = Dict::new();
        grp.insert("$class".into(), grp_cls);
        grp.insert("name".into(), grp_name);
        grp.insert("isHidden".into(), PlistValue::Bool(true));
        grp.insert("opacity".into(), PlistValue::Real(0.75));
        grp.insert("children".into(), grp_children);
        let grp_uid = b.push(PlistValue::Dict(grp));

        let layers_arr = b.push_nsarray(vec![grp_uid, l2]);

        // Non-RGB CMYK ICC profile header should be ignored safely.
        let mut fake_cmyk_icc = vec![0u8; 32];
        fake_cmyk_icc[16..20].copy_from_slice(b"CMYK");
        let icc_uid = b.push(PlistValue::Data(fake_cmyk_icc));
        let mut cp = Dict::new();
        cp.insert("SiColorProfileArchiveICCData".into(), icc_uid);
        let cp_uid = b.push(PlistValue::Dict(cp));

        let mut bg_bytes = Vec::new();
        for f in [0.25f32, 0.5, 1.0, 1.0] {
            bg_bytes.extend_from_slice(&f.to_le_bytes());
        }
        let bg_uid = b.push(PlistValue::Data(bg_bytes));
        let size_uid = b.push(PlistValue::String("{2, 2}".into()));

        let mut root = Dict::new();
        root.insert("size".into(), size_uid);
        root.insert("tileSize".into(), PlistValue::Int(2));
        root.insert("orientation".into(), PlistValue::Int(1));
        root.insert("layers".into(), layers_arr);
        root.insert("backgroundHidden".into(), PlistValue::Bool(false));
        root.insert("backgroundColor".into(), bg_uid);
        root.insert("colorProfile".into(), cp_uid);
        let root_uid = b.push(PlistValue::Dict(root));
        let doc_archive = b.finish(root_uid);

        // 2x2 premultiplied RGBA tile (stored bottom-to-top!):
        // ty=0 (canvas y=1): (0,1)=premul red@50% [128,0,0,128], (1,1)=transparent [0,0,0,0]
        // ty=1 (canvas y=0): (0,0)=opaque green [0,200,0,255],   (1,0)=opaque blue [0,0,255,255]
        let tile1_raw: Vec<u8> = vec![128, 0, 0, 128, 0, 0, 0, 0, 0, 200, 0, 255, 0, 0, 255, 255];
        let tile1_lz4 = lz4_flex::block::compress(&tile1_raw);

        // Mask tile for UUID-1 (premultiplied RGBA, bottom-to-top):
        // ty=0 (canvas y=1): (0,1)=white [255,255,255,255], (1,1)=black [0,0,0,255]
        // ty=1 (canvas y=0): (0,0)=premul 50% [128,128,128,128], (1,0)=black [0,0,0,255]
        let mask1_raw: Vec<u8> = vec![
            255, 255, 255, 255, 0, 0, 0, 255, 128, 128, 128, 128, 0, 0, 0, 255,
        ];
        let mask1_lz4 = lz4_flex::block::compress(&mask1_raw);

        // Legacy LZO1X .chunk tile for UUID-2 (bottom-to-top):
        let tile2_raw: Vec<u8> = vec![
            10, 20, 30, 255, 40, 50, 60, 255, 70, 80, 90, 255, 100, 110, 120, 255,
        ];
        let tile2_lzo = lzo_literals(&tile2_raw);

        let zip_bytes = build_zip(
            &doc_archive,
            &[
                ("UUID-1/0~0.lz4", &tile1_lz4),
                ("MASK-1/0~0.lz4", &mask1_lz4),
                ("UUID-2/0~0.chunk", &tile2_lzo),
            ],
        );

        let doc = parse_reader(Box::new(Cursor::new(zip_bytes))).expect("parse procreate");
        assert_eq!((doc.width, doc.height), (2, 2));
        assert_eq!(doc.groups.len(), 1);
        assert_eq!(doc.groups[0].name, "GroupA");
        assert!(!doc.groups[0].visible);
        assert_eq!(doc.groups[0].opacity, 191);
        assert_eq!(
            doc.nodes,
            vec![
                Node::Group(0),
                Node::Layer(0),
                Node::Layer(1),
                Node::Layer(2)
            ]
        );

        // Layer 0 (PaintLZ4 inside GroupA)
        let layer0 = &doc.layers[0];
        assert_eq!(layer0.parent, Some(0));
        assert_eq!(layer0.blend_mode, BlendMode::Darken);
        assert_eq!(layer0.opacity, 128);
        assert!(layer0.clipped);
        let px0 = layer0.raster.decode().unwrap();
        let (w0, h0, bytes0) = rgba_pixels(&px0);
        assert_eq!((w0, h0), (2, 2));
        // (0,0): opaque green masked by premul [128,128,128,128] -> mask=128 (NOT 64!) -> [0,200,0,128]
        assert_eq!(&bytes0[0..4], &[0, 200, 0, 128]);
        // (1,0): opaque blue masked by black -> alpha 0
        assert_eq!(&bytes0[4..8], &[0, 0, 255, 0]);
        // (0,1): premul [128,0,0,128] unpremultiplied -> [255,0,0,128], masked by white -> [255,0,0,128]
        assert_eq!(&bytes0[8..12], &[255, 0, 0, 128]);
        // (1,1): transparent -> [0,0,0,0]
        assert_eq!(&bytes0[12..16], &[0, 0, 0, 0]);

        // Layer 1 (LegacyLZO with hidden mask ignored)
        let layer1 = &doc.layers[1];
        assert_eq!(layer1.blend_mode, BlendMode::Multiply);
        let px1 = layer1.raster.decode().unwrap();
        let (_, _, bytes1) = rgba_pixels(&px1);
        assert_eq!(&bytes1[0..4], &[70, 80, 90, 255]); // canvas (0,0) = ty=1
        assert_eq!(&bytes1[8..12], &[10, 20, 30, 255]); // canvas (0,1) = ty=0

        // Layer 2 (Background)
        let bg = &doc.layers[2];
        assert_eq!(bg.name, "Background");
        let bg_px = bg.raster.decode().unwrap();
        let (_, _, bg_data) = rgba_pixels(&bg_px);
        assert_eq!(&bg_data[0..4], &[64, 128, 255, 255]);
    }

    #[test]
    fn orientations_flips_and_clipped_edge_tiles() {
        // Raw 3x2 canvas with tileSize = 2:
        // col=0, row=0 -> (x=0..2, y_gl=0..2 -> canvas y=1,0) clipped to 2x2
        // col=1, row=0 -> (x=2..3, y_gl=0..2 -> canvas y=1,0) clipped to 1x2
        // Distinct pixels at each raw canvas coordinate (sx, sy):
        // (0,0)=[1,0,0,255]  (1,0)=[2,0,0,255]  (2,0)=[3,0,0,255]
        // (0,1)=[4,0,0,255]  (1,1)=[5,0,0,255]  (2,1)=[6,0,0,255]
        let t00 = lz4_flex::block::compress(&[
            4, 0, 0, 255, 5, 0, 0, 255, // ty=0 -> sy=1
            1, 0, 0, 255, 2, 0, 0, 255, // ty=1 -> sy=0
        ]);
        let t10 = lz4_flex::block::compress(&[
            6, 0, 0, 255, // ty=0 -> sy=1
            3, 0, 0, 255, // ty=1 -> sy=0
        ]);

        let run_case = |orientation: i64, flip_h: bool, flip_v: bool| -> (u32, u32, Vec<u8>) {
            let mut b = ArchiveBuilder::new();
            let l = make_layer(&mut b, "L", "U", Some(0), None, 1.0, false, false, None);
            let arr = b.push_nsarray(vec![l]);
            let size_uid = b.push(PlistValue::String("{3, 2}".into()));
            let mut root = Dict::new();
            root.insert("size".into(), size_uid);
            root.insert("tileSize".into(), PlistValue::Int(2));
            root.insert("orientation".into(), PlistValue::Int(orientation));
            root.insert("flippedHorizontally".into(), PlistValue::Bool(flip_h));
            root.insert("flippedVertically".into(), PlistValue::Bool(flip_v));
            root.insert("layers".into(), arr);
            root.insert("backgroundHidden".into(), PlistValue::Bool(true));
            let root_uid = b.push(PlistValue::Dict(root));
            let zip_bytes = build_zip(
                &b.finish(root_uid),
                &[("U/0~0.lz4", &t00), ("U/1~0.lz4", &t10)],
            );
            let doc = parse_reader(Box::new(Cursor::new(zip_bytes))).unwrap();
            assert_eq!(doc.layers.len(), 1);
            let px = doc.layers[0].raster.decode().unwrap();
            let (w, h, bytes) = rgba_pixels(&px);
            let reds: Vec<u8> = bytes.chunks_exact(4).map(|p| p[0]).collect();
            (w, h, reds)
        };

        // Orientation 1 (0 deg): [1,2,3 / 4,5,6]
        assert_eq!(run_case(1, false, false), (3, 2, vec![1, 2, 3, 4, 5, 6]));
        // Orientation 2 (180 deg): [6,5,4 / 3,2,1]
        assert_eq!(run_case(2, false, false), (3, 2, vec![6, 5, 4, 3, 2, 1]));
        // Orientation 3 (90 CCW -> 2x3): [3,6 / 2,5 / 1,4]
        assert_eq!(run_case(3, false, false), (2, 3, vec![3, 6, 2, 5, 1, 4]));
        // Orientation 4 (90 CW -> 2x3): [4,1 / 5,2 / 6,3]
        assert_eq!(run_case(4, false, false), (2, 3, vec![4, 1, 5, 2, 6, 3]));
        // Orientation 3 + flipH -> [6,3 / 5,2 / 4,1]
        assert_eq!(run_case(3, true, false), (2, 3, vec![6, 3, 5, 2, 4, 1]));
        // Orientation 4 + flipV -> [6,3 / 5,2 / 4,1]
        assert_eq!(run_case(4, false, true), (2, 3, vec![6, 3, 5, 2, 4, 1]));
    }

    #[test]
    fn blend_modes_and_cyclic_groups() {
        for code in (0..=17).chain(19..=26) {
            assert!(
                parse_procreate_blend_mode(code).is_ok(),
                "expected valid blend code {code}"
            );
        }
        assert!(parse_procreate_blend_mode(18).is_err());
        assert!(parse_procreate_blend_mode(27).is_err());

        // Cyclic group: group at UID 2 has children containing UID 2
        let mut b = ArchiveBuilder::new();
        let grp_cls = b.push_class("SilicaGroup"); // UID 1
        let mut grp = Dict::new();
        grp.insert("$class".into(), grp_cls);
        grp.insert("name".into(), PlistValue::String("Loop".into()));
        grp.insert(
            "children".into(),
            PlistValue::Array(vec![PlistValue::Uid(2)]),
        );
        let grp_uid = b.push(PlistValue::Dict(grp)); // UID 2
        let arr = b.push_nsarray(vec![grp_uid]);
        let size_uid = b.push(PlistValue::String("{4, 4}".into()));
        let mut root = Dict::new();
        root.insert("size".into(), size_uid);
        root.insert("layers".into(), arr);
        let root_uid = b.push(PlistValue::Dict(root));
        let zip_bytes = build_zip(&b.finish(root_uid), &[]);
        let err = parse_reader(Box::new(Cursor::new(zip_bytes)))
            .err()
            .unwrap();
        assert!(err.contains("cyclic"), "unexpected error: {err}");
    }
}
