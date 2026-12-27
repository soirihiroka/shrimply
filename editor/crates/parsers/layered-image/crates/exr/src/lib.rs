use exr::block::reader::ChunksReader;
use exr::math::Vec2;
use exr::meta::MetaData;
use exr::meta::attribute::{ChannelDescription, SampleType};
use half::f16;
use ika_compositing::layers::{LayerPixels, validate_canvas};
use shrimply_asset::ReadSeek;
use shrimply_layered_image_common::color::{linear_to_srgb_u8, unit_float_to_u8};
use shrimply_layered_image_common::pixels::{empty_pixels, pack_canvas_rgba_owned, try_vec_zeroed};
pub use shrimply_layered_image_common::{BlendMode, Group, Node};
use std::collections::{BTreeMap, HashSet};
use std::io::{BufReader, Seek, SeekFrom};
use std::sync::{Arc, Mutex};

pub type Document = shrimply_layered_image_common::Document<Raster>;
pub type Layer = shrimply_layered_image_common::Layer<Raster>;

#[derive(Clone, Copy)]
enum ChannelMapping {
    Rgba {
        r: Option<usize>,
        g: Option<usize>,
        b: Option<usize>,
        a: Option<usize>,
    },
    Yca {
        y: usize,
        ry: usize,
        by: usize,
        a: Option<usize>,
    },
    Gray {
        ch: usize,
        a: Option<usize>,
        alpha_only: bool,
    },
}

type SharedReader = Arc<Mutex<BufReader<Box<dyn ReadSeek>>>>;

pub struct Raster {
    reader: SharedReader,
    header_index: usize,
    canvas_w: u32,
    canvas_h: u32,
    display_origin: Vec2<i32>,
    channels: ChannelMapping,
}

impl Raster {
    pub fn decode(&self) -> Result<LayerPixels, String> {
        let mut guard = self.reader.lock().expect("EXR reader lock poisoned");
        guard
            .seek(SeekFrom::Start(0))
            .map_err(|e| format!("could not seek EXR stream: {e}"))?;

        let block_reader = exr::block::read(&mut *guard, false)
            .map_err(|e| format!("could not read EXR headers: {e}"))?;
        let header = block_reader
            .headers()
            .get(self.header_index)
            .ok_or("EXR header index out of bounds")?;

        let data_w = header.layer_size.0;
        let data_h = header.layer_size.1;
        if data_w == 0 || data_h == 0 {
            return Ok(empty_pixels());
        }

        let offset_x =
            i64::from(header.own_attributes.layer_position.0) - i64::from(self.display_origin.0);
        let offset_y =
            i64::from(header.own_attributes.layer_position.1) - i64::from(self.display_origin.1);
        let Some(region) = shrimply_layered_image_common::pixels::canvas_region(
            [self.canvas_w, self.canvas_h],
            [offset_x, offset_y],
            [
                u32::try_from(data_w).map_err(|_| "EXR width overflow")?,
                u32::try_from(data_h).map_err(|_| "EXR height overflow")?,
            ],
        ) else {
            return Ok(empty_pixels());
        };
        let [x0, y0] = region.origin.map(i64::from);
        let [vis_w, vis_h] = region.size.map(|n| n as usize);
        let src_x0 = (x0 - offset_x) as usize;
        let src_y0 = (y0 - offset_y) as usize;
        let src_x1 = src_x0 + vis_w;
        let src_y1 = src_y0 + vis_h;
        let pixel_count = vis_w
            .checked_mul(vis_h)
            .ok_or("EXR layer dimensions overflow")?;

        let target_indices = self.channels.needed_indices();
        let mut planes: Vec<(usize, Vec<f32>)> = Vec::with_capacity(target_indices.len());
        for ch_idx in target_indices {
            let mut plane = Vec::new();
            plane
                .try_reserve_exact(pixel_count)
                .map_err(|e| e.to_string())?;
            plane.resize(pixel_count, 0.0);
            planes.push((ch_idx, plane));
        }

        let header_index = self.header_index;
        let chunks = block_reader
            .filter_chunks(false, |_meta, _tile, block| {
                if block.layer != header_index || block.level != Vec2(0, 0) {
                    return false;
                }
                let bx0 = block.pixel_position.0;
                let by0 = block.pixel_position.1;
                let bx1 = bx0.saturating_add(block.pixel_size.0);
                let by1 = by0.saturating_add(block.pixel_size.1);
                bx1 > src_x0 && bx0 < src_x1 && by1 > src_y0 && by0 < src_y1
            })
            .map_err(|e| format!("could not read EXR chunk offset tables: {e}"))?;

        chunks
            .decompress_sequential(false, |meta, block| {
                let channel_list = &meta.headers[header_index].channels;
                for line in block.lines(channel_list) {
                    let ch_idx = line.location.channel;
                    let Some((_, plane)) = planes.iter_mut().find(|(idx, _)| *idx == ch_idx) else {
                        continue;
                    };
                    let y = line.location.position.1;
                    if y < src_y0 || y >= src_y1 {
                        continue;
                    }
                    let line_x0 = line.location.position.0;
                    let line_x1 = line_x0.saturating_add(line.location.sample_count);
                    let copy_x0 = line_x0.max(src_x0);
                    let copy_x1 = line_x1.min(src_x1);
                    if copy_x1 <= copy_x0 {
                        continue;
                    }
                    let sample_type = channel_list.list[ch_idx].sample_type;
                    let dst_row = (y - src_y0) * vis_w;
                    unpack_line_samples(
                        line.value,
                        sample_type,
                        copy_x0 - line_x0,
                        copy_x1 - copy_x0,
                        &mut plane[dst_row + (copy_x0 - src_x0)..dst_row + (copy_x1 - src_x0)],
                    );
                }
                Ok(())
            })
            .map_err(|e| format!("could not decode EXR pixels: {e}"))?;
        drop(guard);

        let rgba = pack_float_planes(self.channels, &planes, pixel_count)?;
        pack_canvas_rgba_owned(
            self.canvas_w,
            self.canvas_h,
            x0 as i32,
            y0 as i32,
            vis_w as u32,
            vis_h as u32,
            rgba,
        )
    }
}

impl ChannelMapping {
    fn needed_indices(self) -> Vec<usize> {
        let mut out = Vec::with_capacity(4);
        let mut push_unique = |idx: usize| {
            if !out.contains(&idx) {
                out.push(idx);
            }
        };
        match self {
            Self::Rgba { r, g, b, a } => {
                if let Some(i) = r {
                    push_unique(i);
                }
                if let Some(i) = g {
                    push_unique(i);
                }
                if let Some(i) = b {
                    push_unique(i);
                }
                if let Some(i) = a {
                    push_unique(i);
                }
            }
            Self::Yca { y, ry, by, a } => {
                push_unique(y);
                push_unique(ry);
                push_unique(by);
                if let Some(i) = a {
                    push_unique(i);
                }
            }
            Self::Gray { ch, a, .. } => {
                push_unique(ch);
                if let Some(i) = a {
                    push_unique(i);
                }
            }
        }
        out
    }
}

fn unpack_line_samples(
    raw: &[u8],
    sample_type: SampleType,
    start_sample: usize,
    count: usize,
    dst: &mut [f32],
) {
    match sample_type {
        SampleType::F16 => {
            let bytes = &raw[start_sample * 2..(start_sample + count) * 2];
            for (&chunk, out) in bytes.as_chunks::<2>().0.iter().zip(dst.iter_mut()) {
                *out = f16::from_ne_bytes(chunk).to_f32();
            }
        }
        SampleType::F32 => {
            let bytes = &raw[start_sample * 4..(start_sample + count) * 4];
            for (&chunk, out) in bytes.as_chunks::<4>().0.iter().zip(dst.iter_mut()) {
                *out = f32::from_ne_bytes(chunk);
            }
        }
        SampleType::U32 => {
            let bytes = &raw[start_sample * 4..(start_sample + count) * 4];
            for (&chunk, out) in bytes.as_chunks::<4>().0.iter().zip(dst.iter_mut()) {
                let v = u32::from_ne_bytes(chunk);
                *out = (f64::from(v) / f64::from(u32::MAX)) as f32;
            }
        }
    }
}

fn pack_float_planes(
    mapping: ChannelMapping,
    planes: &[(usize, Vec<f32>)],
    pixel_count: usize,
) -> Result<Vec<u8>, String> {
    let plane_of = |idx: usize| -> &[f32] {
        planes
            .iter()
            .find(|(i, _)| *i == idx)
            .map(|(_, p)| p.as_slice())
            .expect("decoded EXR channel plane missing")
    };

    let byte_len = pixel_count
        .checked_mul(4)
        .ok_or("EXR RGBA buffer size overflow")?;
    let mut rgba = try_vec_zeroed(byte_len)?;

    match mapping {
        ChannelMapping::Rgba { r, g, b, a } => {
            let pr = r.map(plane_of);
            let pg = g.map(plane_of);
            let pb = b.map(plane_of);
            let pa = a.map(plane_of);
            for (i, px) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                *px = encode_linear_rgba(
                    pr.map_or(0.0, |p| p[i]),
                    pg.map_or(0.0, |p| p[i]),
                    pb.map_or(0.0, |p| p[i]),
                    pa.map(|p| p[i]),
                );
            }
        }
        ChannelMapping::Yca { y, ry, by, a } => {
            // OpenEXR Rec. 709 luminance weights.
            const YW_R: f32 = 0.2126;
            const YW_G: f32 = 0.7152;
            const YW_B: f32 = 0.0722;
            let py = plane_of(y);
            let pry = plane_of(ry);
            let pby = plane_of(by);
            let pa = a.map(plane_of);
            for (i, px) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let yv = py[i];
                let rv = (pry[i] + 1.0) * yv;
                let bv = (pby[i] + 1.0) * yv;
                let gv = (yv - YW_R * rv - YW_B * bv) / YW_G;
                *px = encode_linear_rgba(rv, gv, bv, pa.map(|p| p[i]));
            }
        }
        ChannelMapping::Gray { ch, a, alpha_only } => {
            let pch = plane_of(ch);
            let pa = a.map(plane_of);
            for (i, px) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let v = pch[i];
                if let Some(pa) = pa {
                    let a_clamped = clamp_unit(pa[i]);
                    let uv = if a_clamped > 1e-6 { v / a_clamped } else { 0.0 };
                    let g = linear_to_srgb_u8(uv);
                    *px = [g, g, g, unit_float_to_u8(a_clamped)];
                } else {
                    let g = if alpha_only {
                        unit_float_to_u8(v)
                    } else {
                        linear_to_srgb_u8(v)
                    };
                    *px = [g, g, g, u8::MAX];
                }
            }
        }
    }

    Ok(rgba)
}

#[inline]
fn clamp_unit(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

#[inline]
fn encode_linear_rgba(r: f32, g: f32, b: f32, a: Option<f32>) -> [u8; 4] {
    if let Some(a_raw) = a {
        let a_clamped = clamp_unit(a_raw);
        let (ur, ug, ub) = if a_clamped > 1e-6 {
            (r / a_clamped, g / a_clamped, b / a_clamped)
        } else {
            (0.0, 0.0, 0.0)
        };
        [
            linear_to_srgb_u8(ur),
            linear_to_srgb_u8(ug),
            linear_to_srgb_u8(ub),
            unit_float_to_u8(a_clamped),
        ]
    } else {
        [
            linear_to_srgb_u8(r),
            linear_to_srgb_u8(g),
            linear_to_srgb_u8(b),
            u8::MAX,
        ]
    }
}

/// Fast header-only probe that checks whether an OpenEXR stream contains
/// multiple parts or multiple dot-prefixed logical layers without decoding pixels.
pub fn is_multilayer(reader: Box<dyn ReadSeek>) -> Result<bool, String> {
    let meta = MetaData::read_from_buffered(BufReader::new(reader), false)
        .map_err(|e| format!("could not read EXR metadata: {e}"))?;
    if meta.headers.len() > 1 {
        return Ok(true);
    }
    let Some(header) = meta.headers.first() else {
        return Ok(false);
    };
    let mut prefixes = HashSet::new();
    for channel in &header.channels.list {
        let name = channel.name.to_string();
        let (prefix, _) = split_channel_name(&name);
        prefixes.insert(prefix.to_owned());
        if prefixes.len() > 1 {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Parse an OpenEXR stream into a layered `Document` with lazy per-layer decoding.
///
/// Layer ordering (top-to-bottom):
/// - Multi-part EXRs preserve part order (part 0 topmost).
/// - Within a header (and within dot-separated groups), primary beauty/RGBA/Combined
///   layers are placed first (topmost), followed by remaining passes in name order.
pub fn parse_reader(reader: Box<dyn ReadSeek>) -> Result<Document, String> {
    let mut buf_reader = BufReader::new(reader);
    let meta = MetaData::read_from_buffered(&mut buf_reader, false)
        .map_err(|e| format!("could not read EXR metadata: {e}"))?;
    if meta.headers.is_empty() {
        return Err("EXR file contains no headers".into());
    }
    for header in &meta.headers {
        if header.deep {
            return Err("deep OpenEXR data is not supported".into());
        }
        if header
            .channels
            .list
            .iter()
            .any(|ch| ch.sampling != Vec2(1, 1))
        {
            return Err("subsampled OpenEXR channels are not supported".into());
        }
    }

    let display_window = meta.headers[0].shared_attributes.display_window;
    let width =
        u32::try_from(display_window.size.0).map_err(|_| "EXR display window width overflow")?;
    let height =
        u32::try_from(display_window.size.1).map_err(|_| "EXR display window height overflow")?;
    validate_canvas(width, height)?;
    let display_origin = display_window.position;

    let shared: SharedReader = Arc::new(Mutex::new(buf_reader));
    let multi_part = meta.headers.len() > 1;
    let mut root_items = Vec::new();

    for (header_index, header) in meta.headers.iter().enumerate() {
        let part_name = header
            .own_attributes
            .layer_name
            .as_ref()
            .map(|t| t.to_string())
            .filter(|s| !s.is_empty());

        let specs = build_header_layers(
            header_index,
            part_name.as_deref(),
            &header.channels.list,
            multi_part,
        );
        for spec in specs {
            let path = spec.path.clone();
            insert_tree_item(&mut root_items, &path, spec);
        }
    }

    promote_primary_layers(&mut root_items);

    let mut output = Document::new(width, height);
    TreeFlattener {
        reader: &shared,
        canvas_w: width,
        canvas_h: height,
        display_origin,
        output: &mut output,
    }
    .flatten(root_items, None)?;

    Ok(output)
}

struct LayerSpec {
    path: Vec<String>,
    header_index: usize,
    channels: ChannelMapping,
    is_primary: bool,
}

enum TreeItem {
    Group {
        name: String,
        children: Vec<TreeItem>,
    },
    Layer(LayerSpec),
}

fn split_channel_name(full: &str) -> (&str, &str) {
    match full.rsplit_once('.') {
        Some((p, s)) if !s.is_empty() => (p, s),
        _ => ("", full),
    }
}

fn build_header_layers(
    header_index: usize,
    part_name: Option<&str>,
    channels: &[ChannelDescription],
    multi_part: bool,
) -> Vec<LayerSpec> {
    let mut grouped: BTreeMap<String, Vec<(String, usize)>> = BTreeMap::new();
    for (idx, ch) in channels.iter().enumerate() {
        let full = ch.name.to_string();
        let (prefix, short) = split_channel_name(&full);
        grouped
            .entry(prefix.to_owned())
            .or_default()
            .push((short.to_owned(), idx));
    }

    let mut specs = Vec::new();
    for (prefix, group_channels) in grouped {
        let base_path = resolve_layer_path(part_name, &prefix, header_index, multi_part);
        let base_is_primary = is_primary_layer_name(&prefix, part_name, header_index);
        specs.extend(classify_channel_group(
            header_index,
            base_path,
            base_is_primary,
            &group_channels,
        ));
    }
    specs
}

fn resolve_layer_path(
    part_name: Option<&str>,
    prefix: &str,
    header_index: usize,
    multi_part: bool,
) -> Vec<String> {
    let combined = match (part_name, prefix.is_empty()) {
        (Some(part), true) => part.to_owned(),
        (Some(part), false) => {
            if prefix == part || prefix.starts_with(&format!("{part}.")) {
                prefix.to_owned()
            } else {
                format!("{part}.{prefix}")
            }
        }
        (None, false) => prefix.to_owned(),
        (None, true) => {
            if multi_part {
                format!("Part {}", header_index + 1)
            } else {
                "RGBA".to_owned()
            }
        }
    };
    let segments: Vec<String> = combined
        .split('.')
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect();
    if segments.is_empty() {
        vec!["RGBA".to_owned()]
    } else {
        segments
    }
}

fn is_primary_layer_name(prefix: &str, part_name: Option<&str>, header_index: usize) -> bool {
    if prefix.is_empty() && header_index == 0 {
        return true;
    }
    let leaf = prefix.rsplit('.').next().unwrap_or(prefix);
    let check = |s: &str| {
        matches!(
            s.to_ascii_lowercase().as_str(),
            "rgba" | "rgb" | "combined" | "beauty" | "color" | "main"
        )
    };
    check(leaf) || (prefix.is_empty() && part_name.is_some_and(check))
}

fn classify_channel_group(
    header_index: usize,
    base_path: Vec<String>,
    base_is_primary: bool,
    channels: &[(String, usize)],
) -> Vec<LayerSpec> {
    let mut r = None;
    let mut g = None;
    let mut b = None;
    let mut a = None;
    let mut y = None;
    let mut ry = None;
    let mut by = None;
    let mut x = None;
    let mut z = None;
    let mut extras: Vec<(&str, usize)> = Vec::new();

    for (name, idx) in channels {
        match name.to_ascii_lowercase().as_str() {
            "r" | "red" => r = Some(*idx),
            "g" | "green" => g = Some(*idx),
            "b" | "blue" => b = Some(*idx),
            "a" | "alpha" => a = Some(*idx),
            "y" => y = Some(*idx),
            "ry" => ry = Some(*idx),
            "by" => by = Some(*idx),
            "x" => x = Some(*idx),
            "z" => z = Some(*idx),
            _ => extras.push((name.as_str(), *idx)),
        }
    }

    let mut out = Vec::new();
    let has_rgb = r.is_some() || g.is_some() || b.is_some();
    let use_yca = !has_rgb && y.is_some() && ry.is_some() && by.is_some();
    if !use_yca {
        if let Some(idx) = ry {
            extras.push(("RY", idx));
        }
        if let Some(idx) = by {
            extras.push(("BY", idx));
        }
    }

    if has_rgb {
        out.push(LayerSpec {
            path: base_path.clone(),
            header_index,
            channels: ChannelMapping::Rgba { r, g, b, a },
            is_primary: base_is_primary,
        });
        if let Some(idx) = x {
            extras.push(("X", idx));
        }
        if let Some(idx) = y {
            extras.push(("Y", idx));
        }
        if let Some(idx) = z {
            extras.push(("Z", idx));
        }
    } else if use_yca {
        out.push(LayerSpec {
            path: base_path.clone(),
            header_index,
            channels: ChannelMapping::Yca {
                y: y.unwrap(),
                ry: ry.unwrap(),
                by: by.unwrap(),
                a,
            },
            is_primary: base_is_primary,
        });
        if let Some(idx) = x {
            extras.push(("X", idx));
        }
        if let Some(idx) = z {
            extras.push(("Z", idx));
        }
    } else if [x, y, z].into_iter().flatten().count() >= 2 {
        out.push(LayerSpec {
            path: base_path.clone(),
            header_index,
            channels: ChannelMapping::Rgba {
                r: x,
                g: y,
                b: z,
                a,
            },
            is_primary: false,
        });
    } else if let Some(y_idx) = y {
        out.push(LayerSpec {
            path: base_path.clone(),
            header_index,
            channels: ChannelMapping::Gray {
                ch: y_idx,
                a,
                alpha_only: false,
            },
            is_primary: base_is_primary,
        });
    } else if let Some(idx) = x.or(z) {
        let ch_name = if x.is_some() { "X" } else { "Z" };
        let path = if base_path.len() == 1 && base_path[0] == "RGBA" {
            vec![ch_name.to_owned()]
        } else {
            base_path.clone()
        };
        out.push(LayerSpec {
            path,
            header_index,
            channels: ChannelMapping::Gray {
                ch: idx,
                a,
                alpha_only: false,
            },
            is_primary: false,
        });
    } else if extras.len() == 1 {
        let (ch_name, ch_idx) = extras.remove(0);
        let path = if base_path.len() == 1 && base_path[0] == "RGBA" {
            vec![ch_name.to_owned()]
        } else {
            base_path.clone()
        };
        out.push(LayerSpec {
            path,
            header_index,
            channels: ChannelMapping::Gray {
                ch: ch_idx,
                a,
                alpha_only: false,
            },
            is_primary: false,
        });
    } else if let Some(a_idx) = a.filter(|_| extras.is_empty()) {
        out.push(LayerSpec {
            path: base_path.clone(),
            header_index,
            channels: ChannelMapping::Gray {
                ch: a_idx,
                a: None,
                alpha_only: true,
            },
            is_primary: false,
        });
    } else if let Some(a_idx) = a {
        extras.push(("A", a_idx));
    }

    for (ch_name, ch_idx) in extras {
        let mut path = base_path.clone();
        if path.len() == 1 && path[0] == "RGBA" {
            path[0] = ch_name.to_owned();
        } else {
            path.push(ch_name.to_owned());
        }
        out.push(LayerSpec {
            path,
            header_index,
            channels: ChannelMapping::Gray {
                ch: ch_idx,
                a: None,
                alpha_only: ch_name.eq_ignore_ascii_case("a")
                    || ch_name.eq_ignore_ascii_case("alpha"),
            },
            is_primary: false,
        });
    }

    out
}

fn insert_tree_item(items: &mut Vec<TreeItem>, path: &[String], spec: LayerSpec) {
    if path.len() <= 1 {
        items.push(TreeItem::Layer(spec));
        return;
    }
    let group_name = &path[0];
    if let Some(TreeItem::Group { children, .. }) = items
        .iter_mut()
        .find(|item| matches!(item, TreeItem::Group { name, .. } if name == group_name))
    {
        insert_tree_item(children, &path[1..], spec);
    } else {
        let mut children = Vec::new();
        insert_tree_item(&mut children, &path[1..], spec);
        items.push(TreeItem::Group {
            name: group_name.clone(),
            children,
        });
    }
}

fn promote_primary_layers(items: &mut Vec<TreeItem>) {
    for item in items.iter_mut() {
        if let TreeItem::Group { children, .. } = item {
            promote_primary_layers(children);
        }
    }
    let mut primary = Vec::new();
    let mut rest = Vec::new();
    for item in std::mem::take(items) {
        if matches!(&item, TreeItem::Layer(spec) if spec.is_primary) {
            primary.push(item);
        } else {
            rest.push(item);
        }
    }
    primary.extend(rest);
    *items = primary;
}

struct TreeFlattener<'a> {
    reader: &'a SharedReader,
    canvas_w: u32,
    canvas_h: u32,
    display_origin: Vec2<i32>,
    output: &'a mut Document,
}

impl TreeFlattener<'_> {
    fn flatten(&mut self, items: Vec<TreeItem>, parent: Option<u32>) -> Result<(), String> {
        for item in items {
            match item {
                TreeItem::Group { name, children } => {
                    let id = self.output.push_group(Group {
                        blend_mode: BlendMode::PassThrough,
                        clipped: false,
                        name,
                        parent,
                        visible: true,
                        opacity: u8::MAX,
                    });

                    self.flatten(children, Some(id))?;
                }
                TreeItem::Layer(spec) => {
                    let name = spec
                        .path
                        .last()
                        .cloned()
                        .unwrap_or_else(|| "Layer".to_owned());

                    self.output.push_layer(Layer {
                        name,
                        parent,
                        raster: Raster {
                            reader: self.reader.clone(),
                            header_index: spec.header_index,
                            canvas_w: self.canvas_w,
                            canvas_h: self.canvas_h,
                            display_origin: self.display_origin,
                            channels: spec.channels,
                        },
                        visible: true,
                        opacity: u8::MAX,
                        blend_mode: BlendMode::Normal,
                        clipped: false,
                    });
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use exr::prelude::{
        AnyChannel, AnyChannels, Encoding, FlatSamples, Image, ImageAttributes, IntegerBounds,
        LayerAttributes, SmallVec, Vec2, WritableImage,
    };
    use ika_compositing::layers::LayerLayout;
    use std::io::Cursor;

    fn write_exr_bytes<'a, L>(image: &'a Image<L>) -> Vec<u8>
    where
        L: exr::image::write::layers::WritableLayers<'a>,
    {
        let mut cursor = Cursor::new(Vec::new());
        image.write().to_buffered(&mut cursor).expect("write EXR");
        cursor.into_inner()
    }

    fn rgba_region(pixels: &LayerPixels) -> ([u32; 2], [u32; 2], &[u8]) {
        match pixels.layout {
            LayerLayout::Rgba { region, .. } => {
                (region.origin, region.size, pixels.bytes.as_slice())
            }
            LayerLayout::Tiles => panic!("expected Rgba layout"),
        }
    }

    #[test]
    fn is_multilayer_distinguishes_single_vs_multi_channel_and_multipart() {
        // 1. Single-layer R,G,B,A -> false
        let rgba_channels = AnyChannels::sort(SmallVec::from_vec(vec![
            AnyChannel::new("R", FlatSamples::F32(vec![1.0; 4])),
            AnyChannel::new("G", FlatSamples::F32(vec![0.0; 4])),
            AnyChannel::new("B", FlatSamples::F32(vec![0.0; 4])),
            AnyChannel::new("A", FlatSamples::F32(vec![1.0; 4])),
        ]));
        let rgba_exr = write_exr_bytes(&Image::from_layer(exr::image::Layer::new(
            (2, 2),
            LayerAttributes::named("main"),
            Encoding::FAST_LOSSLESS,
            rgba_channels,
        )));
        assert!(!is_multilayer(Box::new(Cursor::new(rgba_exr))).unwrap());

        // 2. Single-layer R,G,B,A,Z -> false (all share root prefix "")
        let rgbaz_channels = AnyChannels::sort(SmallVec::from_vec(vec![
            AnyChannel::new("R", FlatSamples::F32(vec![1.0; 4])),
            AnyChannel::new("G", FlatSamples::F32(vec![0.5; 4])),
            AnyChannel::new("B", FlatSamples::F32(vec![0.0; 4])),
            AnyChannel::new("A", FlatSamples::F32(vec![1.0; 4])),
            AnyChannel::new("Z", FlatSamples::F32(vec![0.25; 4])),
        ]));
        let rgbaz_exr = write_exr_bytes(&Image::from_layer(exr::image::Layer::new(
            (2, 2),
            LayerAttributes::default(),
            Encoding::FAST_LOSSLESS,
            rgbaz_channels,
        )));
        assert!(!is_multilayer(Box::new(Cursor::new(rgbaz_exr))).unwrap());

        // 3. Single-part dot-prefix multi-channel (diffuse + specular) -> true
        let multi_ch = AnyChannels::sort(SmallVec::from_vec(vec![
            AnyChannel::new("diffuse.R", FlatSamples::F32(vec![1.0; 4])),
            AnyChannel::new("diffuse.G", FlatSamples::F32(vec![0.0; 4])),
            AnyChannel::new("diffuse.B", FlatSamples::F32(vec![0.0; 4])),
            AnyChannel::new("specular.R", FlatSamples::F32(vec![0.0; 4])),
            AnyChannel::new("specular.G", FlatSamples::F32(vec![1.0; 4])),
            AnyChannel::new("specular.B", FlatSamples::F32(vec![0.0; 4])),
        ]));
        let dot_exr = write_exr_bytes(&Image::from_layer(exr::image::Layer::new(
            (2, 2),
            LayerAttributes::default(),
            Encoding::FAST_LOSSLESS,
            multi_ch,
        )));
        assert!(is_multilayer(Box::new(Cursor::new(dot_exr))).unwrap());

        // 4. Multi-part EXR (2 headers) -> true
        let part0 = exr::image::Layer::new(
            (2, 2),
            LayerAttributes::named("PartA"),
            Encoding::FAST_LOSSLESS,
            AnyChannels::sort(SmallVec::from_vec(vec![AnyChannel::new(
                "Y",
                FlatSamples::F32(vec![0.5; 4]),
            )])),
        );
        let part1 = exr::image::Layer::new(
            (2, 2),
            LayerAttributes::named("PartB"),
            Encoding::FAST_LOSSLESS,
            AnyChannels::sort(SmallVec::from_vec(vec![AnyChannel::new(
                "Y",
                FlatSamples::F32(vec![1.0; 4]),
            )])),
        );
        let mp_exr = write_exr_bytes(&Image::from_layers(
            ImageAttributes::with_size((2, 2)),
            vec![part0, part1],
        ));
        assert!(is_multilayer(Box::new(Cursor::new(mp_exr))).unwrap());
    }

    #[test]
    fn decodes_nested_dot_groups_premultiplied_f32_f16_and_yca() {
        // Premultiplied linear RGBA pixel (0,0): straight linear (0.5, 0.0, 1.0) * alpha 0.5
        //   -> stored premul (0.25, 0.0, 0.5, 0.5)
        //   -> unpremultiplied linear (0.5, 0.0, 1.0), alpha 0.5
        //   -> sRGB u8: linear_to_srgb_u8(0.5) = 188, 0, 255, alpha = 128
        // Pixel (1,0): alpha 0.0 -> [0, 0, 0, 0]
        let channels = AnyChannels::sort(SmallVec::from_vec(vec![
            // Nested group: ViewLayer -> DiffDir (F16)
            AnyChannel::new(
                "ViewLayer.DiffDir.R",
                FlatSamples::F16(vec![f16::from_f32(1.0), f16::from_f32(0.0)]),
            ),
            AnyChannel::new(
                "ViewLayer.DiffDir.G",
                FlatSamples::F16(vec![f16::from_f32(0.0), f16::from_f32(1.0)]),
            ),
            AnyChannel::new(
                "ViewLayer.DiffDir.B",
                FlatSamples::F16(vec![f16::from_f32(0.0), f16::from_f32(0.0)]),
            ),
            // Nested primary layer: ViewLayer -> Combined (F32 premultiplied)
            AnyChannel::new("ViewLayer.Combined.R", FlatSamples::F32(vec![0.25, 0.9])),
            AnyChannel::new("ViewLayer.Combined.G", FlatSamples::F32(vec![0.0, 0.9])),
            AnyChannel::new("ViewLayer.Combined.B", FlatSamples::F32(vec![0.5, 0.9])),
            AnyChannel::new("ViewLayer.Combined.A", FlatSamples::F32(vec![0.5, 0.0])),
            // Single-channel U32 pass
            AnyChannel::new("ViewLayer.Id.U", FlatSamples::U32(vec![u32::MAX, 0])),
            // Vector X/Y/Z pass
            AnyChannel::new("Normal.X", FlatSamples::F32(vec![1.0, 0.0])),
            AnyChannel::new("Normal.Y", FlatSamples::F32(vec![0.0, 1.0])),
            AnyChannel::new("Normal.Z", FlatSamples::F32(vec![0.0, 0.0])),
            // Rec.709 Y/RY/BY pass representing pure linear (1.0, 0.0, 0.0) -> Y=0.2126, RY=(1-Y)/Y, BY=-1
            AnyChannel::new("Luma.Y", FlatSamples::F32(vec![0.2126, 0.0])),
            AnyChannel::new(
                "Luma.RY",
                FlatSamples::F32(vec![(1.0 - 0.2126) / 0.2126, 0.0]),
            ),
            AnyChannel::new("Luma.BY", FlatSamples::F32(vec![-1.0, 0.0])),
        ]));

        let bytes = write_exr_bytes(&Image::from_layer(exr::image::Layer::new(
            (2, 1),
            LayerAttributes::default(),
            Encoding::FAST_LOSSLESS,
            channels,
        )));

        let doc = parse_reader(Box::new(Cursor::new(bytes))).expect("parse EXR");
        assert_eq!((doc.width, doc.height), (2, 1));
        assert_eq!(doc.groups.len(), 1);
        assert_eq!(doc.groups[0].name, "ViewLayer");

        // Inside ViewLayer, Combined must be promoted before DiffDir and Id
        let vl_layers: Vec<&str> = doc
            .layers
            .iter()
            .filter(|l| l.parent == Some(0))
            .map(|l| l.name.as_str())
            .collect();
        assert_eq!(vl_layers, vec!["Combined", "DiffDir", "Id"]);

        let combined = doc.layers.iter().find(|l| l.name == "Combined").unwrap();
        let px_c = combined.raster.decode().unwrap();
        let (orig, size, data) = rgba_region(&px_c);
        assert_eq!((orig, size), ([0, 0], [2, 1]));
        assert_eq!(&data[0..4], &[linear_to_srgb_u8(0.5), 0, 255, 128]);
        assert_eq!(&data[4..8], &[0, 0, 0, 0]);

        let diff = doc.layers.iter().find(|l| l.name == "DiffDir").unwrap();
        let px_d = diff.raster.decode().unwrap();
        let (_, _, data_d) = rgba_region(&px_d);
        assert_eq!(&data_d[0..4], &[255, 0, 0, 255]);
        assert_eq!(&data_d[4..8], &[0, 255, 0, 255]);

        let id_layer = doc.layers.iter().find(|l| l.name == "Id").unwrap();
        let px_id = id_layer.raster.decode().unwrap();
        let (_, _, data_id) = rgba_region(&px_id);
        assert_eq!(&data_id[0..4], &[255, 255, 255, 255]);
        assert_eq!(&data_id[4..8], &[0, 0, 0, 255]);

        let normal = doc.layers.iter().find(|l| l.name == "Normal").unwrap();
        let px_n = normal.raster.decode().unwrap();
        let (_, _, data_n) = rgba_region(&px_n);
        assert_eq!(&data_n[0..4], &[255, 0, 0, 255]);
        assert_eq!(&data_n[4..8], &[0, 255, 0, 255]);

        let luma = doc.layers.iter().find(|l| l.name == "Luma").unwrap();
        let px_l = luma.raster.decode().unwrap();
        let (_, _, data_l) = rgba_region(&px_l);
        assert_eq!(&data_l[0..4], &[255, 0, 0, 255]);
        assert_eq!(&data_l[4..8], &[0, 0, 0, 255]);
    }

    #[test]
    fn multipart_offset_data_window_clips_to_display_window() {
        // Display window: origin (10, 20), size (4, 3)
        // Part 0 data window: origin (9, 21), size (3, 3) -> offset (-1, +1)
        //   Visible canvas region: x in 0..2 (data x in 1..3), y in 1..3 (data y in 0..2)
        //   Visible size: 2x2 at canvas origin (0, 1)
        // Part 1 data window: completely outside display window at (50, 50) -> empty_pixels
        let mut r0 = Vec::new();
        for dy in 0..3 {
            for dx in 0..3 {
                // Distinct linear values so we verify exact clipping coordinates
                r0.push(if dx == 1 && dy == 0 { 1.0 } else { 0.0 });
            }
        }
        let part0 = exr::image::Layer::new(
            (3, 3),
            LayerAttributes::named("Beauty").with_position(Vec2(9, 21)),
            Encoding::FAST_LOSSLESS,
            AnyChannels::sort(SmallVec::from_vec(vec![
                AnyChannel::new("R", FlatSamples::F32(r0)),
                AnyChannel::new("G", FlatSamples::F32(vec![0.0; 9])),
                AnyChannel::new("B", FlatSamples::F32(vec![0.0; 9])),
            ])),
        );
        let part1 = exr::image::Layer::new(
            (2, 2),
            LayerAttributes::named("Offscreen").with_position(Vec2(50, 50)),
            Encoding::FAST_LOSSLESS,
            AnyChannels::sort(SmallVec::from_vec(vec![AnyChannel::new(
                "Z",
                FlatSamples::F32(vec![1.0; 4]),
            )])),
        );

        let image = Image::from_layers(
            ImageAttributes::new(IntegerBounds::new(Vec2(10, 20), Vec2(4, 3))),
            vec![part0, part1],
        );
        let bytes = write_exr_bytes(&image);

        let doc = parse_reader(Box::new(Cursor::new(bytes))).expect("parse multipart EXR");
        assert_eq!((doc.width, doc.height), (4, 3));
        assert_eq!(doc.layers.len(), 2);

        let px0 = doc.layers[0].raster.decode().unwrap();
        let (orig0, size0, data0) = rgba_region(&px0);
        assert_eq!(orig0, [0, 1]);
        assert_eq!(size0, [2, 2]);
        // (src_x=1, src_y=0) -> visible (0, 0) is red [255, 0, 0, 255]; remaining 3 are black
        assert_eq!(&data0[0..4], &[255, 0, 0, 255]);
        assert_eq!(&data0[4..8], &[0, 0, 0, 255]);

        let px1 = doc.layers[1].raster.decode().unwrap();
        let (_, size1, _) = rgba_region(&px1);
        assert_eq!(size1, [0, 0]);
    }

    #[test]
    fn rejects_subsampled_channels() {
        let layer = exr::image::Layer::new(
            (2, 2),
            LayerAttributes::default(),
            Encoding::UNCOMPRESSED,
            AnyChannels::sort(SmallVec::from_vec(vec![
                AnyChannel::new("RY", FlatSamples::F32(vec![0.0; 4])),
                AnyChannel::new("Y", FlatSamples::F32(vec![0.5; 4])),
            ])),
        );
        let mut bytes = write_exr_bytes(&Image::from_layer(layer));
        // Locate "RY\0" in chlist attribute and patch xSampling (offset +11) from 1 to 2.
        let pos = bytes
            .windows(3)
            .position(|w| w == b"RY\0")
            .expect("RY channel in chlist");
        assert_eq!(&bytes[pos + 11..pos + 15], &1i32.to_le_bytes());
        bytes[pos + 11..pos + 15].copy_from_slice(&2i32.to_le_bytes());
        let err = parse_reader(Box::new(Cursor::new(bytes))).err().unwrap();
        assert!(
            err.to_ascii_lowercase().contains("subsampl"),
            "unexpected error: {err}"
        );
    }
}
