use std::io::Write;

use flate2::Compression;
use flate2::write::ZlibEncoder;
use ika_compositing::layers::LayerLayout;
use moxcms::ColorProfile;

use crate::io::Endian;
use crate::{
    BlendMode, Node, parse, parse_adobe_image_source_data, probe_adobe_image_source_data_count,
};

fn zlib_compress(raw: &[u8]) -> Vec<u8> {
    let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
    enc.write_all(raw).unwrap();
    enc.finish().unwrap()
}

fn packbits_encode_row(row: &[u8]) -> Vec<u8> {
    // Simple deterministic PackBits encoder (literal chunks + repeat runs).
    let mut out = Vec::new();
    let mut i = 0;
    while i < row.len() {
        let mut run = 1;
        while i + run < row.len() && run < 128 && row[i + run] == row[i] {
            run += 1;
        }
        if run >= 3 {
            out.push((1i32 - run as i32) as i8 as u8);
            out.push(row[i]);
            i += run;
        } else {
            let start = i;
            i += 1;
            while i < row.len() && i - start < 128 {
                if i + 2 < row.len() && row[i] == row[i + 1] && row[i] == row[i + 2] {
                    break;
                }
                i += 1;
            }
            out.push(((i - start) - 1) as u8);
            out.extend_from_slice(&row[start..i]);
        }
    }
    out
}

fn push_len(buf: &mut Vec<u8>, len: u64, wide: bool, endian: Endian) {
    if wide {
        let b = match endian {
            Endian::Big => len.to_be_bytes(),
            Endian::Little => len.to_le_bytes(),
        };
        buf.extend_from_slice(&b);
    } else {
        buf.extend_from_slice(&endian.u32_to_bytes(len as u32));
    }
}

fn push_i16(buf: &mut Vec<u8>, v: i16, endian: Endian) {
    let b = match endian {
        Endian::Big => v.to_be_bytes(),
        Endian::Little => v.to_le_bytes(),
    };
    buf.extend_from_slice(&b);
}

fn push_i32(buf: &mut Vec<u8>, v: i32, endian: Endian) {
    let b = match endian {
        Endian::Big => v.to_be_bytes(),
        Endian::Little => v.to_le_bytes(),
    };
    buf.extend_from_slice(&b);
}

fn make_tagged_block(
    sig: &[u8; 4],
    key: &[u8; 4],
    payload: &[u8],
    wide: bool,
    pad_align: usize,
    endian: Endian,
) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(sig);
    out.extend_from_slice(key);
    push_len(&mut out, payload.len() as u64, wide, endian);
    out.extend_from_slice(payload);
    if pad_align > 1 {
        let rem = payload.len() % pad_align;
        if rem != 0 {
            out.resize(out.len() + (pad_align - rem), 0);
        }
    }
    out
}

fn make_luni_payload(name: &str, endian: Endian) -> Vec<u8> {
    let mut units: Vec<u16> = name.encode_utf16().collect();
    units.push(0); // Trailing NUL like Photoshop writes
    let mut out = Vec::new();
    out.extend_from_slice(&endian.u32_to_bytes(units.len() as u32));
    for u in units {
        out.extend_from_slice(&endian.u16_to_bytes(u));
    }
    out
}

fn make_lsct_payload(kind: u32, blend_key: Option<&[u8; 4]>, endian: Endian) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&endian.u32_to_bytes(kind));
    if let Some(bk) = blend_key {
        out.extend_from_slice(b"8BIM");
        out.extend_from_slice(bk);
    }
    out
}

fn encode_channel_raw(data: &[u8], endian: Endian) -> Vec<u8> {
    let mut out = Vec::with_capacity(2 + data.len());
    out.extend_from_slice(&endian.u16_to_bytes(0));
    out.extend_from_slice(data);
    out
}

fn encode_channel_rle(rows: &[&[u8]], is_psb: bool, endian: Endian, inject_noop: bool) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&endian.u16_to_bytes(1));
    let mut encoded_rows = Vec::with_capacity(rows.len());
    for (idx, row) in rows.iter().enumerate() {
        let mut r = packbits_encode_row(row);
        if inject_noop && idx == 0 {
            r.insert(0, 0x80); // PackBits -128 no-op
        }
        encoded_rows.push(r);
    }
    for r in &encoded_rows {
        if is_psb {
            out.extend_from_slice(&endian.u32_to_bytes(r.len() as u32));
        } else {
            out.extend_from_slice(&endian.u16_to_bytes(r.len() as u16));
        }
    }
    for r in encoded_rows {
        out.extend_from_slice(&r);
    }
    out
}

fn encode_channel_zip(raw: &[u8], endian: Endian) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&endian.u16_to_bytes(2));
    out.extend_from_slice(&zlib_compress(raw));
    out
}

fn encode_channel_zip_pred_u8(raw: &[u8], width: usize, endian: Endian) -> Vec<u8> {
    let mut pred = raw.to_vec();
    for row in pred.chunks_exact_mut(width) {
        for i in (1..row.len()).rev() {
            row[i] = row[i].wrapping_sub(row[i - 1]);
        }
    }
    let mut out = Vec::new();
    out.extend_from_slice(&endian.u16_to_bytes(3));
    out.extend_from_slice(&zlib_compress(&pred));
    out
}

fn encode_channel_zip_pred_u16(samples: &[u16], width: usize, endian: Endian) -> Vec<u8> {
    let mut pred = Vec::with_capacity(samples.len() * 2);
    for row in samples.chunks_exact(width) {
        let mut prev = 0u16;
        for (x, &s) in row.iter().enumerate() {
            let val = if x == 0 { s } else { s.wrapping_sub(prev) };
            pred.extend_from_slice(&endian.u16_to_bytes(val));
            prev = s;
        }
    }
    let mut out = Vec::new();
    out.extend_from_slice(&endian.u16_to_bytes(3));
    out.extend_from_slice(&zlib_compress(&pred));
    out
}

fn encode_channel_zip_pred_f32(samples: &[f32], width: usize, endian: Endian) -> Vec<u8> {
    let mut pred = Vec::with_capacity(samples.len() * 4);
    for row in samples.chunks_exact(width) {
        let mut planes = vec![0u8; width * 4];
        for (x, &f) in row.iter().enumerate() {
            let b = f.to_be_bytes();
            planes[x] = b[0];
            planes[width + x] = b[1];
            planes[width * 2 + x] = b[2];
            planes[width * 3 + x] = b[3];
        }
        for i in (1..planes.len()).rev() {
            planes[i] = planes[i].wrapping_sub(planes[i - 1]);
        }
        pred.extend_from_slice(&planes);
    }
    let mut out = Vec::new();
    out.extend_from_slice(&endian.u16_to_bytes(3));
    out.extend_from_slice(&zlib_compress(&pred));
    out
}

struct TestLayer {
    top: i32,
    left: i32,
    bottom: i32,
    right: i32,
    channels: Vec<(i16, Vec<u8>)>,
    blend_key: [u8; 4],
    opacity: u8,
    clipping: u8,
    flags: u8,
    mask_data: Vec<u8>,
    pascal_name: Vec<u8>,
    extra_blocks: Vec<u8>,
}

impl TestLayer {
    fn new(name: &str, top: i32, left: i32, bottom: i32, right: i32) -> Self {
        Self {
            top,
            left,
            bottom,
            right,
            channels: Vec::new(),
            blend_key: *b"norm",
            opacity: 255,
            clipping: 0,
            flags: 0,
            mask_data: Vec::new(),
            pascal_name: name.as_bytes().to_vec(),
            extra_blocks: Vec::new(),
        }
    }
}

fn build_layer_info_payload(
    raw_count: i16,
    layers: &[TestLayer],
    is_psb: bool,
    endian: Endian,
) -> Vec<u8> {
    let mut out = Vec::new();
    push_i16(&mut out, raw_count, endian);
    for l in layers {
        push_i32(&mut out, l.top, endian);
        push_i32(&mut out, l.left, endian);
        push_i32(&mut out, l.bottom, endian);
        push_i32(&mut out, l.right, endian);
        out.extend_from_slice(&endian.u16_to_bytes(l.channels.len() as u16));
        for (id, payload) in &l.channels {
            push_i16(&mut out, *id, endian);
            push_len(&mut out, payload.len() as u64, is_psb, endian);
        }
        out.extend_from_slice(b"8BIM");
        out.extend_from_slice(&l.blend_key);
        out.push(l.opacity);
        out.push(l.clipping);
        out.push(l.flags);
        out.push(0); // filler

        let mut extra = Vec::new();
        extra.extend_from_slice(&endian.u32_to_bytes(l.mask_data.len() as u32));
        extra.extend_from_slice(&l.mask_data);
        extra.extend_from_slice(&endian.u32_to_bytes(0)); // blending ranges
        extra.push(l.pascal_name.len() as u8);
        extra.extend_from_slice(&l.pascal_name);
        let pad = (4 - ((1 + l.pascal_name.len()) % 4)) % 4;
        extra.resize(extra.len() + pad, 0);
        extra.extend_from_slice(&l.extra_blocks);

        out.extend_from_slice(&endian.u32_to_bytes(extra.len() as u32));
        out.extend_from_slice(&extra);
    }
    for l in layers {
        for (_, payload) in &l.channels {
            out.extend_from_slice(payload);
        }
    }
    if !out.len().is_multiple_of(2) {
        out.push(0);
    }
    out
}

fn make_image_resource(id: u16, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"8BIM");
    out.extend_from_slice(&id.to_be_bytes());
    out.extend_from_slice(&[0, 0]); // empty Pascal name padded to 2 bytes
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(data);
    if !data.len().is_multiple_of(2) {
        out.push(0);
    }
    out
}

struct PsdBuilder {
    is_psb: bool,
    channels: u16,
    width: u32,
    height: u32,
    depth: u16,
    color_mode: u16,
    color_data: Vec<u8>,
    resources: Vec<u8>,
    layer_info: Option<Vec<u8>>,
    global_mask: Vec<u8>,
    global_blocks: Vec<u8>,
    include_lm_section: bool,
    merged: Vec<u8>,
}

impl PsdBuilder {
    fn new(width: u32, height: u32, channels: u16, depth: u16, color_mode: u16) -> Self {
        Self {
            is_psb: false,
            channels,
            width,
            height,
            depth,
            color_mode,
            color_data: Vec::new(),
            resources: Vec::new(),
            layer_info: None,
            global_mask: Vec::new(),
            global_blocks: Vec::new(),
            include_lm_section: true,
            merged: encode_channel_raw(&[], Endian::Big),
        }
    }

    fn build(self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(b"8BPS");
        out.extend_from_slice(&(if self.is_psb { 2u16 } else { 1u16 }).to_be_bytes());
        out.extend_from_slice(&[0u8; 6]);
        out.extend_from_slice(&self.channels.to_be_bytes());
        out.extend_from_slice(&self.height.to_be_bytes());
        out.extend_from_slice(&self.width.to_be_bytes());
        out.extend_from_slice(&self.depth.to_be_bytes());
        out.extend_from_slice(&self.color_mode.to_be_bytes());

        // Section 2: Color Mode Data
        out.extend_from_slice(&(self.color_data.len() as u32).to_be_bytes());
        out.extend_from_slice(&self.color_data);

        // Section 3: Image Resources
        out.extend_from_slice(&(self.resources.len() as u32).to_be_bytes());
        out.extend_from_slice(&self.resources);

        // Section 4: Layer & Mask Info
        if !self.include_lm_section {
            push_len(&mut out, 0, self.is_psb, Endian::Big);
        } else {
            let mut lm = Vec::new();
            match self.layer_info {
                Some(li) => {
                    push_len(&mut lm, li.len() as u64, self.is_psb, Endian::Big);
                    lm.extend_from_slice(&li);
                }
                None => push_len(&mut lm, 0, self.is_psb, Endian::Big),
            }
            lm.extend_from_slice(&(self.global_mask.len() as u32).to_be_bytes());
            lm.extend_from_slice(&self.global_mask);
            lm.extend_from_slice(&self.global_blocks);
            push_len(&mut out, lm.len() as u64, self.is_psb, Endian::Big);
            out.extend_from_slice(&lm);
        }

        // Section 5: Merged Image Data
        out.extend_from_slice(&self.merged);
        out
    }
}

fn unwrap_rgba(pixels: &ika_compositing::layers::LayerPixels) -> ([u32; 2], [u32; 2], &[u8]) {
    match pixels.layout {
        LayerLayout::Rgba { region, .. } => (region.origin, region.size, &pixels.bytes),
        LayerLayout::Tiles => panic!("expected Rgba layout"),
    }
}

#[test]
fn psd_v1_compressions_blend_modes_clipping_and_negative_rect() {
    // 4x2 canvas, 4 layers testing Raw, PackBits RLE (with -128 no-op), ZIP, and ZIP+pred.
    let mut l_raw = TestLayer::new("Raw", 0, 0, 1, 2);
    l_raw.blend_key = *b"mul ";
    l_raw.opacity = 180;
    l_raw.channels = vec![
        (-1, encode_channel_raw(&[255, 128], Endian::Big)),
        (0, encode_channel_raw(&[10, 20], Endian::Big)),
        (1, encode_channel_raw(&[30, 40], Endian::Big)),
        (2, encode_channel_raw(&[50, 60], Endian::Big)),
    ];

    let mut l_rle = TestLayer::new("RLE", 0, 1, 2, 4);
    l_rle.blend_key = *b"over";
    l_rle.clipping = 1;
    l_rle.flags = 0x02; // hidden
    l_rle.channels = vec![
        (
            0,
            encode_channel_rle(&[&[9, 9, 9], &[1, 2, 3]], false, Endian::Big, true),
        ),
        (
            1,
            encode_channel_rle(&[&[100, 100, 100], &[4, 5, 6]], false, Endian::Big, false),
        ),
        (
            2,
            encode_channel_rle(&[&[200, 200, 200], &[7, 8, 9]], false, Endian::Big, false),
        ),
    ];

    let mut l_zip = TestLayer::new("Zip", -1, -1, 1, 1); // overlaps canvas at (0,0) only
    l_zip.blend_key = *b"sLit";
    l_zip.channels = vec![
        (0, encode_channel_zip(&[1, 2, 3, 210], Endian::Big)),
        (1, encode_channel_zip(&[4, 5, 6, 220], Endian::Big)),
        (2, encode_channel_zip(&[7, 8, 9, 230], Endian::Big)),
        (-1, encode_channel_zip(&[10, 20, 30, 240], Endian::Big)),
    ];

    let mut l_zpred = TestLayer::new("ZipPred", 0, 0, 2, 4);
    l_zpred.blend_key = *b"lum ";
    let r_data = [10u8, 25, 40, 55, 250, 5, 10, 15];
    let g_data = [1u8, 2, 3, 4, 5, 6, 7, 8];
    let b_data = [200u8, 150, 100, 50, 0, 255, 128, 64];
    l_zpred.channels = vec![
        (0, encode_channel_zip_pred_u8(&r_data, 4, Endian::Big)),
        (1, encode_channel_zip_pred_u8(&g_data, 4, Endian::Big)),
        (2, encode_channel_zip_pred_u8(&b_data, 4, Endian::Big)),
    ];

    // PSD stores layers bottom-to-top.
    let li = build_layer_info_payload(4, &[l_raw, l_rle, l_zip, l_zpred], false, Endian::Big);
    let mut b = PsdBuilder::new(4, 2, 3, 8, 3);
    b.layer_info = Some(li);

    let doc = parse(&b.build()).unwrap();
    assert_eq!((doc.width, doc.height), (4, 2));
    assert_eq!(doc.layers.len(), 4);
    assert_eq!(
        doc.nodes,
        vec![
            Node::Layer(0),
            Node::Layer(1),
            Node::Layer(2),
            Node::Layer(3)
        ]
    );

    // Topmost is ZipPred (index 0)
    assert_eq!(doc.layers[0].name, "ZipPred");
    assert_eq!(doc.layers[0].blend_mode, BlendMode::Luminosity);
    let zp = doc.layers[0].raster.decode().unwrap();
    let (origin, size, bytes) = unwrap_rgba(&zp);
    assert_eq!((origin, size), ([0, 0], [4, 2]));
    for i in 0..8 {
        assert_eq!(
            &bytes[i * 4..i * 4 + 4],
            &[r_data[i], g_data[i], b_data[i], 255]
        );
    }

    // Zip (index 1) was at (-1,-1..1,1), clipped to [0,0] 1x1 -> bottom-right pixel (index 3)
    assert_eq!(doc.layers[1].blend_mode, BlendMode::SoftLight);
    let z = doc.layers[1].raster.decode().unwrap();
    let (origin, size, bytes) = unwrap_rgba(&z);
    assert_eq!((origin, size), ([0, 0], [1, 1]));
    assert_eq!(bytes, &[210, 220, 230, 240]);

    // RLE (index 2)
    assert_eq!(doc.layers[2].blend_mode, BlendMode::Overlay);
    assert!(doc.layers[2].clipped);
    assert!(!doc.layers[2].visible);
    let rle = doc.layers[2].raster.decode().unwrap();
    let (origin, size, bytes) = unwrap_rgba(&rle);
    assert_eq!((origin, size), ([1, 0], [3, 2]));
    assert_eq!(&bytes[0..4], &[9, 100, 200, 255]);
    assert_eq!(&bytes[12..16], &[1, 4, 7, 255]);

    // Raw (index 3)
    assert_eq!(doc.layers[3].blend_mode, BlendMode::Multiply);
    assert_eq!(doc.layers[3].opacity, 180);
    assert!(doc.layers[3].visible);
    let raw = doc.layers[3].raster.decode().unwrap();
    let (origin, size, bytes) = unwrap_rgba(&raw);
    assert_eq!((origin, size), ([0, 0], [2, 1]));
    assert_eq!(bytes, &[10, 30, 50, 255, 20, 40, 60, 128]);
}

#[test]
fn psb_v2_64bit_rle_and_8b64_unknown_block() {
    let mut layer = TestLayer::new("PSB", 0, 0, 2, 3);
    // Prepend an 8B64 block with an unlisted custom key AND an 8BIM 64-bit key (Txt2) before luni.
    layer.extra_blocks.extend_from_slice(&make_tagged_block(
        b"8B64",
        b"Xyz1",
        &[1, 2, 3, 4],
        true,
        2,
        Endian::Big,
    ));
    layer.extra_blocks.extend_from_slice(&make_tagged_block(
        b"8BIM",
        b"Txt2",
        &[5, 6],
        true,
        2,
        Endian::Big,
    ));
    layer.extra_blocks.extend_from_slice(&make_tagged_block(
        b"8BIM",
        b"anFX",
        &[7, 8, 9, 10],
        true,
        2,
        Endian::Big,
    ));
    layer.extra_blocks.extend_from_slice(&make_tagged_block(
        b"8BIM",
        b"luni",
        &make_luni_payload("PSB Big Layer", Endian::Big),
        false,
        2,
        Endian::Big,
    ));
    layer.channels = vec![
        (
            0,
            encode_channel_rle(&[&[11, 22, 33], &[44, 55, 66]], true, Endian::Big, false),
        ),
        (
            1,
            encode_channel_rle(&[&[1, 1, 1], &[2, 2, 2]], true, Endian::Big, false),
        ),
        (
            2,
            encode_channel_rle(&[&[99, 99, 99], &[88, 88, 88]], true, Endian::Big, false),
        ),
    ];

    let li = build_layer_info_payload(1, &[layer], true, Endian::Big);
    let mut b = PsdBuilder::new(3, 2, 3, 8, 3);
    b.is_psb = true;
    b.layer_info = Some(li);

    let doc = parse(&b.build()).unwrap();
    assert_eq!(doc.layers.len(), 1);
    assert_eq!(doc.layers[0].name, "PSB Big Layer");
    let px = doc.layers[0].raster.decode().unwrap();
    let (_, _, bytes) = unwrap_rgba(&px);
    assert_eq!(&bytes[0..4], &[11, 1, 99, 255]);
    assert_eq!(&bytes[20..24], &[66, 2, 88, 255]);
}

#[test]
fn psd_16bit_and_32bit_zip_prediction_and_global_lr16_lr32() {
    // 16-bit PSD with empty main layer_info and layers inside Global Additional Layer Info `Lr16`.
    // Include sample values crossing byte boundaries (0x00FF -> 0x0100 -> 0x8000 -> 0xFFFF) to
    // prove 16-bit prediction operates on u16 samples, NOT bytes.
    let r16 = [0x00FFu16, 0x0100, 0x8000, 0xFFFF];
    let g16 = [0x1000u16, 0x2000, 0x3000, 0x4000];
    let b16 = [0xFFFFu16, 0x8000, 0x0100, 0x0000];
    let mut l16 = TestLayer::new("Sixteen", 0, 0, 1, 4);
    l16.channels = vec![
        (0, encode_channel_zip_pred_u16(&r16, 4, Endian::Big)),
        (1, encode_channel_zip_pred_u16(&g16, 4, Endian::Big)),
        (2, encode_channel_zip_pred_u16(&b16, 4, Endian::Big)),
    ];
    let lr16_payload = build_layer_info_payload(1, &[l16], false, Endian::Big);

    let mut b16 = PsdBuilder::new(4, 1, 3, 16, 3);
    b16.layer_info = None; // empty main layer_info -> forces Lr16 lookup
    b16.global_blocks.extend_from_slice(&make_tagged_block(
        b"8BIM",
        b"Patt",
        &[0, 0],
        false,
        4,
        Endian::Big,
    ));
    b16.global_blocks.extend_from_slice(&make_tagged_block(
        b"8BIM",
        b"Lr16",
        &lr16_payload,
        false,
        4,
        Endian::Big,
    ));
    let doc16 = parse(&b16.build()).unwrap();
    assert_eq!(doc16.layers.len(), 1);
    assert_eq!(doc16.layers[0].name, "Sixteen");
    let px16 = doc16.layers[0].raster.decode().unwrap();
    let (_, _, bytes16) = unwrap_rgba(&px16);
    assert_eq!(
        bytes16,
        &[
            0x00, 0x10, 0xFF, 255, // pixel 0
            0x01, 0x20, 0x80, 255, // pixel 1
            0x80, 0x30, 0x01, 255, // pixel 2
            0xFF, 0x40, 0x00, 255, // pixel 3
        ]
    );

    // 32-bit float PSB with empty main layer_info and `Lr32` (8-byte block length) using TIFF TN#3 prediction.
    let r32 = [0.0f32, 0.5, 1.0];
    let g32 = [0.21404114f32, 0.0, 1.0]; // 0.214 linear ~= 127 sRGB
    let b32 = [1.0f32, 0.5, 0.0];
    let a32 = [0.5f32, 1.0, 0.0]; // alpha stays linear!
    let mut l32 = TestLayer::new("Float32", 0, 0, 1, 3);
    l32.channels = vec![
        (-1, encode_channel_zip_pred_f32(&a32, 3, Endian::Big)),
        (0, encode_channel_zip_pred_f32(&r32, 3, Endian::Big)),
        (1, encode_channel_zip_pred_f32(&g32, 3, Endian::Big)),
        (2, encode_channel_zip_pred_f32(&b32, 3, Endian::Big)),
    ];
    let lr32_payload = build_layer_info_payload(1, &[l32], true, Endian::Big);

    let mut b32 = PsdBuilder::new(3, 1, 4, 32, 3);
    b32.is_psb = true;
    b32.layer_info = None;
    b32.global_blocks.extend_from_slice(&make_tagged_block(
        b"8B64",
        b"Lr32",
        &lr32_payload,
        true,
        4,
        Endian::Big,
    ));
    let doc32 = parse(&b32.build()).unwrap();
    assert_eq!(doc32.layers.len(), 1);
    let px32 = doc32.layers[0].raster.decode().unwrap();
    let (_, _, bytes32) = unwrap_rgba(&px32);
    // Pixel 0: R=0 -> 0, G=0.214 linear -> 127 sRGB, B=1 -> 255, A=0.5 linear -> 128
    assert_eq!(bytes32[0], 0);
    assert!((i16::from(bytes32[1]) - 127).abs() <= 1);
    assert_eq!(bytes32[2], 255);
    assert_eq!(bytes32[3], 128);
    // Pixel 1: R=0.5 linear -> 188 sRGB, G=0, B=0.5 linear -> 188 sRGB, A=1.0 -> 255
    assert!((i16::from(bytes32[4]) - 188).abs() <= 1);
    assert_eq!(bytes32[5], 0);
    assert!((i16::from(bytes32[6]) - 188).abs() <= 1);
    assert_eq!(bytes32[7], 255);
    // Pixel 2: R=255, G=255, B=0, A=0
    assert_eq!(&bytes32[8..12], &[255, 255, 0, 0]);
}

#[test]
fn psd_color_modes_gray_cmyk_indexed_bitmap_and_icc() {
    // 1. Grayscale 8-bit with alpha
    let mut lg = TestLayer::new("Gray", 0, 0, 1, 2);
    lg.channels = vec![
        (0, encode_channel_raw(&[42, 200], Endian::Big)),
        (-1, encode_channel_raw(&[255, 100], Endian::Big)),
    ];
    let mut bg = PsdBuilder::new(2, 1, 2, 8, 1);
    bg.layer_info = Some(build_layer_info_payload(1, &[lg], false, Endian::Big));
    let doc_g = parse(&bg.build()).unwrap();
    let pxg = doc_g.layers[0].raster.decode().unwrap();
    assert_eq!(unwrap_rgba(&pxg).2, &[42, 42, 42, 255, 200, 200, 200, 100]);

    // 2. CMYK 8-bit (PSD stores CMYK inverted: 255 = 0% ink, 0 = 100% ink)
    // Pixels: [white=(255,255,255,255), black=(255,255,255,0), cyan=(0,255,255,255)]
    let mut lc = TestLayer::new("Cmyk", 0, 0, 1, 3);
    lc.channels = vec![
        (0, encode_channel_raw(&[255, 255, 0], Endian::Big)),
        (1, encode_channel_raw(&[255, 255, 255], Endian::Big)),
        (2, encode_channel_raw(&[255, 255, 255], Endian::Big)),
        (3, encode_channel_raw(&[255, 0, 255], Endian::Big)),
        (-1, encode_channel_raw(&[255, 255, 128], Endian::Big)),
    ];
    let mut bc = PsdBuilder::new(3, 1, 5, 8, 4);
    bc.layer_info = Some(build_layer_info_payload(1, &[lc], false, Endian::Big));
    let doc_c = parse(&bc.build()).unwrap();
    let pxc = doc_c.layers[0].raster.decode().unwrap();
    assert_eq!(
        unwrap_rgba(&pxc).2,
        &[255, 255, 255, 255, 0, 0, 0, 255, 0, 255, 255, 128]
    );

    // 3. Indexed 8-bit with 768-byte palette and resource 1047 transparent index = 1
    let mut pal = vec![0u8; 768];
    pal[0] = 10;
    pal[256] = 20;
    pal[512] = 30;
    pal[1] = 250;
    pal[257] = 100;
    pal[513] = 50;
    let mut bi = PsdBuilder::new(2, 1, 1, 8, 2);
    bi.color_data = pal;
    bi.resources = make_image_resource(1047, &1u16.to_be_bytes());
    bi.include_lm_section = false;
    bi.merged = encode_channel_raw(&[0, 1], Endian::Big);
    let doc_i = parse(&bi.build()).unwrap();
    let pxi = doc_i.layers[0].raster.decode().unwrap();
    assert_eq!(unwrap_rgba(&pxi).2, &[10, 20, 30, 255, 250, 100, 50, 0]);

    // 4. Bitmap 1-bit merged (width 3x2, 0 = white, 1 = black)
    // Row 0: 0b010_00000 -> white, black, white
    // Row 1: 0b101_00000 -> black, white, black
    let mut bb = PsdBuilder::new(3, 2, 1, 1, 0);
    bb.include_lm_section = false;
    bb.merged = encode_channel_raw(&[0b0100_0000, 0b1010_0000], Endian::Big);
    let doc_b = parse(&bb.build()).unwrap();
    let pxb = doc_b.layers[0].raster.decode().unwrap();
    assert_eq!(
        unwrap_rgba(&pxb).2,
        &[
            255, 255, 255, 255, 0, 0, 0, 255, 255, 255, 255, 255, // row 0
            0, 0, 0, 255, 255, 255, 255, 255, 0, 0, 0, 255, // row 1
        ]
    );

    // 5. RGB with embedded Adobe RGB ICC profile (Image Resource 1039)
    let adobe_icc = ColorProfile::new_adobe_rgb().encode().unwrap();
    let mut l_icc = TestLayer::new("Icc", 0, 0, 1, 1);
    l_icc.channels = vec![
        (0, encode_channel_raw(&[0], Endian::Big)),
        (1, encode_channel_raw(&[200], Endian::Big)),
        (2, encode_channel_raw(&[0], Endian::Big)),
    ];
    let mut b_icc = PsdBuilder::new(1, 1, 3, 8, 3);
    b_icc.resources = make_image_resource(1039, &adobe_icc);
    b_icc.layer_info = Some(build_layer_info_payload(1, &[l_icc], false, Endian::Big));
    let doc_icc = parse(&b_icc.build()).unwrap();
    let px_icc = doc_icc.layers[0].raster.decode().unwrap();
    let rgba = unwrap_rgba(&px_icc).2;
    // Pure Adobe RGB green has wider gamut than sRGB -> converts with high G and alpha 255.
    assert!(rgba[1] >= 195);
    assert_eq!(rgba[3], 255);
}

#[test]
fn psd_nested_folders_lsdk_luni_orphan_and_padding() {
    // Bottom-to-top PSD order:
    // [0] Orphan BoundingDivider
    // [1] Bottom (root layer)
    // [2] </Outer> (BoundingDivider)
    // [3] </Inner> (lsdk=3 followed by legacy lsct=0 -> MUST stay BoundingDivider!)
    // [4] Deep (inside Inner)
    // [5] Inner (ClosedFolder via lsdk=2 + legacy lsct=0, 4-byte padded unknown block before luni)
    // [6] Outer (OpenFolder via lsct=1 with PassThrough blend)
    let mut orphan = TestLayer::new("</Orphan>", 0, 0, 0, 0);
    orphan.extra_blocks.extend_from_slice(&make_tagged_block(
        b"8BIM",
        b"lsct",
        &make_lsct_payload(3, None, Endian::Big),
        false,
        2,
        Endian::Big,
    ));

    let mut bottom = TestLayer::new("Bottom", 0, 0, 1, 1);
    bottom.channels = vec![
        (0, encode_channel_raw(&[1], Endian::Big)),
        (1, encode_channel_raw(&[2], Endian::Big)),
        (2, encode_channel_raw(&[3], Endian::Big)),
    ];

    let mut end_outer = TestLayer::new("</Outer>", 0, 0, 0, 0);
    end_outer.extra_blocks.extend_from_slice(&make_tagged_block(
        b"8BIM",
        b"lsct",
        &make_lsct_payload(3, Some(b"pass"), Endian::Big),
        false,
        2,
        Endian::Big,
    ));

    let mut end_inner = TestLayer::new("</Inner>", 0, 0, 0, 0);
    end_inner.extra_blocks.extend_from_slice(&make_tagged_block(
        b"8BIM",
        b"lsdk",
        &make_lsct_payload(3, None, Endian::Big),
        false,
        2,
        Endian::Big,
    ));
    end_inner.extra_blocks.extend_from_slice(&make_tagged_block(
        b"8BIM",
        b"lsct",
        &make_lsct_payload(0, None, Endian::Big),
        false,
        2,
        Endian::Big,
    ));

    let mut deep = TestLayer::new("ascii", 0, 0, 1, 1);
    deep.extra_blocks.extend_from_slice(&make_tagged_block(
        b"8BIM",
        b"luni",
        &make_luni_payload("レイヤー🎨", Endian::Big),
        false,
        2,
        Endian::Big,
    ));
    deep.channels = vec![
        (0, encode_channel_raw(&[9], Endian::Big)),
        (1, encode_channel_raw(&[8], Endian::Big)),
        (2, encode_channel_raw(&[7], Endian::Big)),
    ];

    let mut inner = TestLayer::new("InnerAscii", 0, 0, 0, 0);
    inner.opacity = 120;
    inner.flags = 0x02; // hidden group
    // 2-byte payload padded to 4-byte boundary before lsdk + legacy lsct=0 + luni
    inner.extra_blocks.extend_from_slice(&make_tagged_block(
        b"8BIM",
        b"clbl",
        &[1, 0],
        false,
        4,
        Endian::Big,
    ));
    inner.extra_blocks.extend_from_slice(&make_tagged_block(
        b"8BIM",
        b"lsdk",
        &make_lsct_payload(2, Some(b"norm"), Endian::Big),
        false,
        4,
        Endian::Big,
    ));
    inner.extra_blocks.extend_from_slice(&make_tagged_block(
        b"8BIM",
        b"lsct",
        &make_lsct_payload(0, None, Endian::Big),
        false,
        4,
        Endian::Big,
    ));
    inner.extra_blocks.extend_from_slice(&make_tagged_block(
        b"8BIM",
        b"luni",
        &make_luni_payload("Inner Group", Endian::Big),
        false,
        2,
        Endian::Big,
    ));

    let mut outer = TestLayer::new("Outer Group", 0, 0, 0, 0);
    outer.extra_blocks.extend_from_slice(&make_tagged_block(
        b"8BIM",
        b"lsct",
        &make_lsct_payload(1, Some(b"pass"), Endian::Big),
        false,
        2,
        Endian::Big,
    ));

    let li = build_layer_info_payload(
        7,
        &[orphan, bottom, end_outer, end_inner, deep, inner, outer],
        false,
        Endian::Big,
    );
    let mut b = PsdBuilder::new(2, 2, 3, 8, 3);
    b.layer_info = Some(li);

    let doc = parse(&b.build()).unwrap();
    assert_eq!(doc.groups.len(), 2);
    assert_eq!(doc.groups[0].name, "Outer Group");
    assert_eq!(doc.groups[0].parent, None);
    assert!(doc.groups[0].visible);
    assert_eq!(doc.groups[1].name, "Inner Group");
    assert_eq!(doc.groups[1].parent, Some(0));
    assert!(!doc.groups[1].visible);
    assert_eq!(doc.groups[1].opacity, 120);

    assert_eq!(doc.layers.len(), 2);
    assert_eq!(doc.layers[0].name, "レイヤー🎨");
    assert_eq!(doc.layers[0].parent, Some(1));
    assert_eq!(doc.layers[1].name, "Bottom");
    assert_eq!(doc.layers[1].parent, None);
    assert_eq!(
        doc.nodes,
        vec![
            Node::Group(0),
            Node::Group(1),
            Node::Layer(0),
            Node::Layer(1)
        ]
    );
}

fn make_mask20(
    top: i32,
    left: i32,
    bottom: i32,
    right: i32,
    default_color: u8,
    flags: u8,
) -> Vec<u8> {
    let mut m = Vec::with_capacity(20);
    m.extend_from_slice(&top.to_be_bytes());
    m.extend_from_slice(&left.to_be_bytes());
    m.extend_from_slice(&bottom.to_be_bytes());
    m.extend_from_slice(&right.to_be_bytes());
    m.push(default_color);
    m.push(flags);
    m.extend_from_slice(&[0, 0]);
    m
}

#[test]
fn psd_layer_masks_relative_disabled_invert_default_negative_and_real_mask() {
    // 4x2 canvas.
    // 1. Relative mask (flags & 0x01) on offset layer at (2, 0..4, 1) with mask relative rect (1, 0..2, 1),
    //    default_color = 0 -> left pixel (doc x=2) masked to 0, right pixel (doc x=3) keeps mask value 128!
    let mut l_rel = TestLayer::new("RelMask", 0, 2, 1, 4);
    l_rel.mask_data = make_mask20(0, 1, 1, 2, 0, 0x01);
    l_rel.channels = vec![
        (0, encode_channel_raw(&[200, 200], Endian::Big)),
        (1, encode_channel_raw(&[100, 100], Endian::Big)),
        (2, encode_channel_raw(&[50, 50], Endian::Big)),
        (-2, encode_channel_raw(&[128], Endian::Big)),
    ];

    // 2. Disabled mask (flags & 0x02) with default_color = 0 -> MUST be ignored (alpha stays 255).
    let mut l_dis = TestLayer::new("DisMask", 0, 0, 1, 2);
    l_dis.mask_data = make_mask20(0, 0, 0, 0, 0, 0x02);
    l_dis.channels = vec![
        (0, encode_channel_raw(&[10, 20], Endian::Big)),
        (1, encode_channel_raw(&[30, 40], Endian::Big)),
        (2, encode_channel_raw(&[50, 60], Endian::Big)),
    ];

    // 3. Inverted mask (flags & 0x04) with negative mask rect (-1..1, 0..1) and default_color = 255.
    //    Layer at (0..2, 0..1):
    //    - x=0 overlaps mask pixel 1 (val=55) -> inverted to 200.
    //    - x=1 outside mask rect -> default_color 255 inverted to 0!
    let mut l_inv = TestLayer::new("InvNegMask", 0, 0, 1, 2);
    l_inv.mask_data = make_mask20(0, -1, 1, 1, 255, 0x04);
    l_inv.channels = vec![
        (0, encode_channel_raw(&[10, 20], Endian::Big)),
        (1, encode_channel_raw(&[30, 40], Endian::Big)),
        (2, encode_channel_raw(&[50, 60], Endian::Big)),
        (-2, encode_channel_raw(&[99, 55], Endian::Big)),
    ];

    // 4. 36-byte mask_data with real mask (-3) fallback when -2 is absent.
    let mut m36 = Vec::with_capacity(36);
    m36.extend_from_slice(&0i32.to_be_bytes());
    m36.extend_from_slice(&0i32.to_be_bytes());
    m36.extend_from_slice(&0i32.to_be_bytes());
    m36.extend_from_slice(&0i32.to_be_bytes());
    m36.push(255); // user default
    m36.push(0); // user flags
    m36.push(0); // real flags
    m36.push(0); // real default_color = 0
    m36.extend_from_slice(&0i32.to_be_bytes()); // real top
    m36.extend_from_slice(&0i32.to_be_bytes()); // real left
    m36.extend_from_slice(&1i32.to_be_bytes()); // real bottom
    m36.extend_from_slice(&1i32.to_be_bytes()); // real right
    let mut l_real = TestLayer::new("RealMask", 0, 0, 1, 2);
    l_real.mask_data = m36;
    l_real.channels = vec![
        (0, encode_channel_raw(&[7, 8], Endian::Big)),
        (1, encode_channel_raw(&[7, 8], Endian::Big)),
        (2, encode_channel_raw(&[7, 8], Endian::Big)),
        (-3, encode_channel_raw(&[200], Endian::Big)),
    ];

    let li = build_layer_info_payload(4, &[l_real, l_inv, l_dis, l_rel], false, Endian::Big);
    let mut b = PsdBuilder::new(4, 2, 3, 8, 3);
    b.layer_info = Some(li);
    let doc = parse(&b.build()).unwrap();

    // Index 0: RelMask
    let px_rel = doc.layers[0].raster.decode().unwrap();
    let (origin, size, bytes) = unwrap_rgba(&px_rel);
    assert_eq!((origin, size), ([2, 0], [2, 1]));
    assert_eq!(bytes[3], 0); // x=2 outside relative mask -> default_color 0
    assert_eq!(bytes[7], 128); // x=3 inside relative mask -> 128

    // Index 1: DisMask
    let px_dis = doc.layers[1].raster.decode().unwrap();
    assert_eq!(unwrap_rgba(&px_dis).2[3], 255);
    assert_eq!(unwrap_rgba(&px_dis).2[7], 255);

    // Index 2: InvNegMask
    let px_inv = doc.layers[2].raster.decode().unwrap();
    let b_inv = unwrap_rgba(&px_inv).2;
    assert_eq!(b_inv[3], 200);
    assert_eq!(b_inv[7], 0);

    // Index 3: RealMask (-3)
    let px_real = doc.layers[3].raster.decode().unwrap();
    let b_real = unwrap_rgba(&px_real).2;
    assert_eq!(b_real[3], 200);
    assert_eq!(b_real[7], 0);
}

#[test]
fn psd_section5_merged_fallback_rle_unmatte_and_extra_channel() {
    // 1. 0-layer PSD with `Mtrn` global block -> 4th channel is merged transparency, white-matted.
    //    Straight pixel (100, 0, 255, alpha=128) white-matted over 255:
    //    R = (100*128 + 255*127 + 127)/255 = 177, G = 127, B = 255, A = 128.
    let mut b_matte = PsdBuilder::new(2, 1, 4, 8, 3);
    b_matte.layer_info = None;
    b_matte.global_blocks.extend_from_slice(&make_tagged_block(
        b"8BIM",
        b"Mtrn",
        &[],
        false,
        4,
        Endian::Big,
    ));
    // PackBits RLE across 4 channels * 1 row each (PSD u16 counts)
    b_matte.merged = encode_channel_rle(
        &[&[177, 255], &[127, 255], &[255, 255], &[128, 0]],
        false,
        Endian::Big,
        false,
    );
    let doc_m = parse(&b_matte.build()).unwrap();
    assert_eq!(doc_m.layers.len(), 1);
    assert_eq!(doc_m.layers[0].name, "Background");
    let px_m = doc_m.layers[0].raster.decode().unwrap();
    let bm = unwrap_rgba(&px_m).2;
    assert!((i16::from(bm[0]) - 100).abs() <= 1);
    assert_eq!(bm[1], 0);
    assert_eq!(bm[2], 255);
    assert_eq!(bm[3], 128);
    assert_eq!(&bm[4..8], &[0, 0, 0, 0]);

    // 2. Flat PSB (`lm_len == 0`) with 4 channels (RGB + saved user selection, NOT transparency)
    //    using PSB u32 RLE row counts -> stays opaque alpha=255.
    let mut b_flat = PsdBuilder::new(2, 1, 4, 8, 3);
    b_flat.is_psb = true;
    b_flat.include_lm_section = false;
    b_flat.merged = encode_channel_rle(
        &[&[10, 20], &[30, 40], &[50, 60], &[0, 0]],
        true,
        Endian::Big,
        false,
    );
    let doc_f = parse(&b_flat.build()).unwrap();
    let px_f = doc_f.layers[0].raster.decode().unwrap();
    assert_eq!(unwrap_rgba(&px_f).2, &[10, 30, 50, 255, 20, 40, 60, 255]);
}

#[test]
fn adobe_image_source_data_be_le_v2_and_empty_layr_fallback() {
    // 1. Big-Endian V1 (`Adobe Photoshop Document Data Block\0`)
    let mut l_be = TestLayer::new("BE", 0, 0, 1, 2);
    l_be.extra_blocks.extend_from_slice(&make_tagged_block(
        b"8BIM",
        b"luni",
        &make_luni_payload("Big Endian", Endian::Big),
        false,
        2,
        Endian::Big,
    ));
    l_be.channels = vec![
        (0, encode_channel_raw(&[11, 22], Endian::Big)),
        (1, encode_channel_raw(&[33, 44], Endian::Big)),
        (2, encode_channel_raw(&[55, 66], Endian::Big)),
    ];
    let mut blob_be = b"Adobe Photoshop Document Data Block\0".to_vec();
    blob_be.extend_from_slice(&make_tagged_block(
        b"8BIM",
        b"Layr",
        &build_layer_info_payload(1, &[l_be], false, Endian::Big),
        false,
        4,
        Endian::Big,
    ));
    let count_be = probe_adobe_image_source_data_count(
        |off, buf| {
            let s = off as usize;
            let n = buf.len().min(blob_be.len().saturating_sub(s));
            buf[..n].copy_from_slice(&blob_be[s..s + n]);
            Ok(n)
        },
        blob_be.len() as u64,
        false,
    )
    .unwrap();
    assert_eq!(count_be, Some(1));
    let doc_be = parse_adobe_image_source_data(2, 1, 8, 3, None, blob_be, false).unwrap();
    assert_eq!(doc_be.layers[0].name, "Big Endian");
    assert_eq!(
        unwrap_rgba(&doc_be.layers[0].raster.decode().unwrap()).2,
        &[11, 33, 55, 255, 22, 44, 66, 255]
    );

    // 2. Little-Endian V2 (`Adobe Photoshop Document Data V0002\0`) with empty `Layr` (count=0)
    //    followed by 64-bit `Lr16` with 2 16-bit layers in LE byte order (ASCII 8BIM/Lr16/luni/norm!).
    let mut l_le1 = TestLayer::new("L1", 0, 0, 1, 2);
    l_le1.extra_blocks.extend_from_slice(&make_tagged_block(
        b"8BIM",
        b"luni",
        &make_luni_payload("LE 16-bit 日本語", Endian::Little),
        false,
        2,
        Endian::Little,
    ));
    l_le1.channels = vec![
        (
            0,
            encode_channel_zip_pred_u16(&[0x1200, 0x3400], 2, Endian::Little),
        ),
        (
            1,
            encode_channel_zip_pred_u16(&[0x5600, 0x7800], 2, Endian::Little),
        ),
        (
            2,
            encode_channel_zip_pred_u16(&[0x9A00, 0xBC00], 2, Endian::Little),
        ),
    ];
    let mut l_le2 = TestLayer::new("L2", 0, 0, 1, 1);
    l_le2.channels = vec![
        (
            0,
            encode_channel_raw(&0xFF00u16.to_le_bytes(), Endian::Little),
        ),
        (
            1,
            encode_channel_raw(&0x0000u16.to_le_bytes(), Endian::Little),
        ),
        (
            2,
            encode_channel_raw(&0x8000u16.to_le_bytes(), Endian::Little),
        ),
    ];
    let mut blob_le = b"Adobe Photoshop Document Data V0002\0".to_vec();
    // Empty Layr block (2-byte count = 0) must be skipped in favor of Lr16!
    blob_le.extend_from_slice(&make_tagged_block(
        b"8B64",
        b"Layr",
        &[0, 0],
        true,
        4,
        Endian::Little,
    ));
    blob_le.extend_from_slice(&make_tagged_block(
        b"8B64",
        b"Lr16",
        &build_layer_info_payload(-2, &[l_le1, l_le2], true, Endian::Little),
        true,
        4,
        Endian::Little,
    ));
    let count_le = probe_adobe_image_source_data_count(
        |off, buf| {
            let s = off as usize;
            let n = buf.len().min(blob_le.len().saturating_sub(s));
            buf[..n].copy_from_slice(&blob_le[s..s + n]);
            Ok(n)
        },
        blob_le.len() as u64,
        true,
    )
    .unwrap();
    assert_eq!(count_le, Some(2));
    let doc_le = parse_adobe_image_source_data(2, 1, 8, 3, None, blob_le, true).unwrap();
    assert_eq!(doc_le.layers.len(), 2);
    assert_eq!(doc_le.layers[0].name, "L2");
    assert_eq!(doc_le.layers[1].name, "LE 16-bit 日本語");
    assert_eq!(
        unwrap_rgba(&doc_le.layers[0].raster.decode().unwrap()).2,
        &[0xFF, 0x00, 0x80, 255]
    );
    assert_eq!(
        unwrap_rgba(&doc_le.layers[1].raster.decode().unwrap()).2,
        &[0x12, 0x56, 0x9A, 255, 0x34, 0x78, 0xBC, 255]
    );
}
