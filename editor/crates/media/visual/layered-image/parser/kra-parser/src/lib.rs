use std::borrow::Cow;
use std::io::{BufRead, Cursor, Read};
use std::sync::Arc;

use half::f16;
use moxcms::{ColorProfile, Layout, TransformOptions};
use panko::{I64Vec2, IVec2, UVec2};
use quick_xml::Reader;
use quick_xml::XmlVersion;
use quick_xml::events::{BytesStart, Event};
use rayon::prelude::*;
use zip::ZipArchive;

const TILE_WIDTH: usize = 64;
const TILE_HEIGHT: usize = 64;
const MAX_CANVAS_PIXELS: usize = 268_435_456;

pub struct Document {
    pub width: u32,
    pub height: u32,
    pub layers: Vec<Layer>,
    pub groups: Vec<Group>,
    pub nodes: Vec<Node>,
}

pub struct Layer {
    pub name: String,
    pub parent: Option<u32>,
    pub content: LayerContent,
    pub visible: bool,
    pub opacity: u8,
    pub blend_mode: String,
}

pub enum LayerContent {
    Rgba(Vec<u8>),
    Svg(Option<Arc<ika::svg::Svg>>),
}

pub struct Group {
    pub id: u32,
    pub name: String,
    pub parent: Option<u32>,
    pub visible: bool,
    pub opacity: u8,
}

#[derive(Clone, Copy)]
pub enum Node {
    Layer(usize),
    Group(u32),
}

struct LayerMetadata {
    name: String,
    filename: String,
    vector: bool,
    color_space: String,
    profile_name: Option<String>,
    position: IVec2,
    parent: Option<u32>,
    visible: bool,
    opacity: u8,
    blend_mode: String,
}

struct XmlDocument {
    width: u32,
    height: u32,
    image_name: String,
    profile_name: Option<String>,
    layers: Vec<LayerMetadata>,
    groups: Vec<Group>,
    nodes: Vec<Node>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Model {
    Rgb,
    Gray,
    Cmyk,
    Lab,
    Xyz,
    YCbCr,
    Alpha,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Depth {
    U8,
    U16,
    F16,
    F32,
}

#[derive(Clone, Copy)]
struct PixelSpec {
    model: Model,
    depth: Depth,
}

impl PixelSpec {
    fn parse(name: &str) -> Result<Self, String> {
        use {Depth::*, Model::*};
        let (model, depth) = match name {
            "RGBA" => (Rgb, U8),
            "RGBA16" => (Rgb, U16),
            "RGBAF16" | "RgbAF16" => (Rgb, F16),
            "RGBAF32" | "RgbAF32" => (Rgb, F32),
            "GRAYA" | "Grayscale + Alpha" => (Gray, U8),
            "GRAYAU16" | "GRAYA16" => (Gray, U16),
            "GRAYAF16" => (Gray, F16),
            "GRAYAF32" | "GrayF32" => (Gray, F32),
            "CMYK" => (Cmyk, U8),
            "CMYKAU16" | "CMYKA16" => (Cmyk, U16),
            "CMYKAF32" => (Cmyk, F32),
            "LABAU8" => (Lab, U8),
            "LABA" => (Lab, U16),
            "LABAF32" => (Lab, F32),
            "XYZA8" => (Xyz, U8),
            "XYZA16" => (Xyz, U16),
            "XYZAF16" | "XyzAF16" => (Xyz, F16),
            "XYZAF32" | "XyzAF32" => (Xyz, F32),
            "YCBCRA8" | "YCbCrA" => (YCbCr, U8),
            "YCBCRAU16" | "YCbCrAU16" => (YCbCr, U16),
            "YCBCRF32" => (YCbCr, F32),
            "ALPHA" => (Alpha, U8),
            "ALPHAU16" => (Alpha, U16),
            "ALPHAF16" => (Alpha, F16),
            "ALPHAF32" => (Alpha, F32),
            _ => return Err(format!("unsupported Krita color space {name}")),
        };
        Ok(Self { model, depth })
    }

    fn channels(self) -> usize {
        match self.model {
            Model::Alpha => 1,
            Model::Gray => 2,
            Model::Cmyk => 5,
            Model::Rgb | Model::Lab | Model::Xyz | Model::YCbCr => 4,
        }
    }

    fn blue_first(self) -> bool {
        self.model == Model::Rgb && matches!(self.depth, Depth::U8 | Depth::U16)
    }

    fn bytes_per_channel(self) -> usize {
        match self.depth {
            Depth::U8 => 1,
            Depth::U16 | Depth::F16 => 2,
            Depth::F32 => 4,
        }
    }

    fn pixel_size(self) -> usize {
        self.channels() * self.bytes_per_channel()
    }
}

pub fn parse(bytes: &[u8]) -> Result<Document, String> {
    let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(|error| error.to_string())?;
    let maindoc = read_entry(&mut archive, "maindoc.xml")?;
    let xml = parse_xml(&maindoc)?;
    let pixels = (xml.width as usize)
        .checked_mul(xml.height as usize)
        .filter(|pixels| *pixels <= MAX_CANVAS_PIXELS)
        .ok_or_else(|| format!("Krita canvas {}x{} is too large", xml.width, xml.height))?;
    if xml.layers.iter().any(|layer| layer.vector) {
        use ika::image::codecs::{MAX_PIXELS, validate_size};
        validate_size([xml.width, xml.height], MAX_PIXELS)?;
    }
    let document_profile =
        read_optional_entry(&mut archive, &format!("{}/annotations/icc", xml.image_name))?;
    let mut layers = Vec::with_capacity(xml.layers.len());
    for metadata in xml.layers {
        let base = format!("{}/layers/{}", xml.image_name, metadata.filename);
        let content = if metadata.vector {
            let svg = read_entry(&mut archive, &format!("{base}.shapelayer/content.svg"))?;
            if svg.iter().all(u8::is_ascii_whitespace) {
                LayerContent::Svg(None)
            } else {
                LayerContent::Svg(Some(Arc::new(ika::svg::Svg::parse(&svg)?)))
            }
        } else {
            let spec = PixelSpec::parse(&metadata.color_space)?;
            let stream = read_entry(&mut archive, &base)?;
            let default_pixel = read_optional_entry(&mut archive, &format!("{base}.defaultpixel"))?
                .unwrap_or_else(|| vec![0; spec.pixel_size()]);
            if default_pixel.len() != spec.pixel_size() {
                return Err(format!(
                    "{} has a {} byte default pixel, expected {}",
                    metadata.name,
                    default_pixel.len(),
                    spec.pixel_size(),
                ));
            }
            let native = decode_tiles(
                &stream,
                UVec2::new(xml.width, xml.height),
                metadata.position,
                spec,
                &default_pixel,
                pixels,
            )?;
            let layer_profile = read_optional_entry(&mut archive, &format!("{base}.icc"))?;
            let profile = layer_profile.as_deref().or(document_profile.as_deref());
            LayerContent::Rgba(convert_to_rgba8(
                &native,
                spec,
                profile,
                metadata
                    .profile_name
                    .as_deref()
                    .or(xml.profile_name.as_deref()),
            )?)
        };
        layers.push(Layer {
            name: metadata.name,
            parent: metadata.parent,
            content,
            visible: metadata.visible,
            opacity: metadata.opacity,
            blend_mode: metadata.blend_mode,
        });
    }
    Ok(Document {
        width: xml.width,
        height: xml.height,
        layers,
        groups: xml.groups,
        nodes: xml.nodes,
    })
}

fn read_entry(archive: &mut ZipArchive<Cursor<&[u8]>>, name: &str) -> Result<Vec<u8>, String> {
    read_optional_entry(archive, name)?.ok_or_else(|| format!("missing {name}"))
}

fn read_optional_entry(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    name: &str,
) -> Result<Option<Vec<u8>>, String> {
    match archive.by_name(name) {
        Ok(mut file) => {
            let capacity =
                usize::try_from(file.size()).map_err(|_| format!("{name} is too large"))?;
            let mut bytes = Vec::with_capacity(capacity);
            file.read_to_end(&mut bytes)
                .map_err(|error| format!("could not read {name}: {error}"))?;
            Ok(Some(bytes))
        }
        Err(zip::result::ZipError::FileNotFound) => Ok(None),
        Err(error) => Err(format!("could not open {name}: {error}")),
    }
}

fn parse_xml(bytes: &[u8]) -> Result<XmlDocument, String> {
    let xml = std::str::from_utf8(bytes).map_err(|error| error.to_string())?;
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);
    let mut width = None;
    let mut height = None;
    let mut image_name = None;
    let mut document_color_space = "RGBA".to_string();
    let mut profile_name = None;
    let mut layers = Vec::new();
    let mut groups = Vec::new();
    let mut nodes = Vec::new();
    let mut scopes = Vec::<Option<u32>>::new();
    loop {
        let event = reader.read_event().map_err(|error| error.to_string())?;
        let is_start = matches!(event, Event::Start(_));
        match event {
            Event::Start(element) if element.local_name().as_ref() == "IMAGE" => {
                width = Some(parse_attribute(&element, "width", None)?);
                height = Some(parse_attribute(&element, "height", None)?);
                image_name = Some(required_attribute(&element, "name")?);
                if let Some(value) = attribute(&element, "colorspacename")? {
                    document_color_space = value;
                }
                profile_name = attribute(&element, "profile")?;
            }
            Event::Start(element) | Event::Empty(element)
                if element.local_name().as_ref() == "layer" =>
            {
                let scope = parse_layer(
                    &element,
                    &document_color_space,
                    &scopes,
                    &mut layers,
                    &mut groups,
                    &mut nodes,
                )?;
                if is_start {
                    scopes.push(scope);
                }
            }
            Event::End(element) if element.local_name().as_ref() == "layer" => {
                scopes.pop();
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(XmlDocument {
        width: width.ok_or_else(|| "Krita document has no width".to_string())?,
        height: height.ok_or_else(|| "Krita document has no height".to_string())?,
        image_name: image_name.ok_or_else(|| "Krita document has no image name".to_string())?,
        profile_name,
        layers,
        groups,
        nodes,
    })
}

fn parse_layer(
    element: &BytesStart<'_>,
    document_color_space: &str,
    scopes: &[Option<u32>],
    layers: &mut Vec<LayerMetadata>,
    groups: &mut Vec<Group>,
    nodes: &mut Vec<Node>,
) -> Result<Option<u32>, String> {
    let node_type = required_attribute(element, "nodetype")?;
    if !matches!(
        node_type.as_str(),
        "grouplayer" | "paintlayer" | "shapelayer"
    ) {
        return Ok(None);
    }
    let parent = scopes.iter().rev().find_map(|scope| *scope);
    let name = required_attribute(element, "name")?;
    let visible = attribute(element, "visible")?.is_none_or(|v| v != "0" && v != "false");
    let opacity = parse_attribute(element, "opacity", Some(u8::MAX))?;
    if node_type == "grouplayer" {
        let id = groups.len() as u32;
        groups.push(Group {
            id,
            name,
            parent,
            visible,
            opacity,
        });
        nodes.push(Node::Group(id));
        return Ok(Some(id));
    }
    let index = layers.len();
    layers.push(LayerMetadata {
        name,
        filename: required_attribute(element, "filename")?,
        vector: node_type == "shapelayer",
        color_space: attribute(element, "colorspacename")?
            .unwrap_or_else(|| document_color_space.to_string()),
        profile_name: attribute(element, "profile")?,
        position: IVec2::new(
            parse_attribute(element, "x", Some(0))?,
            parse_attribute(element, "y", Some(0))?,
        ),
        parent,
        visible,
        opacity,
        blend_mode: attribute(element, "compositeop")?.unwrap_or_else(|| "normal".to_string()),
    });
    nodes.push(Node::Layer(index));
    Ok(None)
}

fn attribute(element: &BytesStart<'_>, key: &str) -> Result<Option<String>, String> {
    for attribute in element.attributes().with_checks(false) {
        let attribute = attribute.map_err(|error| error.to_string())?;
        if attribute.key.local_name().as_ref() == key {
            return attribute
                .normalized_value(XmlVersion::Implicit1_0)
                .map(|value| Some(value.into_owned()))
                .map_err(|error| error.to_string());
        }
    }
    Ok(None)
}

fn required_attribute(element: &BytesStart<'_>, key: &str) -> Result<String, String> {
    attribute(element, key)?.ok_or_else(|| {
        format!(
            "Krita XML element {} has no {} attribute",
            element.local_name().as_ref(),
            key,
        )
    })
}

fn parse_attribute<T: std::str::FromStr>(
    element: &BytesStart<'_>,
    key: &str,
    default: Option<T>,
) -> Result<T, String> {
    let value = match default {
        Some(default) => match attribute(element, key)? {
            Some(value) => value,
            None => return Ok(default),
        },
        None => required_attribute(element, key)?,
    };
    value
        .parse()
        .map_err(|_| format!("invalid {key} attribute"))
}

fn decode_tiles(
    bytes: &[u8],
    size: UVec2,
    offset: IVec2,
    spec: PixelSpec,
    default_pixel: &[u8],
    pixels: usize,
) -> Result<Vec<u8>, String> {
    let pixel_size = spec.pixel_size();
    let total_bytes = pixels
        .checked_mul(pixel_size)
        .ok_or_else(|| "Krita layer is too large".to_string())?;
    let mut native = if default_pixel.iter().all(|&b| b == 0) {
        vec![0; total_bytes]
    } else {
        let mut buf = Vec::with_capacity(total_bytes);
        for _ in 0..pixels {
            buf.extend_from_slice(default_pixel);
        }
        buf
    };
    let mut cursor = Cursor::new(bytes);
    read_header(&mut cursor, "VERSION", Some("2"))?;
    read_header(&mut cursor, "TILEWIDTH", Some(&TILE_WIDTH.to_string()))?;
    read_header(&mut cursor, "TILEHEIGHT", Some(&TILE_HEIGHT.to_string()))?;
    read_header(&mut cursor, "PIXELSIZE", Some(&pixel_size.to_string()))?;
    let tile_count = read_header(&mut cursor, "DATA", None)?
        .parse::<usize>()
        .map_err(|_| "invalid Krita tile count".to_string())?;
    let tile_bytes = TILE_WIDTH * TILE_HEIGHT * pixel_size;
    let mut header = String::new();
    let mut payload = Vec::new();
    let mut tile = vec![0; tile_bytes];
    for _ in 0..tile_count {
        header.clear();
        cursor
            .read_line(&mut header)
            .map_err(|error| error.to_string())?;
        let mut fields = header.trim_end().split(',');
        let (Some(x), Some(y), Some("LZF"), Some(size_str), None) = (
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
        ) else {
            return Err(format!("invalid Krita tile header {header:?}"));
        };
        let tile_position = IVec2::new(
            x.parse::<i32>()
                .map_err(|_| "invalid Krita tile x coordinate".to_string())?,
            y.parse::<i32>()
                .map_err(|_| "invalid Krita tile y coordinate".to_string())?,
        );
        let payload_size = size_str
            .parse::<usize>()
            .map_err(|_| "invalid Krita tile size".to_string())?;
        if payload_size == 0 || payload_size > tile_bytes + 1 {
            return Err(format!("invalid Krita tile payload size {payload_size}"));
        }
        payload.resize(payload_size, 0);
        cursor
            .read_exact(&mut payload)
            .map_err(|error| format!("truncated Krita tile: {error}"))?;
        let tile_slice: &[u8] = match payload[0] {
            0 if payload.len() == tile_bytes + 1 => &payload[1..],
            0 => return Err("raw Krita tile has the wrong size".to_string()),
            1 => {
                let linear = lzf::decompress(&payload[1..], tile_bytes)
                    .map_err(|error| format!("could not decompress Krita tile: {error:?}"))?;
                if linear.len() != tile_bytes {
                    return Err("decompressed Krita tile has the wrong size".to_string());
                }
                delinearize_into(&linear, pixel_size, &mut tile);
                &tile
            }
            flag => return Err(format!("unknown Krita tile compression flag {flag}")),
        };
        copy_tile(
            &mut native,
            size,
            pixel_size,
            tile_position.as_i64vec2() + offset.as_i64vec2(),
            tile_slice,
        );
    }
    Ok(native)
}

fn read_header(
    cursor: &mut Cursor<&[u8]>,
    key: &str,
    expected: Option<&str>,
) -> Result<String, String> {
    let mut line = String::new();
    cursor
        .read_line(&mut line)
        .map_err(|error| error.to_string())?;
    let (actual_key, value) = line
        .trim_end()
        .split_once(' ')
        .ok_or_else(|| format!("invalid Krita layer header {line:?}"))?;
    if actual_key != key {
        return Err(format!("expected Krita {key} header, found {actual_key}"));
    }
    if expected.is_some_and(|expected| value != expected) {
        return Err(format!("unsupported Krita {key} {value}"));
    }
    Ok(value.to_string())
}

fn delinearize_into(linear: &[u8], pixel_size: usize, out: &mut [u8]) {
    let stride = linear.len() / pixel_size;
    for pixel in 0..stride {
        for byte in 0..pixel_size {
            out[pixel * pixel_size + byte] = linear[byte * stride + pixel];
        }
    }
}

fn copy_tile(
    canvas: &mut [u8],
    canvas_size: UVec2,
    pixel_size: usize,
    tile_position: I64Vec2,
    tile: &[u8],
) {
    let x_start = (-tile_position.x).clamp(0, TILE_WIDTH as i64) as usize;
    let x_end = (i64::from(canvas_size.x) - tile_position.x).clamp(0, TILE_WIDTH as i64) as usize;
    if x_start >= x_end {
        return;
    }
    let copy_bytes = (x_end - x_start) * pixel_size;
    let dst_x = (tile_position.x + x_start as i64) as usize;
    for row in 0..TILE_HEIGHT {
        let y = tile_position.y + row as i64;
        if !(0..i64::from(canvas_size.y)).contains(&y) {
            continue;
        }
        let src = (row * TILE_WIDTH + x_start) * pixel_size;
        let dst = (y as usize * canvas_size.x as usize + dst_x) * pixel_size;
        canvas[dst..dst + copy_bytes].copy_from_slice(&tile[src..src + copy_bytes]);
    }
}

fn convert_to_rgba8(
    native: &[u8],
    spec: PixelSpec,
    profile: Option<&[u8]>,
    profile_name: Option<&str>,
) -> Result<Vec<u8>, String> {
    let source = normalize_u8(native, spec)?;
    if spec.model == Model::Alpha {
        return Ok(source
            .iter()
            .flat_map(|&gray| [gray, gray, gray, u8::MAX])
            .collect());
    }
    let source_profile = if let Some(profile) = profile {
        ColorProfile::new_from_slice(profile)
            .map_err(|error| format!("could not parse embedded ICC profile: {error:?}"))?
    } else if spec.model == Model::Rgb
        && profile_name
            .is_none_or(|name| name.is_empty() || name.to_ascii_lowercase().contains("srgb"))
    {
        ColorProfile::new_srgb()
    } else {
        return Err(format!(
            "{:?} pixels require an embedded ICC profile",
            spec.model,
        ));
    };
    let destination_profile = ColorProfile::new_srgb();
    let layout = match spec.model {
        Model::Gray => Layout::GrayAlpha,
        Model::Cmyk => Layout::Cmyka,
        _ => Layout::Rgba,
    };
    let transform = source_profile
        .create_transform_8bit(
            layout,
            &destination_profile,
            Layout::Rgba,
            TransformOptions::default(),
        )
        .map_err(|error| format!("could not create ICC transform: {error:?}"))?;
    let pixel_count = native.len() / spec.pixel_size();
    let mut rgba = vec![0; pixel_count * 4];
    transform
        .transform(&source, &mut rgba)
        .map_err(|error| format!("ICC transform failed: {error:?}"))?;
    Ok(rgba)
}

fn normalize_u8(native: &[u8], spec: PixelSpec) -> Result<Cow<'_, [u8]>, String> {
    if !native.len().is_multiple_of(spec.pixel_size()) {
        return Err("Krita pixel buffer has the wrong size".to_string());
    }
    if spec.depth == Depth::U8 && !spec.blue_first() {
        return Ok(Cow::Borrowed(native));
    }
    let mut output = vec![0; native.len() / spec.bytes_per_channel()];
    let channels = spec.channels();
    let blue_first = spec.blue_first();
    output
        .par_chunks_mut(channels)
        .zip(native.par_chunks_exact(spec.pixel_size()))
        .for_each(|(out, pixel)| {
            for (channel, dst) in out.iter_mut().enumerate() {
                let offset = channel * spec.bytes_per_channel();
                *dst = match spec.depth {
                    Depth::U8 => pixel[offset],
                    Depth::U16 => {
                        let value = u16::from_le_bytes([pixel[offset], pixel[offset + 1]]);
                        (value >> 8) as u8
                    }
                    Depth::F16 => {
                        let value = f16::from_le_bytes([pixel[offset], pixel[offset + 1]]).to_f32();
                        unit_float_to_u8(value)
                    }
                    Depth::F32 => {
                        let value = f32::from_le_bytes([
                            pixel[offset],
                            pixel[offset + 1],
                            pixel[offset + 2],
                            pixel[offset + 3],
                        ]);
                        unit_float_to_u8(value)
                    }
                };
            }
            if blue_first {
                out.swap(0, 2);
            }
        });
    Ok(Cow::Owned(output))
}

fn unit_float_to_u8(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}
