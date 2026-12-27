use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use turso_core::{
    Buffer, Completion, Connection, Database, IO, MemoryIO, Numeric, OpenFlags, OpenOptions, Row,
    SqliteDialect, StepResult, TempStore, Value,
};

use crate::chunk::normalize_external_id;

const MAX_SQL_STEPS: u64 = 100_000_000;

#[derive(Default)]
pub(crate) struct QueryIo(MemoryIO);

impl turso_core::io::Clock for QueryIo {
    fn current_time_monotonic(&self) -> turso_core::io::clock::MonotonicInstant {
        turso_core::io::clock::MonotonicInstant::from_nanos(0)
    }

    fn current_time_wall_clock(&self) -> turso_core::io::clock::WallClockInstant {
        turso_core::io::clock::WallClockInstant { secs: 0, micros: 0 }
    }
}

impl IO for QueryIo {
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

struct SqliteDb {
    conn: Arc<Connection>,
}

impl SqliteDb {
    fn open(bytes: Vec<u8>) -> Result<Self, String> {
        if !bytes.starts_with(b"SQLite format 3\0") || bytes.len() < 100 {
            return Err("invalid CLIP embedded SQLite database".into());
        }
        let io = Arc::new(QueryIo::default());
        static NEXT_DB_ID: AtomicU64 = AtomicU64::new(1);
        let path = format!("clip-{}.sqlite", NEXT_DB_ID.fetch_add(1, Ordering::Relaxed));
        let file = io
            .open_file(&path, OpenFlags::Create, false)
            .map_err(err_str)?;
        let write = file
            .pwrite(
                0,
                Arc::new(Buffer::new(bytes)),
                Completion::new_write(|_| {}),
            )
            .map_err(err_str)?;
        io.wait_for_completion(write).map_err(err_str)?;

        let conn = Database::open(io, &path, OpenOptions::new(Arc::new(SqliteDialect)))
            .and_then(|db| db.connect())
            .map_err(err_str)?;
        conn.set_temp_store(TempStore::Memory);
        conn.set_query_only(true);
        let steps = Arc::new(AtomicU64::new(0));
        conn.set_progress_handler(
            1,
            Some(Box::new(move || {
                steps.fetch_add(1, Ordering::Relaxed) >= MAX_SQL_STEPS
            })),
        );
        Ok(Self { conn })
    }

    fn query_rows(
        &self,
        sql: &str,
        mut visit: impl FnMut(&Row) -> Result<(), String>,
    ) -> Result<(), String> {
        let mut stmt = self.conn.prepare(sql).map_err(err_str)?;
        loop {
            match stmt.step().map_err(err_str)? {
                StepResult::Done => return Ok(()),
                StepResult::Row => visit(stmt.row().expect("row step"))?,
                StepResult::IO | StepResult::Sleep { .. } | StepResult::Yield => {
                    stmt._io().step().map_err(err_str)?;
                }
                StepResult::Busy => return Err("CLIP SQLite database busy".into()),
                StepResult::Interrupt => {
                    return Err("CLIP SQLite query exceeded instruction budget".into());
                }
            }
        }
    }

    fn tables(&self) -> Result<HashMap<String, String>, String> {
        let mut names = HashMap::new();
        self.query_rows(
            "SELECT name FROM sqlite_master WHERE type = 'table'",
            |row| {
                if let Some(name) = val_text(row.get_value(0)) {
                    names.insert(name.to_ascii_lowercase(), name);
                }
                Ok(())
            },
        )?;
        Ok(names)
    }

    fn table_columns(&self, table: &str) -> Result<HashMap<String, String>, String> {
        let mut cols = HashMap::new();
        let sql = format!(r#"PRAGMA table_info("{table}")"#);
        self.query_rows(&sql, |row| {
            if let Some(name) = val_text(row.get_value(1)) {
                cols.insert(name.to_ascii_lowercase(), name);
            }
            Ok(())
        })?;
        Ok(cols)
    }

    fn query_dynamic(
        &self,
        table: &str,
        wanted: &[&'static str],
        mut visit: impl FnMut(&Row, &ColMap) -> Result<(), String>,
    ) -> Result<(), String> {
        let existing = self.table_columns(table)?;
        let mut selected = Vec::new();
        let mut map = HashMap::new();
        for &col in wanted {
            if let Some(actual) = existing.get(&col.to_ascii_lowercase()) {
                map.insert(col, selected.len());
                selected.push(format!(r#""{actual}""#));
            }
        }
        if selected.is_empty() {
            return Ok(());
        }
        let sql = format!(r#"SELECT {} FROM "{table}""#, selected.join(", "));
        let cols = ColMap(map);
        self.query_rows(&sql, |row| visit(row, &cols))
    }
}

struct ColMap(HashMap<&'static str, usize>);

impl ColMap {
    fn value<'a>(&self, row: &'a Row, name: &str) -> Option<&'a Value> {
        self.0.get(name).map(|&idx| row.get_value(idx))
    }

    fn i64(&self, row: &Row, name: &str) -> Option<i64> {
        self.value(row, name).and_then(val_i64)
    }

    fn f64(&self, row: &Row, name: &str) -> Option<f64> {
        self.value(row, name).and_then(val_f64)
    }

    fn text(&self, row: &Row, name: &str) -> Option<String> {
        self.value(row, name).and_then(val_text)
    }

    fn bytes(&self, row: &Row, name: &str) -> Option<Vec<u8>> {
        self.value(row, name).and_then(val_bytes)
    }

    fn row_id(&self, row: &Row) -> Option<i64> {
        self.i64(row, "MainId").or_else(|| self.i64(row, "_PW_ID"))
    }
}

fn err_str(error: impl std::fmt::Display) -> String {
    format!("CLIP SQLite error: {error}")
}

fn val_i64(value: &Value) -> Option<i64> {
    match value {
        Value::Numeric(Numeric::Integer(v)) => Some(*v),
        Value::Numeric(Numeric::Float(v)) => {
            let f = f64::from(*v);
            f.is_finite().then_some(f.round() as i64)
        }
        _ => None,
    }
}

fn val_f64(value: &Value) -> Option<f64> {
    match value {
        Value::Numeric(Numeric::Integer(v)) => Some(*v as f64),
        Value::Numeric(Numeric::Float(v)) => {
            let f = f64::from(*v);
            f.is_finite().then_some(f)
        }
        _ => None,
    }
}

fn val_text(value: &Value) -> Option<String> {
    match value {
        Value::Text(t) => Some(t.as_str().to_owned()),
        Value::Blob(b) => std::str::from_utf8(b.as_slice()).ok().map(str::to_owned),
        _ => None,
    }
}

fn val_bytes(value: &Value) -> Option<Vec<u8>> {
    match value {
        Value::Blob(b) => Some(b.clone()),
        Value::Text(t) => Some(t.as_str().as_bytes().to_vec()),
        _ => None,
    }
}

fn clamp_i32(raw: Option<i64>) -> i32 {
    raw.unwrap_or(0)
        .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

fn pw_color_channel(raw: Option<i64>, default: u8) -> u8 {
    match raw {
        Some(v) if (0..=255).contains(&v) => v as u8,
        // CSP stores 32-bit replicated color channels (v * 0x0101_0101), which may be signed in SQLite.
        Some(v) => ((v as u32) >> 24) as u8,
        None => default,
    }
}

fn positive_id(raw: Option<i64>) -> Option<i64> {
    raw.filter(|&id| id > 0)
}

pub struct LayerRow {
    pub name: String,
    pub folder_flags: i64,
    pub next_index: i64,
    pub first_child_index: i64,
    pub visible: bool,
    pub opacity: i64,
    pub composite: i64,
    pub clipped: bool,
    pub masking: i64,
    pub offset_x: i32,
    pub offset_y: i32,
    pub render_offscr_offset_x: i32,
    pub render_offscr_offset_y: i32,
    pub mask_offset_x: i32,
    pub mask_offset_y: i32,
    pub mask_offscr_offset_x: i32,
    pub mask_offscr_offset_y: i32,
    pub render_mipmap: Option<i64>,
    pub render_offscreen: Option<i64>,
    pub mask_mipmap: Option<i64>,
    pub monochrome_fill_info: Option<Vec<u8>>,
    pub draw_color_enable: bool,
    pub draw_color_main: [u8; 3],
    pub draw_color_sub: [u8; 3],
}

pub struct MipmapInfoRow {
    pub this_scale: f64,
    pub offscreen_id: i64,
    pub next_index: i64,
}

pub struct OffscreenRow {
    pub attribute: Vec<u8>,
    pub block_data_id: Vec<u8>,
}

pub struct ClipMetadata {
    pub width: u32,
    pub height: u32,
    pub root_folder: Option<i64>,
    pub icc_profile: Option<Vec<u8>>,
    pub layers: HashMap<i64, LayerRow>,
    pub layer_insert_order: Vec<i64>,
    pub mipmaps: HashMap<i64, i64>,
    pub mipmap_infos: HashMap<i64, MipmapInfoRow>,
    pub offscreens: HashMap<i64, OffscreenRow>,
    pub external_chunk_offsets: HashMap<Vec<u8>, u64>,
}

impl ClipMetadata {
    pub fn resolve_mipmap_offscreen(&self, mipmap_id: i64) -> Option<&OffscreenRow> {
        if mipmap_id <= 0 {
            return None;
        }
        let mut info_id = *self.mipmaps.get(&mipmap_id)?;
        let mut fallback: Option<&OffscreenRow> = None;
        let mut seen = HashSet::new();
        while info_id > 0 && seen.insert(info_id) {
            let Some(info) = self.mipmap_infos.get(&info_id) else {
                break;
            };
            if info.offscreen_id > 0
                && let Some(offscreen) = self.offscreens.get(&info.offscreen_id)
            {
                if (info.this_scale - 1.0).abs() < 1e-6 {
                    return Some(offscreen);
                }
                fallback.get_or_insert(offscreen);
            }
            info_id = info.next_index;
        }
        fallback
    }
}

pub fn load_metadata(sqli_bytes: Vec<u8>) -> Result<ClipMetadata, String> {
    let db = SqliteDb::open(sqli_bytes)?;
    let tables = db.tables()?;

    let Some(canvas_table) = tables.get("canvas").cloned() else {
        return Err("CLIP database is missing required Canvas table".into());
    };

    let mut width: Option<u32> = None;
    let mut height: Option<u32> = None;
    let mut root_folder: Option<i64> = None;
    let mut icc_profile: Option<Vec<u8>> = None;

    db.query_dynamic(
        &canvas_table,
        &[
            "CanvasWidth",
            "CanvasHeight",
            "CanvasRootFolder",
            "CanvasSrcProfile",
        ],
        |row, cols| {
            if width.is_none() {
                if let Some(w) = cols.f64(row, "CanvasWidth")
                    && w > 0.0
                    && w <= f64::from(u32::MAX)
                {
                    width = Some(w.round() as u32);
                }
                if let Some(h) = cols.f64(row, "CanvasHeight")
                    && h > 0.0
                    && h <= f64::from(u32::MAX)
                {
                    height = Some(h.round() as u32);
                }
                root_folder = positive_id(cols.i64(row, "CanvasRootFolder"));
                icc_profile = cols
                    .bytes(row, "CanvasSrcProfile")
                    .filter(|b| !b.is_empty());
            }
            Ok(())
        },
    )?;

    let width = width.ok_or("CLIP Canvas table is missing CanvasWidth")?;
    let height = height.ok_or("CLIP Canvas table is missing CanvasHeight")?;

    let mut layers = HashMap::new();
    let mut layer_insert_order = Vec::new();
    if let Some(layer_table) = tables.get("layer").cloned() {
        db.query_dynamic(
            &layer_table,
            &[
                "MainId",
                "_PW_ID",
                "LayerName",
                "LayerFolder",
                "LayerNextIndex",
                "LayerFirstChildIndex",
                "LayerVisibility",
                "LayerOpacity",
                "LayerComposite",
                "LayerClip",
                "LayerMasking",
                "LayerOffsetX",
                "LayerOffsetY",
                "LayerRenderOffscrOffsetX",
                "LayerRenderOffscrOffsetY",
                "LayerMaskOffsetX",
                "LayerMaskOffsetY",
                "LayerMaskOffscrOffsetX",
                "LayerMaskOffscrOffsetY",
                "LayerRenderMipmap",
                "LayerRenderOffscreen",
                "LayerLayerMaskMipmap",
                "LayerMaskMipmap",
                "MonochromeFillInfo",
                "DrawColorEnable",
                "DrawColorMainRed",
                "DrawColorMainGreen",
                "DrawColorMainBlue",
                "DrawColorSubRed",
                "DrawColorSubGreen",
                "DrawColorSubBlue",
            ],
            |row, cols| {
                let Some(id) = cols.row_id(row) else {
                    return Ok(());
                };
                let mask_mipmap = positive_id(cols.i64(row, "LayerLayerMaskMipmap"))
                    .or_else(|| positive_id(cols.i64(row, "LayerMaskMipmap")));
                let layer = LayerRow {
                    name: cols.text(row, "LayerName").unwrap_or_default(),
                    folder_flags: cols.i64(row, "LayerFolder").unwrap_or(0),
                    next_index: cols.i64(row, "LayerNextIndex").unwrap_or(0),
                    first_child_index: cols.i64(row, "LayerFirstChildIndex").unwrap_or(0),
                    visible: cols.i64(row, "LayerVisibility").unwrap_or(1) != 0,
                    opacity: cols.i64(row, "LayerOpacity").unwrap_or(256),
                    composite: cols.i64(row, "LayerComposite").unwrap_or(0),
                    clipped: cols.i64(row, "LayerClip").unwrap_or(0) != 0,
                    masking: cols.i64(row, "LayerMasking").unwrap_or(0),
                    offset_x: clamp_i32(cols.i64(row, "LayerOffsetX")),
                    offset_y: clamp_i32(cols.i64(row, "LayerOffsetY")),
                    render_offscr_offset_x: clamp_i32(cols.i64(row, "LayerRenderOffscrOffsetX")),
                    render_offscr_offset_y: clamp_i32(cols.i64(row, "LayerRenderOffscrOffsetY")),
                    mask_offset_x: clamp_i32(cols.i64(row, "LayerMaskOffsetX")),
                    mask_offset_y: clamp_i32(cols.i64(row, "LayerMaskOffsetY")),
                    mask_offscr_offset_x: clamp_i32(cols.i64(row, "LayerMaskOffscrOffsetX")),
                    mask_offscr_offset_y: clamp_i32(cols.i64(row, "LayerMaskOffscrOffsetY")),
                    render_mipmap: positive_id(cols.i64(row, "LayerRenderMipmap")),
                    render_offscreen: positive_id(cols.i64(row, "LayerRenderOffscreen")),
                    mask_mipmap,
                    monochrome_fill_info: cols
                        .bytes(row, "MonochromeFillInfo")
                        .filter(|b| !b.is_empty()),
                    draw_color_enable: cols.i64(row, "DrawColorEnable").unwrap_or(0) != 0,
                    draw_color_main: [
                        pw_color_channel(cols.i64(row, "DrawColorMainRed"), 0),
                        pw_color_channel(cols.i64(row, "DrawColorMainGreen"), 0),
                        pw_color_channel(cols.i64(row, "DrawColorMainBlue"), 0),
                    ],
                    draw_color_sub: [
                        pw_color_channel(cols.i64(row, "DrawColorSubRed"), 255),
                        pw_color_channel(cols.i64(row, "DrawColorSubGreen"), 255),
                        pw_color_channel(cols.i64(row, "DrawColorSubBlue"), 255),
                    ],
                };
                layer_insert_order.push(id);
                layers.insert(id, layer);
                Ok(())
            },
        )?;
    }

    let mut mipmaps = HashMap::new();
    if let Some(mipmap_table) = tables.get("mipmap").cloned() {
        db.query_dynamic(
            &mipmap_table,
            &["MainId", "_PW_ID", "BaseMipmapInfo"],
            |row, cols| {
                if let (Some(id), Some(base)) = (
                    cols.row_id(row),
                    positive_id(cols.i64(row, "BaseMipmapInfo")),
                ) {
                    mipmaps.insert(id, base);
                }
                Ok(())
            },
        )?;
    }

    let mut mipmap_infos = HashMap::new();
    for key in ["mipmapinfo", "mipmapstorable"] {
        let Some(info_table) = tables.get(key) else {
            continue;
        };
        if !mipmap_infos.is_empty() {
            continue;
        }
        db.query_dynamic(
            info_table,
            &["MainId", "_PW_ID", "ThisScale", "Offscreen", "NextIndex"],
            |row, cols| {
                let Some(id) = cols.row_id(row) else {
                    return Ok(());
                };
                let offscreen_id = cols.i64(row, "Offscreen").unwrap_or(0);
                let next_index = cols.i64(row, "NextIndex").unwrap_or(0);
                if offscreen_id > 0 || next_index > 0 {
                    mipmap_infos.insert(
                        id,
                        MipmapInfoRow {
                            this_scale: cols.f64(row, "ThisScale").unwrap_or(1.0),
                            offscreen_id,
                            next_index,
                        },
                    );
                }
                Ok(())
            },
        )?;
    }

    let mut offscreens = HashMap::new();
    if let Some(offscreen_table) = tables.get("offscreen").cloned() {
        db.query_dynamic(
            &offscreen_table,
            &["MainId", "_PW_ID", "Attribute", "BlockData"],
            |row, cols| {
                let Some(id) = cols.row_id(row) else {
                    return Ok(());
                };
                let attribute = cols.bytes(row, "Attribute").unwrap_or_default();
                let block_data_id = cols
                    .bytes(row, "BlockData")
                    .map(|b| normalize_external_id(&b))
                    .unwrap_or_default();
                if !attribute.is_empty() {
                    offscreens.insert(
                        id,
                        OffscreenRow {
                            attribute,
                            block_data_id,
                        },
                    );
                }
                Ok(())
            },
        )?;
    }

    let mut external_chunk_offsets = HashMap::new();
    if let Some(ext_table) = tables.get("externalchunk").cloned() {
        db.query_dynamic(&ext_table, &["ExternalID", "Offset"], |row, cols| {
            if let (Some(id), Some(offset)) =
                (cols.bytes(row, "ExternalID"), cols.i64(row, "Offset"))
                && offset >= 0
            {
                external_chunk_offsets.insert(normalize_external_id(&id), offset as u64);
            }
            Ok(())
        })?;
    }

    Ok(ClipMetadata {
        width,
        height,
        root_folder,
        icc_profile,
        layers,
        layer_insert_order,
        mipmaps,
        mipmap_infos,
        offscreens,
        external_chunk_offsets,
    })
}
