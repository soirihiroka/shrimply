use half::f16;
use ika_compositing::layers::{LayerPixels, RgbaTiles, TILE_EDGE, validate_canvas};
use panko::IVec2;
use shrimply_asset::ReadSeek;
use shrimply_layered_image_common::color::{
    ColorMap, ColorModel, apply_mask_alpha, color_transform, convert_to_rgba, srgb_u8_from_f16,
    srgb_u8_from_f32, srgb_u8_from_u8, srgb_u8_from_u16, srgb_u8_from_u32, unit_float_to_u8,
};
use shrimply_layered_image_common::io::BytesReader;
use shrimply_layered_image_common::io::{gzip_decompress, zlib_decompress_exact};
use shrimply_layered_image_common::pixels::{empty_pixels, try_vec_zeroed};
pub use shrimply_layered_image_common::{BlendMode, Group, Node};
use std::collections::HashMap;
use std::io::{BufReader, Cursor, Read, SeekFrom};
use std::sync::{Arc, Mutex};

const MAX_GZIP_XCF_BYTES: u64 = 512 * 1024 * 1024;
const MAX_STRING_BYTES: u32 = 16 * 1024 * 1024;
const MAX_PARASITES_BYTES: u32 = 64 * 1024 * 1024;
const MAX_COLORMAP_ENTRIES: u32 = 65_536;
const MAX_ITEM_PATH_BYTES: u32 = 4096;

const PROP_END: u32 = 0;
const PROP_COLORMAP: u32 = 1;
const PROP_OPACITY: u32 = 6;
const PROP_MODE: u32 = 7;
const PROP_VISIBLE: u32 = 8;
const PROP_APPLY_MASK: u32 = 11;
const PROP_OFFSETS: u32 = 15;
const PROP_COMPRESSION: u32 = 17;
const PROP_PARASITES: u32 = 21;
const PROP_GROUP_ITEM: u32 = 29;
const PROP_ITEM_PATH: u32 = 30;
const PROP_FLOAT_OPACITY: u32 = 33;

pub type Document = shrimply_layered_image_common::Document<Raster>;
pub type Layer = shrimply_layered_image_common::Layer<Raster>;

pub struct Raster {
    reader: Arc<Mutex<Box<dyn ReadSeek>>>,
    ptr64: bool,
    compression: Compression,
    precision: Precision,
    kind: LayerKind,
    color_map: ColorMap,
    colormap: Arc<[u8]>,
    width: u32,
    height: u32,
    offset_x: i32,
    offset_y: i32,
    hierarchy_ptr: u64,
    mask_ptr: Option<u64>,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum BaseType {
    Rgb,
    Gray,
    Indexed,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Compression {
    None,
    Rle,
    Zlib,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Depth {
    U8,
    U16,
    U32,
    F16,
    F32,
    F64,
}

#[derive(Clone, Copy, Eq, PartialEq)]
struct Precision {
    depth: Depth,
    linear: bool,
}

impl Precision {
    fn bytes_per_channel(self) -> usize {
        match self.depth {
            Depth::U8 => 1,
            Depth::U16 | Depth::F16 => 2,
            Depth::U32 | Depth::F32 => 4,
            Depth::F64 => 8,
        }
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum LayerKind {
    Rgb,
    Rgba,
    Gray,
    GrayA,
    Indexed,
    IndexedA,
}

impl LayerKind {
    fn from_raw(raw: u32) -> Result<Self, String> {
        match raw {
            0 => Ok(Self::Rgb),
            1 => Ok(Self::Rgba),
            2 => Ok(Self::Gray),
            3 => Ok(Self::GrayA),
            4 => Ok(Self::Indexed),
            5 => Ok(Self::IndexedA),
            _ => Err(format!("unsupported XCF layer type {raw}")),
        }
    }

    fn channels(self) -> usize {
        match self {
            Self::Rgb => 3,
            Self::Rgba => 4,
            Self::Gray | Self::Indexed => 1,
            Self::GrayA | Self::IndexedA => 2,
        }
    }

    fn has_alpha(self) -> bool {
        matches!(self, Self::Rgba | Self::GrayA | Self::IndexedA)
    }

    fn color_model(self) -> ColorModel {
        match self {
            Self::Gray | Self::GrayA => ColorModel::Gray,
            Self::Rgb | Self::Rgba | Self::Indexed | Self::IndexedA => ColorModel::Rgb,
        }
    }
}

pub fn parse(bytes: &[u8]) -> Result<Document, String> {
    parse_reader(Box::new(Cursor::new(bytes.to_owned())))
}

pub fn parse_reader(mut reader: Box<dyn ReadSeek>) -> Result<Document, String> {
    let mut magic2 = [0u8; 2];
    reader
        .seek(SeekFrom::Start(0))
        .map_err(|error| format!("could not seek XCF stream: {error}"))?;
    reader
        .read_exact(&mut magic2)
        .map_err(|error| format!("truncated XCF header: {error}"))?;
    reader
        .seek(SeekFrom::Start(0))
        .map_err(|error| format!("could not rewind XCF stream: {error}"))?;
    let mut retained_bytes = 0;
    if magic2 == [0x1F, 0x8B] {
        let out = gzip_decompress(reader, MAX_GZIP_XCF_BYTES as usize)?;
        retained_bytes = out.capacity();
        reader = Box::new(Cursor::new(out));
    }

    let shared = Arc::new(Mutex::new(reader));
    let mut guard = shared.lock().expect("XCF reader lock poisoned");
    let mut stream = StreamReader(guard.as_mut());

    let magic = stream.read_array::<9>()?;
    if &magic != b"gimp xcf " {
        return Err("not a GIMP XCF file".into());
    }
    let version = parse_version(stream.read_array::<5>()?)?;
    let ptr64 = version >= 11;
    let width = stream.read_u32_be()?;
    let height = stream.read_u32_be()?;
    validate_canvas(width, height)?;
    let base_type = match stream.read_u32_be()? {
        0 => BaseType::Rgb,
        1 => BaseType::Gray,
        2 => BaseType::Indexed,
        raw => return Err(format!("unsupported XCF base type {raw}")),
    };
    let precision = if version >= 4 {
        parse_precision(version, stream.read_u32_be()?)?
    } else {
        Precision {
            depth: Depth::U8,
            linear: false,
        }
    };
    if base_type == BaseType::Indexed && precision.depth != Depth::U8 {
        return Err("unsupported high-bit-depth indexed XCF image".into());
    }

    let mut colormap: Vec<u8> = Vec::new();
    let mut compression = Compression::None;
    let mut icc_profile: Option<Vec<u8>> = None;
    loop {
        let prop_type = stream.read_u32_be()?;
        let prop_size = stream.read_u32_be()?;
        match prop_type {
            PROP_END => break,
            PROP_COLORMAP => {
                if prop_size < 4 {
                    return Err("truncated XCF PROP_COLORMAP".into());
                }
                let count = stream.read_u32_be()?;
                if count > MAX_COLORMAP_ENTRIES {
                    return Err(format!("XCF colormap too large ({count} entries)"));
                }
                let rgb_bytes = (count as usize) * 3;
                colormap.clear();
                colormap
                    .try_reserve_exact(rgb_bytes)
                    .map_err(|error| error.to_string())?;
                colormap.resize(rgb_bytes, 0);
                stream.read_exact(&mut colormap)?;
                // GIMP v0 wrote prop_size = count + 4 instead of 3 * count + 4.
                let consumed = 4u64 + rgb_bytes as u64;
                if u64::from(prop_size) > consumed {
                    stream.skip(u64::from(prop_size) - consumed)?;
                }
            }
            PROP_COMPRESSION => {
                if prop_size < 1 {
                    return Err("truncated XCF PROP_COMPRESSION".into());
                }
                let code = stream.read_u8()?;
                compression = match code {
                    0 => Compression::None,
                    1 => Compression::Rle,
                    2 => Compression::Zlib,
                    _ => return Err(format!("unsupported XCF compression {code}")),
                };
                if prop_size > 1 {
                    stream.skip(u64::from(prop_size - 1))?;
                }
            }
            PROP_PARASITES => {
                if prop_size > MAX_PARASITES_BYTES {
                    return Err("XCF PROP_PARASITES block exceeds limit".into());
                }
                let mut payload = try_vec_zeroed(prop_size as usize)?;
                stream.read_exact(&mut payload)?;
                if let Some(profile) = extract_icc_parasite(&payload)? {
                    icc_profile = Some(profile);
                }
            }
            _ => stream.skip(u64::from(prop_size))?,
        }
    }

    let mut layer_ptrs = Vec::new();
    loop {
        let ptr = stream.read_ptr(ptr64)?;
        if ptr == 0 {
            break;
        }
        layer_ptrs.push(ptr);
    }

    let colormap: Arc<[u8]> = colormap.into();
    let mut cached_rgb_map: Option<ColorMap> = None;
    let mut cached_gray_map: Option<ColorMap> = None;
    let mut output = Document::new(width, height);
    output.retained_bytes = retained_bytes + colormap.len();
    let mut group_paths: HashMap<Vec<u32>, u32> = HashMap::new();
    let mut top_level_index = 0u32;

    for ptr in layer_ptrs {
        stream.seek(ptr)?;
        let layer_w = stream.read_u32_be()?;
        let layer_h = stream.read_u32_be()?;
        let kind = LayerKind::from_raw(stream.read_u32_be()?)?;
        let name = stream.read_xcf_string()?;

        let mut opacity = u8::MAX;
        let mut float_opacity: Option<f32> = None;
        let mut visible = true;
        let mut apply_mask = true;
        let mut offset_x = 0i32;
        let mut offset_y = 0i32;
        let mut blend_mode_raw = 0u32;
        let mut is_group = false;
        let mut item_path: Option<Vec<u32>> = None;

        loop {
            let prop_type = stream.read_u32_be()?;
            let prop_size = stream.read_u32_be()?;
            match prop_type {
                PROP_END => break,
                PROP_OPACITY => {
                    opacity = stream.read_prop_u32(prop_size, "PROP_OPACITY")?.min(255) as u8;
                }
                PROP_MODE => {
                    blend_mode_raw = stream.read_prop_u32(prop_size, "PROP_MODE")?;
                }
                PROP_VISIBLE => {
                    visible = stream.read_prop_u32(prop_size, "PROP_VISIBLE")? != 0;
                }
                PROP_APPLY_MASK => {
                    apply_mask = stream.read_prop_u32(prop_size, "PROP_APPLY_MASK")? != 0;
                }
                PROP_OFFSETS => {
                    if prop_size < 8 {
                        return Err("truncated XCF PROP_OFFSETS".into());
                    }
                    offset_x = stream.read_i32_be()?;
                    offset_y = stream.read_i32_be()?;
                    if prop_size > 8 {
                        stream.skip(u64::from(prop_size - 8))?;
                    }
                }
                PROP_GROUP_ITEM => {
                    is_group = true;
                    if prop_size > 0 {
                        stream.skip(u64::from(prop_size))?;
                    }
                }
                PROP_ITEM_PATH => {
                    if prop_size % 4 != 0 || prop_size > MAX_ITEM_PATH_BYTES {
                        return Err("invalid XCF PROP_ITEM_PATH size".into());
                    }
                    let count = (prop_size / 4) as usize;
                    let mut path = Vec::new();
                    path.try_reserve_exact(count)
                        .map_err(|error| error.to_string())?;
                    for _ in 0..count {
                        path.push(stream.read_u32_be()?);
                    }
                    item_path = Some(path);
                }
                PROP_FLOAT_OPACITY => {
                    let bits = stream.read_prop_u32(prop_size, "PROP_FLOAT_OPACITY")?;
                    float_opacity = Some(f32::from_bits(bits));
                }
                _ => stream.skip(u64::from(prop_size))?,
            }
        }

        let hierarchy_ptr = stream.read_ptr(ptr64)?;
        let mask_ptr = stream.read_ptr(ptr64)?;

        if version >= 20 {
            check_layer_effects(&mut stream, version, ptr64, &name)?;
        }

        let opacity = float_opacity.map(unit_float_to_u8).unwrap_or(opacity);
        let effective_path = match item_path {
            Some(path) if !path.is_empty() => {
                if path.len() == 1 {
                    top_level_index = top_level_index.max(path[0].saturating_add(1));
                }
                path
            }
            _ => {
                let path = vec![top_level_index];
                top_level_index = top_level_index.saturating_add(1);
                path
            }
        };
        let parent = if effective_path.len() > 1 {
            group_paths
                .get(&effective_path[..effective_path.len() - 1])
                .copied()
        } else {
            None
        };

        if is_group {
            if apply_mask && mask_ptr != 0 {
                return Err(format!(
                    "Unsupported XCF group mask on {:?}. Merge the masked group before importing.",
                    name
                ));
            }
            let id = output.push_group(Group {
                blend_mode: map_blend_mode(blend_mode_raw)?,
                clipped: false,
                name,
                parent,
                visible,
                opacity,
            });
            group_paths.insert(effective_path, id);
            continue;
        }

        if matches!(kind, LayerKind::Indexed | LayerKind::IndexedA) && colormap.is_empty() {
            return Err("indexed XCF image is missing PROP_COLORMAP".into());
        }
        let blend_mode = map_blend_mode(blend_mode_raw)?;
        let model = kind.color_model();
        let slot = match model {
            ColorModel::Gray => &mut cached_gray_map,
            _ => &mut cached_rgb_map,
        };
        let color_map = match slot {
            Some(existing) => existing.clone(),
            None => {
                let created = color_transform(model, icc_profile.as_deref(), None, true)?;
                *slot = Some(created.clone());
                created
            }
        };
        output.push_layer(Layer {
            name,
            parent,
            raster: Raster {
                reader: shared.clone(),
                ptr64,
                compression,
                precision,
                kind,
                color_map,
                colormap: colormap.clone(),
                width: layer_w,
                height: layer_h,
                offset_x,
                offset_y,
                hierarchy_ptr,
                mask_ptr: (apply_mask && mask_ptr != 0).then_some(mask_ptr),
            },
            visible,
            opacity,
            blend_mode,
            clipped: false,
        });
    }

    Ok(output)
}

impl Raster {
    pub fn decode(&self) -> Result<LayerPixels, String> {
        if self.width == 0 || self.height == 0 || self.hierarchy_ptr == 0 {
            return Ok(empty_pixels());
        }
        let mut guard = self.reader.lock().expect("XCF reader lock poisoned");
        let mut stream = StreamReader(guard.as_mut());

        let layer_level = read_hierarchy_level0(&mut stream, self.hierarchy_ptr, self.ptr64)?;
        let Some(layer_level) = layer_level else {
            return Ok(empty_pixels());
        };
        if layer_level.width != self.width || layer_level.height != self.height {
            return Err("XCF layer hierarchy dimensions do not match layer".into());
        }
        let expected_bpp = self.kind.channels() * self.precision.bytes_per_channel();
        if layer_level.bpp != expected_bpp {
            return Err(format!(
                "XCF layer bpp mismatch: got {}, expected {expected_bpp}",
                layer_level.bpp
            ));
        }

        let mask_level = match self.mask_ptr {
            Some(mask_ptr) => {
                let mask_hptr = read_channel_hierarchy_ptr(
                    &mut stream,
                    mask_ptr,
                    self.ptr64,
                    layer_level.width,
                    layer_level.height,
                )?;
                let level = read_hierarchy_level0(&mut stream, mask_hptr, self.ptr64)?
                    .ok_or_else(|| "missing XCF layer mask tile level".to_string())?;
                if level.width != layer_level.width || level.height != layer_level.height {
                    return Err("XCF layer mask dimensions do not match layer".into());
                }
                if level.tiles.len() != layer_level.tiles.len() {
                    return Err("XCF layer mask tile count mismatch".into());
                }
                Some(level)
            }
            None => None,
        };

        let w = layer_level.width as usize;
        let h = layer_level.height as usize;
        let tiles_x = w.div_ceil(TILE_EDGE);
        let tiles_y = h.div_ceil(TILE_EDGE);
        let tile_count = tiles_x * tiles_y;
        if tile_count == 0 {
            return Ok(empty_pixels());
        }

        let mut rgba_tiles = RgbaTiles::new(tile_count, [0, 0, 0, 0])?;
        let mut raw_tile = Vec::new();
        let mut conv_buf = Vec::new();
        let mut tile_rgba = Vec::new();
        let mut mask_raw = Vec::new();
        let mut mask_alpha = Vec::new();

        for ty_idx in 0..tiles_y {
            for tx_idx in 0..tiles_x {
                let tile_idx = ty_idx * tiles_x + tx_idx;
                let tx = tx_idx * TILE_EDGE;
                let ty = ty_idx * TILE_EDGE;
                let tw = (w - tx).min(TILE_EDGE);
                let th = (h - ty).min(TILE_EDGE);
                let pixels = tw * th;

                decode_tile_bytes(
                    &mut stream,
                    layer_level.tiles[tile_idx],
                    self.compression,
                    pixels,
                    layer_level.bpp,
                    &mut raw_tile,
                )?;
                self.convert_tile_to_rgba(pixels, &raw_tile, &mut conv_buf, &mut tile_rgba)?;

                if let Some(mask) = &mask_level {
                    decode_tile_bytes(
                        &mut stream,
                        mask.tiles[tile_idx],
                        self.compression,
                        pixels,
                        mask.bpp,
                        &mut mask_raw,
                    )?;
                    decode_mask_samples(
                        &mask_raw,
                        mask.bpp,
                        self.precision.depth,
                        &mut mask_alpha,
                    )?;
                    apply_mask_alpha(&mut tile_rgba, &mask_alpha);
                }

                let dst = rgba_tiles.push(IVec2::new(
                    i32::try_from(tx).map_err(|_| "XCF tile x overflow")?,
                    i32::try_from(ty).map_err(|_| "XCF tile y overflow")?,
                ))?;
                copy_tile_to_rgba_tiles(&tile_rgba, dst, tw, th);
            }
        }

        rgba_tiles.finish(IVec2::new(self.offset_x, self.offset_y))
    }

    fn convert_tile_to_rgba(
        &self,
        pixels: usize,
        raw: &[u8],
        scratch: &mut Vec<u8>,
        out_rgba: &mut Vec<u8>,
    ) -> Result<(), String> {
        let apply_linear = self.precision.linear && !matches!(self.color_map, ColorMap::Icc(_));
        let bpc = self.precision.bytes_per_channel();
        let bpp = self.kind.channels() * bpc;
        let rgba_len = pixels * 4;
        let has_alpha = self.kind.has_alpha();

        if self.kind == LayerKind::Rgba
            && self.precision.depth == Depth::U8
            && !apply_linear
            && matches!(self.color_map, ColorMap::SrgbDirect)
        {
            out_rgba.resize(rgba_len, 0);
            out_rgba.copy_from_slice(raw);
            return Ok(());
        }

        if matches!(self.kind, LayerKind::Gray | LayerKind::GrayA) {
            scratch.clear();
            scratch.reserve(pixels * 2);
            for px in raw.chunks_exact(bpp) {
                let g = decode_sample(&px[0..bpc], self.precision.depth, apply_linear);
                let a = if has_alpha {
                    decode_sample(&px[bpc..2 * bpc], self.precision.depth, false)
                } else {
                    u8::MAX
                };
                scratch.extend_from_slice(&[g, a]);
            }
            out_rgba.resize(rgba_len, 0);
            return convert_to_rgba(&self.color_map, scratch, out_rgba);
        }

        let direct = matches!(self.color_map, ColorMap::SrgbDirect);
        let target = if direct {
            out_rgba.clear();
            out_rgba.reserve(rgba_len);
            &mut *out_rgba
        } else {
            scratch.clear();
            scratch.reserve(rgba_len);
            &mut *scratch
        };
        match self.kind {
            LayerKind::Rgb | LayerKind::Rgba => {
                for px in raw.chunks_exact(bpp) {
                    let r = decode_sample(&px[0..bpc], self.precision.depth, apply_linear);
                    let g = decode_sample(&px[bpc..2 * bpc], self.precision.depth, apply_linear);
                    let b =
                        decode_sample(&px[2 * bpc..3 * bpc], self.precision.depth, apply_linear);
                    let a = if has_alpha {
                        decode_sample(&px[3 * bpc..4 * bpc], self.precision.depth, false)
                    } else {
                        u8::MAX
                    };
                    target.extend_from_slice(&[r, g, b, a]);
                }
            }
            LayerKind::Indexed | LayerKind::IndexedA => {
                for px in raw.chunks_exact(bpp) {
                    let idx = usize::from(px[0]) * 3;
                    let [r, g, b] = if idx + 3 <= self.colormap.len() {
                        [
                            self.colormap[idx],
                            self.colormap[idx + 1],
                            self.colormap[idx + 2],
                        ]
                    } else {
                        [0, 0, 0]
                    };
                    let a = if has_alpha { px[1] } else { u8::MAX };
                    target.extend_from_slice(&[r, g, b, a]);
                }
            }
            LayerKind::Gray | LayerKind::GrayA => unreachable!(),
        }
        if !direct {
            out_rgba.resize(rgba_len, 0);
            convert_to_rgba(&self.color_map, scratch, out_rgba)?;
        }
        Ok(())
    }
}

struct Level0 {
    width: u32,
    height: u32,
    bpp: usize,
    tiles: Vec<u64>,
}

fn read_channel_hierarchy_ptr(
    stream: &mut StreamReader<'_>,
    channel_ptr: u64,
    ptr64: bool,
    expected_w: u32,
    expected_h: u32,
) -> Result<u64, String> {
    stream.seek(channel_ptr)?;
    let width = stream.read_u32_be()?;
    let height = stream.read_u32_be()?;
    if width != expected_w || height != expected_h {
        return Err("XCF layer mask dimensions do not match layer".into());
    }
    let _name = stream.read_xcf_string()?;
    loop {
        let prop_type = stream.read_u32_be()?;
        let prop_size = stream.read_u32_be()?;
        if prop_type == PROP_END {
            break;
        }
        stream.skip(u64::from(prop_size))?;
    }
    let hptr = stream.read_ptr(ptr64)?;
    if hptr == 0 {
        return Err("XCF layer mask has no hierarchy pointer".into());
    }
    Ok(hptr)
}

fn read_hierarchy_level0(
    stream: &mut StreamReader<'_>,
    hierarchy_ptr: u64,
    ptr64: bool,
) -> Result<Option<Level0>, String> {
    stream.seek(hierarchy_ptr)?;
    let h_width = stream.read_u32_be()?;
    let h_height = stream.read_u32_be()?;
    let bpp = usize::try_from(stream.read_u32_be()?)
        .map_err(|_| "invalid XCF hierarchy bpp".to_string())?;
    let level0_ptr = stream.read_ptr(ptr64)?;
    if h_width == 0 || h_height == 0 || level0_ptr == 0 {
        return Ok(None);
    }
    validate_canvas(h_width, h_height)?;
    stream.seek(level0_ptr)?;
    let l_width = stream.read_u32_be()?;
    let l_height = stream.read_u32_be()?;
    if l_width != h_width || l_height != h_height {
        return Err("XCF level 0 dimensions do not match hierarchy".into());
    }
    let tiles_x = (l_width as usize).div_ceil(TILE_EDGE);
    let tiles_y = (l_height as usize).div_ceil(TILE_EDGE);
    let expected_tiles = tiles_x
        .checked_mul(tiles_y)
        .ok_or_else(|| "XCF tile count overflow".to_string())?;
    let mut tiles = Vec::new();
    tiles
        .try_reserve_exact(expected_tiles)
        .map_err(|error| error.to_string())?;
    loop {
        let ptr = stream.read_ptr(ptr64)?;
        if ptr == 0 {
            break;
        }
        tiles.push(ptr);
        if tiles.len() > expected_tiles {
            return Err("XCF level 0 has more tiles than expected".into());
        }
    }
    if tiles.len() != expected_tiles {
        return Err(format!(
            "XCF level 0 tile count mismatch: got {}, expected {expected_tiles}",
            tiles.len()
        ));
    }
    Ok(Some(Level0 {
        width: l_width,
        height: l_height,
        bpp,
        tiles,
    }))
}

fn check_layer_effects(
    stream: &mut StreamReader<'_>,
    version: u32,
    ptr64: bool,
    layer_name: &str,
) -> Result<(), String> {
    let mut effect_ptrs = Vec::new();
    loop {
        let eptr = stream.read_ptr(ptr64)?;
        if eptr == 0 {
            break;
        }
        effect_ptrs.push(eptr);
    }
    for eptr in effect_ptrs {
        stream.seek(eptr)?;
        let _effect_name = stream.read_xcf_string()?;
        let _effect_icon = stream.read_xcf_string()?;
        let effect_op = stream.read_xcf_string()?;
        if version >= 22 {
            let _effect_version = stream.read_xcf_string()?;
        }
        let mut enabled = true;
        loop {
            let prop_type = stream.read_u32_be()?;
            let prop_size = stream.read_u32_be()?;
            match prop_type {
                PROP_END => break,
                PROP_VISIBLE => {
                    enabled = stream.read_prop_u32(prop_size, "effect PROP_VISIBLE")? != 0;
                }
                _ => stream.skip(u64::from(prop_size))?,
            }
        }
        if enabled {
            return Err(format!(
                "GIMP layer {layer_name:?} has an active non-destructive filter ({effect_op}); merge filters in GIMP or export as OpenRaster (.ora)"
            ));
        }
    }
    Ok(())
}

fn decode_tile_bytes(
    stream: &mut StreamReader<'_>,
    tile_ptr: u64,
    compression: Compression,
    pixel_count: usize,
    bpp: usize,
    out: &mut Vec<u8>,
) -> Result<(), String> {
    let expected = pixel_count
        .checked_mul(bpp)
        .ok_or_else(|| "XCF tile byte size overflow".to_string())?;
    stream.seek(tile_ptr)?;
    match compression {
        Compression::None => {
            out.resize(expected, 0);
            stream.read_exact(out)?;
        }
        Compression::Zlib => {
            *out = zlib_decompress_exact(&mut *stream.0, expected)?;
        }
        Compression::Rle => {
            out.resize(expected, 0);
            decode_rle_tile(&mut *stream.0, pixel_count, bpp, out)?;
        }
    }
    Ok(())
}

fn decode_rle_tile<R: Read>(
    reader: R,
    pixel_count: usize,
    bpp: usize,
    out: &mut [u8],
) -> Result<(), String> {
    let mut br = BufReader::with_capacity(8192, reader);
    for plane in 0..bpp {
        let mut remaining = pixel_count;
        let mut out_idx = plane;
        while remaining > 0 {
            let n = read_buf_u8(&mut br)?;
            let is_repeat = n <= 127;
            let count = match n {
                0..=126 => usize::from(n) + 1,
                127 | 128 => usize::from(read_buf_u16_be(&mut br)?),
                129..=255 => 256 - usize::from(n),
            };
            if count == 0 || count > remaining {
                return Err("invalid XCF RLE run length".into());
            }
            if is_repeat {
                let value = read_buf_u8(&mut br)?;
                for _ in 0..count {
                    out[out_idx] = value;
                    out_idx += bpp;
                }
            } else {
                for _ in 0..count {
                    out[out_idx] = read_buf_u8(&mut br)?;
                    out_idx += bpp;
                }
            }
            remaining -= count;
        }
    }
    Ok(())
}

fn read_buf_u8(reader: &mut impl Read) -> Result<u8, String> {
    let mut b = [0u8; 1];
    reader
        .read_exact(&mut b)
        .map_err(|error| format!("truncated XCF RLE tile: {error}"))?;
    Ok(b[0])
}

fn read_buf_u16_be(reader: &mut impl Read) -> Result<u16, String> {
    let mut b = [0u8; 2];
    reader
        .read_exact(&mut b)
        .map_err(|error| format!("truncated XCF RLE tile: {error}"))?;
    Ok(u16::from_be_bytes(b))
}

fn decode_mask_samples(
    raw: &[u8],
    bpp: usize,
    image_depth: Depth,
    out: &mut Vec<u8>,
) -> Result<(), String> {
    let depth = match bpp {
        1 => Depth::U8,
        2 => match image_depth {
            Depth::F16 => Depth::F16,
            _ => Depth::U16,
        },
        4 => match image_depth {
            Depth::F32 => Depth::F32,
            _ => Depth::U32,
        },
        8 => Depth::F64,
        _ => return Err(format!("unsupported XCF mask bpp {bpp}")),
    };
    out.clear();
    out.reserve(raw.len() / bpp);
    for sample in raw.chunks_exact(bpp) {
        out.push(decode_sample(sample, depth, false));
    }
    Ok(())
}

fn decode_sample(bytes: &[u8], depth: Depth, linear: bool) -> u8 {
    match depth {
        Depth::U8 => srgb_u8_from_u8(bytes[0], linear),
        Depth::U16 => srgb_u8_from_u16(u16::from_be_bytes([bytes[0], bytes[1]]), linear),
        Depth::U32 => srgb_u8_from_u32(
            u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
            linear,
        ),
        Depth::F16 => srgb_u8_from_f16(f16::from_be_bytes([bytes[0], bytes[1]]), linear),
        Depth::F32 => srgb_u8_from_f32(
            f32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
            linear,
        ),
        Depth::F64 => {
            let value = f64::from_be_bytes([
                bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
            ]);
            let clamped = if !value.is_finite() {
                0.0
            } else {
                value.clamp(0.0, 1.0) as f32
            };
            srgb_u8_from_f32(clamped, linear)
        }
    }
}

fn copy_tile_to_rgba_tiles(src_rgba: &[u8], dst_tile: &mut [u8], tw: usize, th: usize) {
    if tw == TILE_EDGE && th == TILE_EDGE {
        dst_tile.copy_from_slice(src_rgba);
        return;
    }
    let row_bytes = tw * 4;
    let dst_stride = TILE_EDGE * 4;
    for row in 0..th {
        let dst_start = row * dst_stride;
        let src_start = row * row_bytes;
        dst_tile[dst_start..dst_start + row_bytes]
            .copy_from_slice(&src_rgba[src_start..src_start + row_bytes]);
    }
}

fn parse_version(raw: [u8; 5]) -> Result<u32, String> {
    if &raw == b"file\0" {
        return Ok(0);
    }
    if raw[0] == b'v' && raw[4] == 0 && raw[1..4].iter().all(u8::is_ascii_digit) {
        let version = u32::from(raw[1] - b'0') * 100
            + u32::from(raw[2] - b'0') * 10
            + u32::from(raw[3] - b'0');
        return Ok(version);
    }
    Err("unsupported XCF version header".into())
}

fn parse_precision(version: u32, raw: u32) -> Result<Precision, String> {
    let p = |depth, linear| Ok(Precision { depth, linear });
    match raw {
        100 => p(Depth::U8, true),
        150 | 175 => p(Depth::U8, false),
        200 => p(Depth::U16, true),
        250 | 275 => p(Depth::U16, false),
        300 => p(Depth::U32, true),
        350 | 375 => p(Depth::U32, false),
        500 => p(Depth::F16, true),
        550 | 575 => p(Depth::F16, false),
        600 => p(Depth::F32, true),
        650 | 675 => p(Depth::F32, false),
        700 => p(Depth::F64, true),
        750 | 775 => p(Depth::F64, false),
        0 if version == 4 => p(Depth::U8, false),
        1 if version == 4 => p(Depth::U16, false),
        2 if version == 4 => p(Depth::U32, true),
        3 if version == 4 => p(Depth::F16, true),
        4 if version == 4 => p(Depth::F32, true),
        0 if matches!(version, 5 | 6) => p(Depth::U8, true),
        1 if matches!(version, 5 | 6) => p(Depth::U8, false),
        2 if matches!(version, 5 | 6) => p(Depth::U16, true),
        3 if matches!(version, 5 | 6) => p(Depth::U16, false),
        4 if matches!(version, 5 | 6) => p(Depth::U32, true),
        5 if matches!(version, 5 | 6) => p(Depth::U32, false),
        6 if matches!(version, 5 | 6) => p(Depth::F16, true),
        7 if matches!(version, 5 | 6) => p(Depth::F16, false),
        8 if matches!(version, 5 | 6) => p(Depth::F32, true),
        9 if matches!(version, 5 | 6) => p(Depth::F32, false),
        _ => Err(format!("unsupported XCF precision {raw}")),
    }
}

fn extract_icc_parasite(payload: &[u8]) -> Result<Option<Vec<u8>>, String> {
    let mut reader = BytesReader::new(payload);
    let mut icc_profile = None;
    while reader.remaining() > 0 {
        let name_len = reader.read_u32_be()? as usize;
        let name_bytes = reader.read_bytes(name_len)?;
        let name_trimmed = name_bytes.strip_suffix(&[0]).unwrap_or(name_bytes);
        let name = String::from_utf8_lossy(name_trimmed);
        let _flags = reader.read_u32_be()?;
        let data_len = reader.read_u32_be()? as usize;
        let data = reader.read_bytes(data_len)?;
        if !data.is_empty() && (name == "icc-profile" || name == "gimp-icc-profile") {
            icc_profile = Some(data.to_vec());
        }
    }
    Ok(icc_profile)
}

fn map_blend_mode(mode: u32) -> Result<BlendMode, String> {
    use BlendMode::*;
    Ok(match mode {
        0 | 28 => Normal,
        1 => Dissolve,
        2 | 29 => return Err(format!("unsupported GIMP XCF blend mode Behind ({mode})")),
        3 | 30 => Multiply,
        4 | 31 => Screen,
        5 | 23 => Overlay,
        6 | 32 => Difference,
        7 | 33 => Add,
        8 | 34 => Subtract,
        9 | 35 => Darken,
        10 | 36 => Lighten,
        11 | 37 => Hue,
        12 | 38 => Saturation,
        13 | 39 => Color,
        14 | 40 | 56 => Luminosity,
        15 | 41 => Divide,
        16 | 42 => ColorDodge,
        17 | 43 => ColorBurn,
        18 | 44 => HardLight,
        19 | 45 => SoftLight,
        20 | 46 => {
            return Err(format!(
                "unsupported GIMP XCF blend mode Grain Extract ({mode})"
            ));
        }
        21 | 47 => {
            return Err(format!(
                "unsupported GIMP XCF blend mode Grain Merge ({mode})"
            ));
        }
        22 | 57 => {
            return Err(format!(
                "unsupported GIMP XCF blend mode Color Erase ({mode})"
            ));
        }
        24 => return Err("unsupported GIMP XCF blend mode LCh Hue (24)".into()),
        25 => return Err("unsupported GIMP XCF blend mode LCh Chroma (25)".into()),
        26 => return Err("unsupported GIMP XCF blend mode LCh Color (26)".into()),
        27 => return Err("unsupported GIMP XCF blend mode LCh Lightness (27)".into()),
        48 => VividLight,
        49 => PinLight,
        50 => LinearLight,
        51 => HardMix,
        52 => Exclusion,
        53 => LinearBurn,
        54 => DarkerColor,
        55 => LighterColor,
        58 => return Err("unsupported GIMP XCF blend mode Erase (58)".into()),
        59 => return Err("unsupported GIMP XCF blend mode Merge (59)".into()),
        60 => return Err("unsupported GIMP XCF blend mode Split (60)".into()),
        61 => PassThrough,
        62 => return Err("unsupported GIMP XCF blend mode Replace (62)".into()),
        _ => return Err(format!("unsupported GIMP XCF blend mode {mode}")),
    })
}

struct StreamReader<'a>(&'a mut dyn ReadSeek);

impl StreamReader<'_> {
    fn seek(&mut self, offset: u64) -> Result<(), String> {
        self.0
            .seek(SeekFrom::Start(offset))
            .map(|_| ())
            .map_err(|error| format!("XCF seek to {offset} failed: {error}"))
    }

    fn skip(&mut self, bytes: u64) -> Result<(), String> {
        let delta = i64::try_from(bytes).map_err(|_| "XCF skip offset overflow".to_string())?;
        self.0
            .seek(SeekFrom::Current(delta))
            .map(|_| ())
            .map_err(|error| format!("XCF skip failed: {error}"))
    }

    fn read_exact(&mut self, buf: &mut [u8]) -> Result<(), String> {
        self.0
            .read_exact(buf)
            .map_err(|error| format!("unexpected end of XCF file: {error}"))
    }

    fn read_array<const N: usize>(&mut self) -> Result<[u8; N], String> {
        let mut buf = [0u8; N];
        self.read_exact(&mut buf)?;
        Ok(buf)
    }

    fn read_u8(&mut self) -> Result<u8, String> {
        Ok(self.read_array::<1>()?[0])
    }

    fn read_u32_be(&mut self) -> Result<u32, String> {
        Ok(u32::from_be_bytes(self.read_array()?))
    }

    fn read_i32_be(&mut self) -> Result<i32, String> {
        Ok(i32::from_be_bytes(self.read_array()?))
    }

    fn read_u64_be(&mut self) -> Result<u64, String> {
        Ok(u64::from_be_bytes(self.read_array()?))
    }

    fn read_prop_u32(&mut self, prop_size: u32, label: &str) -> Result<u32, String> {
        if prop_size < 4 {
            return Err(format!("truncated XCF {label}"));
        }
        let value = self.read_u32_be()?;
        if prop_size > 4 {
            self.skip(u64::from(prop_size - 4))?;
        }
        Ok(value)
    }

    fn read_ptr(&mut self, ptr64: bool) -> Result<u64, String> {
        if ptr64 {
            self.read_u64_be()
        } else {
            Ok(u64::from(self.read_u32_be()?))
        }
    }

    fn read_xcf_string(&mut self) -> Result<String, String> {
        let len = self.read_u32_be()?;
        if len == 0 {
            return Ok(String::new());
        }
        if len > MAX_STRING_BYTES {
            return Err(format!("XCF string exceeds limit ({len} bytes)"));
        }
        let mut bytes = try_vec_zeroed(len as usize)?;
        self.read_exact(&mut bytes)?;
        if bytes.last() == Some(&0) {
            bytes.pop();
        }
        Ok(String::from_utf8(bytes)
            .unwrap_or_else(|error| String::from_utf8_lossy(error.as_bytes()).into_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::{GzEncoder, ZlibEncoder};
    use ika_compositing::layers::LayerLayout;
    use std::io::Write;

    fn push_u32_be(out: &mut Vec<u8>, v: u32) {
        out.extend_from_slice(&v.to_be_bytes());
    }

    fn push_i32_be(out: &mut Vec<u8>, v: i32) {
        out.extend_from_slice(&v.to_be_bytes());
    }

    fn push_ptr(out: &mut Vec<u8>, v: u64, ptr64: bool) {
        if ptr64 {
            out.extend_from_slice(&v.to_be_bytes());
        } else {
            out.extend_from_slice(&(v as u32).to_be_bytes());
        }
    }

    fn patch_ptr(buf: &mut [u8], pos: usize, v: u64, ptr64: bool) {
        if ptr64 {
            buf[pos..pos + 8].copy_from_slice(&v.to_be_bytes());
        } else {
            buf[pos..pos + 4].copy_from_slice(&(v as u32).to_be_bytes());
        }
    }

    fn push_xcf_string(out: &mut Vec<u8>, s: &str) {
        if s.is_empty() {
            push_u32_be(out, 0);
        } else {
            push_u32_be(out, (s.len() + 1) as u32);
            out.extend_from_slice(s.as_bytes());
            out.push(0);
        }
    }

    fn push_prop(out: &mut Vec<u8>, prop_type: u32, payload: &[u8]) {
        push_u32_be(out, prop_type);
        push_u32_be(out, payload.len() as u32);
        out.extend_from_slice(payload);
    }

    fn push_prop_u32(out: &mut Vec<u8>, prop_type: u32, val: u32) {
        push_prop(out, prop_type, &val.to_be_bytes());
    }

    fn push_prop_end(out: &mut Vec<u8>) {
        push_u32_be(out, PROP_END);
        push_u32_be(out, 0);
    }

    fn sample_tiled_pixel(pixels: &LayerPixels, canvas_x: i32, canvas_y: i32) -> [u8; 4] {
        assert!(matches!(pixels.layout, LayerLayout::Tiles));
        let b = &pixels.bytes;
        let bg = [b[0], b[1], b[2], b[3]];
        let tile_edge = u32::from_le_bytes([b[4], b[5], b[6], b[7]]) as i32;
        assert_eq!(tile_edge, TILE_EDGE as i32);
        let table_words = u32::from_le_bytes([b[8], b[9], b[10], b[11]]) as usize;
        let origin_x = i32::from_le_bytes([b[12], b[13], b[14], b[15]]);
        let origin_y = i32::from_le_bytes([b[16], b[17], b[18], b[19]]);
        let grid_w = i32::from_le_bytes([b[20], b[21], b[22], b[23]]);
        let grid_h = i32::from_le_bytes([b[24], b[25], b[26], b[27]]);

        let lx = canvas_x - origin_x;
        let ly = canvas_y - origin_y;
        if lx < 0 || ly < 0 {
            return bg;
        }
        let tx = lx / tile_edge;
        let ty = ly / tile_edge;
        if tx >= grid_w || ty >= grid_h {
            return bg;
        }
        let slot = table_words * 4 + (ty * grid_w + tx) as usize * 4;
        let addr_words =
            u32::from_le_bytes([b[slot], b[slot + 1], b[slot + 2], b[slot + 3]]) as usize;
        if addr_words == 0 {
            return bg;
        }
        let px = (lx % tile_edge) as usize;
        let py = (ly % tile_edge) as usize;
        let off = (addr_words + py * (tile_edge as usize) + px) * 4;
        [b[off], b[off + 1], b[off + 2], b[off + 3]]
    }

    fn encode_rle_plane_all_ops(plane: &[u8]) -> Vec<u8> {
        // Exercises short repeat (0..=126), long repeat (127), long verbatim (128), short verbatim (129..=255).
        let mut out = Vec::new();
        let mut i = 0;
        while i < plane.len() {
            let rem = plane.len() - i;
            let mut run = 1;
            while run < rem && plane[i + run] == plane[i] && run < 4096 {
                run += 1;
            }
            if run >= 3 {
                if run <= 127 {
                    out.push((run - 1) as u8);
                    out.push(plane[i]);
                } else {
                    out.push(127);
                    out.extend_from_slice(&(run as u16).to_be_bytes());
                    out.push(plane[i]);
                }
                i += run;
            } else {
                let start = i;
                while i < plane.len() && (i - start) < 300 {
                    if i + 2 < plane.len() && plane[i] == plane[i + 1] && plane[i] == plane[i + 2] {
                        break;
                    }
                    i += 1;
                }
                let lit = i - start;
                if lit <= 127 {
                    out.push((256 - lit) as u8);
                } else {
                    out.push(128);
                    out.extend_from_slice(&(lit as u16).to_be_bytes());
                }
                out.extend_from_slice(&plane[start..i]);
            }
        }
        out
    }

    fn encode_tile(raw: &[u8], bpp: usize, comp: u8) -> Vec<u8> {
        match comp {
            0 => raw.to_vec(),
            1 => {
                let pixels = raw.len() / bpp;
                let mut out = Vec::new();
                for plane in 0..bpp {
                    let mut pdata = Vec::with_capacity(pixels);
                    for p in 0..pixels {
                        pdata.push(raw[p * bpp + plane]);
                    }
                    out.extend_from_slice(&encode_rle_plane_all_ops(&pdata));
                }
                out
            }
            2 => {
                let mut enc = ZlibEncoder::new(Vec::new(), flate2::Compression::default());
                enc.write_all(raw).unwrap();
                enc.finish().unwrap()
            }
            _ => unreachable!(),
        }
    }

    fn write_hierarchy_and_tiles(
        out: &mut Vec<u8>,
        w: u32,
        h: u32,
        bpp: usize,
        raw_image: &[u8],
        comp: u8,
        ptr64: bool,
    ) -> u64 {
        let h_ptr = out.len() as u64;
        push_u32_be(out, w);
        push_u32_be(out, h);
        push_u32_be(out, bpp as u32);
        let l0_ptr_pos = out.len();
        push_ptr(out, 0, ptr64);
        push_ptr(out, 0, ptr64); // end of levels

        let l0_ptr = out.len() as u64;
        patch_ptr(out, l0_ptr_pos, l0_ptr, ptr64);
        push_u32_be(out, w);
        push_u32_be(out, h);

        let tiles_x = (w as usize).div_ceil(TILE_EDGE);
        let tiles_y = (h as usize).div_ceil(TILE_EDGE);
        let tile_count = tiles_x * tiles_y;
        let mut tile_ptr_positions = Vec::with_capacity(tile_count);
        for _ in 0..tile_count {
            tile_ptr_positions.push(out.len());
            push_ptr(out, 0, ptr64);
        }
        push_ptr(out, 0, ptr64); // end of tile ptrs

        for ty_idx in 0..tiles_y {
            for tx_idx in 0..tiles_x {
                let idx = ty_idx * tiles_x + tx_idx;
                let tx = tx_idx * TILE_EDGE;
                let ty = ty_idx * TILE_EDGE;
                let tw = (w as usize - tx).min(TILE_EDGE);
                let th = (h as usize - ty).min(TILE_EDGE);
                let mut tile_raw = Vec::with_capacity(tw * th * bpp);
                for row in 0..th {
                    let row_start = ((ty + row) * (w as usize) + tx) * bpp;
                    tile_raw.extend_from_slice(&raw_image[row_start..row_start + tw * bpp]);
                }
                let encoded = encode_tile(&tile_raw, bpp, comp);
                let t_ptr = out.len() as u64;
                patch_ptr(out, tile_ptr_positions[idx], t_ptr, ptr64);
                out.extend_from_slice(&encoded);
            }
        }
        h_ptr
    }

    struct TestLayerSpec<'a> {
        name: &'a str,
        w: u32,
        h: u32,
        kind: u32,
        bpp: usize,
        raw: &'a [u8],
        props: Vec<(u32, Vec<u8>)>,
        mask: Option<(usize, &'a [u8])>,
        effects: Vec<(&'a str, &'a str, &'a str, Option<&'a str>, Option<bool>)>,
    }

    fn build_xcf(
        version_tag: &[u8; 5],
        version: u32,
        w: u32,
        h: u32,
        base_type: u32,
        precision: Option<u32>,
        comp: u8,
        img_props: &[(u32, Vec<u8>)],
        layers: &[TestLayerSpec<'_>],
    ) -> Vec<u8> {
        let ptr64 = version >= 11;
        let mut out = Vec::new();
        out.extend_from_slice(b"gimp xcf ");
        out.extend_from_slice(version_tag);
        push_u32_be(&mut out, w);
        push_u32_be(&mut out, h);
        push_u32_be(&mut out, base_type);
        if let Some(p) = precision {
            push_u32_be(&mut out, p);
        }
        for (pt, data) in img_props {
            if *pt == PROP_COLORMAP && version == 0 {
                // v0 quirk: prop_size = count + 4 instead of 3*count + 4
                let count = u32::from_be_bytes([data[0], data[1], data[2], data[3]]);
                push_u32_be(&mut out, PROP_COLORMAP);
                push_u32_be(&mut out, count + 4);
                out.extend_from_slice(data);
            } else {
                push_prop(&mut out, *pt, data);
            }
        }
        push_prop(&mut out, PROP_COMPRESSION, &[comp]);
        push_prop_end(&mut out);

        let mut layer_ptr_positions = Vec::new();
        for _ in layers {
            layer_ptr_positions.push(out.len());
            push_ptr(&mut out, 0, ptr64);
        }
        push_ptr(&mut out, 0, ptr64); // end of layers
        push_ptr(&mut out, 0, ptr64); // end of channels

        for (i, layer) in layers.iter().enumerate() {
            let l_ptr = out.len() as u64;
            patch_ptr(&mut out, layer_ptr_positions[i], l_ptr, ptr64);
            push_u32_be(&mut out, layer.w);
            push_u32_be(&mut out, layer.h);
            push_u32_be(&mut out, layer.kind);
            push_xcf_string(&mut out, layer.name);
            for (pt, data) in &layer.props {
                push_prop(&mut out, *pt, data);
            }
            push_prop_end(&mut out);

            let h_ptr_pos = out.len();
            push_ptr(&mut out, 0, ptr64);
            let m_ptr_pos = out.len();
            push_ptr(&mut out, 0, ptr64);

            let mut eff_ptr_positions = Vec::new();
            if version >= 20 {
                for _ in &layer.effects {
                    eff_ptr_positions.push(out.len());
                    push_ptr(&mut out, 0, ptr64);
                }
                push_ptr(&mut out, 0, ptr64); // end of eptrs
            }

            if layer.w > 0 && layer.h > 0 && !layer.raw.is_empty() {
                let h_ptr = write_hierarchy_and_tiles(
                    &mut out, layer.w, layer.h, layer.bpp, layer.raw, comp, ptr64,
                );
                patch_ptr(&mut out, h_ptr_pos, h_ptr, ptr64);
            }

            if let Some((mask_bpp, mask_raw)) = layer.mask {
                let ch_ptr = out.len() as u64;
                patch_ptr(&mut out, m_ptr_pos, ch_ptr, ptr64);
                push_u32_be(&mut out, layer.w);
                push_u32_be(&mut out, layer.h);
                push_xcf_string(&mut out, "Mask");
                push_prop_end(&mut out);
                let mh_ptr_pos = out.len();
                push_ptr(&mut out, 0, ptr64);
                let mh_ptr = write_hierarchy_and_tiles(
                    &mut out, layer.w, layer.h, mask_bpp, mask_raw, comp, ptr64,
                );
                patch_ptr(&mut out, mh_ptr_pos, mh_ptr, ptr64);
            }

            if version >= 20 {
                for (ei, &(ename, eicon, eop, ever, evis)) in layer.effects.iter().enumerate() {
                    let e_ptr = out.len() as u64;
                    patch_ptr(&mut out, eff_ptr_positions[ei], e_ptr, ptr64);
                    push_xcf_string(&mut out, ename);
                    push_xcf_string(&mut out, eicon);
                    push_xcf_string(&mut out, eop);
                    if version >= 22 {
                        push_xcf_string(&mut out, ever.unwrap_or("1.0"));
                    }
                    if let Some(v) = evis {
                        push_prop_u32(&mut out, PROP_VISIBLE, u32::from(v));
                    }
                    push_prop_end(&mut out);
                }
            }
        }
        out
    }

    #[test]
    fn xcf_v0_indexed_colormap_quirk_rle_partial_edge_tiles_and_offsets() {
        // 70x68 exercises 2x2 tiles: (64x64), (6x64), (64x4), (6x4)
        let w = 70u32;
        let h = 68u32;
        let mut colormap_payload = Vec::new();
        push_u32_be(&mut colormap_payload, 3);
        colormap_payload.extend_from_slice(&[
            255, 0, 0, // 0: red
            0, 255, 0, // 1: green
            0, 0, 255, // 2: blue
        ]);

        // Construct pixel pattern triggering long verbatim (128), long repeat (127), short repeat, short verbatim.
        let mut raw = vec![0u8; (w * h * 2) as usize];
        for y in 0..h as usize {
            for x in 0..w as usize {
                let p = y * w as usize + x;
                let idx = if y < 4 {
                    (x % 3) as u8 // non-repeating sequence across 256+ pixels -> opcode 128
                } else if y < 60 {
                    1u8 // long constant run -> opcode 127
                } else {
                    2u8 // bottom partial edge tile
                };
                let alpha = if x == 69 && y == 67 { 123 } else { 255 };
                raw[p * 2] = idx;
                raw[p * 2 + 1] = alpha;
            }
        }

        let mut offsets = Vec::new();
        push_i32_be(&mut offsets, -5);
        push_i32_be(&mut offsets, -3);

        let xcf = build_xcf(
            b"file\0",
            0,
            w,
            h,
            2, // Indexed
            None,
            1, // RLE
            &[(PROP_COLORMAP, colormap_payload)],
            &[TestLayerSpec {
                name: "IndexedLayer",
                w,
                h,
                kind: 5, // IndexedA
                bpp: 2,
                raw: &raw,
                props: vec![
                    (PROP_OPACITY, 200u32.to_be_bytes().to_vec()),
                    (PROP_MODE, 3u32.to_be_bytes().to_vec()), // legacy Multiply
                    (PROP_OFFSETS, offsets),
                ],
                mask: None,
                effects: vec![],
            }],
        );

        let doc = parse(&xcf).unwrap();
        assert_eq!((doc.width, doc.height), (w, h));
        assert_eq!(doc.layers.len(), 1);
        assert_eq!(doc.layers[0].opacity, 200);
        assert_eq!(doc.layers[0].blend_mode, BlendMode::Multiply);

        let decoded = doc.layers[0].raster.decode().unwrap();
        // Layer pixel (0, 0) lands at canvas (-5, -3)
        assert_eq!(sample_tiled_pixel(&decoded, -5, -3), [255, 0, 0, 255]);
        // Layer pixel (1, 0) -> green
        assert_eq!(sample_tiled_pixel(&decoded, -4, -3), [0, 255, 0, 255]);
        // Layer pixel (10, 10) -> green (long RLE run)
        assert_eq!(sample_tiled_pixel(&decoded, 5, 7), [0, 255, 0, 255]);
        // Bottom-right corner of bottom-right partial edge tile: layer (69, 67) -> canvas (64, 64)
        assert_eq!(sample_tiled_pixel(&decoded, 64, 64), [0, 0, 255, 123]);
        // Just past partial edge tile padding: layer (70, 67) -> transparent [0, 0, 0, 0]
        assert_eq!(sample_tiled_pixel(&decoded, 65, 64), [0, 0, 0, 0]);
    }

    #[test]
    fn xcf_v11_zlib_high_bit_depths_linear_gamma_and_legacy_precision() {
        // Test U16 linear (200) + Zlib compression on 64-bit pointers (v11)
        let mut raw_u16 = Vec::new();
        // 1x1 RGB: linear ~0.5 (0x8000), 0.0, 1.0 (0xFFFF)
        raw_u16.extend_from_slice(&0x8000u16.to_be_bytes());
        raw_u16.extend_from_slice(&0x0000u16.to_be_bytes());
        raw_u16.extend_from_slice(&0xFFFFu16.to_be_bytes());

        let xcf_u16_lin = build_xcf(
            b"v011\0",
            11,
            1,
            1,
            0,
            Some(200), // U16 linear
            2,         // Zlib
            &[],
            &[TestLayerSpec {
                name: "U16Lin",
                w: 1,
                h: 1,
                kind: 0, // Rgb
                bpp: 6,
                raw: &raw_u16,
                props: vec![
                    (PROP_OPACITY, 10u32.to_be_bytes().to_vec()),
                    (PROP_FLOAT_OPACITY, 0.5f32.to_bits().to_be_bytes().to_vec()),
                ],
                mask: None,
                effects: vec![],
            }],
        );
        let doc = parse(&xcf_u16_lin).unwrap();
        assert_eq!(doc.layers[0].opacity, 128); // PROP_FLOAT_OPACITY overrides PROP_OPACITY
        let px = sample_tiled_pixel(&doc.layers[0].raster.decode().unwrap(), 0, 0);
        // linear 0.5 -> sRGB ~188
        assert!((186..=190).contains(&px[0]), "got {px:?}");
        assert_eq!((px[1], px[2], px[3]), (0, 255, 255));

        // Test F32 gamma (650) + None compression + GrayA
        let mut raw_f32 = Vec::new();
        raw_f32.extend_from_slice(&0.5f32.to_be_bytes());
        raw_f32.extend_from_slice(&0.25f32.to_be_bytes());
        let xcf_f32_gamma = build_xcf(
            b"v011\0",
            11,
            1,
            1,
            1, // Gray
            Some(650),
            0, // None
            &[],
            &[TestLayerSpec {
                name: "GrayAF32",
                w: 1,
                h: 1,
                kind: 3, // GrayA
                bpp: 8,
                raw: &raw_f32,
                props: vec![],
                mask: None,
                effects: vec![],
            }],
        );
        let doc_f32 = parse(&xcf_f32_gamma).unwrap();
        let px_f32 = sample_tiled_pixel(&doc_f32.layers[0].raster.decode().unwrap(), 0, 0);
        assert_eq!(px_f32, [128, 128, 128, 64]);

        // Test F64 linear (700): huge finite value 1e40 clamps to 255, NaN -> 0
        let mut raw_f64 = Vec::new();
        raw_f64.extend_from_slice(&1e40f64.to_be_bytes());
        raw_f64.extend_from_slice(&f64::NAN.to_be_bytes());
        raw_f64.extend_from_slice(&0.0f64.to_be_bytes());
        raw_f64.extend_from_slice(&1.0f64.to_be_bytes());
        let xcf_f64 = build_xcf(
            b"v012\0",
            12,
            1,
            1,
            0,
            Some(700),
            0,
            &[],
            &[TestLayerSpec {
                name: "F64",
                w: 1,
                h: 1,
                kind: 1, // Rgba
                bpp: 32,
                raw: &raw_f64,
                props: vec![],
                mask: None,
                effects: vec![],
            }],
        );
        let doc_f64 = parse(&xcf_f64).unwrap();
        let px_f64 = sample_tiled_pixel(&doc_f64.layers[0].raster.decode().unwrap(), 0, 0);
        assert_eq!(px_f64, [255, 0, 0, 255]);

        // Test U32 linear (300) and F16 gamma (550) + F32 mask (bpp=4)
        let mut raw_u32 = Vec::new();
        raw_u32.extend_from_slice(&u32::MAX.to_be_bytes());
        raw_u32.extend_from_slice(&0u32.to_be_bytes());
        raw_u32.extend_from_slice(&0x8000_0000u32.to_be_bytes());
        let xcf_u32 = build_xcf(
            b"v011\0",
            11,
            1,
            1,
            0,
            Some(300),
            0,
            &[],
            &[TestLayerSpec {
                name: "U32",
                w: 1,
                h: 1,
                kind: 0,
                bpp: 12,
                raw: &raw_u32,
                props: vec![],
                mask: None,
                effects: vec![],
            }],
        );
        let px_u32 = sample_tiled_pixel(
            &parse(&xcf_u32).unwrap().layers[0].raster.decode().unwrap(),
            0,
            0,
        );
        assert_eq!((px_u32[0], px_u32[1], px_u32[3]), (255, 0, 255));
        assert!((186..=190).contains(&px_u32[2]), "got {px_u32:?}");

        let mut raw_f16 = Vec::new();
        for v in [0.5f32, 0.25, 1.0, 1.0] {
            raw_f16.extend_from_slice(&f16::from_f32(v).to_be_bytes());
        }
        let xcf_f16 = build_xcf(
            b"v011\0",
            11,
            1,
            1,
            0,
            Some(550),
            0,
            &[],
            &[TestLayerSpec {
                name: "F16",
                w: 1,
                h: 1,
                kind: 1,
                bpp: 8,
                raw: &raw_f16,
                props: vec![],
                mask: None,
                effects: vec![],
            }],
        );
        let px_f16 = sample_tiled_pixel(
            &parse(&xcf_f16).unwrap().layers[0].raster.decode().unwrap(),
            0,
            0,
        );
        assert_eq!(px_f16, [128, 64, 255, 255]);

        // Test F32 layer with active F32 mask (bpp=4)
        let mut raw_f32_rgba = Vec::new();
        for v in [1.0f32, 0.0, 0.0, 1.0] {
            raw_f32_rgba.extend_from_slice(&v.to_be_bytes());
        }
        let mask_f32 = 0.5f32.to_be_bytes();
        let xcf_f32_mask = build_xcf(
            b"v012\0",
            12,
            1,
            1,
            0,
            Some(650),
            0,
            &[],
            &[TestLayerSpec {
                name: "F32Masked",
                w: 1,
                h: 1,
                kind: 1,
                bpp: 16,
                raw: &raw_f32_rgba,
                props: vec![],
                mask: Some((4, &mask_f32)),
                effects: vec![],
            }],
        );
        let px_f32_mask = sample_tiled_pixel(
            &parse(&xcf_f32_mask).unwrap().layers[0]
                .raster
                .decode()
                .unwrap(),
            0,
            0,
        );
        assert_eq!(px_f32_mask, [255, 0, 0, 128]);

        // Verify legacy v4/v5/v6 precision codes and rejection of legacy code 0 in v11.
        assert!(parse_precision(4, 0).unwrap().depth == Depth::U8);
        assert!(!parse_precision(4, 0).unwrap().linear);
        assert!(parse_precision(5, 0).unwrap().linear);
        assert!(parse_precision(6, 9).unwrap().depth == Depth::F32);
        assert!(!parse_precision(6, 9).unwrap().linear);
        assert!(parse_precision(11, 0).is_err());
    }

    #[test]
    fn xcf_nested_groups_item_path_and_active_vs_disabled_high_depth_masks() {
        let mut item_path_1_0 = Vec::new();
        push_u32_be(&mut item_path_1_0, 1);
        push_u32_be(&mut item_path_1_0, 0);

        let mut item_path_1_1 = Vec::new();
        push_u32_be(&mut item_path_1_1, 1);
        push_u32_be(&mut item_path_1_1, 1);

        let mut item_path_1_1_0 = Vec::new();
        push_u32_be(&mut item_path_1_1_0, 1);
        push_u32_be(&mut item_path_1_1_0, 1);
        push_u32_be(&mut item_path_1_1_0, 0);

        let mut item_path_1_2 = Vec::new();
        push_u32_be(&mut item_path_1_2, 1);
        push_u32_be(&mut item_path_1_2, 2);

        // 1x1 U16 non-linear RGBA pixel: (255, 128, 64, 200)
        let mut px_u16 = Vec::new();
        for v in [0xFFFFu16, 0x8000, 0x4000, 0xC800] {
            px_u16.extend_from_slice(&v.to_be_bytes());
        }
        // 16-bit mask: ~50% (0x8000 -> 128)
        let mask_u16 = 0x8000u16.to_be_bytes();

        let xcf = build_xcf(
            b"v012\0",
            12,
            1,
            1,
            0,
            Some(250), // U16 non-linear
            0,
            &[],
            &[
                TestLayerSpec {
                    name: "Top",
                    w: 1,
                    h: 1,
                    kind: 1,
                    bpp: 8,
                    raw: &px_u16,
                    props: vec![],
                    mask: None,
                    effects: vec![],
                },
                TestLayerSpec {
                    name: "OuterGroup",
                    w: 1,
                    h: 1,
                    kind: 1,
                    bpp: 8,
                    raw: &[],
                    props: vec![(PROP_GROUP_ITEM, vec![])],
                    mask: None,
                    effects: vec![],
                },
                TestLayerSpec {
                    name: "MaskedChild",
                    w: 1,
                    h: 1,
                    kind: 1,
                    bpp: 8,
                    raw: &px_u16,
                    props: vec![(PROP_ITEM_PATH, item_path_1_0)],
                    mask: Some((2, &mask_u16)), // PROP_APPLY_MASK omitted -> default true
                    effects: vec![],
                },
                TestLayerSpec {
                    name: "InnerGroup",
                    w: 1,
                    h: 1,
                    kind: 1,
                    bpp: 8,
                    raw: &[],
                    props: vec![
                        (PROP_GROUP_ITEM, vec![]),
                        (PROP_ITEM_PATH, item_path_1_1),
                        (PROP_VISIBLE, 0u32.to_be_bytes().to_vec()),
                        (PROP_FLOAT_OPACITY, 0.5f32.to_bits().to_be_bytes().to_vec()),
                    ],
                    mask: None,
                    effects: vec![],
                },
                TestLayerSpec {
                    name: "DisabledMaskChild",
                    w: 1,
                    h: 1,
                    kind: 1,
                    bpp: 8,
                    raw: &px_u16,
                    props: vec![
                        (PROP_ITEM_PATH, item_path_1_1_0),
                        (PROP_APPLY_MASK, 0u32.to_be_bytes().to_vec()),
                    ],
                    mask: Some((2, &mask_u16)),
                    effects: vec![],
                },
                TestLayerSpec {
                    name: "EmptyGroup",
                    w: 1,
                    h: 1,
                    kind: 1,
                    bpp: 8,
                    raw: &[],
                    props: vec![(PROP_GROUP_ITEM, vec![]), (PROP_ITEM_PATH, item_path_1_2)],
                    mask: None,
                    effects: vec![],
                },
                TestLayerSpec {
                    name: "Bottom",
                    w: 1,
                    h: 1,
                    kind: 1,
                    bpp: 8,
                    raw: &px_u16,
                    props: vec![],
                    mask: None,
                    effects: vec![],
                },
            ],
        );

        let doc = parse(&xcf).unwrap();
        assert_eq!(doc.groups.len(), 3);
        assert_eq!(doc.groups[0].name, "OuterGroup");
        assert_eq!(doc.groups[0].parent, None);
        assert_eq!(doc.groups[1].name, "InnerGroup");
        assert_eq!(doc.groups[1].parent, Some(0));
        assert!(!doc.groups[1].visible);
        assert_eq!(doc.groups[1].opacity, 128);
        assert_eq!(doc.groups[2].name, "EmptyGroup");
        assert_eq!(doc.groups[2].parent, Some(0));

        assert_eq!(doc.layers.len(), 4);
        assert_eq!(doc.layers[0].parent, None); // Top
        assert_eq!(doc.layers[1].parent, Some(0)); // MaskedChild
        assert_eq!(doc.layers[2].parent, Some(1)); // DisabledMaskChild
        assert_eq!(doc.layers[3].parent, None); // Bottom

        assert_eq!(
            doc.nodes,
            vec![
                Node::Layer(0),
                Node::Group(0),
                Node::Layer(1),
                Node::Group(1),
                Node::Layer(2),
                Node::Group(2),
                Node::Layer(3),
            ]
        );

        // MaskedChild: alpha 0xC8 (200) * mask 0x80 (128) / 255 = 100
        let masked_px = sample_tiled_pixel(&doc.layers[1].raster.decode().unwrap(), 0, 0);
        assert_eq!(masked_px, [255, 128, 64, 100]);

        // DisabledMaskChild: mask ignored -> alpha stays 200
        let unmasked_px = sample_tiled_pixel(&doc.layers[2].raster.decode().unwrap(), 0, 0);
        assert_eq!(unmasked_px, [255, 128, 64, 200]);
    }

    #[test]
    fn xcf_v20_and_v22_gimp3_nde_filters() {
        let raw = [10u8, 20, 30, 255];

        // v20 disabled filter -> allowed
        let v20_disabled = build_xcf(
            b"v020\0",
            20,
            1,
            1,
            0,
            Some(150),
            0,
            &[],
            &[TestLayerSpec {
                name: "Layer",
                w: 1,
                h: 1,
                kind: 1,
                bpp: 4,
                raw: &raw,
                props: vec![],
                mask: None,
                effects: vec![("Blur", "icon", "gegl:gaussian-blur", None, Some(false))],
            }],
        );
        assert!(parse(&v20_disabled).is_ok());

        // v20 enabled filter -> clear error naming the op
        let v20_enabled = build_xcf(
            b"v020\0",
            20,
            1,
            1,
            0,
            Some(150),
            0,
            &[],
            &[TestLayerSpec {
                name: "BlurLayer",
                w: 1,
                h: 1,
                kind: 1,
                bpp: 4,
                raw: &raw,
                props: vec![],
                mask: None,
                effects: vec![("Blur", "icon", "gegl:gaussian-blur", None, Some(true))],
            }],
        );
        let err = parse(&v20_enabled).err().unwrap();
        assert!(err.contains("gegl:gaussian-blur"), "unexpected err: {err}");

        // v22 disabled filter (4th op_version string) -> allowed
        let v22_disabled = build_xcf(
            b"v022\0",
            22,
            1,
            1,
            0,
            Some(150),
            0,
            &[],
            &[TestLayerSpec {
                name: "Layer",
                w: 1,
                h: 1,
                kind: 1,
                bpp: 4,
                raw: &raw,
                props: vec![],
                mask: None,
                effects: vec![("Drop", "icon", "gegl:dropshadow", Some("2.0"), Some(false))],
            }],
        );
        assert!(parse(&v22_disabled).is_ok());

        // v22 enabled filter (omitted PROP_VISIBLE defaults to enabled) -> error
        let v22_enabled = build_xcf(
            b"v022\0",
            22,
            1,
            1,
            0,
            Some(150),
            0,
            &[],
            &[TestLayerSpec {
                name: "ShadowLayer",
                w: 1,
                h: 1,
                kind: 1,
                bpp: 4,
                raw: &raw,
                props: vec![],
                mask: None,
                effects: vec![("Drop", "icon", "gegl:dropshadow", Some("2.0"), None)],
            }],
        );
        let err22 = parse(&v22_enabled).err().unwrap();
        assert!(err22.contains("gegl:dropshadow"), "unexpected err: {err22}");
    }

    #[test]
    fn xcf_gz_icc_parasites_and_blend_modes() {
        let p3_icc = moxcms::ColorProfile::new_display_p3().encode().unwrap();
        let mut parasite = Vec::new();
        push_xcf_string(&mut parasite, "icc-profile");
        push_u32_be(&mut parasite, 0); // flags
        push_u32_be(&mut parasite, p3_icc.len() as u32);
        parasite.extend_from_slice(&p3_icc);

        let raw = [120u8, 200, 60, 240];
        let xcf = build_xcf(
            b"v011\0",
            11,
            1,
            1,
            0,
            Some(150),
            0,
            &[(PROP_PARASITES, parasite)],
            &[TestLayerSpec {
                name: "P3",
                w: 1,
                h: 1,
                kind: 1,
                bpp: 4,
                raw: &raw,
                props: vec![(PROP_MODE, 48u32.to_be_bytes().to_vec())], // VividLight
                mask: None,
                effects: vec![],
            }],
        );

        // Wrap XCF in gzip (.xcf.gz)
        let mut gz = GzEncoder::new(Vec::new(), flate2::Compression::default());
        gz.write_all(&xcf).unwrap();
        let xcf_gz = gz.finish().unwrap();

        let doc = parse(&xcf_gz).unwrap();
        assert_eq!(doc.layers[0].blend_mode, BlendMode::VividLight);
        let px = sample_tiled_pixel(&doc.layers[0].raster.decode().unwrap(), 0, 0);
        assert_eq!(px[3], 240);
        assert_ne!(&px[..3], &[120, 200, 60]);

        // Blend mode spot-checks
        assert_eq!(map_blend_mode(0).unwrap(), BlendMode::Normal);
        assert_eq!(map_blend_mode(23).unwrap(), BlendMode::Overlay);
        assert_eq!(map_blend_mode(28).unwrap(), BlendMode::Normal);
        assert_eq!(map_blend_mode(52).unwrap(), BlendMode::Exclusion);
        assert_eq!(map_blend_mode(53).unwrap(), BlendMode::LinearBurn);
        assert_eq!(map_blend_mode(54).unwrap(), BlendMode::DarkerColor);
        assert_eq!(map_blend_mode(55).unwrap(), BlendMode::LighterColor);
        assert_eq!(map_blend_mode(56).unwrap(), BlendMode::Luminosity);
        assert_eq!(map_blend_mode(61).unwrap(), BlendMode::PassThrough);
        assert!(map_blend_mode(20).is_err()); // Grain Extract
        assert!(map_blend_mode(22).is_err()); // Color Erase
        assert!(map_blend_mode(24).is_err()); // LCh Hue
        assert!(map_blend_mode(58).is_err()); // Erase
        assert!(map_blend_mode(62).is_err()); // Replace
    }
}
