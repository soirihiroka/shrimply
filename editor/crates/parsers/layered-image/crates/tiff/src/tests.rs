use std::io::Cursor;

use ika_compositing::layers::LayerLayout;
use moxcms::ColorProfile;

use crate::{Node, is_layered, parse};

#[derive(Clone, Copy)]
enum ByteOrder {
    Le,
    Be,
}

impl ByteOrder {
    fn u16_bytes(self, v: u16) -> [u8; 2] {
        match self {
            Self::Le => v.to_le_bytes(),
            Self::Be => v.to_be_bytes(),
        }
    }

    fn i16_bytes(self, v: i16) -> [u8; 2] {
        match self {
            Self::Le => v.to_le_bytes(),
            Self::Be => v.to_be_bytes(),
        }
    }

    fn u32_bytes(self, v: u32) -> [u8; 4] {
        match self {
            Self::Le => v.to_le_bytes(),
            Self::Be => v.to_be_bytes(),
        }
    }

    fn i32_bytes(self, v: i32) -> [u8; 4] {
        match self {
            Self::Le => v.to_le_bytes(),
            Self::Be => v.to_be_bytes(),
        }
    }

    fn u64_bytes(self, v: u64) -> [u8; 8] {
        match self {
            Self::Le => v.to_le_bytes(),
            Self::Be => v.to_be_bytes(),
        }
    }

    fn f32_bytes(self, v: f32) -> [u8; 4] {
        match self {
            Self::Le => v.to_le_bytes(),
            Self::Be => v.to_be_bytes(),
        }
    }
}

struct TagEntry {
    tag: u16,
    field_type: u16,
    count: u32,
    raw: Vec<u8>,
}

struct IfdBuilder {
    bo: ByteOrder,
    entries: Vec<TagEntry>,
    strips: Vec<Vec<u8>>,
}

impl IfdBuilder {
    fn new(
        bo: ByteOrder,
        width: u32,
        height: u32,
        bits_per_sample: &[u16],
        photometric: u16,
        samples_per_pixel: u16,
        planar: u16,
        strips: Vec<Vec<u8>>,
    ) -> Self {
        let mut b = Self {
            bo,
            entries: Vec::new(),
            strips,
        };
        b.long(256, width);
        b.long(257, height);
        b.shorts(258, bits_per_sample);
        b.short(259, 1); // uncompressed
        b.short(262, photometric);
        b.short(277, samples_per_pixel);
        b.long(278, height);
        b.short(284, planar);
        b
    }

    fn short(&mut self, tag: u16, val: u16) -> &mut Self {
        self.entries.push(TagEntry {
            tag,
            field_type: 3,
            count: 1,
            raw: self.bo.u16_bytes(val).to_vec(),
        });
        self
    }

    fn shorts(&mut self, tag: u16, vals: &[u16]) -> &mut Self {
        let mut raw = Vec::with_capacity(vals.len() * 2);
        for &v in vals {
            raw.extend_from_slice(&self.bo.u16_bytes(v));
        }
        self.entries.push(TagEntry {
            tag,
            field_type: 3,
            count: vals.len() as u32,
            raw,
        });
        self
    }

    fn long(&mut self, tag: u16, val: u32) -> &mut Self {
        self.entries.push(TagEntry {
            tag,
            field_type: 4,
            count: 1,
            raw: self.bo.u32_bytes(val).to_vec(),
        });
        self
    }

    fn rational(&mut self, tag: u16, num: u32, den: u32) -> &mut Self {
        let mut raw = Vec::with_capacity(8);
        raw.extend_from_slice(&self.bo.u32_bytes(num));
        raw.extend_from_slice(&self.bo.u32_bytes(den));
        self.entries.push(TagEntry {
            tag,
            field_type: 5,
            count: 1,
            raw,
        });
        self
    }

    fn ascii(&mut self, tag: u16, text: &str) -> &mut Self {
        let mut raw = text.as_bytes().to_vec();
        raw.push(0);
        self.entries.push(TagEntry {
            tag,
            field_type: 2,
            count: raw.len() as u32,
            raw,
        });
        self
    }

    fn undefined(&mut self, tag: u16, data: &[u8]) -> &mut Self {
        self.entries.push(TagEntry {
            tag,
            field_type: 7,
            count: data.len() as u32,
            raw: data.to_vec(),
        });
        self
    }
}

fn build_tiff(bo: ByteOrder, mut ifds: Vec<IfdBuilder>) -> Vec<u8> {
    let mut out = Vec::new();
    match bo {
        ByteOrder::Le => out.extend_from_slice(b"II"),
        ByteOrder::Be => out.extend_from_slice(b"MM"),
    }
    out.extend_from_slice(&bo.u16_bytes(42));
    out.extend_from_slice(&bo.u32_bytes(0)); // placeholder for first IFD offset

    let mut next_ifd_patch_pos = 4usize;

    for ifd in &mut ifds {
        // Write strip payloads first so offsets are known.
        let mut strip_offsets = Vec::with_capacity(ifd.strips.len() * 4);
        let mut strip_counts = Vec::with_capacity(ifd.strips.len() * 4);
        for strip in &ifd.strips {
            let off = out.len() as u32;
            strip_offsets.extend_from_slice(&bo.u32_bytes(off));
            strip_counts.extend_from_slice(&bo.u32_bytes(strip.len() as u32));
            out.extend_from_slice(strip);
            if !out.len().is_multiple_of(2) {
                out.push(0);
            }
        }
        ifd.entries.push(TagEntry {
            tag: 273,
            field_type: 4,
            count: ifd.strips.len() as u32,
            raw: strip_offsets,
        });
        ifd.entries.push(TagEntry {
            tag: 279,
            field_type: 4,
            count: ifd.strips.len() as u32,
            raw: strip_counts,
        });
        ifd.entries.sort_by_key(|e| e.tag);

        // Write external (>4 byte) entry payloads before the IFD table.
        let mut resolved: Vec<(u16, u16, u32, [u8; 4])> = Vec::with_capacity(ifd.entries.len());
        for entry in &ifd.entries {
            let mut val_field = [0u8; 4];
            if entry.raw.len() <= 4 {
                val_field[..entry.raw.len()].copy_from_slice(&entry.raw);
            } else {
                let off = out.len() as u32;
                val_field = bo.u32_bytes(off);
                out.extend_from_slice(&entry.raw);
                if !out.len().is_multiple_of(2) {
                    out.push(0);
                }
            }
            resolved.push((entry.tag, entry.field_type, entry.count, val_field));
        }

        let ifd_offset = out.len() as u32;
        out[next_ifd_patch_pos..next_ifd_patch_pos + 4].copy_from_slice(&bo.u32_bytes(ifd_offset));

        out.extend_from_slice(&bo.u16_bytes(resolved.len() as u16));
        for (tag, ftype, count, val_field) in resolved {
            out.extend_from_slice(&bo.u16_bytes(tag));
            out.extend_from_slice(&bo.u16_bytes(ftype));
            out.extend_from_slice(&bo.u32_bytes(count));
            out.extend_from_slice(&val_field);
        }
        next_ifd_patch_pos = out.len();
        out.extend_from_slice(&bo.u32_bytes(0)); // placeholder for next IFD offset
    }

    out
}

fn build_adobe_layer_blob(
    bo: ByteOrder,
    is_v2: bool,
    prepend_empty_layr: bool,
    block_key: &[u8; 4],
    layers: &[(&str, i32, i32, i32, i32, Vec<(i16, Vec<u8>)>)],
) -> Vec<u8> {
    let mut out = if is_v2 {
        b"Adobe Photoshop Document Data V0002\0".to_vec()
    } else {
        b"Adobe Photoshop Document Data Block\0".to_vec()
    };

    let code = |mut k: [u8; 4]| {
        if matches!(bo, ByteOrder::Le) {
            k.reverse();
        }
        k
    };
    let signature = code(if is_v2 { *b"8B64" } else { *b"8BIM" });
    if prepend_empty_layr {
        out.extend_from_slice(&signature);
        out.extend_from_slice(&code(*b"Layr"));
        if is_v2 {
            out.extend_from_slice(&bo.u64_bytes(2));
        } else {
            out.extend_from_slice(&bo.u32_bytes(2));
        }
        out.extend_from_slice(&bo.i16_bytes(0));
        out.extend_from_slice(&[0, 0]); // pad to 4 bytes
    }

    // Build PSD Layer Info payload in `bo` endianness.
    let mut li = Vec::new();
    li.extend_from_slice(&bo.i16_bytes(layers.len() as i16));
    for (name, top, left, bottom, right, chs) in layers {
        li.extend_from_slice(&bo.i32_bytes(*top));
        li.extend_from_slice(&bo.i32_bytes(*left));
        li.extend_from_slice(&bo.i32_bytes(*bottom));
        li.extend_from_slice(&bo.i32_bytes(*right));
        li.extend_from_slice(&bo.u16_bytes(chs.len() as u16));
        for (id, payload) in chs {
            li.extend_from_slice(&bo.i16_bytes(*id));
            if is_v2 {
                li.extend_from_slice(&bo.u64_bytes(payload.len() as u64));
            } else {
                li.extend_from_slice(&bo.u32_bytes(payload.len() as u32));
            }
        }
        li.extend_from_slice(&code(*b"8BIM"));
        li.extend_from_slice(&code(*b"norm"));
        li.push(255); // opacity
        li.push(0); // clipping
        li.push(0); // flags (visible)
        li.push(0); // filler

        let mut extra = Vec::new();
        extra.extend_from_slice(&bo.u32_bytes(0)); // mask len
        extra.extend_from_slice(&bo.u32_bytes(0)); // blending ranges len
        let ascii_name = b"layer";
        extra.push(ascii_name.len() as u8);
        extra.extend_from_slice(ascii_name);
        let pad = (4 - ((1 + ascii_name.len()) % 4)) % 4;
        extra.resize(extra.len() + pad, 0);

        // `luni` Unicode name block
        let units: Vec<u16> = name.encode_utf16().collect();
        let mut luni = Vec::new();
        luni.extend_from_slice(&bo.u32_bytes(units.len() as u32));
        for u in units {
            luni.extend_from_slice(&bo.u16_bytes(u));
        }
        extra.extend_from_slice(&code(*b"8BIM"));
        extra.extend_from_slice(&code(*b"luni"));
        extra.extend_from_slice(&bo.u32_bytes(luni.len() as u32));
        extra.extend_from_slice(&luni);
        if !luni.len().is_multiple_of(2) {
            extra.push(0);
        }

        li.extend_from_slice(&bo.u32_bytes(extra.len() as u32));
        li.extend_from_slice(&extra);
    }
    for (_, _, _, _, _, chs) in layers {
        for (_, payload) in chs {
            li.extend_from_slice(payload);
        }
    }
    if !li.len().is_multiple_of(2) {
        li.push(0);
    }

    out.extend_from_slice(&signature);
    out.extend_from_slice(&code(*block_key));
    if is_v2 {
        out.extend_from_slice(&bo.u64_bytes(li.len() as u64));
    } else {
        out.extend_from_slice(&bo.u32_bytes(li.len() as u32));
    }
    out.extend_from_slice(&li);
    out
}

fn psd_raw_channel(bo: ByteOrder, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(2 + data.len());
    out.extend_from_slice(&bo.u16_bytes(0));
    out.extend_from_slice(data);
    out
}

fn unwrap_rgba(pixels: &ika_compositing::layers::LayerPixels) -> ([u32; 2], [u32; 2], &[u8]) {
    match pixels.layout {
        LayerLayout::Rgba { region, .. } => (region.origin, region.size, &pixels.bytes),
        LayerLayout::Tiles => panic!("expected Rgba layout"),
    }
}

#[test]
fn is_layered_flat_thumbnail_multi_ifd_and_adobe_tag() {
    // 1. Single-layer flat TIFF -> false
    let flat = build_tiff(
        ByteOrder::Le,
        vec![IfdBuilder::new(
            ByteOrder::Le,
            2,
            1,
            &[8, 8, 8],
            2,
            3,
            1,
            vec![vec![1, 2, 3, 4, 5, 6]],
        )],
    );
    assert!(!is_layered(Box::new(Cursor::new(flat))).unwrap());

    // 2. 1 full-res IFD + 1 thumbnail sub-IFD (NewSubfileType & 1 != 0) -> false
    let full = IfdBuilder::new(ByteOrder::Le, 2, 2, &[8, 8, 8], 2, 3, 1, vec![vec![0; 12]]);
    let mut thumb = IfdBuilder::new(ByteOrder::Le, 1, 1, &[8, 8, 8], 2, 3, 1, vec![vec![0; 3]]);
    thumb.long(254, 1); // Reduced-resolution thumbnail
    let with_thumb = build_tiff(ByteOrder::Le, vec![full, thumb]);
    assert!(!is_layered(Box::new(Cursor::new(with_thumb))).unwrap());

    // 3. Multi-IFD TIFF with 2 full-res IFDs -> true
    let mut p0 = IfdBuilder::new(ByteOrder::Le, 2, 1, &[8, 8, 8], 2, 3, 1, vec![vec![0; 6]]);
    p0.long(254, 2); // Page bit (bit 0 is 0 -> full res)
    let mut p1 = IfdBuilder::new(ByteOrder::Le, 2, 1, &[8, 8, 8], 2, 3, 1, vec![vec![0; 6]]);
    p1.long(254, 2);
    let multi = build_tiff(ByteOrder::Le, vec![p0, p1]);
    assert!(is_layered(Box::new(Cursor::new(multi))).unwrap());

    // 4. Adobe Tag 37724 with 1 layer -> false (consistent with single-layer image)
    let blob1 = build_adobe_layer_blob(
        ByteOrder::Le,
        false,
        false,
        b"Layr",
        &[(
            "OnlyLayer",
            0,
            0,
            1,
            1,
            vec![
                (0, psd_raw_channel(ByteOrder::Le, &[10])),
                (1, psd_raw_channel(ByteOrder::Le, &[20])),
                (2, psd_raw_channel(ByteOrder::Le, &[30])),
            ],
        )],
    );
    let mut adobe1 = IfdBuilder::new(ByteOrder::Le, 1, 1, &[8, 8, 8], 2, 3, 1, vec![vec![0; 3]]);
    adobe1.undefined(37724, &blob1);
    let adobe1_bytes = build_tiff(ByteOrder::Le, vec![adobe1]);
    assert!(!is_layered(Box::new(Cursor::new(adobe1_bytes.clone()))).unwrap());
    // Explicit parse still decodes the single Adobe layer with its name.
    let doc1 = parse(&adobe1_bytes).unwrap();
    assert_eq!(doc1.layers.len(), 1);
    assert_eq!(doc1.layers[0].name, "OnlyLayer");

    // 5. Adobe Tag 37724 with 2 layers -> true
    let blob2 = build_adobe_layer_blob(
        ByteOrder::Le,
        false,
        false,
        b"Layr",
        &[
            (
                "Bottom",
                0,
                0,
                1,
                1,
                vec![
                    (0, psd_raw_channel(ByteOrder::Le, &[1])),
                    (1, psd_raw_channel(ByteOrder::Le, &[2])),
                    (2, psd_raw_channel(ByteOrder::Le, &[3])),
                ],
            ),
            (
                "Top",
                0,
                0,
                1,
                1,
                vec![
                    (0, psd_raw_channel(ByteOrder::Le, &[4])),
                    (1, psd_raw_channel(ByteOrder::Le, &[5])),
                    (2, psd_raw_channel(ByteOrder::Le, &[6])),
                ],
            ),
        ],
    );
    let mut adobe2 = IfdBuilder::new(ByteOrder::Le, 1, 1, &[8, 8, 8], 2, 3, 1, vec![vec![0; 3]]);
    adobe2.undefined(37724, &blob2);
    let adobe2_bytes = build_tiff(ByteOrder::Le, vec![adobe2]);
    assert!(is_layered(Box::new(Cursor::new(adobe2_bytes))).unwrap());
}

#[test]
fn multi_ifd_names_positions_thumbnail_skip_and_white_is_zero() {
    // IFD 0: PageName, XPosition = 1/2 inch * 10 DPI = 5px, YPosition = 1/5 inch * 10 DPI = 2px, 2x1 RGB
    let mut l0 = IfdBuilder::new(
        ByteOrder::Le,
        2,
        1,
        &[8, 8, 8],
        2,
        3,
        1,
        vec![vec![10, 20, 30, 40, 50, 60]],
    );
    l0.ascii(285, "Foreground");
    l0.short(296, 2); // inches
    l0.rational(282, 10, 1); // 10 DPI
    l0.rational(283, 10, 1);
    l0.rational(286, 1, 2); // 0.5 in -> x=5
    l0.rational(287, 1, 5); // 0.2 in -> y=2

    // IFD 1: Thumbnail (NewSubfileType = 1) -> must be skipped!
    let mut thumb = IfdBuilder::new(ByteOrder::Le, 1, 1, &[8], 1, 1, 1, vec![vec![99]]);
    thumb.long(254, 1);

    // IFD 2: DocumentName fallback, WhiteIsZero 8-bit Grayscale (0 -> white 255, 255 -> black 0)
    let mut l1 = IfdBuilder::new(ByteOrder::Le, 2, 1, &[8], 0, 1, 1, vec![vec![0, 255]]);
    l1.ascii(269, "InvertedGray");

    // IFD 3: Unnamed fallback ("Layer 3"), WhiteIsZero 1-bit Grayscale (width 2: 0b01_000000 -> white, black)
    let l2 = IfdBuilder::new(ByteOrder::Le, 2, 1, &[1], 0, 1, 1, vec![vec![0b0100_0000]]);

    let bytes = build_tiff(ByteOrder::Le, vec![l0, thumb, l1, l2]);
    let doc = parse(&bytes).unwrap();
    // Canvas must expand to cover l0 at (5, 2) size (2, 1) -> 7x3
    assert_eq!((doc.width, doc.height), (7, 3));
    assert_eq!(doc.layers.len(), 3);
    assert_eq!(
        doc.nodes,
        vec![Node::Layer(0), Node::Layer(1), Node::Layer(2)]
    );
    assert_eq!(doc.layers[0].name, "Foreground");
    assert_eq!(doc.layers[1].name, "InvertedGray");
    assert_eq!(doc.layers[2].name, "Layer 3");

    let px0 = doc.layers[0].raster.decode().unwrap();
    let (o0, s0, b0) = unwrap_rgba(&px0);
    assert_eq!((o0, s0), ([5, 2], [2, 1]));
    assert_eq!(b0, &[10, 20, 30, 255, 40, 50, 60, 255]);

    let px1 = doc.layers[1].raster.decode().unwrap();
    assert_eq!(unwrap_rgba(&px1).2, &[255, 255, 255, 255, 0, 0, 0, 255]);

    let px2 = doc.layers[2].raster.decode().unwrap();
    assert_eq!(unwrap_rgba(&px2).2, &[255, 255, 255, 255, 0, 0, 0, 255]);
}

#[test]
fn multi_ifd_extra_samples_associated_vs_unassociated_8_16_and_float32() {
    // 1. 8-bit RGBA chunky: Associated (premultiplied) vs Unassociated (straight)
    let mut assoc8 = IfdBuilder::new(
        ByteOrder::Le,
        2,
        1,
        &[8, 8, 8, 8],
        2,
        4,
        1,
        // px0: premul (64, 32, 0, 128) -> straight (128, 64, 0, 128); px1: (50, 50, 50, 0) -> (0,0,0,0)
        vec![vec![64, 32, 0, 128, 50, 50, 50, 0]],
    );
    assoc8.short(338, 1); // AssociatedAlpha

    let mut unassoc8 = IfdBuilder::new(
        ByteOrder::Le,
        1,
        1,
        &[8, 8, 8, 8],
        2,
        4,
        1,
        vec![vec![64, 32, 0, 128]],
    );
    unassoc8.short(338, 2); // UnassociatedAlpha

    // 2. 16-bit RGBA AssociatedAlpha: test low-alpha precision (Bug #5 regression!)
    //    a = 383/65535 (in 8-bit truncates to 1), r_pre = 255/65535 (in 8-bit truncates to 0!).
    //    True straight R = 255 / 383 * 65535 = 43633 -> >> 8 = 170!
    let mut data16 = Vec::new();
    for v in [255u16, 192, 0, 383] {
        data16.extend_from_slice(&v.to_le_bytes());
    }
    let mut assoc16 = IfdBuilder::new(
        ByteOrder::Le,
        1,
        1,
        &[16, 16, 16, 16],
        2,
        4,
        1,
        vec![data16],
    );
    assoc16.short(338, 1); // AssociatedAlpha

    // 3. 32-bit float RGBA AssociatedAlpha vs UnassociatedAlpha (linear unpremultiplication BEFORE sRGB!)
    //    Associated: linear premul R=0.25, A=0.5 -> unpremul linear R=0.5 -> sRGB ~188, A=128
    //    Unassociated: linear straight R=0.25, A=0.5 -> sRGB ~137, A=128
    let mut f_assoc_bytes = Vec::new();
    for f in [0.25f32, 0.0, 0.5, 0.5] {
        f_assoc_bytes.extend_from_slice(&ByteOrder::Le.f32_bytes(f));
    }
    let mut assoc_f32 = IfdBuilder::new(
        ByteOrder::Le,
        1,
        1,
        &[32, 32, 32, 32],
        2,
        4,
        1,
        vec![f_assoc_bytes.clone()],
    );
    assoc_f32.short(338, 1);
    assoc_f32.shorts(339, &[3, 3, 3, 3]); // IEEEFP

    let mut unassoc_f32 = IfdBuilder::new(
        ByteOrder::Le,
        1,
        1,
        &[32, 32, 32, 32],
        2,
        4,
        1,
        vec![f_assoc_bytes],
    );
    unassoc_f32.short(338, 2);
    unassoc_f32.shorts(339, &[3, 3, 3, 3]); // IEEEFP

    let bytes = build_tiff(
        ByteOrder::Le,
        vec![assoc8, unassoc8, assoc16, assoc_f32, unassoc_f32],
    );
    let doc = parse(&bytes).unwrap();
    assert_eq!(doc.layers.len(), 5);

    // 8-bit associated
    assert_eq!(
        unwrap_rgba(&doc.layers[0].raster.decode().unwrap()).2,
        &[128, 64, 0, 128, 0, 0, 0, 0]
    );
    // 8-bit unassociated
    assert_eq!(
        unwrap_rgba(&doc.layers[1].raster.decode().unwrap()).2,
        &[64, 32, 0, 128]
    );
    // 16-bit associated (exact native 16-bit unpremultiplication!)
    let p16 = doc.layers[2].raster.decode().unwrap();
    let b16 = unwrap_rgba(&p16).2;
    assert_eq!(b16[0], 170);
    assert_eq!(b16[1], 128);
    assert_eq!(b16[2], 0);
    assert_eq!(b16[3], 1);
    // 32-bit float associated: R=0.25/0.5=0.5 linear -> 188 sRGB, B=0.5/0.5=1.0 -> 255, A=128
    let pf_a = doc.layers[3].raster.decode().unwrap();
    let bf_a = unwrap_rgba(&pf_a).2;
    assert!((i16::from(bf_a[0]) - 188).abs() <= 1);
    assert_eq!(bf_a[1], 0);
    assert_eq!(bf_a[2], 255);
    assert_eq!(bf_a[3], 128);
    // 32-bit float unassociated: R=0.25 linear -> 137 sRGB, B=0.5 linear -> 188 sRGB, A=128
    let pf_u = doc.layers[4].raster.decode().unwrap();
    let bf_u = unwrap_rgba(&pf_u).2;
    assert!((i16::from(bf_u[0]) - 137).abs() <= 1);
    assert_eq!(bf_u[1], 0);
    assert!((i16::from(bf_u[2]) - 188).abs() <= 1);
    assert_eq!(bf_u[3], 128);
}

#[test]
fn multi_ifd_planar_cmyk_graya_u32_and_icc() {
    // 1. Planar (PlanarConfiguration = 2) 16-bit RGB in Big-Endian (MM)
    let r_plane = [0x1100u16, 0x2200]
        .iter()
        .flat_map(|v| v.to_be_bytes())
        .collect::<Vec<u8>>();
    let g_plane = [0x3300u16, 0x4400]
        .iter()
        .flat_map(|v| v.to_be_bytes())
        .collect::<Vec<u8>>();
    let b_plane = [0x5500u16, 0x6600]
        .iter()
        .flat_map(|v| v.to_be_bytes())
        .collect::<Vec<u8>>();
    let planar16 = IfdBuilder::new(
        ByteOrder::Be,
        2,
        1,
        &[16, 16, 16],
        2,
        3,
        2, // Planar
        vec![r_plane, g_plane, b_plane],
    );

    // 2. Chunky 8-bit CMYK (TIFF CMYK is 0 = 0% ink, 255 = 100% ink -> white=(0,0,0,0), cyan=(255,0,0,0))
    let cmyk = IfdBuilder::new(
        ByteOrder::Be,
        2,
        1,
        &[8, 8, 8, 8],
        5, // CMYK
        4,
        1,
        vec![vec![0, 0, 0, 0, 255, 0, 0, 0]],
    );

    // 3. GrayA (2-sample Multiband in tiff 0.11) with 32-bit uint samples
    let mut g32 = Vec::new();
    for v in [0x8000_0000u32, 0x4000_0000u32] {
        g32.extend_from_slice(&v.to_be_bytes());
    }
    let mut graya32 = IfdBuilder::new(
        ByteOrder::Be,
        1,
        1,
        &[32, 32],
        1, // BlackIsZero
        2,
        1,
        vec![g32],
    );
    graya32.short(338, 2); // UnassociatedAlpha

    // 4. RGB with embedded Adobe RGB ICC profile (Tag 34675)
    let adobe_icc = ColorProfile::new_adobe_rgb().encode().unwrap();
    let mut rgb_icc = IfdBuilder::new(
        ByteOrder::Be,
        1,
        1,
        &[8, 8, 8],
        2,
        3,
        1,
        vec![vec![0, 200, 0]],
    );
    rgb_icc.undefined(34675, &adobe_icc);

    let bytes = build_tiff(ByteOrder::Be, vec![planar16, cmyk, graya32, rgb_icc]);
    let doc = parse(&bytes).unwrap();
    assert_eq!(doc.layers.len(), 4);

    assert_eq!(
        unwrap_rgba(&doc.layers[0].raster.decode().unwrap()).2,
        &[0x11, 0x33, 0x55, 255, 0x22, 0x44, 0x66, 255]
    );
    assert_eq!(
        unwrap_rgba(&doc.layers[1].raster.decode().unwrap()).2,
        &[255, 255, 255, 255, 0, 255, 255, 255]
    );
    assert_eq!(
        unwrap_rgba(&doc.layers[2].raster.decode().unwrap()).2,
        &[0x80, 0x80, 0x80, 0x40]
    );
    let p_icc = doc.layers[3].raster.decode().unwrap();
    let icc_px = unwrap_rgba(&p_icc).2;
    assert!(icc_px[1] >= 195);
    assert_eq!(icc_px[3], 255);
}

#[test]
fn adobe_tag_37724_little_endian_v1_v2_big_endian_and_cmyk() {
    // 1. Little-Endian (II) V1 RGB with BitsPerSample array [8, 8, 8] + ICC Profile Tag 34675
    let srgb_icc = ColorProfile::new_srgb().encode().unwrap();
    let blob_le_v1 = build_adobe_layer_blob(
        ByteOrder::Le,
        false,
        false,
        b"Layr",
        &[
            (
                "Base LE",
                0,
                0,
                1,
                2,
                vec![
                    (0, psd_raw_channel(ByteOrder::Le, &[10, 20])),
                    (1, psd_raw_channel(ByteOrder::Le, &[30, 40])),
                    (2, psd_raw_channel(ByteOrder::Le, &[50, 60])),
                ],
            ),
            (
                "Overlay LE",
                0,
                1,
                1,
                2,
                vec![
                    (-1, psd_raw_channel(ByteOrder::Le, &[128])),
                    (0, psd_raw_channel(ByteOrder::Le, &[200])),
                    (1, psd_raw_channel(ByteOrder::Le, &[150])),
                    (2, psd_raw_channel(ByteOrder::Le, &[100])),
                ],
            ),
        ],
    );
    let mut ifd_le_v1 = IfdBuilder::new(ByteOrder::Le, 2, 1, &[8, 8, 8], 2, 3, 1, vec![vec![0; 6]]);
    ifd_le_v1.undefined(34675, &srgb_icc);
    ifd_le_v1.undefined(37724, &blob_le_v1);
    let bytes_le_v1 = build_tiff(ByteOrder::Le, vec![ifd_le_v1]);
    assert!(is_layered(Box::new(Cursor::new(bytes_le_v1.clone()))).unwrap());
    let doc_le_v1 = parse(&bytes_le_v1).unwrap();
    assert_eq!(doc_le_v1.layers.len(), 2);
    assert_eq!(doc_le_v1.layers[0].name, "Overlay LE");
    assert_eq!(doc_le_v1.layers[1].name, "Base LE");
    let px_top = doc_le_v1.layers[0].raster.decode().unwrap();
    assert_eq!(
        unwrap_rgba(&px_top),
        ([1, 0], [1, 1], &[200, 150, 100, 128][..])
    );
    let px_bot = doc_le_v1.layers[1].raster.decode().unwrap();
    assert_eq!(
        unwrap_rgba(&px_bot),
        ([0, 0], [2, 1], &[10, 30, 50, 255, 20, 40, 60, 255][..])
    );

    // 2. Big-Endian (MM) V1 Grayscale with scalar BitsPerSample = 8 (PhotometricInterpretation = 1)
    let blob_be_gray = build_adobe_layer_blob(
        ByteOrder::Be,
        false,
        false,
        b"Layr",
        &[
            (
                "Gray 1",
                0,
                0,
                1,
                1,
                vec![(0, psd_raw_channel(ByteOrder::Be, &[77]))],
            ),
            (
                "Gray 2",
                0,
                0,
                1,
                1,
                vec![
                    (0, psd_raw_channel(ByteOrder::Be, &[200])),
                    (-1, psd_raw_channel(ByteOrder::Be, &[180])),
                ],
            ),
        ],
    );
    let mut ifd_be_gray = IfdBuilder::new(ByteOrder::Be, 1, 1, &[8], 1, 1, 1, vec![vec![0]]);
    ifd_be_gray.undefined(37724, &blob_be_gray);
    let bytes_be_gray = build_tiff(ByteOrder::Be, vec![ifd_be_gray]);
    assert!(is_layered(Box::new(Cursor::new(bytes_be_gray.clone()))).unwrap());
    let doc_be = parse(&bytes_be_gray).unwrap();
    assert_eq!(doc_be.layers[0].name, "Gray 2");
    assert_eq!(
        unwrap_rgba(&doc_be.layers[0].raster.decode().unwrap()).2,
        &[200, 200, 200, 180]
    );
    assert_eq!(
        unwrap_rgba(&doc_be.layers[1].raster.decode().unwrap()).2,
        &[77, 77, 77, 255]
    );

    // 3. Little-Endian (II) V2 (`Adobe Photoshop Document Data V0002\0`) with empty Layr + 16-bit Lr16
    // TIFF metadata follows II byte order, but Photoshop samples stay big-endian.
    let blob_le_v2 = build_adobe_layer_blob(
        ByteOrder::Le,
        true,
        true,
        b"Lr16",
        &[
            (
                "V2 Bottom",
                0,
                0,
                1,
                1,
                vec![
                    (0, psd_raw_channel(ByteOrder::Le, &0x1000u16.to_be_bytes())),
                    (1, psd_raw_channel(ByteOrder::Le, &0x2000u16.to_be_bytes())),
                    (2, psd_raw_channel(ByteOrder::Le, &0x3000u16.to_be_bytes())),
                ],
            ),
            (
                "V2 Top",
                0,
                0,
                1,
                1,
                vec![
                    (0, psd_raw_channel(ByteOrder::Le, &0xAA00u16.to_be_bytes())),
                    (1, psd_raw_channel(ByteOrder::Le, &0xBB00u16.to_be_bytes())),
                    (2, psd_raw_channel(ByteOrder::Le, &0xCC00u16.to_be_bytes())),
                ],
            ),
        ],
    );
    let mut ifd_v2 = IfdBuilder::new(
        ByteOrder::Le,
        1,
        1,
        &[16, 16, 16],
        2,
        3,
        1,
        vec![vec![0; 6]],
    );
    ifd_v2.undefined(37724, &blob_le_v2);
    let bytes_v2 = build_tiff(ByteOrder::Le, vec![ifd_v2]);
    assert!(is_layered(Box::new(Cursor::new(bytes_v2.clone()))).unwrap());
    let doc_v2 = parse(&bytes_v2).unwrap();
    assert_eq!(doc_v2.layers.len(), 2);
    assert_eq!(doc_v2.layers[0].name, "V2 Top");
    assert_eq!(
        unwrap_rgba(&doc_v2.layers[0].raster.decode().unwrap()).2,
        &[0xAA, 0xBB, 0xCC, 255]
    );
    assert_eq!(
        unwrap_rgba(&doc_v2.layers[1].raster.decode().unwrap()).2,
        &[0x10, 0x20, 0x30, 255]
    );

    // 4. Adobe CMYK Layered TIFF (PhotometricInterpretation = 5; PSD channels inside Tag 37724 are inverted!)
    let blob_cmyk = build_adobe_layer_blob(
        ByteOrder::Be,
        false,
        false,
        b"Layr",
        &[
            (
                "CMYK White",
                0,
                0,
                1,
                1,
                vec![
                    (0, psd_raw_channel(ByteOrder::Be, &[255])),
                    (1, psd_raw_channel(ByteOrder::Be, &[255])),
                    (2, psd_raw_channel(ByteOrder::Be, &[255])),
                    (3, psd_raw_channel(ByteOrder::Be, &[255])),
                ],
            ),
            (
                "CMYK Cyan",
                0,
                0,
                1,
                1,
                vec![
                    (0, psd_raw_channel(ByteOrder::Be, &[0])),
                    (1, psd_raw_channel(ByteOrder::Be, &[255])),
                    (2, psd_raw_channel(ByteOrder::Be, &[255])),
                    (3, psd_raw_channel(ByteOrder::Be, &[255])),
                ],
            ),
        ],
    );
    let mut ifd_cmyk = IfdBuilder::new(
        ByteOrder::Be,
        1,
        1,
        &[8, 8, 8, 8],
        5, // CMYK
        4,
        1,
        vec![vec![0; 4]],
    );
    ifd_cmyk.undefined(37724, &blob_cmyk);
    let bytes_cmyk = build_tiff(ByteOrder::Be, vec![ifd_cmyk]);
    let doc_cmyk = parse(&bytes_cmyk).unwrap();
    assert_eq!(
        unwrap_rgba(&doc_cmyk.layers[0].raster.decode().unwrap()).2,
        &[0, 255, 255, 255]
    );
    assert_eq!(
        unwrap_rgba(&doc_cmyk.layers[1].raster.decode().unwrap()).2,
        &[255, 255, 255, 255]
    );
}
