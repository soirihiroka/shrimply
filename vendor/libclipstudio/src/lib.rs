mod bytes;
mod chunk;
mod decode;
mod sqlite;

use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Read, Seek};
use std::sync::{Arc, Mutex};

use crate::chunk::{ExternalBlock, read_external_at, scan_envelope};
use crate::decode::{
    DocInfo, DrawColor, OffscreenSpec, RasterSource, decode_raster, parse_monochrome_fill_info,
};
use crate::sqlite::{ClipMetadata, LayerRow, OffscreenRow, load_metadata};

const MAX_LAYER_COUNT: usize = 16_384;
const MAX_FOLDER_DEPTH: usize = 256;

pub(crate) trait ReadSeek: Read + Seek + Send {}
impl<T: Read + Seek + Send + ?Sized> ReadSeek for T {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BlendMode {
    PassThrough,
    Normal,
    Dissolve,
    Darken,
    Multiply,
    ColorBurn,
    LinearBurn,
    DarkerColor,
    Lighten,
    Screen,
    ColorDodge,
    GlowDodge,
    Add,
    AddGlow,
    LighterColor,
    Overlay,
    SoftLight,
    HardLight,
    VividLight,
    LinearLight,
    PinLight,
    HardMix,
    Difference,
    Exclusion,
    Subtract,
    Divide,
    Hue,
    Saturation,
    Color,
    Luminosity,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Node {
    Layer(usize),
    Group(u32),
}

pub struct Group {
    pub blend_mode: BlendMode,
    pub clipped: bool,
    pub id: u32,
    pub name: String,
    pub parent: Option<u32>,
    pub visible: bool,
    pub opacity: u8,
}

pub struct DecodedLayer {
    pub width: u32,
    pub height: u32,
    pub x: i32,
    pub y: i32,
    pub rgba: Vec<u8>,
}

pub struct Raster {
    doc: Arc<DocInfo>,
    source: RasterSource,
}

impl Raster {
    pub fn decode(&self) -> Result<DecodedLayer, String> {
        decode_raster(&self.doc, &self.source)
    }
}

const _: fn() = || {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<Raster>();
};

pub struct Layer {
    pub name: String,
    pub parent: Option<u32>,
    pub raster: Raster,
    pub visible: bool,
    pub opacity: u8,
    pub blend_mode: BlendMode,
    pub clipped: bool,
}

pub struct Document {
    pub width: u32,
    pub height: u32,
    pub icc_profile: Option<Vec<u8>>,
    pub layers: Vec<Layer>,
    pub groups: Vec<Group>,
    pub nodes: Vec<Node>,
}

pub fn parse(bytes: &[u8]) -> Result<Document, String> {
    parse_reader(Cursor::new(bytes.to_owned()))
}

pub fn parse_reader<R: Read + Seek + Send + 'static>(reader: R) -> Result<Document, String> {
    let mut boxed: Box<dyn ReadSeek> = Box::new(reader);
    let mut envelope = scan_envelope(boxed.as_mut())?;
    let mut meta = load_metadata(envelope.sqli_bytes)?;
    if meta.width == 0 || meta.height == 0 {
        return Err(format!(
            "invalid CLIP canvas dimensions {}x{}",
            meta.width, meta.height
        ));
    }

    for (id, offset) in &meta.external_chunk_offsets {
        if !envelope.external_blocks.contains_key(id)
            && let Ok((found_id, block)) = read_external_at(boxed.as_mut(), *offset)
        {
            envelope.external_blocks.insert(found_id, block);
        }
    }

    let icc_profile = meta.icc_profile.take();
    let doc = Arc::new(DocInfo {
        width: meta.width,
        height: meta.height,
        reader: Mutex::new(boxed),
    });

    let mut builder = TreeBuilder {
        doc,
        meta: &meta,
        external_blocks: &envelope.external_blocks,
        layers: Vec::new(),
        groups: Vec::new(),
        nodes: Vec::new(),
        visited: HashSet::new(),
    };

    if let Some(root_id) = meta.root_folder
        && let Some(root) = meta.layers.get(&root_id)
    {
        builder.visited.insert(root_id);
        builder.emit_chain_top_to_bottom(root.first_child_index, None, 0)?;
    } else {
        let mut referenced = HashSet::new();
        for layer in meta.layers.values() {
            if layer.next_index > 0 {
                referenced.insert(layer.next_index);
            }
            if layer.first_child_index > 0 {
                referenced.insert(layer.first_child_index);
            }
        }
        let roots: Vec<i64> = meta
            .layer_insert_order
            .iter()
            .copied()
            .filter(|id| !referenced.contains(id))
            .collect();
        for root_id in roots.into_iter().rev() {
            builder.emit_chain_top_to_bottom(root_id, None, 0)?;
        }
    }

    Ok(Document {
        width: meta.width,
        height: meta.height,
        icc_profile,
        layers: builder.layers,
        groups: builder.groups,
        nodes: builder.nodes,
    })
}

struct TreeBuilder<'a> {
    doc: Arc<DocInfo>,
    meta: &'a ClipMetadata,
    external_blocks: &'a HashMap<Vec<u8>, ExternalBlock>,
    layers: Vec<Layer>,
    groups: Vec<Group>,
    nodes: Vec<Node>,
    visited: HashSet<i64>,
}

impl<'a> TreeBuilder<'a> {
    fn emit_chain_top_to_bottom(
        &mut self,
        first_sibling: i64,
        parent: Option<u32>,
        depth: usize,
    ) -> Result<(), String> {
        if depth > MAX_FOLDER_DEPTH {
            return Err(format!(
                "CLIP folder nesting depth exceeds limit ({MAX_FOLDER_DEPTH})"
            ));
        }
        // CSP stores siblings bottom-to-top via LayerFirstChildIndex -> LayerNextIndex.
        // Reverse each sibling list so layers[0] is TOPMOST and nodes are top-to-bottom.
        let mut siblings = Vec::new();
        let mut cur = first_sibling;
        while cur > 0 {
            if !self.visited.insert(cur) {
                break;
            }
            let Some(row) = self.meta.layers.get(&cur) else {
                break;
            };
            siblings.push(row);
            cur = row.next_index;
            if siblings.len() > MAX_LAYER_COUNT {
                return Err(format!(
                    "CLIP layer count exceeds limit ({MAX_LAYER_COUNT})"
                ));
            }
        }

        for row in siblings.into_iter().rev() {
            if self.layers.len() + self.groups.len() >= MAX_LAYER_COUNT {
                return Err(format!(
                    "CLIP layer count exceeds limit ({MAX_LAYER_COUNT})"
                ));
            }
            let is_folder = (row.folder_flags & 1) != 0 || row.first_child_index > 0;
            if is_folder {
                if self.mask_offscreen(row).is_some() {
                    return Err(format!(
                        "Unsupported CLIP group mask on {:?}. Merge the masked group before importing.",
                        row.name
                    ));
                }
                let group_id = self.groups.len() as u32;
                self.groups.push(Group {
                    blend_mode: map_blend_mode(row.composite)?,
                    clipped: row.clipped,
                    id: group_id,
                    name: row.name.clone(),
                    parent,
                    visible: row.visible,
                    opacity: convert_opacity(row.opacity),
                });
                self.nodes.push(Node::Group(group_id));
                self.emit_chain_top_to_bottom(row.first_child_index, Some(group_id), depth + 1)?;
            } else {
                let blend_mode = map_blend_mode(row.composite)?;
                let source = self.build_raster_source(row)?;
                let layer_idx = self.layers.len();
                self.layers.push(Layer {
                    name: row.name.clone(),
                    parent,
                    raster: Raster {
                        doc: Arc::clone(&self.doc),
                        source,
                    },
                    visible: row.visible,
                    opacity: convert_opacity(row.opacity),
                    blend_mode,
                    clipped: row.clipped,
                });
                self.nodes.push(Node::Layer(layer_idx));
            }
        }
        Ok(())
    }

    fn resolve_offscreen_spec(
        &self,
        offscreen: &OffscreenRow,
        offset_x: i32,
        offset_y: i32,
    ) -> Result<OffscreenSpec, String> {
        let block = if offscreen.block_data_id.is_empty() {
            None
        } else {
            let block = *self
                .external_blocks
                .get(&offscreen.block_data_id)
                .ok_or_else(|| {
                    format!(
                        "missing CLIP CHNKExta block {:?}",
                        String::from_utf8_lossy(&offscreen.block_data_id)
                    )
                })?;
            Some(block)
        };
        Ok(OffscreenSpec {
            attribute: offscreen.attribute.clone(),
            block,
            offset_x,
            offset_y,
        })
    }

    fn mask_offscreen(&self, row: &LayerRow) -> Option<&OffscreenRow> {
        if row.masking & 1 == 0 {
            return None;
        }
        self.meta.resolve_mipmap_offscreen(row.mask_mipmap?)
    }

    fn build_raster_source(&self, row: &LayerRow) -> Result<RasterSource, String> {
        let mask = if let Some(mask_offscreen) = self.mask_offscreen(row) {
            let mask_x = row
                .offset_x
                .saturating_add(row.mask_offset_x)
                .saturating_add(row.mask_offscr_offset_x);
            let mask_y = row
                .offset_y
                .saturating_add(row.mask_offset_y)
                .saturating_add(row.mask_offscr_offset_y);
            Some(self.resolve_offscreen_spec(mask_offscreen, mask_x, mask_y)?)
        } else {
            None
        };

        let image_offscreen = row
            .render_mipmap
            .and_then(|id| self.meta.resolve_mipmap_offscreen(id))
            .or_else(|| {
                row.render_offscreen
                    .and_then(|id| self.meta.offscreens.get(&id))
            });

        if let Some(offscreen) = image_offscreen {
            let x = row.offset_x.saturating_add(row.render_offscr_offset_x);
            let y = row.offset_y.saturating_add(row.render_offscr_offset_y);
            return Ok(RasterSource::Offscreen {
                image: self.resolve_offscreen_spec(offscreen, x, y)?,
                mask,
                draw_color: DrawColor {
                    enabled: row.draw_color_enable,
                    main_rgb: row.draw_color_main,
                    sub_rgb: row.draw_color_sub,
                },
            });
        }

        if let Some(fill_blob) = row.monochrome_fill_info.as_deref()
            && let Some(rgb) = parse_monochrome_fill_info(fill_blob)
        {
            return Ok(RasterSource::SolidFill { rgb, mask });
        }

        Ok(RasterSource::Empty)
    }
}

/// CSP stores LayerOpacity in 0..=256 (0x100 = 100%).
fn convert_opacity(raw: i64) -> u8 {
    let clamped = raw.clamp(0, 256) as u32;
    ((clamped * 255 + 128) / 256) as u8
}

/// Verified from CLIPStudioPaint.exe 5.2.2 blend-mode enum jump table (0..=36).
fn map_blend_mode(code: i64) -> Result<BlendMode, String> {
    use BlendMode::*;
    Ok(match code {
        0 => Normal,
        1 => Darken,
        2 => Multiply,
        3 => ColorBurn,
        4 => LinearBurn,
        5 => Subtract,
        6 => DarkerColor,
        7 => Lighten,
        8 => Screen,
        9 => ColorDodge,
        10 => GlowDodge,
        11 => Add,
        12 => AddGlow,
        13 => LighterColor,
        14 => Overlay,
        15 => SoftLight,
        16 => HardLight,
        17 => VividLight,
        18 => LinearLight,
        19 => PinLight,
        20 => HardMix,
        21 => Difference,
        22 => Exclusion,
        23 => Hue,
        24 => Saturation,
        25 => Color,
        26 => Luminosity,
        28 => Dissolve,
        30 => PassThrough,
        36 => Divide,
        other => return Err(format!("unsupported Clip Studio Paint blend mode {other}")),
    })
}

#[cfg(test)]
mod tests;
