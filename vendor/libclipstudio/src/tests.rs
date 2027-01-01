use std::io::Write;
use std::sync::Arc;

use flate2::Compression;
use flate2::write::{DeflateEncoder, ZlibEncoder};
use image_webp::{ColorType, WebPEncoder};
use turso_core::{
    Buffer, CheckpointMode, Completion, Database, IO, OpenFlags, OpenOptions, SqliteDialect,
    TempStore,
};

use crate::sqlite::QueryIo;
use crate::{BlendMode, Node, parse};

fn build_sqlite(statements: &[&str]) -> Vec<u8> {
    let io: Arc<dyn IO> = Arc::new(QueryIo::default());
    static NEXT_TEST_DB_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let path = format!(
        "test-clip-{}.sqlite",
        NEXT_TEST_DB_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    );
    let db = Database::open(
        Arc::clone(&io),
        &path,
        OpenOptions::new(Arc::new(SqliteDialect)),
    )
    .expect("open in-memory turso db");
    let conn = db.connect().expect("connect in-memory turso db");
    conn.set_temp_store(TempStore::Memory);
    for sql in statements {
        conn.execute(sql)
            .unwrap_or_else(|e| panic!("SQL failed ({sql}): {e}"));
    }
    conn.checkpoint(CheckpointMode::Truncate {
        upper_bound_inclusive: None,
    })
    .expect("checkpoint sqlite db");
    conn.close().expect("close sqlite db");
    drop(conn);
    drop(db);

    let file = io
        .open_file(&path, OpenFlags::None, false)
        .expect("reopen sqlite memory file");
    let size = file.size().expect("sqlite file size") as usize;
    let buf = Arc::new(Buffer::new(vec![0u8; size]));
    let out_buf = Arc::clone(&buf);
    let completion = file
        .pread(0, Completion::new_read(buf, |_| None))
        .expect("pread sqlite memory file");
    io.wait_for_completion(completion)
        .expect("wait pread sqlite memory file");
    let bytes = out_buf.as_slice().to_vec();
    assert!(bytes.starts_with(b"SQLite format 3\0"));
    bytes
}

fn sql_hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2 + 3);
    s.push_str("X'");
    for &b in bytes {
        use std::fmt::Write as _;
        let _ = write!(s, "{b:02X}");
    }
    s.push('\'');
    s
}

fn push_utf16be_tag(out: &mut Vec<u8>, tag: &str) {
    let units: Vec<u16> = tag.encode_utf16().collect();
    out.extend_from_slice(&(units.len() as u32).to_be_bytes());
    for u in units {
        out.extend_from_slice(&u.to_be_bytes());
    }
}

#[derive(Clone)]
struct AttrCfg {
    width: u32,
    height: u32,
    grid_w: u32,
    grid_h: u32,
    channel_order: u32,
    channel_bytes: u32,
    image_channel_count: u32,
    pixel_bytes: u32,
    offset_image_block_bytes: u32,
    offset_image_pixel_bytes: u32,
    offset_image_row_bytes: u32,
    offset_alpha_pixel_bytes: u32,
    offset_alpha_row_bytes: u32,
    tile_w: u32,
    tile_h: u32,
    is_1bit: Option<bool>,
    init_do_init: bool,
    init_alpha: u32,
    init_image_values: Vec<u32>,
}

impl AttrCfg {
    fn standard(
        width: u32,
        height: u32,
        tile: u32,
        channel_order: u32,
        channel_bytes: u32,
    ) -> Self {
        let grid_w = width.div_ceil(tile);
        let grid_h = height.div_ceil(tile);
        let has_alpha = (channel_order & 0x01) != 0;
        let img_ch = match channel_order & !0x01 {
            0x00 => 0,
            0x10 => 1,
            0x20 => 4,
            0x40 => 4,
            0x100 => 2,
            _ => 0,
        };
        let a_px = if has_alpha { channel_bytes } else { 0 };
        let a_row = if has_alpha { tile * a_px } else { 0 };
        let img_blk = if img_ch > 0 && has_alpha {
            a_row * tile
        } else {
            0
        };
        let img_px = img_ch * channel_bytes;
        let img_row = tile * img_px;
        let pixel_bytes = a_px + img_px;
        Self {
            width,
            height,
            grid_w,
            grid_h,
            channel_order,
            channel_bytes,
            image_channel_count: img_ch,
            pixel_bytes,
            offset_image_block_bytes: img_blk,
            offset_image_pixel_bytes: img_px,
            offset_image_row_bytes: img_row,
            offset_alpha_pixel_bytes: a_px,
            offset_alpha_row_bytes: a_row,
            tile_w: tile,
            tile_h: tile,
            is_1bit: None,
            init_do_init: false,
            init_alpha: 0,
            init_image_values: Vec::new(),
        }
    }

    fn one_bit(width: u32, height: u32, tile: u32, channel_order: u32) -> Self {
        let grid_w = width.div_ceil(tile);
        let grid_h = height.div_ceil(tile);
        let row_bytes = tile.div_ceil(8);
        let has_alpha = (channel_order & 0x01) != 0;
        let has_img = (channel_order & 0x10) != 0;
        let img_blk = if has_alpha && has_img {
            row_bytes * tile
        } else {
            0
        };
        Self {
            width,
            height,
            grid_w,
            grid_h,
            channel_order,
            channel_bytes: 0,
            image_channel_count: u32::from(has_img),
            pixel_bytes: 0,
            offset_image_block_bytes: img_blk,
            offset_image_pixel_bytes: 0,
            offset_image_row_bytes: if has_img { row_bytes } else { 0 },
            offset_alpha_pixel_bytes: 0,
            offset_alpha_row_bytes: if has_alpha { row_bytes } else { 0 },
            tile_w: tile,
            tile_h: tile,
            is_1bit: Some(true),
            init_do_init: false,
            init_alpha: 0,
            init_image_values: Vec::new(),
        }
    }
}

fn build_attribute(cfg: &AttrCfg) -> Vec<u8> {
    let mut param = Vec::new();
    push_utf16be_tag(&mut param, "Parameter");
    let shift_w = cfg.tile_w.trailing_zeros();
    let shift_h = cfg.tile_h.trailing_zeros();
    let fields = [
        cfg.width,
        cfg.height,
        cfg.grid_w,
        cfg.grid_h,
        cfg.channel_order,
        cfg.channel_bytes,
        cfg.image_channel_count,
        cfg.pixel_bytes,
        cfg.offset_image_block_bytes,
        cfg.offset_image_pixel_bytes,
        cfg.offset_image_row_bytes,
        cfg.offset_alpha_pixel_bytes,
        cfg.offset_alpha_row_bytes,
        cfg.offset_image_block_bytes,
        cfg.tile_w,
        cfg.tile_h,
        shift_w,
        shift_h,
    ];
    for v in fields {
        param.extend_from_slice(&v.to_be_bytes());
    }
    if let Some(is_1bit) = cfg.is_1bit {
        param.extend_from_slice(&u32::from(is_1bit).to_be_bytes());
    }

    let mut init = Vec::new();
    push_utf16be_tag(&mut init, "InitColor");
    init.extend_from_slice(&20u32.to_be_bytes()); // sub_header
    init.extend_from_slice(&u32::from(cfg.init_do_init).to_be_bytes());
    init.extend_from_slice(&cfg.init_alpha.to_be_bytes());
    init.extend_from_slice(&(cfg.init_image_values.len() as u32).to_be_bytes());
    init.extend_from_slice(&4u32.to_be_bytes());
    for &v in &cfg.init_image_values {
        init.extend_from_slice(&v.to_be_bytes());
    }

    let mut block_size = Vec::new();
    push_utf16be_tag(&mut block_size, "BlockSize");
    let tile_count = cfg.grid_w.saturating_mul(cfg.grid_h).min(16);
    block_size.extend_from_slice(&12u32.to_be_bytes());
    block_size.extend_from_slice(&tile_count.to_be_bytes());
    block_size.extend_from_slice(&4u32.to_be_bytes());
    for _ in 0..tile_count {
        block_size.extend_from_slice(&104u32.to_be_bytes());
    }

    let mut out = Vec::new();
    out.extend_from_slice(&16u32.to_be_bytes());
    out.extend_from_slice(&(param.len() as u32).to_be_bytes());
    out.extend_from_slice(&(init.len() as u32).to_be_bytes());
    out.extend_from_slice(&(block_size.len() as u32).to_be_bytes());
    out.extend_from_slice(&param);
    out.extend_from_slice(&init);
    out.extend_from_slice(&block_size);
    out
}

#[derive(Clone, Copy)]
enum TileCompression {
    LenPrefixedZlibLe,
    LenPrefixedZlibBe,
    LenPrefixedDeflateLe,
    UnprefixedZlib,
    UnprefixedDeflate,
    UncompressedRaw,
    WebpRgba,
    LenPrefixedWebpRgba,
}

struct TileBlock {
    idx: u32,
    tw: u32,
    th: u32,
    uncompressed_len: u32,
    payload: Option<Vec<u8>>,
}

fn encode_tile_payload(raw: &[u8], tw: u32, th: u32, mode: TileCompression) -> Vec<u8> {
    match mode {
        TileCompression::LenPrefixedZlibLe => {
            let mut enc = ZlibEncoder::new(Vec::new(), Compression::fast());
            enc.write_all(raw).unwrap();
            let comp = enc.finish().unwrap();
            let mut out = (comp.len() as u32).to_le_bytes().to_vec();
            out.extend_from_slice(&comp);
            out
        }
        TileCompression::LenPrefixedZlibBe => {
            let mut enc = ZlibEncoder::new(Vec::new(), Compression::fast());
            enc.write_all(raw).unwrap();
            let comp = enc.finish().unwrap();
            let mut out = (comp.len() as u32).to_be_bytes().to_vec();
            out.extend_from_slice(&comp);
            out
        }
        TileCompression::LenPrefixedDeflateLe => {
            let mut enc = DeflateEncoder::new(Vec::new(), Compression::fast());
            enc.write_all(raw).unwrap();
            let comp = enc.finish().unwrap();
            let mut out = (comp.len() as u32).to_le_bytes().to_vec();
            out.extend_from_slice(&comp);
            out
        }
        TileCompression::UnprefixedZlib => {
            let mut enc = ZlibEncoder::new(Vec::new(), Compression::fast());
            enc.write_all(raw).unwrap();
            enc.finish().unwrap()
        }
        TileCompression::UnprefixedDeflate => {
            let mut enc = DeflateEncoder::new(Vec::new(), Compression::fast());
            enc.write_all(raw).unwrap();
            enc.finish().unwrap()
        }
        TileCompression::UncompressedRaw => raw.to_vec(),
        TileCompression::WebpRgba => {
            let mut out = Vec::new();
            WebPEncoder::new(&mut out)
                .encode(raw, tw, th, ColorType::Rgba8)
                .expect("encode lossless webp");
            out
        }
        TileCompression::LenPrefixedWebpRgba => {
            let mut webp = Vec::new();
            WebPEncoder::new(&mut webp)
                .encode(raw, tw, th, ColorType::Rgba8)
                .expect("encode lossless webp");
            let mut out = (webp.len() as u32).to_le_bytes().to_vec();
            out.extend_from_slice(&webp);
            out
        }
    }
}

fn build_block_data(tiles: &[TileBlock], append_block_status: bool) -> Vec<u8> {
    let mut out = Vec::new();
    for t in tiles {
        let mut blk = Vec::new();
        push_utf16be_tag(&mut blk, "BlockDataBeginChunk");
        blk.extend_from_slice(&t.idx.to_be_bytes());
        blk.extend_from_slice(&t.uncompressed_len.to_be_bytes());
        blk.extend_from_slice(&t.tw.to_be_bytes());
        blk.extend_from_slice(&t.th.to_be_bytes());
        if let Some(payload) = &t.payload {
            blk.extend_from_slice(&1u32.to_be_bytes());
            blk.extend_from_slice(&(payload.len() as u32).to_be_bytes());
            blk.extend_from_slice(payload);
        } else {
            blk.extend_from_slice(&0u32.to_be_bytes());
        }
        push_utf16be_tag(&mut blk, "BlockDataEndChunk");
        let total = (blk.len() + 4) as u32;
        out.extend_from_slice(&total.to_be_bytes());
        out.extend_from_slice(&blk);
    }
    if append_block_status {
        push_utf16be_tag(&mut out, "BlockStatus");
        out.extend_from_slice(&12u32.to_be_bytes());
        out.extend_from_slice(&(tiles.len() as u32).to_be_bytes());
        out.extend_from_slice(&4u32.to_be_bytes());
        for _ in tiles {
            out.extend_from_slice(&0u32.to_be_bytes());
        }
    }
    out
}

fn build_exta_chunk(id: &[u8], body: &[u8]) -> Vec<u8> {
    let payload_len = (8 + id.len() + 8 + body.len()) as u64;
    let mut out = Vec::new();
    out.extend_from_slice(b"CHNKExta");
    out.extend_from_slice(&payload_len.to_be_bytes());
    out.extend_from_slice(&(id.len() as u64).to_be_bytes());
    out.extend_from_slice(id);
    out.extend_from_slice(&(body.len() as u64).to_be_bytes());
    out.extend_from_slice(body);
    out
}

fn build_clip_envelope(sqlite: &[u8], extas: &[(&[u8], &[u8])]) -> Vec<u8> {
    let head_offset: u64 = 24;
    let head_chunk_len: u64 = 16 + 40;
    let mut exta_bytes = Vec::new();
    for (id, body) in extas {
        exta_bytes.extend_from_slice(&build_exta_chunk(id, body));
    }
    let sqli_offset = head_offset + head_chunk_len + exta_bytes.len() as u64;
    let sqli_chunk_len = 16 + sqlite.len() as u64;
    let foot_chunk_len = 16 + 8;
    let total_size = sqli_offset + sqli_chunk_len + foot_chunk_len;

    let mut out = Vec::with_capacity(total_size as usize);
    out.extend_from_slice(b"CSFCHUNK");
    out.extend_from_slice(&total_size.to_be_bytes());
    out.extend_from_slice(&head_offset.to_be_bytes());

    out.extend_from_slice(b"CHNKHead");
    out.extend_from_slice(&40u64.to_be_bytes());
    out.extend_from_slice(&0x0100u64.to_be_bytes()); // version
    out.extend_from_slice(&sqli_offset.to_be_bytes());
    out.extend_from_slice(&16u64.to_be_bytes()); // uuid_len
    out.extend_from_slice(&[0xAB; 16]); // uuid

    out.extend_from_slice(&exta_bytes);

    out.extend_from_slice(b"CHNKSQLi");
    out.extend_from_slice(&(sqlite.len() as u64).to_be_bytes());
    out.extend_from_slice(sqlite);

    out.extend_from_slice(b"CHNKFoot");
    out.extend_from_slice(&8u64.to_be_bytes());
    out.extend_from_slice(&0u64.to_be_bytes());
    out
}

fn build_monochrome_fill_info(r: u8, g: u8, b: u8) -> Vec<u8> {
    let mut body = Vec::new();
    body.extend_from_slice(&1u32.to_be_bytes()); // version = 1
    push_utf16be_tag(&mut body, "PWColor");
    body.extend_from_slice(&(u32::from(r) * 0x0101_0101).to_be_bytes());
    body.extend_from_slice(&(u32::from(g) * 0x0101_0101).to_be_bytes());
    body.extend_from_slice(&(u32::from(b) * 0x0101_0101).to_be_bytes());
    body.extend_from_slice(&0u32.to_be_bytes());
    let mut out = ((body.len() + 4) as u32).to_be_bytes().to_vec();
    out.extend_from_slice(&body);
    out
}

fn base_schema_sql() -> &'static str {
    "CREATE TABLE Canvas(CanvasWidth REAL, CanvasHeight REAL, CanvasRootFolder INTEGER, CanvasSrcProfile BLOB);
     CREATE TABLE Layer(
         MainId INTEGER, LayerName TEXT, LayerFolder INTEGER,
         LayerNextIndex INTEGER, LayerFirstChildIndex INTEGER,
         LayerVisibility INTEGER, LayerOpacity INTEGER, LayerComposite INTEGER,
         LayerClip INTEGER, LayerMasking INTEGER,
         LayerOffsetX INTEGER, LayerOffsetY INTEGER,
         LayerRenderOffscrOffsetX INTEGER, LayerRenderOffscrOffsetY INTEGER,
         LayerMaskOffsetX INTEGER, LayerMaskOffsetY INTEGER,
         LayerMaskOffscrOffsetX INTEGER, LayerMaskOffscrOffsetY INTEGER,
         LayerRenderMipmap INTEGER, LayerRenderOffscreen INTEGER,
         LayerLayerMaskMipmap INTEGER, MonochromeFillInfo BLOB,
         DrawColorEnable INTEGER,
         DrawColorMainRed INTEGER, DrawColorMainGreen INTEGER, DrawColorMainBlue INTEGER,
         DrawColorSubRed INTEGER, DrawColorSubGreen INTEGER, DrawColorSubBlue INTEGER
     );
     CREATE TABLE Mipmap(MainId INTEGER, BaseMipmapInfo INTEGER);
     CREATE TABLE MipmapInfo(MainId INTEGER, ThisScale REAL, Offscreen INTEGER, NextIndex INTEGER);
     CREATE TABLE Offscreen(MainId INTEGER, Attribute BLOB, BlockData BLOB);"
}

fn single_raster_clip(
    canvas_w: u32,
    canvas_h: u32,
    attr: &AttrCfg,
    block_data: &[u8],
    layer_extra_cols: &str,
    layer_extra_vals: &str,
) -> Vec<u8> {
    let attr_bytes = build_attribute(attr);
    let ext_id = b"externalid0";
    let sql = format!(
        "{schema}
         INSERT INTO Canvas(CanvasWidth, CanvasHeight, CanvasRootFolder) VALUES ({canvas_w}, {canvas_h}, 1);
         INSERT INTO Layer(MainId, LayerName, LayerFolder, LayerFirstChildIndex) VALUES (1, 'Root', 1, 2);
         INSERT INTO Layer(MainId, LayerName, LayerFolder, LayerVisibility, LayerOpacity, LayerComposite, LayerRenderMipmap{cols})
             VALUES (2, 'L1', 0, 1, 256, 0, 10{vals});
         INSERT INTO Mipmap(MainId, BaseMipmapInfo) VALUES (10, 20);
         INSERT INTO MipmapInfo(MainId, ThisScale, Offscreen, NextIndex) VALUES (20, 1.0, 30, 0);
         INSERT INTO Offscreen(MainId, Attribute, BlockData) VALUES (30, {attr_hex}, {id_hex});",
        schema = base_schema_sql(),
        cols = layer_extra_cols,
        vals = layer_extra_vals,
        attr_hex = sql_hex(&attr_bytes),
        id_hex = sql_hex(b"externalid0\0"),
    );
    let sqlite = build_sqlite(&[&sql]);
    build_clip_envelope(&sqlite, &[(ext_id, block_data)])
}

fn px_at(rgba: &[u8], w: u32, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * w + x) * 4) as usize;
    [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
}

#[test]
fn hierarchy_nested_folders_opacity_visibility_clip_and_fallback_roots() {
    // Bottom-to-top under Root(1): Bottom(2) -> FolderA(3) -> Top(6)
    // Inside FolderA(3): InnerBottom(4) -> FolderB(5)
    // Inside FolderB(5): DeepLayer(7)
    let sql = format!(
        "{schema}
         INSERT INTO Canvas(CanvasWidth, CanvasHeight, CanvasRootFolder) VALUES (8, 8, 1);
         INSERT INTO Layer(MainId, LayerName, LayerFolder, LayerFirstChildIndex) VALUES (1, 'Root', 1, 2);
         INSERT INTO Layer(MainId, LayerName, LayerFolder, LayerNextIndex, LayerVisibility, LayerOpacity, LayerComposite, LayerClip)
             VALUES (2, 'Bottom', 0, 3, 1, 0, 0, 0);
         INSERT INTO Layer(MainId, LayerName, LayerFolder, LayerNextIndex, LayerFirstChildIndex, LayerVisibility, LayerOpacity)
             VALUES (3, 'FolderA', 17, 6, 4, 0, 128);
         INSERT INTO Layer(MainId, LayerName, LayerFolder, LayerNextIndex, LayerVisibility, LayerOpacity, LayerComposite, LayerClip)
             VALUES (4, 'InnerBottom', 0, 5, 1, 128, 2, 0);
         INSERT INTO Layer(MainId, LayerName, LayerFolder, LayerNextIndex, LayerFirstChildIndex, LayerVisibility, LayerOpacity)
             VALUES (5, 'FolderB', 1, 0, 7, 1, 256);
         INSERT INTO Layer(MainId, LayerName, LayerFolder, LayerNextIndex, LayerVisibility, LayerOpacity, LayerComposite, LayerClip)
             VALUES (6, 'Top', 0, 0, 1, 256, 8, 1);
         INSERT INTO Layer(MainId, LayerName, LayerFolder, LayerNextIndex, LayerVisibility, LayerOpacity, LayerComposite, LayerClip)
             VALUES (7, 'DeepLayer', 0, 0, 0, 256, 14, 0);",
        schema = base_schema_sql(),
    );
    let bytes = build_clip_envelope(&build_sqlite(&[&sql]), &[]);
    let doc = parse(&bytes).expect("parse hierarchy");

    assert_eq!((doc.width, doc.height), (8, 8));
    // Top-to-bottom layers: Top, DeepLayer, InnerBottom, Bottom
    let layer_names: Vec<&str> = doc.layers.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(layer_names, ["Top", "DeepLayer", "InnerBottom", "Bottom"]);

    // Top-to-bottom groups: FolderA (id 0), FolderB (id 1, parent Some(0))
    assert_eq!(doc.groups.len(), 2);
    assert_eq!(doc.groups[0].name, "FolderA");
    assert_eq!(doc.groups[0].parent, None);
    assert!(!doc.groups[0].visible);
    assert_eq!(doc.groups[0].opacity, 128);
    assert_eq!(doc.groups[1].name, "FolderB");
    assert_eq!(doc.groups[1].parent, Some(0));
    assert!(doc.groups[1].visible);
    assert_eq!(doc.groups[1].opacity, 255);

    // Nodes: Top, FolderA, FolderB, DeepLayer, InnerBottom, Bottom
    assert_eq!(
        doc.nodes,
        [
            Node::Layer(0),
            Node::Group(0),
            Node::Group(1),
            Node::Layer(1),
            Node::Layer(2),
            Node::Layer(3),
        ]
    );

    assert_eq!(doc.layers[0].parent, None);
    assert_eq!(doc.layers[0].opacity, 255);
    assert!(doc.layers[0].visible);
    assert!(doc.layers[0].clipped);
    assert_eq!(doc.layers[0].blend_mode, BlendMode::Screen);

    assert_eq!(doc.layers[1].parent, Some(1));
    assert!(!doc.layers[1].visible);
    assert_eq!(doc.layers[1].blend_mode, BlendMode::Overlay);

    assert_eq!(doc.layers[2].parent, Some(0));
    assert_eq!(doc.layers[2].opacity, 128);
    assert_eq!(doc.layers[2].blend_mode, BlendMode::Multiply);

    assert_eq!(doc.layers[3].parent, None);
    assert_eq!(doc.layers[3].opacity, 0);
    assert!(!doc.layers[3].clipped);
    assert_eq!(doc.layers[3].blend_mode, BlendMode::Normal);

    // Also test fallback when CanvasRootFolder is NULL (linked list 2 -> 3 reversed to 3, 2)
    let fallback_sql = format!(
        "{schema}
         INSERT INTO Canvas(CanvasWidth, CanvasHeight, CanvasRootFolder) VALUES (4, 4, NULL);
         INSERT INTO Layer(MainId, LayerName, LayerFolder, LayerNextIndex) VALUES (2, 'Low', 0, 3);
         INSERT INTO Layer(MainId, LayerName, LayerFolder, LayerNextIndex) VALUES (3, 'High', 0, 0);",
        schema = base_schema_sql(),
    );
    let fb_doc = parse(&build_clip_envelope(&build_sqlite(&[&fallback_sql]), &[]))
        .expect("parse without root folder");
    let fb_names: Vec<&str> = fb_doc.layers.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(fb_names, ["High", "Low"]);
}

#[test]
fn blend_modes_all_known_and_unknown_rejected() {
    let cases = [
        (0, BlendMode::Normal),
        (1, BlendMode::Darken),
        (2, BlendMode::Multiply),
        (3, BlendMode::ColorBurn),
        (4, BlendMode::LinearBurn),
        (5, BlendMode::Subtract),
        (6, BlendMode::DarkerColor),
        (7, BlendMode::Lighten),
        (8, BlendMode::Screen),
        (9, BlendMode::ColorDodge),
        (10, BlendMode::GlowDodge),
        (11, BlendMode::Add),
        (12, BlendMode::AddGlow),
        (13, BlendMode::LighterColor),
        (14, BlendMode::Overlay),
        (15, BlendMode::SoftLight),
        (16, BlendMode::HardLight),
        (17, BlendMode::VividLight),
        (18, BlendMode::LinearLight),
        (19, BlendMode::PinLight),
        (20, BlendMode::HardMix),
        (21, BlendMode::Difference),
        (22, BlendMode::Exclusion),
        (23, BlendMode::Hue),
        (24, BlendMode::Saturation),
        (25, BlendMode::Color),
        (26, BlendMode::Luminosity),
        (28, BlendMode::Dissolve),
        (30, BlendMode::PassThrough),
        (36, BlendMode::Divide),
    ];

    let mut sql = format!(
        "{schema}
         INSERT INTO Canvas(CanvasWidth, CanvasHeight, CanvasRootFolder) VALUES (4, 4, 1);
         INSERT INTO Layer(MainId, LayerName, LayerFolder, LayerFirstChildIndex) VALUES (1, 'Root', 1, 100);",
        schema = base_schema_sql(),
    );
    for (i, &(code, _)) in cases.iter().enumerate() {
        let id = 100 + i as i64;
        let next = if i + 1 < cases.len() { id + 1 } else { 0 };
        use std::fmt::Write as _;
        let _ = write!(
            sql,
            "INSERT INTO Layer(MainId, LayerName, LayerFolder, LayerNextIndex, LayerComposite) VALUES ({id}, 'm{code}', 0, {next}, {code});"
        );
    }
    let doc = parse(&build_clip_envelope(&build_sqlite(&[&sql]), &[])).expect("parse blend modes");
    // Reversed from bottom-to-top
    for (layer, &(_, expected)) in doc.layers.iter().zip(cases.iter().rev()) {
        assert_eq!(layer.blend_mode, expected);
    }

    // Unsupported blend mode code must fail explicitly
    let bad_sql = format!(
        "{schema}
         INSERT INTO Canvas(CanvasWidth, CanvasHeight, CanvasRootFolder) VALUES (4, 4, 1);
         INSERT INTO Layer(MainId, LayerName, LayerFolder, LayerFirstChildIndex) VALUES (1, 'Root', 1, 2);
         INSERT INTO Layer(MainId, LayerName, LayerFolder, LayerComposite) VALUES (2, 'Bad', 0, 99);",
        schema = base_schema_sql(),
    );
    let err = parse(&build_clip_envelope(&build_sqlite(&[&bad_sql]), &[]))
        .err()
        .expect("unknown blend mode must error");
    assert!(err.contains("99"), "unexpected error: {err}");
}

#[test]
fn channel_order_rgb_alpha_8bit_16bit_opaque_and_draw_color() {
    // 1. 0x21 (BGRX + split straight alpha), 8-bit
    let attr = AttrCfg::standard(2, 2, 2, 0x21, 1);
    let mut raw = Vec::new();
    // Alpha plane (4 pixels)
    raw.extend_from_slice(&[255, 128, 0, 200]);
    // Image plane (BGRX x 4)
    raw.extend_from_slice(&[
        10, 20, 30, 0, // (0,0) -> RGBA (30, 20, 10, 255)
        40, 50, 60, 255, // (1,0) -> RGBA (60, 50, 40, 128)
        70, 80, 90, 0, // (0,1) -> RGBA (90, 80, 70, 0)
        255, 0, 128, 0, // (1,1) -> RGBA (128, 0, 255, 200)
    ]);
    let blk = build_block_data(
        &[TileBlock {
            idx: 0,
            tw: 2,
            th: 2,
            uncompressed_len: raw.len() as u32,
            payload: Some(encode_tile_payload(
                &raw,
                2,
                2,
                TileCompression::LenPrefixedZlibLe,
            )),
        }],
        true,
    );
    let doc = parse(&single_raster_clip(2, 2, &attr, &blk, "", "")).expect("parse 0x21 8-bit");
    let decoded = doc.layers[0].raster.decode().expect("decode 0x21 8-bit");
    assert_eq!(px_at(&decoded.rgba, 2, 0, 0), [30, 20, 10, 255]);
    assert_eq!(px_at(&decoded.rgba, 2, 1, 0), [60, 50, 40, 128]);
    assert_eq!(px_at(&decoded.rgba, 2, 0, 1), [90, 80, 70, 0]);
    assert_eq!(px_at(&decoded.rgba, 2, 1, 1), [128, 0, 255, 200]);

    // 2. 0x21 with DrawColorEnable (black -> main blue, white -> sub yellow)
    let mut raw_bw = vec![255, 255, 0, 0];
    raw_bw.extend_from_slice(&[
        0, 0, 0, 0, // black -> main_rgb
        255, 255, 255, 0, // white -> sub_rgb
        0, 0, 0, 0, 0, 0, 0, 0,
    ]);
    let blk_bw = build_block_data(
        &[TileBlock {
            idx: 0,
            tw: 2,
            th: 2,
            uncompressed_len: raw_bw.len() as u32,
            payload: Some(encode_tile_payload(
                &raw_bw,
                2,
                2,
                TileCompression::UncompressedRaw,
            )),
        }],
        false,
    );
    let dc_doc = parse(&single_raster_clip(
        2,
        2,
        &attr,
        &blk_bw,
        ", DrawColorEnable, DrawColorMainRed, DrawColorMainGreen, DrawColorMainBlue, DrawColorSubRed, DrawColorSubGreen, DrawColorSubBlue",
        ", 1, 168430090, 336860180, 4294967295, 4294967295, 4294967295, 0",
    ))
    .expect("parse 0x21 with draw color");
    let dc_dec = dc_doc.layers[0].raster.decode().expect("decode draw color");
    assert_eq!(px_at(&dc_dec.rgba, 2, 0, 0), [10, 20, 255, 255]);
    assert_eq!(px_at(&dc_dec.rgba, 2, 1, 0), [255, 255, 0, 255]);

    // 3. 0x21 16-bit LE
    let attr16 = AttrCfg::standard(1, 1, 2, 0x21, 2);
    let mut raw16 = Vec::new();
    // 4 alpha pixels x 2 bytes LE
    raw16.extend_from_slice(&0x8000u16.to_le_bytes());
    raw16.extend_from_slice(&[0u8; 6]);
    // 4 BGRX pixels x 8 bytes LE
    raw16.extend_from_slice(&0x1100u16.to_le_bytes()); // B = 0x11
    raw16.extend_from_slice(&0x2200u16.to_le_bytes()); // G = 0x22
    raw16.extend_from_slice(&0x3300u16.to_le_bytes()); // R = 0x33
    raw16.extend_from_slice(&0x0000u16.to_le_bytes());
    raw16.extend_from_slice(&[0u8; 24]);
    let blk16 = build_block_data(
        &[TileBlock {
            idx: 0,
            tw: 2,
            th: 2,
            uncompressed_len: raw16.len() as u32,
            payload: Some(encode_tile_payload(
                &raw16,
                2,
                2,
                TileCompression::LenPrefixedZlibLe,
            )),
        }],
        false,
    );
    let doc16 = parse(&single_raster_clip(1, 1, &attr16, &blk16, "", "")).expect("parse 16-bit");
    let dec16 = doc16.layers[0].raster.decode().expect("decode 16-bit");
    assert_eq!(dec16.rgba, [0x33, 0x22, 0x11, 0x80]);

    // 4. 0x20 opaque RGB without alpha plane
    let attr_opaque = AttrCfg::standard(1, 1, 1, 0x20, 1);
    let raw_opaque = vec![5, 15, 25, 0];
    let blk_opaque = build_block_data(
        &[TileBlock {
            idx: 0,
            tw: 1,
            th: 1,
            uncompressed_len: 4,
            payload: Some(raw_opaque),
        }],
        false,
    );
    let doc_op =
        parse(&single_raster_clip(1, 1, &attr_opaque, &blk_opaque, "", "")).expect("parse 0x20");
    let dec_op = doc_op.layers[0].raster.decode().expect("decode 0x20");
    assert_eq!(dec_op.rgba, [25, 15, 5, 255]);
}

#[test]
fn channel_order_gray_alpha_8bit_1bit_and_alpha_only_tinting() {
    // 1. 0x11 8-bit Gray + Alpha
    let attr_g = AttrCfg::standard(2, 1, 2, 0x11, 1);
    let raw_g = vec![
        255, 128, 0, 0, // alpha
        64, 200, 0, 0, // gray
    ];
    let blk_g = build_block_data(
        &[TileBlock {
            idx: 0,
            tw: 2,
            th: 2,
            uncompressed_len: raw_g.len() as u32,
            payload: Some(encode_tile_payload(
                &raw_g,
                2,
                2,
                TileCompression::LenPrefixedZlibLe,
            )),
        }],
        false,
    );
    let doc_g = parse(&single_raster_clip(2, 1, &attr_g, &blk_g, "", "")).expect("parse 0x11");
    let dec_g = doc_g.layers[0].raster.decode().expect("decode 0x11");
    assert_eq!(px_at(&dec_g.rgba, 2, 0, 0), [64, 64, 64, 255]);
    assert_eq!(px_at(&dec_g.rgba, 2, 1, 0), [200, 200, 200, 128]);

    // 2. 0x11 1-bit MSB-first packed (tile 8x1)
    let attr_1b = AttrCfg::one_bit(4, 1, 8, 0x11);
    // alpha plane: 8 bytes (row 0 = 0b1101_0000 -> x=0,1,3 opaque, x=2 transparent)
    // image plane: 8 bytes (row 0 = 0b0101_0000 -> x=0 black, x=1 white, x=3 white)
    let mut raw_1b = vec![0u8; 16];
    raw_1b[0] = 0b1101_0000;
    raw_1b[8] = 0b0101_0000;
    let blk_1b = build_block_data(
        &[TileBlock {
            idx: 0,
            tw: 8,
            th: 8,
            uncompressed_len: raw_1b.len() as u32,
            payload: Some(encode_tile_payload(
                &raw_1b,
                8,
                8,
                TileCompression::LenPrefixedZlibLe,
            )),
        }],
        false,
    );
    let doc_1b = parse(&single_raster_clip(4, 1, &attr_1b, &blk_1b, "", "")).expect("parse 1-bit");
    let dec_1b = doc_1b.layers[0].raster.decode().expect("decode 1-bit");
    assert_eq!(px_at(&dec_1b.rgba, 4, 0, 0), [0, 0, 0, 255]);
    assert_eq!(px_at(&dec_1b.rgba, 4, 1, 0), [255, 255, 255, 255]);
    assert_eq!(px_at(&dec_1b.rgba, 4, 2, 0), [0, 0, 0, 0]);
    assert_eq!(px_at(&dec_1b.rgba, 4, 3, 0), [255, 255, 255, 255]);

    // 3. 0x01 Alpha-only + DrawColorEnable (including signed negative 32-bit SQLite value -16777216 == 0xFF000000)
    let attr_a = AttrCfg::standard(2, 1, 2, 0x01, 1);
    let raw_a = vec![255, 100, 0, 0];
    let blk_a = build_block_data(
        &[TileBlock {
            idx: 0,
            tw: 2,
            th: 2,
            uncompressed_len: 4,
            payload: Some(raw_a),
        }],
        false,
    );
    let doc_a_plain =
        parse(&single_raster_clip(2, 1, &attr_a, &blk_a, "", "")).expect("parse 0x01");
    let dec_a_plain = doc_a_plain.layers[0].raster.decode().expect("decode 0x01");
    assert_eq!(px_at(&dec_a_plain.rgba, 2, 0, 0), [0, 0, 0, 255]);
    assert_eq!(px_at(&dec_a_plain.rgba, 2, 1, 0), [0, 0, 0, 100]);

    let doc_a_tint = parse(&single_raster_clip(
        2,
        1,
        &attr_a,
        &blk_a,
        ", DrawColorEnable, DrawColorMainRed, DrawColorMainGreen, DrawColorMainBlue",
        ", 1, -16777216, 128, 32",
    ))
    .expect("parse 0x01 tinted");
    let dec_a_tint = doc_a_tint.layers[0]
        .raster
        .decode()
        .expect("decode 0x01 tinted");
    assert_eq!(px_at(&dec_a_tint.rgba, 2, 0, 0), [255, 128, 32, 255]);
    assert_eq!(px_at(&dec_a_tint.rgba, 2, 1, 0), [255, 128, 32, 100]);
}

#[test]
fn channel_order_cmyk_and_mono_dual() {
    // 1. 0x41 CMYK + Alpha
    let attr_cmyk = AttrCfg::standard(2, 1, 2, 0x41, 1);
    let mut raw_cmyk = vec![255, 180, 0, 0]; // alpha
    // Pixel 0: C=0, M=255, Y=255, K=0 -> pure red (255, 0, 0)
    // Pixel 1: C=0, M=0, Y=0, K=255 -> black (0, 0, 0)
    raw_cmyk.extend_from_slice(&[0, 255, 255, 0, 0, 0, 0, 255, 0, 0, 0, 0, 0, 0, 0, 0]);
    let blk_cmyk = build_block_data(
        &[TileBlock {
            idx: 0,
            tw: 2,
            th: 2,
            uncompressed_len: raw_cmyk.len() as u32,
            payload: Some(encode_tile_payload(
                &raw_cmyk,
                2,
                2,
                TileCompression::LenPrefixedZlibLe,
            )),
        }],
        false,
    );
    let doc_cmyk =
        parse(&single_raster_clip(2, 1, &attr_cmyk, &blk_cmyk, "", "")).expect("parse 0x41");
    let dec_cmyk = doc_cmyk.layers[0].raster.decode().expect("decode 0x41");
    assert_eq!(px_at(&dec_cmyk.rgba, 2, 0, 0), [255, 0, 0, 255]);
    assert_eq!(px_at(&dec_cmyk.rgba, 2, 1, 0), [0, 0, 0, 180]);

    // 2. 0x100 2-channel monochrome (black, white) including black + white > 255
    let attr_mono = AttrCfg::standard(4, 1, 4, 0x100, 1);
    let mut raw_mono = vec![0u8; 4 * 4 * 2];
    raw_mono[0..2].copy_from_slice(&[255, 0]); // pure black
    raw_mono[2..4].copy_from_slice(&[0, 255]); // pure white
    raw_mono[4..6].copy_from_slice(&[200, 200]); // equal black+white > 255 -> mid gray 128, alpha 255
    raw_mono[6..8].copy_from_slice(&[0, 0]); // transparent
    let blk_mono = build_block_data(
        &[TileBlock {
            idx: 0,
            tw: 4,
            th: 4,
            uncompressed_len: raw_mono.len() as u32,
            payload: Some(encode_tile_payload(
                &raw_mono,
                4,
                4,
                TileCompression::LenPrefixedZlibLe,
            )),
        }],
        false,
    );
    let doc_mono =
        parse(&single_raster_clip(4, 1, &attr_mono, &blk_mono, "", "")).expect("parse 0x100");
    let dec_mono = doc_mono.layers[0].raster.decode().expect("decode 0x100");
    assert_eq!(px_at(&dec_mono.rgba, 4, 0, 0), [0, 0, 0, 255]);
    assert_eq!(px_at(&dec_mono.rgba, 4, 1, 0), [255, 255, 255, 255]);
    assert_eq!(px_at(&dec_mono.rgba, 4, 2, 0), [128, 128, 128, 255]);
    assert_eq!(px_at(&dec_mono.rgba, 4, 3, 0), [0, 0, 0, 0]);
}

#[test]
fn tile_compression_modes_and_webp() {
    let attr = AttrCfg::standard(2, 2, 2, 0x21, 1);
    let raw_planes: Vec<u8> = vec![
        255, 200, 100, 50, // alpha
        10, 20, 30, 0, // (0,0) RGBA = 30,20,10,255
        40, 50, 60, 0, // (1,0) RGBA = 60,50,40,200
        70, 80, 90, 0, // (0,1) RGBA = 90,80,70,100
        100, 110, 120, 0, // (1,1) RGBA = 120,110,100,50
    ];
    let expected = [
        30, 20, 10, 255, 60, 50, 40, 200, 90, 80, 70, 100, 120, 110, 100, 50,
    ];

    for mode in [
        TileCompression::LenPrefixedZlibLe,
        TileCompression::LenPrefixedZlibBe,
        TileCompression::LenPrefixedDeflateLe,
        TileCompression::UnprefixedZlib,
        TileCompression::UnprefixedDeflate,
        TileCompression::UncompressedRaw,
    ] {
        let blk = build_block_data(
            &[TileBlock {
                idx: 0,
                tw: 2,
                th: 2,
                uncompressed_len: raw_planes.len() as u32,
                payload: Some(encode_tile_payload(&raw_planes, 2, 2, mode)),
            }],
            false,
        );
        let doc = parse(&single_raster_clip(2, 2, &attr, &blk, "", "")).expect("parse tile");
        let dec = doc.layers[0].raster.decode().expect("decode tile");
        assert_eq!(dec.rgba, expected);
    }

    // Lossless WebP (both raw and 4-byte LE length-prefixed)
    for mode in [
        TileCompression::WebpRgba,
        TileCompression::LenPrefixedWebpRgba,
    ] {
        let blk = build_block_data(
            &[TileBlock {
                idx: 0,
                tw: 2,
                th: 2,
                uncompressed_len: raw_planes.len() as u32,
                payload: Some(encode_tile_payload(&expected, 2, 2, mode)),
            }],
            false,
        );
        let doc = parse(&single_raster_clip(2, 2, &attr, &blk, "", "")).expect("parse webp");
        let dec = doc.layers[0].raster.decode().expect("decode webp");
        assert_eq!(dec.rgba, expected);
    }

    // WebP tile with DrawColorEnable (black -> main_rgb, white -> sub_rgb)
    let bw_rgba = [0, 0, 0, 255, 255, 255, 255, 180, 0, 0, 0, 0, 0, 0, 0, 0];
    let blk_dc = build_block_data(
        &[TileBlock {
            idx: 0,
            tw: 2,
            th: 2,
            uncompressed_len: raw_planes.len() as u32,
            payload: Some(encode_tile_payload(
                &bw_rgba,
                2,
                2,
                TileCompression::WebpRgba,
            )),
        }],
        false,
    );
    let doc_dc = parse(&single_raster_clip(
        2,
        2,
        &attr,
        &blk_dc,
        ", DrawColorEnable, DrawColorMainRed, DrawColorMainGreen, DrawColorMainBlue, DrawColorSubRed, DrawColorSubGreen, DrawColorSubBlue",
        ", 1, 10, 20, 240, 250, 240, 10",
    ))
    .expect("parse webp draw_color");
    let dec_dc = doc_dc.layers[0]
        .raster
        .decode()
        .expect("decode webp draw_color");
    assert_eq!(px_at(&dec_dc.rgba, 2, 0, 0), [10, 20, 240, 255]);
    assert_eq!(px_at(&dec_dc.rgba, 2, 1, 0), [250, 240, 10, 180]);
}

#[test]
fn init_color_32bit_unallocated_tiles_and_offset_bounds() {
    // 4x2 canvas; 2x2 offscreen placed at (2, 0) with 2x1 tiles (tile size 2x2, 1 tile has_data=0)
    // CSP 5.2.2 stores InitColor as 32-bit high-byte-aligned values:
    // alpha = 0x8000_0000 (128), BGRX = [0x4000_0000 (64), 0x8080_8080 (128), 0xFF00_0000 (255), 0]
    let mut attr = AttrCfg::standard(2, 2, 2, 0x21, 1);
    attr.init_do_init = true;
    attr.init_alpha = 0x8000_0000;
    attr.init_image_values = vec![0x4000_0000, 0x8080_8080, 0xFF00_0000, 0];

    let blk = build_block_data(
        &[TileBlock {
            idx: 0,
            tw: 2,
            th: 2,
            uncompressed_len: 20,
            payload: None, // has_data == 0 -> must stay filled from InitColor!
        }],
        true,
    );
    let doc = parse(&single_raster_clip(
        4,
        2,
        &attr,
        &blk,
        ", LayerOffsetX, LayerOffsetY",
        ", 2, 0",
    ))
    .expect("parse init_color");
    let dec = doc.layers[0].raster.decode().expect("decode init_color");

    // Outside offscreen [0..2, 0..2] must stay transparent!
    assert_eq!(px_at(&dec.rgba, 4, 0, 0), [0, 0, 0, 0]);
    assert_eq!(px_at(&dec.rgba, 4, 1, 1), [0, 0, 0, 0]);
    // Inside offscreen [2..4, 0..2] must be filled with InitColor RGBA (255, 128, 64, 128)
    assert_eq!(px_at(&dec.rgba, 4, 2, 0), [255, 128, 64, 128]);
    assert_eq!(px_at(&dec.rgba, 4, 3, 1), [255, 128, 64, 128]);

    // A 0x0 offscreen with InitColor enabled must remain completely transparent
    let mut zero_attr = attr.clone();
    zero_attr.width = 0;
    zero_attr.height = 0;
    zero_attr.grid_w = 0;
    zero_attr.grid_h = 0;
    let zero_doc =
        parse(&single_raster_clip(2, 2, &zero_attr, &[], "", "")).expect("parse 0x0 offscreen");
    let zero_dec = zero_doc.layers[0]
        .raster
        .decode()
        .expect("decode 0x0 offscreen");
    assert!(zero_dec.rgba.iter().all(|&b| b == 0));
}

#[test]
fn layer_masks_offsets_init_color_and_masking_enable_bit() {
    // 4x2 canvas.
    // Layer image: 4x2 solid RGBA(100, 150, 200, 255) at LayerOffset=(1,0), RenderOffscrOffset=(-1,0) -> effective (0,0).
    // Mask: 2x2 offscreen at MaskOffset=(1,0), MaskOffscrOffset=(0,0) -> effective (1+1+0 = 2, 0).
    // Mask InitColor: do_init=true, alpha=0x4000_0000 (64) -> pixels outside [2..4] get alpha 64!
    // Mask tile [2..4, 0..2]: (2,0)=255, (3,0)=0, (2,1)=128, (3,1)=255.
    let img_attr = AttrCfg::standard(4, 2, 4, 0x21, 1);
    let mut img_raw = vec![255u8; 16]; // 4x4 alpha
    for _ in 0..16 {
        img_raw.extend_from_slice(&[200, 150, 100, 0]); // BGRX
    }
    let img_blk = build_block_data(
        &[TileBlock {
            idx: 0,
            tw: 4,
            th: 4,
            uncompressed_len: img_raw.len() as u32,
            payload: Some(encode_tile_payload(
                &img_raw,
                4,
                4,
                TileCompression::LenPrefixedZlibLe,
            )),
        }],
        false,
    );

    let mut mask_attr = AttrCfg::standard(2, 2, 2, 0x01, 1);
    mask_attr.init_do_init = true;
    mask_attr.init_alpha = 0x4000_0000; // 64
    let mask_raw = vec![255, 0, 128, 255];
    let mask_blk = build_block_data(
        &[TileBlock {
            idx: 0,
            tw: 2,
            th: 2,
            uncompressed_len: 4,
            payload: Some(encode_tile_payload(
                &mask_raw,
                2,
                2,
                TileCompression::LenPrefixedZlibLe,
            )),
        }],
        false,
    );

    let img_attr_bytes = build_attribute(&img_attr);
    let mask_attr_bytes = build_attribute(&mask_attr);
    let sql = format!(
        "{schema}
         INSERT INTO Canvas(CanvasWidth, CanvasHeight, CanvasRootFolder) VALUES (4, 2, 1);
         INSERT INTO Layer(MainId, LayerName, LayerFolder, LayerFirstChildIndex) VALUES (1, 'Root', 1, 2);
         INSERT INTO Layer(
             MainId, LayerName, LayerFolder, LayerNextIndex, LayerMasking,
             LayerOffsetX, LayerOffsetY, LayerRenderOffscrOffsetX, LayerRenderOffscrOffsetY,
             LayerMaskOffsetX, LayerMaskOffsetY, LayerMaskOffscrOffsetX, LayerMaskOffscrOffsetY,
             LayerRenderMipmap, LayerLayerMaskMipmap
         ) VALUES (2, 'Masked', 0, 3, 3, 1, 0, -1, 0, 1, 0, 0, 0, 10, 11);
         INSERT INTO Layer(
             MainId, LayerName, LayerFolder, LayerNextIndex, LayerMasking,
             LayerRenderMipmap, LayerLayerMaskMipmap
         ) VALUES (3, 'MaskDisabled', 0, 0, 2, 10, 11);
         INSERT INTO Mipmap(MainId, BaseMipmapInfo) VALUES (10, 20), (11, 21);
         INSERT INTO MipmapInfo(MainId, ThisScale, Offscreen, NextIndex) VALUES (20, 1.0, 30, 0), (21, 1.0, 31, 0);
         INSERT INTO Offscreen(MainId, Attribute, BlockData) VALUES
             (30, {img_attr_hex}, {img_id_hex}),
             (31, {mask_attr_hex}, {mask_id_hex});",
        schema = base_schema_sql(),
        img_attr_hex = sql_hex(&img_attr_bytes),
        img_id_hex = sql_hex(b"img0"),
        mask_attr_hex = sql_hex(&mask_attr_bytes),
        mask_id_hex = sql_hex(b"msk0"),
    );
    let bytes = build_clip_envelope(
        &build_sqlite(&[&sql]),
        &[(b"img0", &img_blk), (b"msk0", &mask_blk)],
    );
    let doc = parse(&bytes).expect("parse masked doc");
    // Top is MaskDisabled (id 3), bottom is Masked (id 2)
    let unmasked = doc.layers[0].raster.decode().expect("decode disabled mask");
    assert_eq!(px_at(&unmasked.rgba, 4, 3, 0), [100, 150, 200, 255]);

    let masked = doc.layers[1].raster.decode().expect("decode enabled mask");
    // Outside mask offscreen [0..2]: mask InitColor = 64
    assert_eq!(px_at(&masked.rgba, 4, 0, 0), [100, 150, 200, 64]);
    assert_eq!(px_at(&masked.rgba, 4, 1, 1), [100, 150, 200, 64]);
    // Inside mask offscreen [2..4, 0..2]
    assert_eq!(px_at(&masked.rgba, 4, 2, 0), [100, 150, 200, 255]);
    assert_eq!(px_at(&masked.rgba, 4, 3, 0), [100, 150, 200, 0]);
    assert_eq!(px_at(&masked.rgba, 4, 2, 1), [100, 150, 200, 128]);
    assert_eq!(px_at(&masked.rgba, 4, 3, 1), [100, 150, 200, 255]);
}

#[test]
fn solid_fill_monochrome_fill_info_and_masked_fill() {
    let fill_blob = build_monochrome_fill_info(240, 220, 180);
    let mask_attr = AttrCfg::standard(2, 1, 2, 0x01, 1);
    let mask_blk = build_block_data(
        &[TileBlock {
            idx: 0,
            tw: 2,
            th: 2,
            uncompressed_len: 4,
            payload: Some(vec![255, 64, 0, 0]),
        }],
        false,
    );
    let mask_attr_bytes = build_attribute(&mask_attr);
    let sql = format!(
        "{schema}
         INSERT INTO Canvas(CanvasWidth, CanvasHeight, CanvasRootFolder) VALUES (2, 1, 1);
         INSERT INTO Layer(MainId, LayerName, LayerFolder, LayerFirstChildIndex) VALUES (1, 'Root', 1, 2);
         INSERT INTO Layer(MainId, LayerName, LayerFolder, LayerNextIndex, MonochromeFillInfo)
             VALUES (2, 'Paper', 0, 3, {fill_hex});
         INSERT INTO Layer(MainId, LayerName, LayerFolder, LayerNextIndex, LayerMasking, LayerLayerMaskMipmap, MonochromeFillInfo)
             VALUES (3, 'MaskedFill', 0, 0, 1, 11, {fill_hex});
         INSERT INTO Mipmap(MainId, BaseMipmapInfo) VALUES (11, 21);
         INSERT INTO MipmapInfo(MainId, ThisScale, Offscreen, NextIndex) VALUES (21, 1.0, 31, 0);
         INSERT INTO Offscreen(MainId, Attribute, BlockData) VALUES (31, {mask_attr_hex}, {mask_id_hex});",
        schema = base_schema_sql(),
        fill_hex = sql_hex(&fill_blob),
        mask_attr_hex = sql_hex(&mask_attr_bytes),
        mask_id_hex = sql_hex(b"fm0"),
    );
    let doc = parse(&build_clip_envelope(
        &build_sqlite(&[&sql]),
        &[(b"fm0", &mask_blk)],
    ))
    .expect("parse solid fill");

    let masked_fill = doc.layers[0].raster.decode().expect("decode masked fill");
    assert_eq!(px_at(&masked_fill.rgba, 2, 0, 0), [240, 220, 180, 255]);
    assert_eq!(px_at(&masked_fill.rgba, 2, 1, 0), [240, 220, 180, 64]);

    let paper = doc.layers[1].raster.decode().expect("decode paper");
    assert_eq!(px_at(&paper.rgba, 2, 0, 0), [240, 220, 180, 255]);
    assert_eq!(px_at(&paper.rgba, 2, 1, 0), [240, 220, 180, 255]);
}

#[test]
fn mipmap_storable_fallback_and_external_chunk_before_head() {
    // 1. MipmapStorable table (no MipmapInfo table), plus dangling scale=1.0 entry falling back to valid entry
    let attr = AttrCfg::standard(1, 1, 1, 0x21, 1);
    let attr_bytes = build_attribute(&attr);
    let raw = vec![255, 11, 22, 33, 0]; // alpha=255, BGRX=(11,22,33,0) -> RGBA=(33,22,11,255)
    let blk = build_block_data(
        &[TileBlock {
            idx: 0,
            tw: 1,
            th: 1,
            uncompressed_len: 5,
            payload: Some(raw),
        }],
        false,
    );

    // Place CHNKExta BEFORE CHNKHead so scan_envelope misses it, and ExternalChunk table supplies its exact offset!
    let pre_exta_offset: u64 = 24;
    let pre_exta = build_exta_chunk(b"prehead0", &blk);
    let head_offset = pre_exta_offset + pre_exta.len() as u64;

    let sql = format!(
        "CREATE TABLE Canvas(CanvasWidth REAL, CanvasHeight REAL, CanvasRootFolder INTEGER);
         CREATE TABLE Layer(MainId INTEGER, LayerName TEXT, LayerFolder INTEGER, LayerFirstChildIndex INTEGER, LayerRenderMipmap INTEGER);
         CREATE TABLE Mipmap(MainId INTEGER, BaseMipmapInfo INTEGER);
         CREATE TABLE MipmapStorable(MainId INTEGER, ThisScale REAL, Offscreen INTEGER, NextIndex INTEGER);
         CREATE TABLE Offscreen(MainId INTEGER, Attribute BLOB, BlockData BLOB);
         CREATE TABLE ExternalChunk(ExternalID BLOB, Offset INTEGER);
         INSERT INTO Canvas VALUES (1, 1, 1);
         INSERT INTO Layer(MainId, LayerName, LayerFolder, LayerFirstChildIndex) VALUES (1, 'Root', 1, 2);
         INSERT INTO Layer(MainId, LayerName, LayerFolder, LayerRenderMipmap) VALUES (2, 'Storable', 0, 10);
         INSERT INTO Mipmap VALUES (10, 20);
         INSERT INTO MipmapStorable VALUES (20, 1.0, 999, 21), (21, 0.5, 30, 0);
         INSERT INTO Offscreen VALUES (30, {attr_hex}, {id_hex});
         INSERT INTO ExternalChunk VALUES ({id_hex}, {pre_exta_offset});",
        attr_hex = sql_hex(&attr_bytes),
        id_hex = sql_hex(b"prehead0\0\0"),
    );
    let sqlite = build_sqlite(&[&sql]);
    let sqli_offset = head_offset + 16 + 40;
    let total_size = sqli_offset + 16 + sqlite.len() as u64 + 24;
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"CSFCHUNK");
    bytes.extend_from_slice(&total_size.to_be_bytes());
    bytes.extend_from_slice(&head_offset.to_be_bytes());
    bytes.extend_from_slice(&pre_exta);
    bytes.extend_from_slice(b"CHNKHead");
    bytes.extend_from_slice(&40u64.to_be_bytes());
    bytes.extend_from_slice(&0x0100u64.to_be_bytes());
    bytes.extend_from_slice(&sqli_offset.to_be_bytes());
    bytes.extend_from_slice(&16u64.to_be_bytes());
    bytes.extend_from_slice(&[0u8; 16]);
    bytes.extend_from_slice(b"CHNKSQLi");
    bytes.extend_from_slice(&(sqlite.len() as u64).to_be_bytes());
    bytes.extend_from_slice(&sqlite);
    bytes.extend_from_slice(b"CHNKFoot");
    bytes.extend_from_slice(&8u64.to_be_bytes());
    bytes.extend_from_slice(&0u64.to_be_bytes());

    let doc = parse(&bytes).expect("parse MipmapStorable + ExternalChunk");
    let dec = doc.layers[0].raster.decode().expect("decode Storable");
    assert_eq!(dec.rgba, [33, 22, 11, 255]);
}

#[test]
fn negative_layer_offsets_and_multi_tile_grid_clipped_to_canvas() {
    // 3x2 canvas; 4x4 offscreen (2x2 tiles of 2x2) shifted by (-1, -1)
    let attr = AttrCfg::standard(4, 4, 2, 0x21, 1);
    let make_tile = |idx: u32, r: u8, g: u8, b: u8| {
        let mut raw = vec![255u8; 4];
        for _ in 0..4 {
            raw.extend_from_slice(&[b, g, r, 0]);
        }
        TileBlock {
            idx,
            tw: 2,
            th: 2,
            uncompressed_len: raw.len() as u32,
            payload: Some(encode_tile_payload(
                &raw,
                2,
                2,
                TileCompression::LenPrefixedZlibLe,
            )),
        }
    };
    let blk = build_block_data(
        &[
            make_tile(0, 10, 0, 0), // offscreen [0..2, 0..2] -> canvas [-1..1, -1..1] -> (0,0)
            make_tile(1, 0, 20, 0), // offscreen [2..4, 0..2] -> canvas [1..3, -1..1] -> (1,0), (2,0)
            make_tile(2, 0, 0, 30), // offscreen [0..2, 2..4] -> canvas [-1..1, 1..3] -> (0,1)
            make_tile(3, 40, 50, 60), // offscreen [2..4, 2..4] -> canvas [1..3, 1..3] -> (1,1), (2,1)
        ],
        true,
    );
    let doc = parse(&single_raster_clip(
        3,
        2,
        &attr,
        &blk,
        ", LayerOffsetX, LayerOffsetY",
        ", -1, -1",
    ))
    .expect("parse negative offset");
    let dec = doc.layers[0]
        .raster
        .decode()
        .expect("decode negative offset");
    assert_eq!((dec.width, dec.height, dec.x, dec.y), (3, 2, 0, 0));
    assert_eq!(px_at(&dec.rgba, 3, 0, 0), [10, 0, 0, 255]);
    assert_eq!(px_at(&dec.rgba, 3, 1, 0), [0, 20, 0, 255]);
    assert_eq!(px_at(&dec.rgba, 3, 2, 0), [0, 20, 0, 255]);
    assert_eq!(px_at(&dec.rgba, 3, 0, 1), [0, 0, 30, 255]);
    assert_eq!(px_at(&dec.rgba, 3, 1, 1), [40, 50, 60, 255]);
    assert_eq!(px_at(&dec.rgba, 3, 2, 1), [40, 50, 60, 255]);
}

#[test]
fn real_csp_522_attribute_layout_and_early_block_status() {
    // Exact 152-byte Attribute header structure verified from Clip Studio Paint 5.2.2
    // (header=16, param=94 with 18 u32s, init_color=42, block_size=70; 626x600, 3x3 tiles of 256x256, 0x21)
    let mut attr_blob = Vec::new();
    attr_blob.extend_from_slice(&16u32.to_be_bytes());
    attr_blob.extend_from_slice(&94u32.to_be_bytes());
    attr_blob.extend_from_slice(&42u32.to_be_bytes());
    attr_blob.extend_from_slice(&70u32.to_be_bytes());
    push_utf16be_tag(&mut attr_blob, "Parameter");
    for v in [
        626u32, 600, 3, 3, 0x21, 1, 4, 5, 65536, 4, 1024, 1, 256, 65536, 256, 256, 8, 8,
    ] {
        attr_blob.extend_from_slice(&v.to_be_bytes());
    }
    push_utf16be_tag(&mut attr_blob, "InitColor");
    for v in [20u32, 0, 0, 0, 4] {
        attr_blob.extend_from_slice(&v.to_be_bytes());
    }
    assert_eq!(attr_blob.len(), 152);

    // Only emit tile 0 (with 1 painted pixel at (0,0)), followed immediately by BlockStatus
    // before the remaining 8 tiles of the 3x3 grid!
    let mut tile0 = vec![0u8; 65536 * 5];
    tile0[0] = 222; // alpha at (0,0)
    tile0[65536] = 10; // B
    tile0[65536 + 1] = 20; // G
    tile0[65536 + 2] = 30; // R
    let blk = build_block_data(
        &[TileBlock {
            idx: 0,
            tw: 256,
            th: 256,
            uncompressed_len: tile0.len() as u32,
            payload: Some(encode_tile_payload(
                &tile0,
                256,
                256,
                TileCompression::LenPrefixedZlibLe,
            )),
        }],
        true,
    );

    let sql = format!(
        "{schema}
         INSERT INTO Canvas(CanvasWidth, CanvasHeight, CanvasRootFolder) VALUES (4, 4, 1);
         INSERT INTO Layer(MainId, LayerName, LayerFolder, LayerFirstChildIndex) VALUES (1, 'Root', 1, 2);
         INSERT INTO Layer(MainId, LayerName, LayerFolder, LayerRenderMipmap) VALUES (2, 'CSP522', 0, 10);
         INSERT INTO Mipmap(MainId, BaseMipmapInfo) VALUES (10, 20);
         INSERT INTO MipmapInfo(MainId, ThisScale, Offscreen, NextIndex) VALUES (20, 1.0, 30, 0);
         INSERT INTO Offscreen(MainId, Attribute, BlockData) VALUES (30, {attr_hex}, {id_hex});",
        schema = base_schema_sql(),
        attr_hex = sql_hex(&attr_blob),
        id_hex = sql_hex(b"csp522"),
    );
    let doc = parse(&build_clip_envelope(
        &build_sqlite(&[&sql]),
        &[(b"csp522", &blk)],
    ))
    .expect("parse CSP 5.2.2 layout");
    let dec = doc.layers[0]
        .raster
        .decode()
        .expect("decode CSP 5.2.2 layout");
    assert_eq!(px_at(&dec.rgba, 4, 0, 0), [30, 20, 10, 222]);
    assert_eq!(px_at(&dec.rgba, 4, 1, 0), [0, 0, 0, 0]);
}

#[test]
fn malformed_inputs_and_cycles_handled_safely() {
    assert!(parse(b"short").is_err());
    assert!(parse(b"NOTCLIP!000000000000000000000000").is_err());

    // Zero canvas dimensions rejected
    let zero_sql = format!(
        "{schema} INSERT INTO Canvas(CanvasWidth, CanvasHeight) VALUES (0, 10);",
        schema = base_schema_sql()
    );
    assert!(parse(&build_clip_envelope(&build_sqlite(&[&zero_sql]), &[])).is_err());

    // Truncated CHNKExta (payload_len < 16) rejected
    let sqlite = build_sqlite(&[&format!(
        "{schema} INSERT INTO Canvas(CanvasWidth, CanvasHeight) VALUES (2, 2);",
        schema = base_schema_sql()
    )]);
    let mut bad_exta = Vec::new();
    bad_exta.extend_from_slice(b"CSFCHUNK");
    bad_exta.extend_from_slice(&0u64.to_be_bytes());
    bad_exta.extend_from_slice(&24u64.to_be_bytes());
    bad_exta.extend_from_slice(b"CHNKHead");
    bad_exta.extend_from_slice(&40u64.to_be_bytes());
    bad_exta.extend_from_slice(&0x0100u64.to_be_bytes());
    bad_exta.extend_from_slice(&0u64.to_be_bytes());
    bad_exta.extend_from_slice(&16u64.to_be_bytes());
    bad_exta.extend_from_slice(&[0u8; 16]);
    bad_exta.extend_from_slice(b"CHNKExta");
    bad_exta.extend_from_slice(&4u64.to_be_bytes()); // truncated!
    bad_exta.extend_from_slice(&[0, 0, 0, 1]);
    bad_exta.extend_from_slice(b"CHNKSQLi");
    bad_exta.extend_from_slice(&(sqlite.len() as u64).to_be_bytes());
    bad_exta.extend_from_slice(&sqlite);
    assert!(parse(&bad_exta).is_err());

    // Excessive tile grid rejected in decode()
    let mut huge_grid = AttrCfg::standard(4, 4, 4, 0x21, 1);
    huge_grid.grid_w = 50_000;
    huge_grid.grid_h = 50_000;
    let doc_huge = parse(&single_raster_clip(4, 4, &huge_grid, &[], "", ""))
        .expect("parse envelope with bad grid");
    assert!(doc_huge.layers[0].raster.decode().is_err());

    // Cyclic LayerNextIndex must terminate without hanging
    let cycle_sql = format!(
        "{schema}
         INSERT INTO Canvas(CanvasWidth, CanvasHeight, CanvasRootFolder) VALUES (4, 4, 1);
         INSERT INTO Layer(MainId, LayerName, LayerFolder, LayerFirstChildIndex) VALUES (1, 'Root', 1, 2);
         INSERT INTO Layer(MainId, LayerName, LayerFolder, LayerNextIndex) VALUES (2, 'A', 0, 3);
         INSERT INTO Layer(MainId, LayerName, LayerFolder, LayerNextIndex) VALUES (3, 'B', 0, 2);",
        schema = base_schema_sql(),
    );
    let cyc_doc = parse(&build_clip_envelope(&build_sqlite(&[&cycle_sql]), &[]))
        .expect("cyclic list must not hang");
    assert_eq!(cyc_doc.layers.len(), 2);
}
