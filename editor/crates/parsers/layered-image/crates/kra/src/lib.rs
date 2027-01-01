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
use panko::IVec2;
use roxmltree::Node as Element;
use shrimply_asset::ReadSeek;
pub use shrimply_layered_image_common::Node;
use shrimply_layered_image_common::color::{
    ColorMap, ColorModel as Model, bgra_to_rgba, color_transform as common_color_transform,
    convert_to_rgba, unit_float_to_u8,
};
use shrimply_layered_image_common::io::{
    ZipArchiveReader as Archive, parse_xml as xml, read_optional_zip_entry as read_optional_entry,
    read_zip_entry as read_entry, read_zip_file,
};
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
    pub blend_mode: shrimply_layered_image_common::BlendMode,
    pub name: String,
    pub parent: Option<u32>,
    pub visible: bool,
    pub opacity: Opacity,
    pub transforms: Transforms,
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
                blend_mode: if node.attribute("passthrough") == Some("1") {
                    shrimply_layered_image_common::BlendMode::PassThrough
                } else {
                    shrimply_layered_image_common::parse_blend_mode(
                        node.attribute("compositeop").unwrap_or("normal"),
                        "Krita",
                    )?
                },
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
        .map(|last| animation::read_animation(&mut archive, name, image, last))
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

fn delinearize_into(linear: &[u8], pixel_size: usize, out: &mut [u8]) {
    let stride = linear.len() / pixel_size;
    for pixel in 0..stride {
        for byte in 0..pixel_size {
            out[pixel * pixel_size + byte] = linear[byte * stride + pixel];
        }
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
        convert_to_rgba(&self.color_map, &source, rgba)
    }
}

fn color_transform(
    spec: PixelSpec,
    profile: Option<&[u8]>,
    profile_name: Option<&str>,
) -> Result<ColorMap, String> {
    common_color_transform(spec.model, profile, profile_name, false)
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

#[cfg(test)]
mod tests {
    use super::*;
    use ika_compositing::layers::LayerLayout;
    use panko_core::{Fraction, Time};
    use std::io::Write;
    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    fn build_kra(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut cursor);
            let opts = SimpleFileOptions::default();
            for (name, data) in entries {
                zip.start_file(*name, opts).unwrap();
                zip.write_all(data).unwrap();
            }
            zip.finish().unwrap();
        }
        cursor.into_inner()
    }

    fn build_lzf_tile_layer(bgra: [u8; 4]) -> Vec<u8> {
        let pixels = TILE_EDGE * TILE_EDGE;
        let mut planar = Vec::with_capacity(pixels * 4);
        for ch in bgra {
            planar.extend(std::iter::repeat_n(ch, pixels));
        }
        let compressed = lzf::compress(&planar).expect("lzf compress uniform planar tile");
        let mut out = format!(
            "VERSION 2\nTILEWIDTH {TILE_EDGE}\nTILEHEIGHT {TILE_EDGE}\nPIXELSIZE 4\nDATA 1\n0,0,LZF,{}\n",
            compressed.len() + 1
        )
        .into_bytes();
        out.push(1); // LZF compressed flag
        out.extend_from_slice(&compressed);
        out
    }

    #[test]
    fn parses_nested_groups_lzf_tiles_svg_and_fixed_rate_animation() {
        let maindoc = br#"<?xml version="1.0" encoding="UTF-8"?>
<DOC>
  <IMAGE name="testdoc" width="64" height="64" colorspacename="RGBA">
    <layers>
      <layer nodetype="grouplayer" name="Scene" visible="1" opacity="200">
        <layers>
          <layer nodetype="paintlayer" name="Anim" filename="layer1" visible="1" opacity="255" compositeop="multiply" x="4" y="8" keyframes="layer1.keyframes"/>
          <layer nodetype="shapelayer" name="Vector" filename="layer2" visible="1" opacity="255"/>
        </layers>
      </layer>
    </layers>
  </IMAGE>
</DOC>"#;

        let keyframes = br#"<?xml version="1.0" encoding="UTF-8"?>
<keyframes>
  <channel name="content">
    <keyframe time="0" frame="layer1.f0"><offset x="2" y="3"/></keyframe>
    <keyframe time="4" frame="layer1.f0"/>
  </channel>
  <channel name="opacity">
    <keyframe time="0" value="0" interpolation="linear"/>
    <keyframe time="4" value="100" interpolation="linear"/>
  </channel>
</keyframes>"#;

        let anim_index = br#"<?xml version="1.0" encoding="UTF-8"?>
<animation>
  <framerate value="12"/>
  <range from="0" to="11"/>
  <currentTime value="2"/>
</animation>"#;

        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><rect x="0" y="0" width="32" height="32" fill="#ff0000"/></svg>"##;
        let tile_data = build_lzf_tile_layer([10, 20, 30, 255]); // BGRA -> RGBA [30, 20, 10, 255]
        let default_pixel = [100u8, 150, 200, 255]; // BGRA -> RGBA [200, 150, 100, 255]

        let bytes = build_kra(&[
            ("maindoc.xml", maindoc),
            ("testdoc/layers/layer1.keyframes", keyframes),
            ("testdoc/layers/layer1.f0", &tile_data),
            ("testdoc/layers/layer1.f0.defaultpixel", &default_pixel),
            ("testdoc/layers/layer2.shapelayer/content.svg", svg),
            ("testdoc/animation/index.xml", anim_index),
        ]);

        let doc = parse(&bytes).expect("parse synthetic KRA");
        assert_eq!((doc.width, doc.height), (64, 64));
        assert_eq!(doc.groups.len(), 1);
        assert_eq!(doc.groups[0].name, "Scene");
        assert!(doc.groups[0].visible);
        assert_eq!(doc.groups[0].opacity.at(0), 200);
        assert_eq!(
            doc.nodes,
            vec![Node::Group(0), Node::Layer(0), Node::Layer(1)]
        );

        // Animation::FixedRate checks
        let anim = doc.animation.as_ref().expect("animation present");
        match anim {
            Animation::FixedRate {
                fps,
                start,
                end,
                current,
            } => {
                assert_eq!(*fps, Fraction::from(12u32));
                assert_eq!((*start, *end, *current), (0, 11, 2));
            }
            other => panic!("expected FixedRate animation, got {other:?}"),
        }
        assert_eq!(
            anim.duration(),
            Time {
                seconds: Fraction::from(1u64)
            }
        );
        assert_eq!(
            anim.frame_at(Time {
                seconds: Fraction::new(1u64, 2u64)
            }),
            6
        );

        // Paint layer with animated opacity + LZF tile + cloned cel + default pixel
        let paint = &doc.layers[0];
        assert_eq!(paint.name, "Anim");
        assert_eq!(paint.parent, Some(0));
        assert_eq!(paint.blend_mode, "multiply");
        assert_eq!(paint.opacity.at(0), 0);
        assert_eq!(paint.opacity.at(2), 127);
        assert_eq!(paint.opacity.at(4), 255);
        let LayerContent::Paint(raster) = &paint.content else {
            panic!("expected Paint layer");
        };
        let cel0 = raster.cel_at(0).expect("cel at frame 0");
        let cel4 = raster.cel_at(4).expect("cloned cel at frame 4");
        assert_eq!(cel0, cel4);
        let pixels = raster.decode(cel0).expect("decode LZF cel");
        assert!(matches!(pixels.layout, LayerLayout::Tiles));
        // Header word 0: default pixel RGBA; words 3..5: cel offset (2, 3); word 7: first tile pixel RGBA
        assert_eq!(&pixels.bytes[0..4], &[200, 150, 100, 255]);
        assert_eq!(
            i32::from_le_bytes(pixels.bytes[12..16].try_into().unwrap()),
            2
        );
        assert_eq!(
            i32::from_le_bytes(pixels.bytes[16..20].try_into().unwrap()),
            3
        );
        assert_eq!(&pixels.bytes[28..32], &[30, 20, 10, 255]);

        // SVG shape layer
        let shape = &doc.layers[1];
        assert_eq!(shape.name, "Vector");
        assert_eq!(shape.parent, Some(0));
        assert!(matches!(shape.content, LayerContent::Svg(Some(_))));
    }

    #[test]
    fn normalizes_u16_f32_and_enforces_icc_for_cmyk() {
        let rgba16 = PixelSpec::parse("RGBA16").unwrap();
        let mut raw16 = Vec::new();
        // BGRA16 LE: B=0x1000, G=0x8000, R=0xFF00, A=0xFFFF -> RGBA8 [0xFF, 0x80, 0x10, 0xFF]
        for v in [0x1000u16, 0x8000, 0xFF00, 0xFFFF] {
            raw16.extend_from_slice(&v.to_le_bytes());
        }
        assert_eq!(
            &*normalize_u8(&raw16, rgba16).unwrap(),
            &[0xFF, 0x80, 0x10, 0xFF]
        );

        let rgbaf32 = PixelSpec::parse("RGBAF32").unwrap();
        let mut rawf32 = Vec::new();
        for v in [1.0f32, 0.5, 0.0, 0.25] {
            rawf32.extend_from_slice(&v.to_le_bytes());
        }
        assert_eq!(
            &*normalize_u8(&rawf32, rgbaf32).unwrap(),
            &[255, 128, 0, 64]
        );

        let cmyk = PixelSpec::parse("CMYK").unwrap();
        assert!(color_transform(cmyk, None, None).is_err());
    }
}
