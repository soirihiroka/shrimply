use std::io::Cursor;

use ika_compositing::layers::{LayerPixels, validate_canvas};
use shrimply_asset::ReadSeek;
use shrimply_layered_image_common::color::{
    ColorMap, ColorModel, color_transform, convert_rgba_owned,
};
use shrimply_layered_image_common::pixels::{empty_pixels, pack_canvas_rgba_owned};
pub use shrimply_layered_image_common::{BlendMode, Group, Node};

pub type Document = shrimply_layered_image_common::Document<Raster>;
pub type Layer = shrimply_layered_image_common::Layer<Raster>;

pub struct Raster {
    inner: libclipstudio::Raster,
    canvas_w: u32,
    canvas_h: u32,
    color_map: Option<ColorMap>,
}

impl Raster {
    pub fn decode(&self) -> Result<LayerPixels, String> {
        let mut decoded = self.inner.decode()?;
        if decoded.width == 0 || decoded.height == 0 || decoded.rgba.is_empty() {
            return Ok(empty_pixels());
        }
        if let Some(color_map) = &self.color_map {
            decoded.rgba = convert_rgba_owned(color_map, decoded.rgba)?;
        }
        pack_canvas_rgba_owned(
            self.canvas_w,
            self.canvas_h,
            decoded.x,
            decoded.y,
            decoded.width,
            decoded.height,
            decoded.rgba,
        )
    }
}

pub fn parse(bytes: &[u8]) -> Result<Document, String> {
    parse_reader(Box::new(Cursor::new(bytes.to_owned())))
}

pub fn parse_reader(reader: Box<dyn ReadSeek>) -> Result<Document, String> {
    let doc = libclipstudio::parse_reader(reader)?;
    validate_canvas(doc.width, doc.height)?;

    let color_map = doc.icc_profile.as_deref().and_then(|icc| {
        color_transform(ColorModel::Rgb, Some(icc), None, true)
            .ok()
            .filter(|map| !matches!(map, ColorMap::SrgbDirect))
    });

    let groups = doc
        .groups
        .into_iter()
        .map(|g| {
            Ok(Group {
                blend_mode: map_blend_mode(g.blend_mode)?,
                clipped: g.clipped,
                name: g.name,
                parent: g.parent,
                visible: g.visible,
                opacity: g.opacity,
            })
        })
        .collect::<Result<_, String>>()?;

    let mut layers = Vec::with_capacity(doc.layers.len());
    for layer in doc.layers {
        layers.push(Layer {
            name: layer.name,
            parent: layer.parent,
            raster: Raster {
                inner: layer.raster,
                canvas_w: doc.width,
                canvas_h: doc.height,
                color_map: color_map.clone(),
            },
            visible: layer.visible,
            opacity: layer.opacity,
            blend_mode: map_blend_mode(layer.blend_mode)?,
            clipped: layer.clipped,
        });
    }

    let nodes = doc
        .nodes
        .into_iter()
        .map(|n| match n {
            libclipstudio::Node::Layer(i) => Node::Layer(i),
            libclipstudio::Node::Group(id) => Node::Group(id),
        })
        .collect();

    Ok(Document {
        width: doc.width,
        height: doc.height,
        layers,
        groups,
        nodes,
        animation: None,
        retained_bytes: 0,
    })
}

fn map_blend_mode(mode: libclipstudio::BlendMode) -> Result<BlendMode, String> {
    use libclipstudio::BlendMode as Src;
    Ok(match mode {
        Src::PassThrough => BlendMode::PassThrough,
        Src::Normal => BlendMode::Normal,
        Src::Dissolve => BlendMode::Dissolve,
        Src::Darken => BlendMode::Darken,
        Src::Multiply => BlendMode::Multiply,
        Src::ColorBurn => BlendMode::ColorBurn,
        Src::LinearBurn => BlendMode::LinearBurn,
        Src::DarkerColor => BlendMode::DarkerColor,
        Src::Lighten => BlendMode::Lighten,
        Src::Screen => BlendMode::Screen,
        Src::ColorDodge => BlendMode::ColorDodge,
        Src::GlowDodge => {
            return Err("unsupported Clip Studio Paint blend mode Glow Dodge (10)".into());
        }
        Src::Add => BlendMode::Add,
        Src::AddGlow => {
            return Err("unsupported Clip Studio Paint blend mode Add (Glow) (12)".into());
        }
        Src::LighterColor => BlendMode::LighterColor,
        Src::Overlay => BlendMode::Overlay,
        Src::SoftLight => BlendMode::SoftLight,
        Src::HardLight => BlendMode::HardLight,
        Src::VividLight => BlendMode::VividLight,
        Src::LinearLight => BlendMode::LinearLight,
        Src::PinLight => BlendMode::PinLight,
        Src::HardMix => BlendMode::HardMix,
        Src::Difference => BlendMode::Difference,
        Src::Exclusion => BlendMode::Exclusion,
        Src::Subtract => BlendMode::Subtract,
        Src::Divide => BlendMode::Divide,
        Src::Hue => BlendMode::Hue,
        Src::Saturation => BlendMode::Saturation,
        Src::Color => BlendMode::Color,
        Src::Luminosity => BlendMode::Luminosity,
    })
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::sync::Arc;

    use flate2::Compression;
    use flate2::write::ZlibEncoder;
    use ika_compositing::layers::LayerLayout;
    use moxcms::ColorProfile;
    use turso_core::{
        Buffer, CheckpointMode, Completion, Database, IO, MemoryIO, OpenFlags, OpenOptions,
        SqliteDialect, TempStore,
    };

    use super::{BlendMode, Node, parse};

    #[derive(Default)]
    struct TestIo(MemoryIO);

    impl turso_core::io::Clock for TestIo {
        fn current_time_monotonic(&self) -> turso_core::io::clock::MonotonicInstant {
            turso_core::io::clock::MonotonicInstant::from_nanos(0)
        }

        fn current_time_wall_clock(&self) -> turso_core::io::clock::WallClockInstant {
            turso_core::io::clock::WallClockInstant { secs: 0, micros: 0 }
        }
    }

    impl IO for TestIo {
        fn open_file(
            &self,
            path: &str,
            flags: OpenFlags,
            direct: bool,
        ) -> turso_core::Result<Arc<dyn turso_core::File>> {
            self.0.open_file(path, flags, direct)
        }

        fn remove_file(&self, path: &str) -> turso_core::Result<()> {
            self.0.remove_file(path)
        }

        fn file_id(&self, path: &str) -> turso_core::Result<turso_core::io::FileId> {
            self.0.file_id(path)
        }
    }

    fn build_sqlite(sql: &str) -> Vec<u8> {
        let io: Arc<dyn IO> = Arc::new(TestIo::default());
        static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let path = format!(
            "test-clip-adapter-{}.sqlite",
            NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        );
        let db = Database::open(
            Arc::clone(&io),
            &path,
            OpenOptions::new(Arc::new(SqliteDialect)),
        )
        .expect("open db");
        let conn = db.connect().expect("connect");
        conn.set_temp_store(TempStore::Memory);
        conn.execute(sql).expect("execute sql");
        conn.checkpoint(CheckpointMode::Truncate {
            upper_bound_inclusive: None,
        })
        .expect("checkpoint");
        conn.close().expect("close");
        drop(conn);
        drop(db);

        let file = io.open_file(&path, OpenFlags::None, false).expect("open");
        let size = file.size().expect("size") as usize;
        let buf = Arc::new(Buffer::new(vec![0u8; size]));
        let out_buf = Arc::clone(&buf);
        let c = file
            .pread(0, Completion::new_read(buf, |_| None))
            .expect("pread");
        io.wait_for_completion(c).expect("wait");
        out_buf.as_slice().to_vec()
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

    fn push_tag(out: &mut Vec<u8>, tag: &str) {
        let units: Vec<u16> = tag.encode_utf16().collect();
        out.extend_from_slice(&(units.len() as u32).to_be_bytes());
        for u in units {
            out.extend_from_slice(&u.to_be_bytes());
        }
    }

    fn build_rgba_attr(w: u32, h: u32, tile: u32) -> Vec<u8> {
        let mut param = Vec::new();
        push_tag(&mut param, "Parameter");
        let gw = w.div_ceil(tile);
        let gh = h.div_ceil(tile);
        let a_blk = tile * tile;
        for v in [
            w,
            h,
            gw,
            gh,
            0x21,
            1,
            4,
            5,
            a_blk,
            4,
            tile * 4,
            1,
            tile,
            a_blk,
            tile,
            tile,
            tile.trailing_zeros(),
            tile.trailing_zeros(),
        ] {
            param.extend_from_slice(&v.to_be_bytes());
        }
        let mut init = Vec::new();
        push_tag(&mut init, "InitColor");
        for v in [20u32, 0, 0, 0, 4] {
            init.extend_from_slice(&v.to_be_bytes());
        }
        let mut out = Vec::new();
        out.extend_from_slice(&16u32.to_be_bytes());
        out.extend_from_slice(&(param.len() as u32).to_be_bytes());
        out.extend_from_slice(&(init.len() as u32).to_be_bytes());
        out.extend_from_slice(&0u32.to_be_bytes());
        out.extend_from_slice(&param);
        out.extend_from_slice(&init);
        out
    }

    fn build_rgba_tile_block(tw: u32, th: u32, rgba: &[[u8; 4]]) -> Vec<u8> {
        let mut raw = Vec::with_capacity(rgba.len() * 5);
        for px in rgba {
            raw.push(px[3]);
        }
        for px in rgba {
            raw.extend_from_slice(&[px[2], px[1], px[0], 0]);
        }
        let mut enc = ZlibEncoder::new(Vec::new(), Compression::fast());
        enc.write_all(&raw).unwrap();
        let comp = enc.finish().unwrap();
        let mut payload = (comp.len() as u32).to_le_bytes().to_vec();
        payload.extend_from_slice(&comp);

        let mut blk = Vec::new();
        push_tag(&mut blk, "BlockDataBeginChunk");
        blk.extend_from_slice(&0u32.to_be_bytes());
        blk.extend_from_slice(&(raw.len() as u32).to_be_bytes());
        blk.extend_from_slice(&tw.to_be_bytes());
        blk.extend_from_slice(&th.to_be_bytes());
        blk.extend_from_slice(&1u32.to_be_bytes());
        blk.extend_from_slice(&(payload.len() as u32).to_be_bytes());
        blk.extend_from_slice(&payload);
        push_tag(&mut blk, "BlockDataEndChunk");

        let mut out = ((blk.len() + 4) as u32).to_be_bytes().to_vec();
        out.extend_from_slice(&blk);
        out
    }

    fn wrap_clip(sqlite: &[u8], extas: &[(&[u8], &[u8])]) -> Vec<u8> {
        let head_offset = 24u64;
        let mut exta_bytes = Vec::new();
        for (id, body) in extas {
            let plen = (8 + id.len() + 8 + body.len()) as u64;
            exta_bytes.extend_from_slice(b"CHNKExta");
            exta_bytes.extend_from_slice(&plen.to_be_bytes());
            exta_bytes.extend_from_slice(&(id.len() as u64).to_be_bytes());
            exta_bytes.extend_from_slice(id);
            exta_bytes.extend_from_slice(&(body.len() as u64).to_be_bytes());
            exta_bytes.extend_from_slice(body);
        }
        let sqli_offset = head_offset + 56 + exta_bytes.len() as u64;
        let total = sqli_offset + 16 + sqlite.len() as u64 + 24;
        let mut out = Vec::with_capacity(total as usize);
        out.extend_from_slice(b"CSFCHUNK");
        out.extend_from_slice(&total.to_be_bytes());
        out.extend_from_slice(&head_offset.to_be_bytes());
        out.extend_from_slice(b"CHNKHead");
        out.extend_from_slice(&40u64.to_be_bytes());
        out.extend_from_slice(&0x0100u64.to_be_bytes());
        out.extend_from_slice(&sqli_offset.to_be_bytes());
        out.extend_from_slice(&16u64.to_be_bytes());
        out.extend_from_slice(&[0u8; 16]);
        out.extend_from_slice(&exta_bytes);
        out.extend_from_slice(b"CHNKSQLi");
        out.extend_from_slice(&(sqlite.len() as u64).to_be_bytes());
        out.extend_from_slice(sqlite);
        out.extend_from_slice(b"CHNKFoot");
        out.extend_from_slice(&8u64.to_be_bytes());
        out.extend_from_slice(&0u64.to_be_bytes());
        out
    }

    #[test]
    fn parses_hierarchy_and_negative_offset_clipped_to_canvas() {
        let attr = build_rgba_attr(4, 4, 4);
        let mut tile_px = [[0u8; 4]; 16];
        // Put red at offscreen (2, 1) -> with offset (-2, -1) lands at canvas (0, 0)!
        tile_px[1 * 4 + 2] = [220, 40, 20, 255];
        // Put green at offscreen (3, 2) -> lands at canvas (1, 1)!
        tile_px[2 * 4 + 3] = [10, 200, 30, 128];
        let blk = build_rgba_tile_block(4, 4, &tile_px);

        let sql = format!(
            "CREATE TABLE Canvas(CanvasWidth REAL, CanvasHeight REAL, CanvasRootFolder INTEGER);
             CREATE TABLE Layer(
                 MainId INTEGER, LayerName TEXT, LayerFolder INTEGER,
                 LayerNextIndex INTEGER, LayerFirstChildIndex INTEGER,
                 LayerVisibility INTEGER, LayerOpacity INTEGER, LayerComposite INTEGER,
                 LayerClip INTEGER, LayerOffsetX INTEGER, LayerOffsetY INTEGER,
                 LayerRenderMipmap INTEGER
             );
             CREATE TABLE Mipmap(MainId INTEGER, BaseMipmapInfo INTEGER);
             CREATE TABLE MipmapInfo(MainId INTEGER, ThisScale REAL, Offscreen INTEGER, NextIndex INTEGER);
             CREATE TABLE Offscreen(MainId INTEGER, Attribute BLOB, BlockData BLOB);
             INSERT INTO Canvas VALUES (4, 4, 1);
             INSERT INTO Layer(MainId, LayerName, LayerFolder, LayerFirstChildIndex) VALUES (1, 'Root', 1, 2);
             INSERT INTO Layer(MainId, LayerName, LayerFolder, LayerNextIndex, LayerVisibility, LayerOpacity, LayerComposite, LayerClip)
                 VALUES (2, 'EmptyBottom', 0, 3, 1, 256, 0, 0);
             INSERT INTO Layer(MainId, LayerName, LayerFolder, LayerNextIndex, LayerFirstChildIndex, LayerVisibility, LayerOpacity)
                 VALUES (3, 'Group', 17, 0, 4, 1, 128);
             INSERT INTO Layer(MainId, LayerName, LayerFolder, LayerNextIndex, LayerVisibility, LayerOpacity, LayerComposite, LayerClip, LayerOffsetX, LayerOffsetY, LayerRenderMipmap)
                 VALUES (4, 'Shifted', 0, 0, 1, 256, 2, 1, -2, -1, 10);
             INSERT INTO Mipmap VALUES (10, 20);
             INSERT INTO MipmapInfo VALUES (20, 1.0, 30, 0);
             INSERT INTO Offscreen VALUES (30, {attr_hex}, {id_hex});",
            attr_hex = sql_hex(&attr),
            id_hex = sql_hex(b"blk0"),
        );

        let doc = parse(&wrap_clip(&build_sqlite(&sql), &[(b"blk0", &blk)]))
            .expect("parse shrimply clip");
        assert_eq!((doc.width, doc.height), (4, 4));
        assert_eq!(doc.groups.len(), 1);
        assert_eq!(doc.groups[0].name, "Group");
        assert_eq!(doc.groups[0].opacity, 128);
        assert_eq!(doc.nodes, [Node::Group(0), Node::Layer(0), Node::Layer(1)]);
        assert_eq!(doc.layers[0].name, "Shifted");
        assert_eq!(doc.layers[0].parent, Some(0));
        assert_eq!(doc.layers[0].blend_mode, BlendMode::Multiply);
        assert!(doc.layers[0].clipped);

        let pixels = doc.layers[0].raster.decode().expect("decode Shifted");
        let LayerLayout::Rgba { region, pitch } = pixels.layout else {
            panic!("expected Rgba layout");
        };
        assert_eq!(region.origin, [0, 0]);
        assert_eq!(region.size, [4, 4]);
        assert_eq!(pitch, 16);
        assert_eq!(&pixels.bytes[0..4], &[220, 40, 20, 255]);
        let p11 = (1 * 4 + 1) * 4;
        assert_eq!(&pixels.bytes[p11..p11 + 4], &[10, 200, 30, 128]);

        let empty = doc.layers[1].raster.decode().expect("decode EmptyBottom");
        let LayerLayout::Rgba { region, .. } = empty.layout else {
            panic!("expected Rgba layout");
        };
        assert_eq!(region.size, [0, 0]);
    }

    #[test]
    fn rejects_unsupported_csp_only_blend_modes() {
        for (code, expected_label) in [(10, "Glow Dodge"), (12, "Add (Glow)")] {
            let sql = format!(
                "CREATE TABLE Canvas(CanvasWidth REAL, CanvasHeight REAL, CanvasRootFolder INTEGER);
                 CREATE TABLE Layer(MainId INTEGER, LayerName TEXT, LayerFolder INTEGER, LayerFirstChildIndex INTEGER, LayerComposite INTEGER);
                 INSERT INTO Canvas VALUES (4, 4, 1);
                 INSERT INTO Layer(MainId, LayerName, LayerFolder, LayerFirstChildIndex) VALUES (1, 'Root', 1, 2);
                 INSERT INTO Layer(MainId, LayerName, LayerFolder, LayerComposite) VALUES (2, 'Unsupported', 0, {code});"
            );
            let err = parse(&wrap_clip(&build_sqlite(&sql), &[]))
                .err()
                .expect("CSP-only blend mode must error");
            assert!(
                err.contains(expected_label),
                "expected {expected_label:?} in error {err:?}"
            );
        }
    }

    #[test]
    fn icc_profile_converts_display_p3_and_preserves_srgb_and_alpha() {
        let attr = build_rgba_attr(1, 1, 1);
        let blk = build_rgba_tile_block(1, 1, &[[200, 100, 50, 200]]);

        let run_with_profile = |icc: Option<&[u8]>| -> [u8; 4] {
            let icc_sql = icc.map(sql_hex).unwrap_or_else(|| "NULL".to_string());
            let sql = format!(
                "CREATE TABLE Canvas(CanvasWidth REAL, CanvasHeight REAL, CanvasRootFolder INTEGER, CanvasSrcProfile BLOB);
                 CREATE TABLE Layer(MainId INTEGER, LayerName TEXT, LayerFolder INTEGER, LayerFirstChildIndex INTEGER, LayerRenderMipmap INTEGER);
                 CREATE TABLE Mipmap(MainId INTEGER, BaseMipmapInfo INTEGER);
                 CREATE TABLE MipmapInfo(MainId INTEGER, ThisScale REAL, Offscreen INTEGER, NextIndex INTEGER);
                 CREATE TABLE Offscreen(MainId INTEGER, Attribute BLOB, BlockData BLOB);
                 INSERT INTO Canvas VALUES (1, 1, 1, {icc_sql});
                 INSERT INTO Layer(MainId, LayerName, LayerFolder, LayerFirstChildIndex) VALUES (1, 'Root', 1, 2);
                 INSERT INTO Layer(MainId, LayerName, LayerFolder, LayerRenderMipmap) VALUES (2, 'Color', 0, 10);
                 INSERT INTO Mipmap VALUES (10, 20);
                 INSERT INTO MipmapInfo VALUES (20, 1.0, 30, 0);
                 INSERT INTO Offscreen VALUES (30, {attr_hex}, {id_hex});",
                attr_hex = sql_hex(&attr),
                id_hex = sql_hex(b"icc0"),
            );
            let doc =
                parse(&wrap_clip(&build_sqlite(&sql), &[(b"icc0", &blk)])).expect("parse icc doc");
            let px = doc.layers[0].raster.decode().expect("decode icc");
            [px.bytes[0], px.bytes[1], px.bytes[2], px.bytes[3]]
        };

        let srgb_icc = ColorProfile::new_srgb().encode().expect("encode srgb");
        let p3_icc = ColorProfile::new_display_p3()
            .encode()
            .expect("encode display p3");

        assert_eq!(run_with_profile(None), [200, 100, 50, 200]);
        assert_eq!(run_with_profile(Some(&srgb_icc)), [200, 100, 50, 200]);
        // Invalid ICC bytes fall back cleanly instead of failing
        assert_eq!(
            run_with_profile(Some(b"not-a-valid-icc")),
            [200, 100, 50, 200]
        );
        // Display P3 transforms RGB channels to sRGB while preserving alpha = 200
        let p3_out = run_with_profile(Some(&p3_icc));
        assert_eq!(p3_out[3], 200);
        assert_ne!(
            &p3_out[..3],
            &[200, 100, 50],
            "expected Display P3 transform to alter RGB channels"
        );
    }
}
