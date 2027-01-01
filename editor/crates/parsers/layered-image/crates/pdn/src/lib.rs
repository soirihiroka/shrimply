mod nrbf;

use std::collections::HashMap;
use std::io::{BufReader, Cursor, Read, Seek, SeekFrom};
use std::sync::{Arc, Mutex};

use ika_compositing::layers::{LayerPixels, validate_canvas};
use nrbf::{NrbfDocument, Object, Value};
use shrimply_asset::ReadSeek;
use shrimply_layered_image_common::color::bgra_to_rgba_in_place;
use shrimply_layered_image_common::io::{gzip_decompress_exact, parse_xml};
use shrimply_layered_image_common::pixels::{empty_pixels, pack_canvas_rgba_owned, try_vec_zeroed};
pub use shrimply_layered_image_common::{BlendMode, Group, Node};

const MAX_XML_HEADER_BYTES: usize = 16 * 1024 * 1024;
const MAX_CHUNKS_PER_BLOCK: u64 = 1_000_000;

pub type Document = shrimply_layered_image_common::Document<Raster>;
pub type Layer = shrimply_layered_image_common::Layer<Raster>;

pub struct Raster {
    canvas_w: u32,
    canvas_h: u32,
    surface_w: u32,
    surface_h: u32,
    stride: usize,
    slice_offset: usize,
    storage: BlockStorage,
}

enum DeferredSource {
    File(Arc<Mutex<Box<dyn ReadSeek>>>),
    Memory(Arc<[u8]>),
}

impl DeferredSource {
    fn read_at(&self, offset: u64, dst: &mut [u8]) -> Result<(), String> {
        match self {
            Self::File(reader) => {
                let mut guard = reader
                    .lock()
                    .map_err(|_| "Paint.NET reader lock poisoned".to_string())?;
                guard
                    .seek(SeekFrom::Start(offset))
                    .map_err(|e| format!("failed to seek Paint.NET stream: {e}"))?;
                guard
                    .read_exact(dst)
                    .map_err(|e| format!("failed to read Paint.NET stream: {e}"))?;
                Ok(())
            }
            Self::Memory(bytes) => {
                let start = usize::try_from(offset).map_err(|_| "Paint.NET offset overflow")?;
                let end = start
                    .checked_add(dst.len())
                    .ok_or("Paint.NET offset overflow")?;
                if end > bytes.len() {
                    return Err("unexpected end of Paint.NET deferred data".into());
                }
                dst.copy_from_slice(&bytes[start..end]);
                Ok(())
            }
        }
    }
}

#[derive(Clone, Copy)]
struct ChunkRef {
    chunk_number: u32,
    offset: u64,
    data_size: usize,
}

#[derive(Clone)]
enum BlockEncoding {
    GzipChunks {
        chunk_size: u32,
        chunks: Vec<ChunkRef>,
    },
    Raw {
        offset: u64,
    },
}

#[derive(Clone)]
struct IndexedBlock {
    length: usize,
    encoding: BlockEncoding,
}

enum BlockStorage {
    Deferred {
        source: Arc<DeferredSource>,
        block: IndexedBlock,
    },
    Inline(Arc<[u8]>),
}

impl Raster {
    pub fn decode(&self) -> Result<LayerPixels, String> {
        if self.surface_w == 0 || self.surface_h == 0 {
            return Ok(empty_pixels());
        }
        let row_bytes = (self.surface_w as usize)
            .checked_mul(4)
            .ok_or("Paint.NET surface row size overflow")?;
        let needed_bytes = (self.surface_h as usize)
            .checked_mul(self.stride)
            .ok_or("Paint.NET surface buffer size overflow")?;

        let raw_block: Vec<u8> = match &self.storage {
            BlockStorage::Inline(bytes) => {
                let end = self
                    .slice_offset
                    .checked_add(needed_bytes)
                    .ok_or("Paint.NET inline buffer offset overflow")?;
                if end > bytes.len() {
                    return Err("Paint.NET inline pixel buffer is truncated".into());
                }
                bytes[self.slice_offset..end].to_vec()
            }
            BlockStorage::Deferred { source, block } => {
                const MAX_DEFERRED_BLOCK_BYTES: usize = 512 * 1024 * 1024;
                if block.length > MAX_DEFERRED_BLOCK_BYTES {
                    return Err("Paint.NET MemoryBlock exceeds size limit".into());
                }
                let mut full = try_vec_zeroed(block.length)?;
                match &block.encoding {
                    BlockEncoding::Raw { offset } => {
                        source.read_at(*offset, &mut full)?;
                    }
                    BlockEncoding::GzipChunks { chunk_size, chunks } => {
                        let cs = *chunk_size as usize;
                        let mut compressed = Vec::new();
                        for chunk in chunks {
                            compressed.clear();
                            compressed
                                .try_reserve(chunk.data_size)
                                .map_err(|e| e.to_string())?;
                            compressed.resize(chunk.data_size, 0);
                            source.read_at(chunk.offset, &mut compressed)?;

                            let chunk_off = (chunk.chunk_number as usize)
                                .checked_mul(cs)
                                .ok_or("Paint.NET chunk offset overflow")?;
                            if chunk_off >= block.length {
                                return Err("Paint.NET chunk index out of range".into());
                            }
                            let expected = (block.length - chunk_off).min(cs);
                            let out = gzip_decompress_exact(&compressed[..], expected)?;
                            full[chunk_off..chunk_off + expected].copy_from_slice(&out);
                        }
                    }
                }
                if self.slice_offset == 0 && full.len() == needed_bytes {
                    full
                } else {
                    let end = self
                        .slice_offset
                        .checked_add(needed_bytes)
                        .ok_or("Paint.NET surface slice overflow")?;
                    if end > full.len() {
                        return Err("Paint.NET surface extends past MemoryBlock".into());
                    }
                    full[self.slice_offset..end].to_vec()
                }
            }
        };

        let mut rgba = if self.stride == row_bytes {
            raw_block
        } else {
            let tight_len = row_bytes
                .checked_mul(self.surface_h as usize)
                .ok_or("Paint.NET RGBA buffer overflow")?;
            let mut tight = Vec::new();
            tight
                .try_reserve_exact(tight_len)
                .map_err(|e| e.to_string())?;
            for row in 0..self.surface_h as usize {
                let start = row * self.stride;
                tight.extend_from_slice(&raw_block[start..start + row_bytes]);
            }
            tight
        };

        bgra_to_rgba_in_place(&mut rgba);
        pack_canvas_rgba_owned(
            self.canvas_w,
            self.canvas_h,
            0,
            0,
            self.surface_w,
            self.surface_h,
            rgba,
        )
    }
}

pub fn parse_reader(mut reader: Box<dyn ReadSeek>) -> Result<Document, String> {
    reader
        .seek(SeekFrom::Start(0))
        .map_err(|e| format!("failed to seek Paint.NET header: {e}"))?;

    let mut magic = [0u8; 4];
    reader
        .read_exact(&mut magic)
        .map_err(|e| format!("failed to read Paint.NET header: {e}"))?;

    let gzipped_nrbf = if &magic == b"PDN3" {
        let mut len_bytes = [0u8; 3];
        reader
            .read_exact(&mut len_bytes)
            .map_err(|e| format!("failed to read Paint.NET XML header length: {e}"))?;
        let xml_len = usize::from(len_bytes[0])
            | (usize::from(len_bytes[1]) << 8)
            | (usize::from(len_bytes[2]) << 16);
        if xml_len > MAX_XML_HEADER_BYTES {
            return Err("Paint.NET XML header exceeds size limit".into());
        }
        let xml_bytes = shrimply_layered_image_common::io::read_exact_vec(&mut *reader, xml_len)?;
        let xml_doc = parse_xml(&xml_bytes)?;
        if xml_doc.root_element().tag_name().name() != "pdnImage" {
            return Err("invalid Paint.NET XML header root element".into());
        }

        let mut marker = [0u8; 2];
        reader
            .read_exact(&mut marker)
            .map_err(|e| format!("failed to read Paint.NET body marker: {e}"))?;
        match marker {
            [0x00, 0x01] => false,
            [0x1F, 0x8B] => {
                reader
                    .seek(SeekFrom::Current(-2))
                    .map_err(|e| format!("failed to rewind Paint.NET gzip marker: {e}"))?;
                true
            }
            _ => {
                return Err(format!(
                    "unsupported Paint.NET body format marker {:02X} {:02X}",
                    marker[0], marker[1]
                ));
            }
        }
    } else if magic[0] == 0x1F && magic[1] == 0x8B {
        reader
            .seek(SeekFrom::Start(0))
            .map_err(|e| format!("failed to rewind legacy Paint.NET stream: {e}"))?;
        true
    } else {
        return Err("not a valid Paint.NET (.pdn) file".into());
    };

    let (nrbf_doc, deferred_source, indexed_blocks) = if !gzipped_nrbf {
        let mut buf_reader = BufReader::new(reader);
        let nrbf_doc = nrbf::parse(&mut buf_reader)?;
        let (source, indexed) = index_file_deferred(buf_reader, &nrbf_doc.deferred_memory_blocks)?;
        (nrbf_doc, source, indexed)
    } else {
        let mut buf_reader = BufReader::new(reader);
        let (nrbf_doc, tail) = {
            let mut gz = flate2::bufread::GzDecoder::new(&mut buf_reader);
            let doc = nrbf::parse(&mut gz)?;
            const MAX_PDN_GZIP_TAIL: usize = 512 * 1024 * 1024;
            let mut tail = Vec::new();
            gz.take(MAX_PDN_GZIP_TAIL as u64 + 1)
                .read_to_end(&mut tail)
                .map_err(|e| format!("failed to finish Paint.NET gzip stream: {e}"))?;
            if tail.len() > MAX_PDN_GZIP_TAIL {
                return Err("Paint.NET gzip payload exceeds size limit".into());
            }
            (doc, tail)
        };
        if !tail.is_empty() {
            let mut cursor = Cursor::new(&tail);
            let indexed = index_deferred_blocks(&mut cursor, 0, &nrbf_doc.deferred_memory_blocks)?;
            let source = Arc::new(DeferredSource::Memory(Arc::from(tail)));
            (nrbf_doc, source, indexed)
        } else {
            let (source, indexed) =
                index_file_deferred(buf_reader, &nrbf_doc.deferred_memory_blocks)?;
            (nrbf_doc, source, indexed)
        }
    };

    build_document(&nrbf_doc, &deferred_source, &indexed_blocks)
}

fn index_file_deferred(
    mut buf_reader: BufReader<Box<dyn ReadSeek>>,
    deferred_blocks: &[(i32, u64)],
) -> Result<(Arc<DeferredSource>, HashMap<i32, IndexedBlock>), String> {
    let deferred_start = buf_reader
        .stream_position()
        .map_err(|e| format!("failed to locate Paint.NET deferred blocks: {e}"))?;
    let mut reader = buf_reader.into_inner();
    let indexed = index_deferred_blocks(&mut *reader, deferred_start, deferred_blocks)?;
    let source = Arc::new(DeferredSource::File(Arc::new(Mutex::new(reader))));
    Ok((source, indexed))
}

fn index_deferred_blocks<R: Read + Seek + ?Sized>(
    reader: &mut R,
    start_offset: u64,
    deferred_blocks: &[(i32, u64)],
) -> Result<HashMap<i32, IndexedBlock>, String> {
    let mut indexed = HashMap::with_capacity(deferred_blocks.len());
    if deferred_blocks.is_empty() {
        return Ok(indexed);
    }

    let end_offset = reader
        .seek(SeekFrom::End(0))
        .map_err(|e| format!("failed to determine Paint.NET stream length: {e}"))?;
    reader
        .seek(SeekFrom::Start(start_offset))
        .map_err(|e| format!("failed to seek Paint.NET deferred blocks: {e}"))?;

    for &(object_id, length_u64) in deferred_blocks {
        let length = usize::try_from(length_u64)
            .map_err(|_| format!("Paint.NET MemoryBlock size {length_u64} exceeds memory"))?;
        let mut version_buf = [0u8; 1];
        reader
            .read_exact(&mut version_buf)
            .map_err(|e| format!("unexpected end of Paint.NET MemoryBlock header: {e}"))?;
        let format_version = version_buf[0];

        let encoding = match format_version {
            0 => {
                let chunk_size = read_u32_be(reader)?;
                if chunk_size == 0 {
                    return Err("Paint.NET MemoryBlock chunkSize cannot be zero".into());
                }
                let chunk_count = length_u64.div_ceil(u64::from(chunk_size));
                if chunk_count > MAX_CHUNKS_PER_BLOCK {
                    return Err("Paint.NET MemoryBlock chunk count exceeds limit".into());
                }
                let cur_pos = reader
                    .stream_position()
                    .map_err(|e| format!("could not get Paint.NET position: {e}"))?;
                let end_pos = reader
                    .seek(SeekFrom::End(0))
                    .map_err(|e| format!("could not measure Paint.NET stream: {e}"))?;
                reader
                    .seek(SeekFrom::Start(cur_pos))
                    .map_err(|e| format!("could not restore Paint.NET position: {e}"))?;
                let remaining = end_pos.saturating_sub(cur_pos);
                if chunk_count.saturating_mul(8) > remaining {
                    return Err(
                        "Paint.NET MemoryBlock chunk count exceeds remaining file size".into(),
                    );
                }
                let mut chunks = Vec::with_capacity(chunk_count as usize);
                let mut seen = vec![false; chunk_count as usize];
                for _ in 0..chunk_count {
                    let chunk_number = read_u32_be(reader)?;
                    if u64::from(chunk_number) >= chunk_count {
                        return Err(format!(
                            "Paint.NET chunk number {chunk_number} out of range (count {chunk_count})"
                        ));
                    }
                    if seen[chunk_number as usize] {
                        return Err(format!("duplicate Paint.NET chunk number {chunk_number}"));
                    }
                    seen[chunk_number as usize] = true;
                    let data_size_u32 = read_u32_be(reader)?;
                    let data_offset = reader
                        .stream_position()
                        .map_err(|e| format!("failed to read Paint.NET chunk offset: {e}"))?;
                    let next_offset = data_offset
                        .checked_add(u64::from(data_size_u32))
                        .ok_or("Paint.NET chunk offset overflow")?;
                    if next_offset > end_offset {
                        return Err("Paint.NET gzip chunk extends past end of file".into());
                    }
                    reader
                        .seek(SeekFrom::Start(next_offset))
                        .map_err(|e| format!("failed to skip Paint.NET chunk data: {e}"))?;
                    chunks.push(ChunkRef {
                        chunk_number,
                        offset: data_offset,
                        data_size: data_size_u32 as usize,
                    });
                }
                BlockEncoding::GzipChunks { chunk_size, chunks }
            }
            1 => {
                let data_offset = reader
                    .stream_position()
                    .map_err(|e| format!("failed to read Paint.NET raw block offset: {e}"))?;
                let next_offset = data_offset
                    .checked_add(length_u64)
                    .ok_or("Paint.NET raw block offset overflow")?;
                if next_offset > end_offset {
                    return Err("Paint.NET raw MemoryBlock extends past end of file".into());
                }
                reader
                    .seek(SeekFrom::Start(next_offset))
                    .map_err(|e| format!("failed to skip Paint.NET raw block: {e}"))?;
                BlockEncoding::Raw {
                    offset: data_offset,
                }
            }
            other => {
                return Err(format!(
                    "unsupported Paint.NET MemoryBlock formatVersion {other}"
                ));
            }
        };

        indexed.insert(object_id, IndexedBlock { length, encoding });
    }

    Ok(indexed)
}

fn read_u32_be<R: Read + ?Sized>(reader: &mut R) -> Result<u32, String> {
    let mut buf = [0u8; 4];
    reader
        .read_exact(&mut buf)
        .map_err(|e| format!("unexpected end of Paint.NET chunk header: {e}"))?;
    Ok(u32::from_be_bytes(buf))
}

fn build_document(
    doc: &NrbfDocument,
    deferred_source: &Arc<DeferredSource>,
    indexed_blocks: &HashMap<i32, IndexedBlock>,
) -> Result<Document, String> {
    let root = doc.get_object(doc.root_id)?;
    let width = required_u32(root, "width")?;
    let height = required_u32(root, "height")?;
    validate_canvas(width, height)?;

    let layers_val = root
        .field("layers")
        .ok_or_else(|| "Paint.NET document is missing layers".to_string())?;
    let layers_obj = doc.resolve_object(layers_val)?;
    let items_val = layers_obj
        .field("_items")
        .ok_or_else(|| "Paint.NET LayerList is missing _items".to_string())?;
    let Value::Array(items) = doc.resolve(items_val)? else {
        return Err("Paint.NET LayerList._items is not an array".into());
    };
    let layer_count = layers_obj
        .field("_size")
        .and_then(Value::as_i64)
        .map(|s| usize::try_from(s).map_err(|_| format!("invalid Paint.NET layer count {s}")))
        .transpose()?
        .unwrap_or(items.len());
    if layer_count > items.len() {
        return Err("Paint.NET LayerList._size exceeds _items length".into());
    }

    let mut output = Document::new(width, height);
    let mut inline = std::collections::HashSet::new();
    let mut has_deferred = false;
    // Paint.NET stores layers bottom-to-top.
    for item in items[..layer_count].iter().rev() {
        let resolved = doc.resolve(item)?;
        if matches!(resolved, Value::Null) {
            continue;
        }
        let Value::Object(layer_obj) = resolved else {
            return Err("Paint.NET layer entry is not an object".into());
        };
        if !layer_obj.class_name.contains("BitmapLayer") {
            return Err(format!(
                "unsupported Paint.NET layer type {:?}",
                layer_obj.class_name
            ));
        }

        let (name, visible, opacity) = extract_layer_properties(doc, layer_obj)?;
        let blend_mode = extract_blend_mode(doc, layer_obj)?;

        let surface_val = layer_obj
            .field("surface")
            .ok_or_else(|| format!("Paint.NET layer {name:?} is missing surface"))?;
        let surface_obj = doc.resolve_object(surface_val)?;
        let surface_w = required_u32(surface_obj, "width")?;
        let surface_h = required_u32(surface_obj, "height")?;
        let stride_u32 = required_u32(surface_obj, "stride")?;
        let stride = stride_u32 as usize;
        let min_stride = (surface_w as usize)
            .checked_mul(4)
            .ok_or("Paint.NET surface width overflow")?;
        if stride < min_stride {
            return Err(format!(
                "invalid Paint.NET surface stride {stride} for width {surface_w}"
            ));
        }
        let scan0_val = surface_obj
            .field("scan0")
            .ok_or_else(|| format!("Paint.NET layer {name:?} surface is missing scan0"))?;
        let (slice_offset, storage) =
            resolve_memory_block(doc, scan0_val, deferred_source, indexed_blocks)?;

        match &storage {
            BlockStorage::Inline(bytes) => {
                if inline.insert(bytes.as_ptr()) {
                    output.retained_bytes += bytes.len();
                }
            }
            BlockStorage::Deferred { .. } => has_deferred = true,
        }
        output.push_layer(Layer {
            name,
            parent: None,
            raster: Raster {
                canvas_w: width,
                canvas_h: height,
                surface_w,
                surface_h,
                stride,
                slice_offset,
                storage,
            },
            visible,
            opacity,
            blend_mode,
            clipped: false,
        });
    }

    if has_deferred && let DeferredSource::Memory(bytes) = deferred_source.as_ref() {
        output.retained_bytes += bytes.len();
    }
    Ok(output)
}

fn extract_layer_properties(
    doc: &NrbfDocument,
    layer_obj: &Object,
) -> Result<(String, bool, u8), String> {
    let props_val = layer_obj.field_exact("Layer+properties").or_else(|| {
        layer_obj.fields.iter().find_map(|(_, v)| {
            let Ok(obj) = doc.resolve_object(v) else {
                return None;
            };
            if obj.class_name.ends_with("LayerProperties")
                && !obj.class_name.contains("BitmapLayerProperties")
            {
                Some(v)
            } else {
                None
            }
        })
    });
    let Some(props_val) = props_val else {
        return Err("Paint.NET layer is missing LayerProperties".into());
    };
    let props = doc.resolve_object(props_val)?;

    let name = match props.field("name") {
        Some(v) => match doc.resolve(v)? {
            Value::String(s) => s.clone(),
            Value::Null => String::new(),
            _ => return Err("Paint.NET layer name is not a string".into()),
        },
        None => String::new(),
    };
    let visible = props
        .field("visible")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let opacity = props
        .field("opacity")
        .and_then(Value::as_u8)
        .unwrap_or(u8::MAX);
    Ok((name, visible, opacity))
}

fn extract_blend_mode(doc: &NrbfDocument, layer_obj: &Object) -> Result<BlendMode, String> {
    let props_val = layer_obj
        .field_exact("BitmapLayer+properties")
        .or_else(|| layer_obj.field_exact("properties"))
        .and_then(|v| {
            let obj = doc.resolve_object(v).ok()?;
            obj.class_name
                .contains("BitmapLayerProperties")
                .then_some(v)
        })
        .or_else(|| {
            layer_obj.fields.iter().find_map(|(_, v)| {
                let obj = doc.resolve_object(v).ok()?;
                obj.class_name
                    .contains("BitmapLayerProperties")
                    .then_some(v)
            })
        });

    let Some(props_val) = props_val else {
        return Ok(BlendMode::Normal);
    };
    let props = doc.resolve_object(props_val)?;
    let Some(blend_val) = props.field("blendOp") else {
        return Ok(BlendMode::Normal);
    };
    let resolved = doc.resolve(blend_val)?;
    if matches!(resolved, Value::Null) {
        return Ok(BlendMode::Normal);
    }
    let Value::Object(blend_obj) = resolved else {
        return Err("Paint.NET blendOp is not an object".into());
    };
    parse_blend_op(&blend_obj.class_name)
}

fn parse_blend_op(class_name: &str) -> Result<BlendMode, String> {
    let short = class_name.rsplit(['+', '.']).next().unwrap_or(class_name);
    use BlendMode::*;
    Ok(match short {
        "NormalBlendOp" => Normal,
        "MultiplyBlendOp" => Multiply,
        "AdditiveBlendOp" => Add,
        "ColorBurnBlendOp" => ColorBurn,
        "ColorDodgeBlendOp" => ColorDodge,
        "ReflectBlendOp" => Reflect,
        "OverlayBlendOp" => Overlay,
        "DifferenceBlendOp" => Difference,
        "LightenBlendOp" => Lighten,
        "DarkenBlendOp" => Darken,
        "ScreenBlendOp" => Screen,
        other => return Err(format!("unsupported Paint.NET blend mode {other:?}")),
    })
}

fn resolve_memory_block(
    doc: &NrbfDocument,
    val: &Value,
    deferred_source: &Arc<DeferredSource>,
    indexed_blocks: &HashMap<i32, IndexedBlock>,
) -> Result<(usize, BlockStorage), String> {
    let mut current_id = match val {
        Value::Ref(id) => *id,
        _ => return Err("Paint.NET scan0 is not a MemoryBlock reference".into()),
    };
    let mut total_offset = 0usize;

    for _ in 0..16 {
        let obj = doc.get_object(current_id)?;
        let has_parent = obj
            .field("hasParent")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if has_parent {
            let parent_offset_raw = obj
                .field("parentOffset64")
                .or_else(|| obj.field("parentOffset"))
                .or_else(|| obj.field("parentOffset32"))
                .and_then(Value::as_i64)
                .unwrap_or(0);
            let parent_offset = usize::try_from(parent_offset_raw)
                .map_err(|_| format!("invalid Paint.NET parentOffset {parent_offset_raw}"))?;
            total_offset = total_offset
                .checked_add(parent_offset)
                .ok_or("Paint.NET MemoryBlock parent offset overflow")?;
            let parent_val = obj
                .field("parent")
                .ok_or_else(|| "Paint.NET child MemoryBlock missing parent".to_string())?;
            current_id = match parent_val {
                Value::Ref(id) => *id,
                _ => return Err("Paint.NET MemoryBlock parent is not a reference".into()),
            };
            continue;
        }

        let deferred = obj
            .field("deferred")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if deferred {
            let block = indexed_blocks
                .get(&current_id)
                .ok_or_else(|| format!("missing deferred Paint.NET MemoryBlock {current_id}"))?
                .clone();
            return Ok((
                total_offset,
                BlockStorage::Deferred {
                    source: Arc::clone(deferred_source),
                    block,
                },
            ));
        }
        let bytes_val = obj
            .field("bytes")
            .ok_or_else(|| "Paint.NET inline MemoryBlock missing bytes".to_string())?;
        let Value::ByteArray(bytes) = doc.resolve(bytes_val)? else {
            return Err("Paint.NET inline MemoryBlock.bytes is not a byte array".into());
        };
        return Ok((total_offset, BlockStorage::Inline(Arc::clone(bytes))));
    }

    Err("Paint.NET MemoryBlock parent chain too deep".into())
}

fn required_u32(obj: &Object, field: &str) -> Result<u32, String> {
    let raw = obj.field(field).and_then(Value::as_i64).ok_or_else(|| {
        format!(
            "Paint.NET {} is missing integer field {field}",
            obj.class_name
        )
    })?;
    u32::try_from(raw).map_err(|_| format!("invalid Paint.NET {field} value {raw}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::GzEncoder;
    use ika_compositing::layers::LayerLayout;
    use std::io::Write;

    fn push_7bit(out: &mut Vec<u8>, mut v: usize) {
        loop {
            let mut b = (v & 0x7F) as u8;
            v >>= 7;
            if v != 0 {
                b |= 0x80;
            }
            out.push(b);
            if v == 0 {
                break;
            }
        }
    }

    fn push_str(out: &mut Vec<u8>, s: &str) {
        push_7bit(out, s.len());
        out.extend_from_slice(s.as_bytes());
    }

    fn gzip(data: &[u8]) -> Vec<u8> {
        let mut enc = GzEncoder::new(Vec::new(), flate2::Compression::default());
        enc.write_all(data).unwrap();
        enc.finish().unwrap()
    }

    fn unpack_rgba(pixels: LayerPixels) -> ([u32; 2], [u32; 2], Vec<u8>) {
        match pixels.layout {
            LayerLayout::Rgba { region, .. } => (region.origin, region.size, pixels.bytes),
            LayerLayout::Tiles => panic!("expected Rgba layout for PDN"),
        }
    }

    enum TestMemBlock<'a> {
        Deferred { len: i64 },
        Inline(&'a [u8]),
        ChildOfInline { parent_bytes: &'a [u8], offset: i64 },
    }

    struct TestPdnLayer<'a> {
        name: &'a str,
        visible: bool,
        opacity: u8,
        blend_op: &'a str,
        w: i32,
        h: i32,
        stride: i32,
        block: TestMemBlock<'a>,
    }

    fn build_nrbf_document(width: i32, height: i32, layers: &[TestPdnLayer<'_>]) -> Vec<u8> {
        let mut s = Vec::new();
        let mut next_id = 10i32;
        let mut alloc = || {
            let id = next_id;
            next_id += 1;
            id
        };

        // SerializedStreamHeader (root=1)
        s.push(0);
        s.extend_from_slice(&1i32.to_le_bytes());
        s.extend_from_slice(&(-1i32).to_le_bytes());
        s.extend_from_slice(&1i32.to_le_bytes());
        s.extend_from_slice(&0i32.to_le_bytes());

        // BinaryLibrary (id=2)
        s.push(12);
        s.extend_from_slice(&2i32.to_le_bytes());
        push_str(&mut s, "PaintDotNet.Data");

        let layer_list_id = alloc();
        let items_arr_id = alloc();

        // Root Document (id=1)
        s.push(5);
        s.extend_from_slice(&1i32.to_le_bytes());
        push_str(&mut s, "PaintDotNet.Document");
        s.extend_from_slice(&3i32.to_le_bytes());
        push_str(&mut s, "width");
        push_str(&mut s, "height");
        push_str(&mut s, "layers");
        s.extend_from_slice(&[0, 0, 2]); // Int32, Int32, Object
        s.extend_from_slice(&[8, 8]);
        s.extend_from_slice(&2i32.to_le_bytes());
        s.extend_from_slice(&width.to_le_bytes());
        s.extend_from_slice(&height.to_le_bytes());
        s.push(9);
        s.extend_from_slice(&layer_list_id.to_le_bytes());

        // LayerList
        s.push(5);
        s.extend_from_slice(&layer_list_id.to_le_bytes());
        push_str(&mut s, "PaintDotNet.LayerList");
        s.extend_from_slice(&2i32.to_le_bytes());
        push_str(&mut s, "_items");
        push_str(&mut s, "_size");
        s.extend_from_slice(&[5, 0]); // ObjectArray, Int32
        s.push(8);
        s.extend_from_slice(&2i32.to_le_bytes());
        s.push(9);
        s.extend_from_slice(&items_arr_id.to_le_bytes());
        s.extend_from_slice(&(layers.len() as i32).to_le_bytes());

        let layer_ids: Vec<i32> = (0..layers.len()).map(|_| alloc()).collect();

        // ArraySingleObject (_items) with extra trailing null slot to verify _size handling
        s.push(16);
        s.extend_from_slice(&items_arr_id.to_le_bytes());
        s.extend_from_slice(&((layers.len() + 1) as i32).to_le_bytes());
        for &lid in &layer_ids {
            s.push(9);
            s.extend_from_slice(&lid.to_le_bytes());
        }
        s.push(10); // trailing null beyond _size

        for (i, layer) in layers.iter().enumerate() {
            let lid = layer_ids[i];
            let lprops_id = alloc();
            let bprops_id = alloc();
            let blend_id = alloc();
            let surf_id = alloc();
            let scan0_id = alloc();
            let name_str_id = alloc();

            // BitmapLayer
            s.push(5);
            s.extend_from_slice(&lid.to_le_bytes());
            push_str(&mut s, "PaintDotNet.BitmapLayer");
            s.extend_from_slice(&3i32.to_le_bytes());
            push_str(&mut s, "Layer+properties");
            push_str(&mut s, "properties");
            push_str(&mut s, "surface");
            s.extend_from_slice(&[2, 2, 2]);
            s.extend_from_slice(&2i32.to_le_bytes());
            for rid in [lprops_id, bprops_id, surf_id] {
                s.push(9);
                s.extend_from_slice(&rid.to_le_bytes());
            }

            // Layer+LayerProperties
            s.push(5);
            s.extend_from_slice(&lprops_id.to_le_bytes());
            push_str(&mut s, "PaintDotNet.Layer+LayerProperties");
            s.extend_from_slice(&3i32.to_le_bytes());
            push_str(&mut s, "name");
            push_str(&mut s, "visible");
            push_str(&mut s, "opacity");
            s.extend_from_slice(&[1, 0, 0]); // String, Bool, Byte
            s.extend_from_slice(&[1, 2]);
            s.extend_from_slice(&2i32.to_le_bytes());
            s.push(6);
            s.extend_from_slice(&name_str_id.to_le_bytes());
            push_str(&mut s, layer.name);
            s.push(u8::from(layer.visible));
            s.push(layer.opacity);

            // BitmapLayer+BitmapLayerProperties
            s.push(5);
            s.extend_from_slice(&bprops_id.to_le_bytes());
            push_str(&mut s, "PaintDotNet.BitmapLayer+BitmapLayerProperties");
            s.extend_from_slice(&1i32.to_le_bytes());
            push_str(&mut s, "blendOp");
            s.push(2);
            s.extend_from_slice(&2i32.to_le_bytes());
            s.push(9);
            s.extend_from_slice(&blend_id.to_le_bytes());

            // BlendOp
            s.push(5);
            s.extend_from_slice(&blend_id.to_le_bytes());
            push_str(&mut s, layer.blend_op);
            s.extend_from_slice(&0i32.to_le_bytes());
            s.extend_from_slice(&2i32.to_le_bytes());

            // Surface
            s.push(5);
            s.extend_from_slice(&surf_id.to_le_bytes());
            push_str(&mut s, "PaintDotNet.Surface");
            s.extend_from_slice(&4i32.to_le_bytes());
            push_str(&mut s, "width");
            push_str(&mut s, "height");
            push_str(&mut s, "stride");
            push_str(&mut s, "scan0");
            s.extend_from_slice(&[0, 0, 0, 2]);
            s.extend_from_slice(&[8, 8, 8]);
            s.extend_from_slice(&2i32.to_le_bytes());
            s.extend_from_slice(&layer.w.to_le_bytes());
            s.extend_from_slice(&layer.h.to_le_bytes());
            s.extend_from_slice(&layer.stride.to_le_bytes());
            s.push(9);
            s.extend_from_slice(&scan0_id.to_le_bytes());

            // MemoryBlock
            match layer.block {
                TestMemBlock::Deferred { len } => {
                    s.push(5);
                    s.extend_from_slice(&scan0_id.to_le_bytes());
                    push_str(&mut s, "PaintDotNet.MemoryBlock");
                    s.extend_from_slice(&3i32.to_le_bytes());
                    push_str(&mut s, "hasParent");
                    push_str(&mut s, "deferred");
                    push_str(&mut s, "length64");
                    s.extend_from_slice(&[0, 0, 0]);
                    s.extend_from_slice(&[1, 1, 9]); // Bool, Bool, Int64
                    s.extend_from_slice(&2i32.to_le_bytes());
                    s.push(0); // hasParent = false
                    s.push(1); // deferred = true
                    s.extend_from_slice(&len.to_le_bytes());
                }
                TestMemBlock::Inline(bytes) => {
                    let arr_id = alloc();
                    s.push(5);
                    s.extend_from_slice(&scan0_id.to_le_bytes());
                    push_str(&mut s, "PaintDotNet.MemoryBlock");
                    s.extend_from_slice(&3i32.to_le_bytes());
                    push_str(&mut s, "hasParent");
                    push_str(&mut s, "deferred");
                    push_str(&mut s, "bytes");
                    s.extend_from_slice(&[0, 0, 7]);
                    s.extend_from_slice(&[1, 1, 2]); // Bool, Bool, PrimArr(Byte)
                    s.extend_from_slice(&2i32.to_le_bytes());
                    s.push(0);
                    s.push(0);
                    s.push(9);
                    s.extend_from_slice(&arr_id.to_le_bytes());

                    s.push(15);
                    s.extend_from_slice(&arr_id.to_le_bytes());
                    s.extend_from_slice(&(bytes.len() as i32).to_le_bytes());
                    s.push(2); // Byte
                    s.extend_from_slice(bytes);
                }
                TestMemBlock::ChildOfInline {
                    parent_bytes,
                    offset,
                } => {
                    let parent_id = alloc();
                    let arr_id = alloc();
                    s.push(5);
                    s.extend_from_slice(&scan0_id.to_le_bytes());
                    push_str(&mut s, "PaintDotNet.MemoryBlock");
                    s.extend_from_slice(&3i32.to_le_bytes());
                    push_str(&mut s, "hasParent");
                    push_str(&mut s, "parentOffset64");
                    push_str(&mut s, "parent");
                    s.extend_from_slice(&[0, 0, 2]);
                    s.extend_from_slice(&[1, 9]); // Bool, Int64
                    s.extend_from_slice(&2i32.to_le_bytes());
                    s.push(1); // hasParent = true
                    s.extend_from_slice(&offset.to_le_bytes());
                    s.push(9);
                    s.extend_from_slice(&parent_id.to_le_bytes());

                    s.push(5);
                    s.extend_from_slice(&parent_id.to_le_bytes());
                    push_str(&mut s, "PaintDotNet.MemoryBlock");
                    s.extend_from_slice(&3i32.to_le_bytes());
                    push_str(&mut s, "hasParent");
                    push_str(&mut s, "deferred");
                    push_str(&mut s, "bytes");
                    s.extend_from_slice(&[0, 0, 7]);
                    s.extend_from_slice(&[1, 1, 2]);
                    s.extend_from_slice(&2i32.to_le_bytes());
                    s.push(0);
                    s.push(0);
                    s.push(9);
                    s.extend_from_slice(&arr_id.to_le_bytes());

                    s.push(15);
                    s.extend_from_slice(&arr_id.to_le_bytes());
                    s.extend_from_slice(&(parent_bytes.len() as i32).to_le_bytes());
                    s.push(2);
                    s.extend_from_slice(parent_bytes);
                }
            }
        }

        s.push(11); // MessageEnd
        s
    }

    fn build_pdn3(xml: &str, gzip_nrbf: bool, nrbf: &[u8], deferred_tail: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(b"PDN3");
        let xml_len = xml.len();
        out.push((xml_len & 0xFF) as u8);
        out.push(((xml_len >> 8) & 0xFF) as u8);
        out.push(((xml_len >> 16) & 0xFF) as u8);
        out.extend_from_slice(xml.as_bytes());
        if gzip_nrbf {
            out.extend_from_slice(&gzip(nrbf));
        } else {
            out.extend_from_slice(&[0x00, 0x01]);
            out.extend_from_slice(nrbf);
        }
        out.extend_from_slice(deferred_tail);
        out
    }

    fn encode_deferred_gzip_chunks(raw: &[u8], chunk_size: u32, reverse_order: bool) -> Vec<u8> {
        let mut out = Vec::new();
        out.push(0); // formatVersion = 0 (gzip chunks)
        out.extend_from_slice(&chunk_size.to_be_bytes());
        let cs = chunk_size as usize;
        let count = raw.len().div_ceil(cs);
        let mut indices: Vec<usize> = (0..count).collect();
        if reverse_order {
            indices.reverse();
        }
        for idx in indices {
            let start = idx * cs;
            let end = (start + cs).min(raw.len());
            let gz = gzip(&raw[start..end]);
            out.extend_from_slice(&(idx as u32).to_be_bytes());
            out.extend_from_slice(&(gz.len() as u32).to_be_bytes());
            out.extend_from_slice(&gz);
        }
        out
    }

    #[test]
    fn pdn3_gzipped_nrbf_multi_layer_reversal_bgra_and_out_of_order_gzip_chunks() {
        // 2x2 BGRA pixels (16 bytes each)
        let bg_bgra: [u8; 16] = [
            30, 20, 10, 255, // RGBA (10, 20, 30, 255)
            60, 50, 40, 255, // RGBA (40, 50, 60, 255)
            90, 80, 70, 255, // RGBA (70, 80, 90, 255)
            120, 110, 100, 255, // RGBA (100, 110, 120, 255)
        ];
        let fg_bgra: [u8; 16] = [
            0, 0, 255, 128, // RGBA (255, 0, 0, 128)
            0, 255, 0, 200, // RGBA (0, 255, 0, 200)
            255, 0, 0, 255, // RGBA (0, 0, 255, 255)
            10, 20, 30, 40, // RGBA (30, 20, 10, 40)
        ];

        let nrbf = build_nrbf_document(
            2,
            2,
            &[
                TestPdnLayer {
                    name: "Background",
                    visible: true,
                    opacity: 255,
                    blend_op: "PaintDotNet.UserBlendOps+NormalBlendOp",
                    w: 2,
                    h: 2,
                    stride: 8,
                    block: TestMemBlock::Deferred { len: 16 },
                },
                TestPdnLayer {
                    name: "TopLayer",
                    visible: false,
                    opacity: 180,
                    blend_op: "PaintDotNet.UserBlendOps+MultiplyBlendOp",
                    w: 2,
                    h: 2,
                    stride: 8,
                    block: TestMemBlock::Deferred { len: 16 },
                },
            ],
        );

        let mut deferred = Vec::new();
        // Split 16 bytes into 2 chunks of 8 bytes written out of order (chunk 1 before chunk 0)!
        deferred.extend_from_slice(&encode_deferred_gzip_chunks(&bg_bgra, 8, true));
        deferred.extend_from_slice(&encode_deferred_gzip_chunks(&fg_bgra, 10, true));

        let pdn = build_pdn3(
            r#"<pdnImage width="2" height="2" layers="2"/>"#,
            true,
            &nrbf,
            &deferred,
        );

        let doc = parse_reader(Box::new(Cursor::new(pdn))).unwrap();
        assert_eq!((doc.width, doc.height), (2, 2));
        assert_eq!(doc.layers.len(), 2);
        assert_eq!(doc.nodes, vec![Node::Layer(0), Node::Layer(1)]);

        // Reversed from bottom-to-top -> top-to-bottom
        assert_eq!(doc.layers[0].name, "TopLayer");
        assert!(!doc.layers[0].visible);
        assert_eq!(doc.layers[0].opacity, 180);
        assert_eq!(doc.layers[0].blend_mode, BlendMode::Multiply);

        assert_eq!(doc.layers[1].name, "Background");
        assert!(doc.layers[1].visible);
        assert_eq!(doc.layers[1].opacity, 255);
        assert_eq!(doc.layers[1].blend_mode, BlendMode::Normal);

        let (o0, s0, b0) = unpack_rgba(doc.layers[0].raster.decode().unwrap());
        assert_eq!((o0, s0), ([0, 0], [2, 2]));
        assert_eq!(
            b0,
            vec![
                255, 0, 0, 128, 0, 255, 0, 200, // row 0
                0, 0, 255, 255, 30, 20, 10, 40, // row 1
            ]
        );

        let (_, _, b1) = unpack_rgba(doc.layers[1].raster.decode().unwrap());
        assert_eq!(
            b1,
            vec![
                10, 20, 30, 255, 40, 50, 60, 255, // row 0
                70, 80, 90, 255, 100, 110, 120, 255, // row 1
            ]
        );
    }

    #[test]
    fn pdn3_raw_nrbf_uncompressed_deferred_and_stride_padding() {
        // 2x2 image with stride=12 (8 pixel bytes + 4 garbage padding bytes per row)
        let raw_padded: Vec<u8> = vec![
            3, 2, 1, 255, 6, 5, 4, 255, 0xDE, 0xAD, 0xBE, 0xEF, // row 0 + pad
            9, 8, 7, 255, 12, 11, 10, 128, 0xCA, 0xFE, 0xBA, 0xBE, // row 1 + pad
        ];

        let nrbf = build_nrbf_document(
            2,
            2,
            &[TestPdnLayer {
                name: "Padded",
                visible: true,
                opacity: 255,
                blend_op: "PaintDotNet.UserBlendOps+AdditiveBlendOp",
                w: 2,
                h: 2,
                stride: 12,
                block: TestMemBlock::Deferred {
                    len: raw_padded.len() as i64,
                },
            }],
        );

        // formatVersion = 1 (uncompressed raw bytes)
        let mut deferred = vec![1u8];
        deferred.extend_from_slice(&raw_padded);

        let pdn = build_pdn3(
            r#"<pdnImage width="2" height="2" layers="1"/>"#,
            false,
            &nrbf,
            &deferred,
        );

        let doc = parse_reader(Box::new(Cursor::new(pdn))).unwrap();
        assert_eq!(doc.layers[0].blend_mode, BlendMode::Add);
        let (_, size, rgba) = unpack_rgba(doc.layers[0].raster.decode().unwrap());
        assert_eq!(size, [2, 2]);
        assert_eq!(
            rgba,
            vec![1, 2, 3, 255, 4, 5, 6, 255, 7, 8, 9, 255, 10, 11, 12, 128]
        );
    }

    #[test]
    fn pdn2_legacy_gzip_inline_and_parent_subslice_memory_blocks() {
        // Parent inline buffer: 8 prefix bytes + 4 BGRA bytes for child sub-slice
        let parent_buf = [
            0xFF, 0xFF, 0xFF, 0xFF, 0xAA, 0xBB, 0xCC, 0xDD, // offset 0..8
            33, 22, 11, 240, // offset 8..12 -> RGBA (11, 22, 33, 240)
        ];
        let inline_buf = [77u8, 66, 55, 255]; // RGBA (55, 66, 77, 255)
        let deferred_raw = [99u8, 88, 77, 200]; // RGBA (77, 88, 99, 200)

        let nrbf = build_nrbf_document(
            1,
            1,
            &[
                TestPdnLayer {
                    name: "Inline",
                    visible: true,
                    opacity: 255,
                    blend_op: "PaintDotNet.UserBlendOps+ScreenBlendOp",
                    w: 1,
                    h: 1,
                    stride: 4,
                    block: TestMemBlock::Inline(&inline_buf),
                },
                TestPdnLayer {
                    name: "SubSlice",
                    visible: true,
                    opacity: 255,
                    blend_op: "PaintDotNet.UserBlendOps+ReflectBlendOp",
                    w: 1,
                    h: 1,
                    stride: 4,
                    block: TestMemBlock::ChildOfInline {
                        parent_bytes: &parent_buf,
                        offset: 8,
                    },
                },
                TestPdnLayer {
                    name: "DeferredInGzipTail",
                    visible: true,
                    opacity: 255,
                    blend_op: "PaintDotNet.UserBlendOps+DifferenceBlendOp",
                    w: 1,
                    h: 1,
                    stride: 4,
                    block: TestMemBlock::Deferred { len: 4 },
                },
            ],
        );

        // PDN2: single gzip stream containing NRBF + deferred MemoryBlock tail
        let mut combined = nrbf;
        combined.push(1); // formatVersion = 1 (raw)
        combined.extend_from_slice(&deferred_raw);
        let pdn2 = gzip(&combined);

        let doc = parse_reader(Box::new(Cursor::new(pdn2))).unwrap();
        assert_eq!(doc.layers.len(), 3);
        // Reversed order: [0]=DeferredInGzipTail, [1]=SubSlice, [2]=Inline
        assert_eq!(doc.layers[0].blend_mode, BlendMode::Difference);
        assert_eq!(doc.layers[1].blend_mode, BlendMode::Reflect);
        assert_eq!(doc.layers[2].blend_mode, BlendMode::Screen);

        assert_eq!(
            unpack_rgba(doc.layers[0].raster.decode().unwrap()).2,
            vec![77, 88, 99, 200]
        );
        assert_eq!(
            unpack_rgba(doc.layers[1].raster.decode().unwrap()).2,
            vec![11, 22, 33, 240]
        );
        assert_eq!(
            unpack_rgba(doc.layers[2].raster.decode().unwrap()).2,
            vec![55, 66, 77, 255]
        );
    }

    #[test]
    fn pdn_blend_ops_and_error_cases() {
        for (name, expected) in [
            ("PaintDotNet.UserBlendOps+NormalBlendOp", BlendMode::Normal),
            (
                "PaintDotNet.UserBlendOps+MultiplyBlendOp",
                BlendMode::Multiply,
            ),
            ("PaintDotNet.UserBlendOps+AdditiveBlendOp", BlendMode::Add),
            (
                "PaintDotNet.UserBlendOps+ColorBurnBlendOp",
                BlendMode::ColorBurn,
            ),
            (
                "PaintDotNet.UserBlendOps+ColorDodgeBlendOp",
                BlendMode::ColorDodge,
            ),
            (
                "PaintDotNet.UserBlendOps+ReflectBlendOp",
                BlendMode::Reflect,
            ),
            (
                "PaintDotNet.UserBlendOps+OverlayBlendOp",
                BlendMode::Overlay,
            ),
            (
                "PaintDotNet.UserBlendOps+DifferenceBlendOp",
                BlendMode::Difference,
            ),
            (
                "PaintDotNet.UserBlendOps+LightenBlendOp",
                BlendMode::Lighten,
            ),
            ("PaintDotNet.UserBlendOps+DarkenBlendOp", BlendMode::Darken),
            ("PaintDotNet.UserBlendOps+ScreenBlendOp", BlendMode::Screen),
        ] {
            assert_eq!(parse_blend_op(name).unwrap(), expected);
        }

        // Unsupported Paint.NET-only blend ops must fail explicitly
        for unsupported in [
            "PaintDotNet.UserBlendOps+GlowBlendOp",
            "PaintDotNet.UserBlendOps+NegationBlendOp",
            "PaintDotNet.UserBlendOps+XorBlendOp",
        ] {
            let nrbf = build_nrbf_document(
                1,
                1,
                &[TestPdnLayer {
                    name: "BadBlend",
                    visible: true,
                    opacity: 255,
                    blend_op: unsupported,
                    w: 1,
                    h: 1,
                    stride: 4,
                    block: TestMemBlock::Inline(&[0, 0, 0, 255]),
                }],
            );
            let pdn = build_pdn3(r#"<pdnImage width="1" height="1"/>"#, false, &nrbf, &[]);
            assert!(parse_reader(Box::new(Cursor::new(pdn))).is_err());
        }

        // Duplicate chunk number in formatVersion == 0 must fail
        let nrbf = build_nrbf_document(
            2,
            1,
            &[TestPdnLayer {
                name: "DupChunk",
                visible: true,
                opacity: 255,
                blend_op: "PaintDotNet.UserBlendOps+NormalBlendOp",
                w: 2,
                h: 1,
                stride: 8,
                block: TestMemBlock::Deferred { len: 8 },
            }],
        );
        let chunk_gz = gzip(&[1, 2, 3, 4]);
        let mut bad_deferred = vec![0u8]; // formatVersion = 0
        bad_deferred.extend_from_slice(&4u32.to_be_bytes()); // chunk_size = 4 (2 chunks)
        // Write chunk_number 0 TWICE instead of 0 and 1!
        for _ in 0..2 {
            bad_deferred.extend_from_slice(&0u32.to_be_bytes());
            bad_deferred.extend_from_slice(&(chunk_gz.len() as u32).to_be_bytes());
            bad_deferred.extend_from_slice(&chunk_gz);
        }
        let bad_pdn = build_pdn3(
            r#"<pdnImage width="2" height="1"/>"#,
            false,
            &nrbf,
            &bad_deferred,
        );
        let err = parse_reader(Box::new(Cursor::new(bad_pdn))).err().unwrap();
        assert!(err.contains("duplicate"), "unexpected err: {err}");
    }
}
