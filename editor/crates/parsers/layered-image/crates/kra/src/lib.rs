mod animation;
mod math;
mod transform;
pub use transform::Transforms;

use animation::Channels;
pub use animation::{Animation, Cel, Opacity, Raster};
use std::borrow::Cow;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Cursor, Read};
use std::sync::{Arc, Mutex};

use half::f16;
use ika_compositing::layers::{LayerPixels, RgbaTiles, TILE_EDGE, validate_canvas};
use moxcms::{ColorProfile, Layout, TransformOptions};
use panko::IVec2;
use roxmltree::Node as Element;
use shrimply_asset::ReadSeek;
use zip::ZipArchive;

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
    pub transforms: Transforms,
    pub blend_mode: String,
}

pub enum LayerContent {
    Paint(Box<Raster>),
    Svg(Option<Arc<ika::svg::Svg>>),
}

pub struct Group {
    pub id: u32,
    pub name: String,
    pub parent: Option<u32>,
    pub visible: bool,
    pub opacity: Opacity,
    pub transforms: Transforms,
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
    validate_canvas(width, height)?;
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
        let visible = is_visible(node);
        let transforms = Transforms::read(&mut archive, &directory, node)?;
        last_key = last_key.max(transforms.last_key());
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
                transforms,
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
            let color_map = color_transform(
                spec,
                profile.as_deref().or(document_profile.as_deref()),
                attr("profile"),
            )?;
            let mut frames = channels.content;
            if frames.is_empty() {
                frames.insert(0, Cel::new(&archive, &base, position(node)?)?);
            }
            LayerContent::Paint(Box::new(Raster {
                archive: shared.clone(),
                spec,
                color_map,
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
            transforms,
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

fn read_zip_file<R: Read>(
    mut file: zip::read::ZipFile<'_, R>,
    label: &str,
) -> Result<Vec<u8>, String> {
    let capacity = usize::try_from(file.size()).map_err(|_| format!("{label} is too large"))?;
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(capacity)
        .map_err(|e| e.to_string())?;
    file.read_to_end(&mut bytes)
        .map_err(|error| format!("could not read {label}: {error}"))?;
    Ok(bytes)
}

fn read_optional_entry(archive: &mut Archive, name: &str) -> Result<Option<Vec<u8>>, String> {
    match archive.by_name(name) {
        Ok(file) => read_zip_file(file, name).map(Some),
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

fn is_visible(node: Element<'_, '_>) -> bool {
    !matches!(node.attribute("visible"), Some("0" | "false"))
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
) -> Result<LayerPixels, String> {
    let pixel_size = raster.spec.pixel_size();
    read_header(&mut cursor, "VERSION", Some("2"))?;
    read_header(&mut cursor, "TILEWIDTH", Some(&TILE_EDGE.to_string()))?;
    read_header(&mut cursor, "TILEHEIGHT", Some(&TILE_EDGE.to_string()))?;
    read_header(&mut cursor, "PIXELSIZE", Some(&pixel_size.to_string()))?;
    let tile_count = read_header(&mut cursor, "DATA", None)?
        .parse::<usize>()
        .map_err(|_| "invalid Krita tile count".to_string())?;
    // Convert only the stored tiles and the default pixel. Never allocate a
    // second canvas in the source color space, even for 32-bit float layers.
    let mut background = [0; 4];
    raster.convert(default_pixel, &mut background)?;
    let mut tiles = RgbaTiles::new(tile_count, background)?;
    let tile_bytes = TILE_EDGE * TILE_EDGE * pixel_size;
    let fast_srgb_bgra = raster.is_direct_srgb_bgra();
    let mut header = String::new();
    let mut payload = Vec::new();
    let mut tile = if fast_srgb_bgra {
        Vec::new()
    } else {
        vec![0; tile_bytes]
    };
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
        let dst = tiles.push(tile_position)?;
        match payload[0] {
            0 if payload.len() == tile_bytes + 1 => {
                if fast_srgb_bgra {
                    bgra_to_rgba(&payload[1..], dst);
                } else {
                    raster.convert(&payload[1..], dst)?;
                }
            }
            0 => return Err("raw Krita tile has the wrong size".to_string()),
            1 => {
                let linear = lzf::decompress(&payload[1..], tile_bytes)
                    .map_err(|error| format!("could not decompress Krita tile: {error:?}"))?;
                if linear.len() != tile_bytes {
                    return Err("decompressed Krita tile has the wrong size".to_string());
                }
                if fast_srgb_bgra {
                    delinearize_bgra_to_rgba(&linear, dst);
                } else {
                    delinearize_into(&linear, pixel_size, &mut tile);
                    raster.convert(&tile, dst)?;
                }
            }
            flag => return Err(format!("unknown Krita tile compression flag {flag}")),
        }
    }
    if !cursor.fill_buf().map_err(|e| e.to_string())?.is_empty() {
        return Err("trailing Krita tile data".into());
    }
    tiles.finish(offset)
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

enum ColorMap {
    Alpha,
    SrgbDirect,
    Icc(Arc<moxcms::Transform8BitExecutor>),
}

fn delinearize_into(linear: &[u8], pixel_size: usize, out: &mut [u8]) {
    let stride = linear.len() / pixel_size;
    for pixel in 0..stride {
        for byte in 0..pixel_size {
            out[pixel * pixel_size + byte] = linear[byte * stride + pixel];
        }
    }
}

fn bgra_to_rgba(src: &[u8], dst: &mut [u8]) {
    for (s, d) in src
        .as_chunks::<4>()
        .0
        .iter()
        .zip(dst.as_chunks_mut::<4>().0)
    {
        *d = [s[2], s[1], s[0], s[3]];
    }
}

fn delinearize_bgra_to_rgba(linear: &[u8], dst: &mut [u8]) {
    let stride = linear.len() / 4;
    let (b, rest) = linear.split_at(stride);
    let (g, rest) = rest.split_at(stride);
    let (r, a) = rest.split_at(stride);
    for (i, d) in dst.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        *d = [r[i], g[i], b[i], a[i]];
    }
}

impl Raster {
    fn is_direct_srgb_bgra(&self) -> bool {
        matches!(self.color_map, ColorMap::SrgbDirect)
            && self.spec.model == Model::Rgb
            && self.spec.depth == Depth::U8
    }

    fn convert(&self, native: &[u8], rgba: &mut [u8]) -> Result<(), String> {
        if self.is_direct_srgb_bgra() {
            bgra_to_rgba(native, rgba);
            return Ok(());
        }
        let source = normalize_u8(native, self.spec)?;
        match &self.color_map {
            ColorMap::Icc(transform) => transform
                .transform(&source, rgba)
                .map_err(|e| format!("ICC transform failed: {e:?}"))?,
            ColorMap::SrgbDirect => rgba.copy_from_slice(&source),
            ColorMap::Alpha => {
                for (&gray, pixel) in source.iter().zip(rgba.as_chunks_mut::<4>().0) {
                    *pixel = [gray, gray, gray, u8::MAX];
                }
            }
        }
        Ok(())
    }
}

fn is_identity_rgba8(transform: &Arc<moxcms::Transform8BitExecutor>) -> bool {
    // Verify identity across a 9x9x9 RGB cube plus the full 256-step gray ramp.
    const STEPS: [u8; 9] = [0, 32, 64, 96, 128, 160, 192, 224, 255];
    let mut input = Vec::with_capacity((9 * 9 * 9 + 256) * 4);
    for r in STEPS {
        for g in STEPS {
            for b in STEPS {
                input.extend_from_slice(&[r, g, b, 255]);
            }
        }
    }
    for v in 0..=255u8 {
        input.extend_from_slice(&[v, v, v, 255]);
    }
    let mut output = vec![0u8; input.len()];
    transform.transform(&input, &mut output).is_ok() && output == input
}

fn color_transform(
    spec: PixelSpec,
    profile: Option<&[u8]>,
    profile_name: Option<&str>,
) -> Result<ColorMap, String> {
    if spec.model == Model::Alpha {
        return Ok(ColorMap::Alpha);
    }
    let source_profile = if let Some(profile) = profile {
        ColorProfile::new_from_slice(profile)
            .map_err(|error| format!("could not parse embedded ICC profile: {error:?}"))?
    } else if spec.model == Model::Rgb
        && profile_name
            .is_none_or(|name| name.is_empty() || name.to_ascii_lowercase().contains("srgb"))
    {
        return Ok(ColorMap::SrgbDirect);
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
    if spec.model == Model::Rgb && is_identity_rgba8(&transform) {
        return Ok(ColorMap::SrgbDirect);
    }
    Ok(ColorMap::Icc(transform))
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
