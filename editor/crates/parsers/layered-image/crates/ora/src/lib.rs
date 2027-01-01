use ika_compositing::layers::{LayerPixels, validate_canvas};
use roxmltree::Node as Element;
use shrimply_asset::ReadSeek;
use shrimply_layered_image_common::color::{
    ColorModel, color_transform, convert_rgba_owned, convert_to_rgba, unit_float_to_u8,
};
use shrimply_layered_image_common::io::{
    ZipArchiveReader, parse_xml, read_zip_entry, read_zip_file,
};
use shrimply_layered_image_common::parse_blend_mode;
use shrimply_layered_image_common::pixels::{pack_canvas_rgba_owned, try_vec_zeroed};
pub use shrimply_layered_image_common::{BlendMode, Group, Node};
use std::borrow::Cow;
use std::io::{BufReader, Cursor};
use std::sync::{Arc, Mutex};
use zip::ZipArchive;

const MAX_PNG_DECODE_BYTES: usize = 512 * 1024 * 1024;

pub type Document = shrimply_layered_image_common::Document<Raster>;
pub type Layer = shrimply_layered_image_common::Layer<Raster>;

pub struct Raster {
    archive: Arc<Mutex<ZipArchiveReader>>,
    entry_index: usize,
    canvas_width: u32,
    canvas_height: u32,
    x: i32,
    y: i32,
}

impl Raster {
    pub fn decode(&self) -> Result<LayerPixels, String> {
        let png_bytes = {
            let mut archive = self
                .archive
                .lock()
                .expect("OpenRaster archive lock poisoned");
            let file = archive
                .by_index(self.entry_index)
                .map_err(|error| format!("could not open OpenRaster layer entry: {error}"))?;
            read_zip_file(file, "OpenRaster layer")?
        };
        let (width, height, rgba) = decode_png(&png_bytes)?;
        pack_canvas_rgba_owned(
            self.canvas_width,
            self.canvas_height,
            self.x,
            self.y,
            width,
            height,
            rgba,
        )
    }
}

pub fn parse(bytes: &[u8]) -> Result<Document, String> {
    parse_reader(Box::new(Cursor::new(bytes.to_owned())))
}

pub fn parse_reader(reader: Box<dyn ReadSeek>) -> Result<Document, String> {
    let shared = Arc::new(Mutex::new(
        ZipArchive::new(BufReader::new(reader)).map_err(|error| error.to_string())?,
    ));
    let mut archive = shared.lock().expect("OpenRaster archive lock poisoned");
    let stack_xml = read_zip_entry(&mut archive, "stack.xml")?;
    let doc = parse_xml(&stack_xml)?;
    let image = doc.root_element();
    if !image.has_tag_name("image") {
        return Err("OpenRaster stack.xml root element is not <image>".into());
    }
    let width = required_u32(image, "w")?;
    let height = required_u32(image, "h")?;
    validate_canvas(width, height)?;
    let root_stack = image
        .children()
        .find(|node| node.has_tag_name("stack"))
        .ok_or_else(|| "OpenRaster stack.xml has no root <stack>".to_string())?;
    let mut ctx = WalkContext {
        archive: &archive,
        shared: &shared,
        doc: Document::new(width, height),
    };
    walk_stack(&mut ctx, root_stack, None)?;
    Ok(ctx.doc)
}

struct WalkContext<'a> {
    archive: &'a ZipArchiveReader,
    shared: &'a Arc<Mutex<ZipArchiveReader>>,
    doc: Document,
}

fn walk_stack(
    ctx: &mut WalkContext<'_>,
    stack: Element<'_, '_>,
    parent: Option<u32>,
) -> Result<(), String> {
    for child in stack.children().filter(|node| node.is_element()) {
        match child.tag_name().name() {
            "stack" => {
                // Stack offsets are ignored by OpenRaster. Only layers have coordinates.
                let blend_mode = match child.attribute("isolation").unwrap_or("isolate") {
                    "auto" => BlendMode::PassThrough,
                    "isolate" => composite_op(child)?,
                    other => return Err(format!("invalid OpenRaster isolation {other:?}")),
                };
                let id = ctx.doc.push_group(Group {
                    name: child.attribute("name").unwrap_or_default().to_owned(),
                    parent,
                    visible: parse_visible(child),
                    opacity: parse_opacity(child)?,
                    blend_mode,
                    clipped: false,
                });
                walk_stack(ctx, child, Some(id))?;
            }
            "layer" => {
                let name = child.attribute("name").unwrap_or("").to_owned();
                let src = child
                    .attribute("src")
                    .ok_or("OpenRaster <layer> has no src attribute")?;
                let entry_index = lookup_zip_entry(ctx.archive, src)
                    .ok_or_else(|| format!("missing OpenRaster layer image {src:?}"))?;
                ctx.doc.push_layer(Layer {
                    name,
                    parent,
                    raster: Raster {
                        archive: ctx.shared.clone(),
                        entry_index,
                        canvas_width: ctx.doc.width,
                        canvas_height: ctx.doc.height,
                        x: parse_i32(child, "x")?,
                        y: parse_i32(child, "y")?,
                    },
                    visible: parse_visible(child),
                    opacity: parse_opacity(child)?,
                    blend_mode: composite_op(child)?,
                    clipped: false,
                });
            }
            _ => {}
        }
    }
    Ok(())
}

fn composite_op(node: Element<'_, '_>) -> Result<BlendMode, String> {
    parse_blend_mode(
        node.attribute("composite-op").unwrap_or("svg:src-over"),
        "OpenRaster",
    )
}

fn lookup_zip_entry(archive: &ZipArchiveReader, src: &str) -> Option<usize> {
    if let Some(idx) = archive.index_for_name(src) {
        return Some(idx);
    }
    let mut normalized = src;
    loop {
        if let Some(rest) = normalized.strip_prefix("./") {
            normalized = rest;
        } else if let Some(rest) = normalized.strip_prefix('/') {
            normalized = rest;
        } else {
            break;
        }
    }
    if normalized != src
        && let Some(idx) = archive.index_for_name(normalized)
    {
        return Some(idx);
    }
    archive.index_for_name(&format!("./{normalized}"))
}

fn required_u32(node: Element<'_, '_>, key: &str) -> Result<u32, String> {
    let raw = node.attribute(key).ok_or_else(|| {
        format!(
            "OpenRaster <{}> has no {key} attribute",
            node.tag_name().name()
        )
    })?;
    raw.trim()
        .parse()
        .map_err(|_| format!("invalid OpenRaster {key} attribute {raw:?}"))
}

fn parse_i32(node: Element<'_, '_>, key: &str) -> Result<i32, String> {
    match node.attribute(key) {
        Some(raw) => raw
            .trim()
            .parse()
            .map_err(|_| format!("invalid OpenRaster {key} attribute {raw:?}")),
        None => Ok(0),
    }
}

fn parse_opacity(node: Element<'_, '_>) -> Result<u8, String> {
    match node.attribute("opacity") {
        Some(raw) => {
            let value: f32 = raw
                .trim()
                .parse()
                .map_err(|_| format!("invalid OpenRaster opacity {raw:?}"))?;
            if !value.is_finite() {
                return Err(format!("invalid OpenRaster opacity {raw:?}"));
            }
            Ok(unit_float_to_u8(value))
        }
        None => Ok(u8::MAX),
    }
}

fn parse_visible(node: Element<'_, '_>) -> bool {
    !matches!(node.attribute("visibility"), Some("hidden"))
}

fn alloc_vec(len: usize) -> Result<Vec<u8>, String> {
    let mut buf = Vec::new();
    buf.try_reserve_exact(len)
        .map_err(|error| error.to_string())?;
    Ok(buf)
}

fn decode_png(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_limits(png::Limits {
        bytes: MAX_PNG_DECODE_BYTES,
    });
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder
        .read_info()
        .map_err(|error| format!("invalid OpenRaster PNG: {error}"))?;
    let info = reader.info();
    validate_canvas(info.width, info.height)?;
    let icc_profile = info
        .icc_profile
        .as_deref()
        .filter(|profile| !profile.is_empty())
        .map(<[u8]>::to_vec);
    let output_size = reader
        .output_buffer_size()
        .ok_or_else(|| "invalid OpenRaster PNG dimensions".to_string())?;
    let mut raw = try_vec_zeroed(output_size)?;
    let frame = reader
        .next_frame(&mut raw)
        .map_err(|error| format!("could not decode OpenRaster PNG: {error}"))?;
    if frame.bit_depth != png::BitDepth::Eight {
        return Err(format!(
            "unsupported OpenRaster PNG bit depth {:?}",
            frame.bit_depth
        ));
    }
    raw.truncate(frame.buffer_size());
    let pixels = (frame.width as usize)
        .checked_mul(frame.height as usize)
        .ok_or_else(|| "OpenRaster PNG dimensions overflow".to_string())?;
    let rgba = convert_png_to_rgba(frame.color_type, pixels, raw, icc_profile.as_deref())?;
    Ok((frame.width, frame.height, rgba))
}

fn convert_png_to_rgba(
    color_type: png::ColorType,
    pixels: usize,
    raw: Vec<u8>,
    icc_profile: Option<&[u8]>,
) -> Result<Vec<u8>, String> {
    let rgba_len = pixels
        .checked_mul(4)
        .ok_or_else(|| "OpenRaster PNG RGBA size overflow".to_string())?;
    match color_type {
        png::ColorType::Rgba => {
            if raw.len() != rgba_len {
                return Err("OpenRaster PNG RGBA buffer size mismatch".into());
            }
            apply_rgb_icc(raw, icc_profile)
        }
        png::ColorType::Rgb => {
            let expected = pixels
                .checked_mul(3)
                .ok_or_else(|| "OpenRaster PNG RGB size overflow".to_string())?;
            if raw.len() != expected {
                return Err("OpenRaster PNG RGB buffer size mismatch".into());
            }
            let mut rgba = alloc_vec(rgba_len)?;
            for px in raw.as_chunks::<3>().0 {
                rgba.extend_from_slice(&[px[0], px[1], px[2], u8::MAX]);
            }
            apply_rgb_icc(rgba, icc_profile)
        }
        png::ColorType::Grayscale | png::ColorType::GrayscaleAlpha => {
            let has_alpha = color_type == png::ColorType::GrayscaleAlpha;
            let expected = pixels
                .checked_mul(if has_alpha { 2 } else { 1 })
                .ok_or_else(|| "OpenRaster PNG grayscale size overflow".to_string())?;
            if raw.len() != expected {
                return Err("OpenRaster PNG grayscale buffer size mismatch".into());
            }
            if let Some(icc) = icc_profile
                && let Ok(map) = color_transform(ColorModel::Gray, Some(icc), None, true)
            {
                let gray_alpha: Cow<'_, [u8]> = if has_alpha {
                    Cow::Borrowed(&raw)
                } else {
                    let mut ga = alloc_vec(pixels * 2)?;
                    for &g in &raw {
                        ga.extend_from_slice(&[g, u8::MAX]);
                    }
                    Cow::Owned(ga)
                };
                let mut rgba = try_vec_zeroed(rgba_len)?;
                convert_to_rgba(&map, &gray_alpha, &mut rgba)?;
                return Ok(rgba);
            }
            let mut rgba = alloc_vec(rgba_len)?;
            if has_alpha {
                for px in raw.as_chunks::<2>().0 {
                    rgba.extend_from_slice(&[px[0], px[0], px[0], px[1]]);
                }
            } else {
                for &g in &raw {
                    rgba.extend_from_slice(&[g, g, g, u8::MAX]);
                }
            }
            apply_rgb_icc(rgba, icc_profile)
        }
        other => Err(format!("unsupported OpenRaster PNG color type {other:?}")),
    }
}

fn apply_rgb_icc(rgba: Vec<u8>, icc_profile: Option<&[u8]>) -> Result<Vec<u8>, String> {
    if let Some(icc) = icc_profile {
        let map = color_transform(ColorModel::Rgb, Some(icc), None, true)?;
        return convert_rgba_owned(&map, rgba);
    }
    Ok(rgba)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ika_compositing::layers::LayerLayout;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    fn build_ora(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut buf);
            let opts = SimpleFileOptions::default();
            for &(name, data) in entries {
                zip.start_file(name, opts).unwrap();
                zip.write_all(data).unwrap();
            }
            zip.finish().unwrap();
        }
        buf.into_inner()
    }

    fn encode_png(
        width: u32,
        height: u32,
        color_type: png::ColorType,
        bit_depth: png::BitDepth,
        data: &[u8],
        palette: Option<&[u8]>,
        trns: Option<&[u8]>,
        icc: Option<&[u8]>,
    ) -> Vec<u8> {
        let mut out = Vec::new();
        let mut info = png::Info::with_size(width, height);
        info.color_type = color_type;
        info.bit_depth = bit_depth;
        if let Some(p) = palette {
            info.palette = Some(Cow::Borrowed(p));
        }
        if let Some(t) = trns {
            info.trns = Some(Cow::Borrowed(t));
        }
        if let Some(profile) = icc {
            info.icc_profile = Some(Cow::Borrowed(profile));
        }
        let encoder = png::Encoder::with_info(&mut out, info).unwrap();
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(data).unwrap();
        drop(writer);
        out
    }

    fn unpack_rgba(pixels: LayerPixels) -> ([u32; 2], [u32; 2], Vec<u8>) {
        match pixels.layout {
            LayerLayout::Rgba { region, .. } => (region.origin, region.size, pixels.bytes),
            LayerLayout::Tiles => panic!("expected Rgba layout for ORA"),
        }
    }

    #[test]
    fn ora_nested_groups_offsets_clipping_prefixes_and_blends() {
        let png_2x2 = encode_png(
            2,
            2,
            png::ColorType::Rgba,
            png::BitDepth::Eight,
            &[
                10, 20, 30, 255, 40, 50, 60, 255, // row 0
                70, 80, 90, 255, 100, 110, 120, 255, // row 1
            ],
            None,
            None,
            None,
        );
        let png_1x1 = encode_png(
            1,
            1,
            png::ColorType::Rgba,
            png::BitDepth::Eight,
            &[200, 150, 100, 128],
            None,
            None,
            None,
        );

        let stack_xml = br#"<?xml version="1.0" encoding="UTF-8"?>
<image w="4" h="4">
  <stack>
    <layer name="Top" src="./data/top.png" x="1" y="1" opacity="0.5" visibility="visible" composite-op="svg:multiply"/>
    <stack name="Outer" x="2" y="1" opacity="0.25" visibility="visible">
      <stack name="Inner" x="-1" y="2" visibility="hidden">
        <layer name="Clipped" src="/data/clipped.png" x="-1" y="2" composite-op="krita:linear_burn"/>
      </stack>
      <layer name="OffCanvas" src="data/off.png" x="20" y="20" composite-op="svg:plus"/>
    </stack>
    <layer name="Bottom" src="data/bottom.png" visibility="hidden"/>
  </stack>
</image>"#;

        let ora = build_ora(&[
            ("mimetype", b"image/openraster"),
            ("stack.xml", stack_xml),
            ("data/top.png", &png_1x1),
            ("data/clipped.png", &png_2x2),
            ("./data/off.png", &png_1x1),
            ("data/bottom.png", &png_1x1),
        ]);

        let doc = parse(&ora).unwrap();
        assert_eq!((doc.width, doc.height), (4, 4));

        // Root <stack> omitted; only Outer (0) and Inner (1) are groups.
        assert_eq!(doc.groups.len(), 2);
        assert_eq!(doc.groups[0].name, "Outer");
        assert_eq!(doc.groups[0].parent, None);
        assert!(doc.groups[0].visible);
        assert_eq!(doc.groups[0].opacity, 64); // round(0.25 * 255)

        assert_eq!(doc.groups[1].name, "Inner");
        assert_eq!(doc.groups[1].parent, Some(0));
        assert!(!doc.groups[1].visible);
        assert_eq!(doc.groups[1].opacity, 255);

        assert_eq!(
            doc.nodes,
            vec![
                Node::Layer(0),
                Node::Group(0),
                Node::Group(1),
                Node::Layer(1),
                Node::Layer(2),
                Node::Layer(3),
            ]
        );

        assert_eq!(doc.layers[0].name, "Top");
        assert_eq!(doc.layers[0].parent, None);
        assert_eq!(doc.layers[0].opacity, 128);
        assert!(doc.layers[0].visible);
        assert_eq!(doc.layers[0].blend_mode, BlendMode::Multiply);

        // Clipped: deprecated stack offsets must not affect the layer position.
        // 2x2 image at (-1, 2) clipped to 4x4 -> origin=[0, 2], size=[1, 2] (right column of 2x2)
        assert_eq!(doc.layers[1].name, "Clipped");
        assert_eq!(doc.layers[1].parent, Some(1));
        assert_eq!(doc.layers[1].blend_mode, BlendMode::LinearBurn);
        let (origin, size, bytes) = unpack_rgba(doc.layers[1].raster.decode().unwrap());
        assert_eq!(origin, [0, 2]);
        assert_eq!(size, [1, 2]);
        assert_eq!(bytes, vec![40, 50, 60, 255, 100, 110, 120, 255]);

        // OffCanvas: completely outside 4x4 canvas -> empty pixels
        assert_eq!(doc.layers[2].blend_mode, BlendMode::Add);
        let (_, off_size, _) = unpack_rgba(doc.layers[2].raster.decode().unwrap());
        assert_eq!(off_size, [0, 0]);

        // Bottom: missing composite-op defaults to Normal, visibility="hidden"
        assert_eq!(doc.layers[3].blend_mode, BlendMode::Normal);
        assert!(!doc.layers[3].visible);
    }

    #[test]
    fn ora_png_bit_depths_color_types_and_indexed_trns() {
        // 1-bit grayscale: 2x1, pixels 0 and 1 -> packed 0b0100_0000 = 0x40
        let g1 = encode_png(
            2,
            1,
            png::ColorType::Grayscale,
            png::BitDepth::One,
            &[0x40],
            None,
            None,
            None,
        );
        // 2-bit grayscale: 4x1, pixels 0,1,2,3 -> packed 0b00_01_10_11 = 0x1B
        let g2 = encode_png(
            4,
            1,
            png::ColorType::Grayscale,
            png::BitDepth::Two,
            &[0x1B],
            None,
            None,
            None,
        );
        // 4-bit grayscale: 2x1, pixels 0, 15 -> packed 0x0F
        let g4 = encode_png(
            2,
            1,
            png::ColorType::Grayscale,
            png::BitDepth::Four,
            &[0x0F],
            None,
            None,
            None,
        );
        // 8-bit grayscale + alpha: 1x1
        let ga8 = encode_png(
            1,
            1,
            png::ColorType::GrayscaleAlpha,
            png::BitDepth::Eight,
            &[90, 180],
            None,
            None,
            None,
        );
        // 16-bit RGB: 1x1 big-endian (0x1234, 0xABCD, 0xFFFF)
        let rgb16 = encode_png(
            1,
            1,
            png::ColorType::Rgb,
            png::BitDepth::Sixteen,
            &[0x12, 0x34, 0xAB, 0xCD, 0xFF, 0xFF],
            None,
            None,
            None,
        );
        // 16-bit RGBA: 1x1
        let rgba16 = encode_png(
            1,
            1,
            png::ColorType::Rgba,
            png::BitDepth::Sixteen,
            &[0x40, 0x00, 0x80, 0x00, 0xC0, 0x00, 0x20, 0x00],
            None,
            None,
            None,
        );
        // Indexed 2-bit with PLTE + tRNS: 4x1 -> indices 0, 1, 2, 3
        let idx_plte = [
            255, 0, 0, // 0: red
            0, 255, 0, // 1: green
            0, 0, 255, // 2: blue
            10, 20, 30, // 3: dark
        ];
        let idx_trns = [0, 128]; // idx 0 alpha=0, idx 1 alpha=128, idx 2..3 default 255
        let idx2 = encode_png(
            4,
            1,
            png::ColorType::Indexed,
            png::BitDepth::Two,
            &[0x1B],
            Some(&idx_plte),
            Some(&idx_trns),
            None,
        );

        let stack_xml = br#"<image w="4" h="1"><stack>
            <layer name="g1" src="g1.png"/>
            <layer name="g2" src="g2.png"/>
            <layer name="g4" src="g4.png"/>
            <layer name="ga8" src="ga8.png"/>
            <layer name="rgb16" src="rgb16.png"/>
            <layer name="rgba16" src="rgba16.png"/>
            <layer name="idx2" src="idx2.png"/>
        </stack></image>"#;

        let ora = build_ora(&[
            ("stack.xml", stack_xml),
            ("g1.png", &g1),
            ("g2.png", &g2),
            ("g4.png", &g4),
            ("ga8.png", &ga8),
            ("rgb16.png", &rgb16),
            ("rgba16.png", &rgba16),
            ("idx2.png", &idx2),
        ]);

        let doc = parse(&ora).unwrap();
        assert_eq!(
            unpack_rgba(doc.layers[0].raster.decode().unwrap()).2,
            vec![0, 0, 0, 255, 255, 255, 255, 255]
        );
        assert_eq!(
            unpack_rgba(doc.layers[1].raster.decode().unwrap()).2,
            vec![
                0, 0, 0, 255, 85, 85, 85, 255, 170, 170, 170, 255, 255, 255, 255, 255
            ]
        );
        assert_eq!(
            unpack_rgba(doc.layers[2].raster.decode().unwrap()).2,
            vec![0, 0, 0, 255, 255, 255, 255, 255]
        );
        assert_eq!(
            unpack_rgba(doc.layers[3].raster.decode().unwrap()).2,
            vec![90, 90, 90, 180]
        );
        assert_eq!(
            unpack_rgba(doc.layers[4].raster.decode().unwrap()).2,
            vec![0x12, 0xAB, 0xFF, 255]
        );
        assert_eq!(
            unpack_rgba(doc.layers[5].raster.decode().unwrap()).2,
            vec![0x40, 0x80, 0xC0, 0x20]
        );
        assert_eq!(
            unpack_rgba(doc.layers[6].raster.decode().unwrap()).2,
            vec![
                255, 0, 0, 0, // idx 0, trns 0
                0, 255, 0, 128, // idx 1, trns 128
                0, 0, 255, 255, // idx 2, default 255
                10, 20, 30, 255, // idx 3, default 255
            ]
        );
    }

    #[test]
    fn ora_png_icc_profiles_rgb_gray_and_empty() {
        let p3_icc = moxcms::ColorProfile::new_display_p3().encode().unwrap();
        let linear_gray_icc = moxcms::ColorProfile::new_gray_with_gamma(1.0)
            .encode()
            .unwrap();

        let p3_png = encode_png(
            1,
            1,
            png::ColorType::Rgba,
            png::BitDepth::Eight,
            &[120, 200, 60, 210],
            None,
            None,
            Some(&p3_icc),
        );
        let gray_icc_png = encode_png(
            1,
            1,
            png::ColorType::Grayscale,
            png::BitDepth::Eight,
            &[128],
            None,
            None,
            Some(&linear_gray_icc),
        );
        let empty_icc_png = encode_png(
            1,
            1,
            png::ColorType::Rgb,
            png::BitDepth::Eight,
            &[11, 22, 33],
            None,
            None,
            Some(&[]),
        );

        let stack_xml = br#"<image w="1" h="1"><stack>
            <layer name="p3" src="p3.png"/>
            <layer name="gray_icc" src="gray_icc.png"/>
            <layer name="empty_icc" src="empty_icc.png"/>
        </stack></image>"#;

        let ora = build_ora(&[
            ("stack.xml", stack_xml),
            ("p3.png", &p3_png),
            ("gray_icc.png", &gray_icc_png),
            ("empty_icc.png", &empty_icc_png),
        ]);

        let doc = parse(&ora).unwrap();
        let p3_px = unpack_rgba(doc.layers[0].raster.decode().unwrap()).2;
        assert_eq!(p3_px[3], 210);
        // Display P3 -> sRGB must alter saturated green/red channels vs raw bytes.
        assert_ne!(&p3_px[..3], &[120, 200, 60]);

        let gray_px = unpack_rgba(doc.layers[1].raster.decode().unwrap()).2;
        assert_eq!(gray_px[0], gray_px[1]);
        assert_eq!(gray_px[1], gray_px[2]);
        assert_eq!(gray_px[3], 255);
        // Linear 0.502 (~128/255) encoded to sRGB is ~188.
        assert!(
            (182..=194).contains(&gray_px[0]),
            "unexpected linear-gray ICC output: {gray_px:?}"
        );

        let empty_px = unpack_rgba(doc.layers[2].raster.decode().unwrap()).2;
        assert_eq!(empty_px, vec![11, 22, 33, 255]);
    }

    #[test]
    fn ora_error_cases() {
        let missing_stack = build_ora(&[("mimetype", b"image/openraster")]);
        assert!(parse(&missing_stack).is_err());

        let missing_src = build_ora(&[(
            "stack.xml",
            br#"<image w="2" h="2"><stack><layer name="x"/></stack></image>"#,
        )]);
        assert!(parse(&missing_src).is_err());

        let missing_entry = build_ora(&[(
            "stack.xml",
            br#"<image w="2" h="2"><stack><layer name="x" src="data/nope.png"/></stack></image>"#,
        )]);
        assert!(parse(&missing_entry).is_err());

        let png_1x1 = encode_png(
            1,
            1,
            png::ColorType::Rgba,
            png::BitDepth::Eight,
            &[1, 2, 3, 255],
            None,
            None,
            None,
        );
        let bad_blend = build_ora(&[
            (
                "stack.xml",
                br#"<image w="1" h="1"><stack><layer src="a.png" composite-op="svg:dst-out"/></stack></image>"#,
            ),
            ("a.png", &png_1x1),
        ]);
        assert!(parse(&bad_blend).is_err());

        let nan_opacity = build_ora(&[
            (
                "stack.xml",
                br#"<image w="1" h="1"><stack><layer src="a.png" opacity="NaN"/></stack></image>"#,
            ),
            ("a.png", &png_1x1),
        ]);
        assert!(parse(&nan_opacity).is_err());
    }
}
