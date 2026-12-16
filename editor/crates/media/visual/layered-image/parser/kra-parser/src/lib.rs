mod animation;
mod math;

use animation::Channels;
pub use animation::{Animation, Cel, Opacity, Raster};
use std::borrow::Cow;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Cursor, Read};
use std::sync::{Arc, Mutex};

use half::f16;
use moxcms::{ColorProfile, Layout, TransformOptions};
use panko::{I64Vec2, IVec2, UVec2};
use roxmltree::Node as Element;
use shrimply_asset::ReadSeek;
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
    pub animation: Option<Animation>,
}

pub struct Layer {
    pub name: String,
    pub parent: Option<u32>,
    pub content: LayerContent,
    pub visible: bool,
    pub opacity: Opacity,
    pub blend_mode: String,
}

pub enum LayerContent {
    Rgba(Vec<u8>),
    Krita(Box<Raster>),
    Svg(Option<Arc<ika::svg::Svg>>),
}

pub struct Group {
    pub id: u32,
    pub name: String,
    pub parent: Option<u32>,
    pub visible: bool,
    pub opacity: Opacity,
}

#[derive(Clone, Copy)]
pub enum Node {
    Layer(usize),
    Group(u32),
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

type Archive = ZipArchive<BufReader<Box<dyn ReadSeek>>>;

pub fn parse(bytes: &[u8]) -> Result<Document, String> {
    parse_reader(Box::new(Cursor::new(bytes.to_owned())))
}

pub fn parse_reader(reader: Box<dyn ReadSeek>) -> Result<Document, String> {
    let shared = Arc::new(Mutex::new(
        ZipArchive::new(BufReader::new(reader)).map_err(|e| e.to_string())?,
    ));
    let mut archive = shared.lock().expect("Krita archive lock poisoned");
    let maindoc = read_entry(&mut archive, "maindoc.xml")?;
    let doc = xml(&maindoc)?;
    let image = doc
        .root_element()
        .children()
        .find(|n| n.has_tag_name("IMAGE"))
        .ok_or("Krita document has no image")?;
    let width = number(image, "width")?;
    let height = number(image, "height")?;
    let size = UVec2::new(width, height);
    (width as usize)
        .checked_mul(height as usize)
        .filter(|pixels| (1..=MAX_CANVAS_PIXELS).contains(pixels))
        .ok_or_else(|| format!("invalid Krita canvas {width}x{height}"))?;
    let name = required(image, "name")?;
    let directory = format!("{name}/layers");
    let document_profile = read_optional_entry(&mut archive, &format!("{name}/annotations/icc"))?;
    let mut layers = Vec::new();
    let mut groups = Vec::new();
    let mut nodes = Vec::new();
    let mut parents = HashMap::new();
    let mut last_key = None;
    for node in image.descendants().filter(|n| n.has_tag_name("layer")) {
        let kind = required(node, "nodetype")?;
        if !matches!(kind, "grouplayer" | "paintlayer" | "shapelayer") {
            continue;
        }
        let parent = node.ancestors().find_map(|n| parents.get(&n.id()).copied());
        let name = required(node, "name")?.to_owned();
        let visible = !matches!(node.attribute("visible"), Some("0" | "false"));
        let channels = Channels::read(&mut archive, &directory, node)?;
        last_key = last_key.max(channels.last_key());
        let opacity = channels.opacity;
        if kind == "grouplayer" {
            let id = groups.len() as u32;
            parents.insert(node.id(), id);
            groups.push(Group {
                id,
                name,
                parent,
                visible,
                opacity,
            });
            nodes.push(Node::Group(id));
            continue;
        }
        let base = format!("{directory}/{}", required(node, "filename")?);
        let content = if kind == "shapelayer" {
            use ika::image::codecs::{MAX_PIXELS, validate_size};
            validate_size([width, height], MAX_PIXELS)?;
            let svg = read_entry(&mut archive, &format!("{base}.shapelayer/content.svg"))?;
            if svg.iter().all(u8::is_ascii_whitespace) {
                LayerContent::Svg(None)
            } else {
                LayerContent::Svg(Some(Arc::new(ika::svg::Svg::parse(&svg)?)))
            }
        } else {
            let attr = |key: &str| node.attribute(key).or_else(|| image.attribute(key));
            let spec = PixelSpec::parse(attr("colorspacename").unwrap_or("RGBA"))?;
            let profile = read_optional_entry(&mut archive, &format!("{base}.icc"))?;
            let transform = color_transform(
                spec,
                profile.as_deref().or(document_profile.as_deref()),
                attr("profile"),
            )?;
            let mut frames = channels.content;
            if frames.is_empty() {
                frames.insert(0, Cel::new(&archive, &base, position(node)?)?);
            }
            LayerContent::Krita(Box::new(Raster {
                archive: shared.clone(),
                size,
                spec,
                transform,
                frames,
            }))
        };
        nodes.push(Node::Layer(layers.len()));
        layers.push(Layer {
            name,
            parent,
            content,
            visible,
            opacity,
            blend_mode: node.attribute("compositeop").unwrap_or("normal").to_owned(),
        });
    }
    let animation = last_key
        .map(|last| Animation::read(&mut archive, name, image, last))
        .transpose()?;
    Ok(Document {
        width,
        height,
        layers,
        groups,
        nodes,
        animation,
    })
}

fn read_entry(archive: &mut Archive, name: &str) -> Result<Vec<u8>, String> {
    read_optional_entry(archive, name)?.ok_or_else(|| format!("missing {name}"))
}

fn read_optional_entry(archive: &mut Archive, name: &str) -> Result<Option<Vec<u8>>, String> {
    match archive.by_name(name) {
        Ok(mut file) => {
            let capacity =
                usize::try_from(file.size()).map_err(|_| format!("{name} is too large"))?;
            let mut bytes = Vec::new();
            bytes
                .try_reserve_exact(capacity)
                .map_err(|e| e.to_string())?;
            file.read_to_end(&mut bytes)
                .map_err(|error| format!("could not read {name}: {error}"))?;
            Ok(Some(bytes))
        }
        Err(zip::result::ZipError::FileNotFound) => Ok(None),
        Err(error) => Err(format!("could not open {name}: {error}")),
    }
}

fn xml(bytes: &[u8]) -> Result<roxmltree::Document<'_>, String> {
    let text = std::str::from_utf8(bytes).map_err(|e| e.to_string())?;
    // Krita writes a public DOCTYPE on the document and its XML sidecars.
    roxmltree::Document::parse_with_options(
        text,
        roxmltree::ParsingOptions {
            allow_dtd: true,
            ..Default::default()
        },
    )
    .map_err(|e| e.to_string())
}

fn required<'a>(node: Element<'a, '_>, key: &str) -> Result<&'a str, String> {
    node.attribute(key)
        .ok_or_else(|| format!("Krita {} has no {key} attribute", node.tag_name().name()))
}

fn number<T: std::str::FromStr>(node: Element<'_, '_>, key: &str) -> Result<T, String> {
    required(node, key)?
        .parse()
        .map_err(|_| format!("invalid Krita {key} attribute"))
}

fn position(node: Element<'_, '_>) -> Result<IVec2, String> {
    let coordinate = |key| {
        node.attribute(key)
            .map(|_| number(node, key))
            .unwrap_or(Ok(0))
    };
    Ok(IVec2::new(coordinate("x")?, coordinate("y")?))
}

fn decode_tiles(
    mut cursor: impl BufRead,
    raster: &Raster,
    offset: IVec2,
    default_pixel: &[u8],
) -> Result<Vec<u8>, String> {
    let size = raster.size;
    let pixel_size = raster.spec.pixel_size();
    read_header(&mut cursor, "VERSION", Some("2"))?;
    read_header(&mut cursor, "TILEWIDTH", Some(&TILE_WIDTH.to_string()))?;
    read_header(&mut cursor, "TILEHEIGHT", Some(&TILE_HEIGHT.to_string()))?;
    read_header(&mut cursor, "PIXELSIZE", Some(&pixel_size.to_string()))?;
    let tile_count = read_header(&mut cursor, "DATA", None)?
        .parse::<usize>()
        .map_err(|_| "invalid Krita tile count".to_string())?;
    // Convert only the stored tiles and the default pixel. Never allocate a
    // second canvas in the source color space, even for 32-bit float layers.
    let mut background = [0; 4];
    raster.convert(default_pixel, &mut background)?;
    let pixels = size.x as usize * size.y as usize;
    let mut canvas = if background == [0; 4] {
        vec![0; pixels * 4]
    } else {
        background.repeat(pixels)
    };
    let mut rgba = vec![0; TILE_WIDTH * TILE_HEIGHT * 4];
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
        raster.convert(tile_slice, &mut rgba)?;
        copy_tile(
            &mut canvas,
            size,
            tile_position.as_i64vec2() + offset.as_i64vec2(),
            &rgba,
        );
    }
    if !cursor.fill_buf().map_err(|e| e.to_string())?.is_empty() {
        return Err("trailing Krita tile data".into());
    }
    Ok(canvas)
}

fn read_header(
    cursor: &mut impl BufRead,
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

fn copy_tile(canvas: &mut [u8], canvas_size: UVec2, tile_position: I64Vec2, tile: &[u8]) {
    let x_start = (-tile_position.x).clamp(0, TILE_WIDTH as i64) as usize;
    let x_end = (i64::from(canvas_size.x) - tile_position.x).clamp(0, TILE_WIDTH as i64) as usize;
    if x_start >= x_end {
        return;
    }
    let copy_bytes = (x_end - x_start) * 4;
    let dst_x = (tile_position.x + x_start as i64) as usize;
    for row in 0..TILE_HEIGHT {
        let y = tile_position.y + row as i64;
        if !(0..i64::from(canvas_size.y)).contains(&y) {
            continue;
        }
        let src = (row * TILE_WIDTH + x_start) * 4;
        let dst = (y as usize * canvas_size.x as usize + dst_x) * 4;
        canvas[dst..dst + copy_bytes].copy_from_slice(&tile[src..src + copy_bytes]);
    }
}

impl Raster {
    fn convert(&self, native: &[u8], rgba: &mut [u8]) -> Result<(), String> {
        let source = normalize_u8(native, self.spec)?;
        if let Some(transform) = &self.transform {
            transform
                .transform(&source, rgba)
                .map_err(|e| format!("ICC transform failed: {e:?}"))?;
        } else {
            for (&gray, pixel) in source.iter().zip(rgba.as_chunks_mut::<4>().0) {
                *pixel = [gray, gray, gray, u8::MAX];
            }
        }
        Ok(())
    }
}

fn color_transform(
    spec: PixelSpec,
    profile: Option<&[u8]>,
    profile_name: Option<&str>,
) -> Result<Option<Arc<moxcms::Transform8BitExecutor>>, String> {
    if spec.model == Model::Alpha {
        return Ok(None);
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
    Ok(Some(transform))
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
        .chunks_mut(channels)
        .zip(native.chunks_exact(spec.pixel_size()))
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
