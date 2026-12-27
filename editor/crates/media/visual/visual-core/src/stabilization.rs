use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use hashbrown::HashMap;
use shrimply_rpc::db::{self, Connection, DbConnection, params};
use shrimply_asset::AssetSnapshot;
use shrimply_path_core::project_cache_directory;
use shrimply_project_document::project::{
    MeshFlowAdaptiveWeights, Project, Time, VideoItem, VideoItemContent, VideoStabilizationMethod,
};
use shrimply_resource_pipeline::analysis::AnalysisRegistry;

use crate::modifier_input::open_cache_db_at;

const CACHE_VERSION: i64 = 5;
const CHUNK_SECONDS: u32 = 10;
const CHUNK_OVERLAP_SECONDS: u32 = 1;
const NANOS_PER_SECOND: i128 = 1_000_000_000;
const CHUNK_NANOS: i128 = CHUNK_SECONDS as i128 * NANOS_PER_SECOND;
const GENERATION_DEBOUNCE: Duration = Duration::from_millis(300);
const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS stabilization_chunks (
    cache_key TEXT PRIMARY KEY,
    file_path TEXT NOT NULL,
    track_id INTEGER NOT NULL,
    file_size INTEGER NOT NULL,
    modified_ns INTEGER NOT NULL,
    cache_version INTEGER NOT NULL,
    chunk_index INTEGER NOT NULL,
    first_frame INTEGER NOT NULL,
    frame_rate_numerator INTEGER NOT NULL,
    frame_rate_denominator INTEGER NOT NULL,
    source_transforms BLOB NOT NULL,
    updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);";

const MAX_MEMORY_CHUNKS: usize = 64;

#[derive(Default)]
struct ChunkMemory {
    map: HashMap<CacheKey, Arc<StabilizationChunk>>,
    order: std::collections::VecDeque<CacheKey>,
}

impl ChunkMemory {
    fn get(&self, key: &CacheKey) -> Option<&Arc<StabilizationChunk>> {
        self.map.get(key)
    }

    fn insert(&mut self, key: CacheKey, chunk: Arc<StabilizationChunk>) {
        if self.map.insert(key.clone(), chunk).is_none() {
            self.order.push_back(key);
            while self.map.len() > MAX_MEMORY_CHUNKS {
                if let Some(old) = self.order.pop_front() {
                    self.map.remove(&old);
                } else {
                    break;
                }
            }
        }
    }

    fn remove(&mut self, key: &CacheKey) {
        if self.map.remove(key).is_some() {
            self.order.retain(|k| k != key);
        }
    }
}

static JOBS: LazyLock<AnalysisRegistry<CacheKey, Option<String>>> =
    LazyLock::new(|| AnalysisRegistry::with_max_terminal(256));
static MEMORY: LazyLock<Mutex<ChunkMemory>> = LazyLock::new(|| Mutex::new(ChunkMemory::default()));
static DBS: LazyLock<Mutex<HashMap<PathBuf, DbConnection>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static GENERATION_LOCK: Mutex<()> = Mutex::new(());

fn lock_memory() -> std::sync::MutexGuard<'static, ChunkMemory> {
    MEMORY.lock().expect("video stabilization memory lock died")
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
struct CacheBase {
    source: AssetSnapshot,
    track_id: u32,
    crop_ratio: u32,
    derivative_weights: [u32; 3],
    method: u8,
    mesh: [u32; 5],
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
struct CacheKey {
    base: CacheBase,
    chunk_index: u64,
}

#[derive(Clone, Debug)]
enum StabilizationChunk {
    L1(shrimply_affine_l1_stabilization::StabilizationChunk),
    MeshFlow(shrimply_mesh_flow_stabilization::StabilizationChunk),
}

impl StabilizationChunk {
    fn timing(&self) -> (u64, u32, u32) {
        match self {
            Self::L1(c) => (
                c.first_frame,
                c.frame_rate_numerator,
                c.frame_rate_denominator,
            ),
            Self::MeshFlow(c) => (
                c.first_frame,
                c.frame_rate_numerator,
                c.frame_rate_denominator,
            ),
        }
    }
}

#[derive(Clone, Debug)]
pub enum StabilizationWarp {
    Affine(panko::Mat3),
    Mesh {
        grid_width: u32,
        grid_height: u32,
        source_offsets: Vec<panko::Vec2>,
    },
}

#[derive(Clone, Debug)]
pub enum FrameState {
    Disabled,
    Pending,
    Ready(StabilizationWarp),
    Failed(String),
}

#[derive(Clone, Copy)]
enum GenerationOptions {
    L1(shrimply_affine_l1_stabilization::StabilizationOptions),
    MeshFlow(shrimply_mesh_flow_stabilization::StabilizationOptions),
}

pub fn request(item: &VideoItem) {
    request_at(item, initial_position(item));
}

pub fn request_at(item: &VideoItem, source_position: Time) {
    if !eligible(item) {
        return;
    }
    let Ok(key) = cache_key(item, source_position) else {
        return;
    };
    JOBS.cancel_where(|job_key, _| {
        (job_key.base.source.asset() == key.base.source.asset()
            && job_key.base.track_id == key.base.track_id
            && job_key.base != key.base)
            .then_some(())
    });
    if cached(&key).is_some() || JOBS.status(&key).flatten().is_some() {
        return;
    }
    let Some((run_id, cancellation)) =
        JOBS.try_start_without_conflict(key.clone(), None, (), |active_key, job| {
            active_key == &key && !job.cancel.is_cancelled()
        })
    else {
        return;
    };
    let options = options(item);
    shrimply_rpc::spawn_blocking_after(GENERATION_DEBOUNCE, move || {
        let result = if cancellation.is_cancelled() {
            Ok(false)
        } else {
            generate(&key, options, cancellation.flag())
        };
        let error = match result {
            Err(error) if !cancellation.is_cancelled() => {
                tracing::error!(
                    input = %key.base.source.path().display(),
                    chunk = key.chunk_index,
                    "Video stabilization failed: {error}"
                );
                Some(error)
            }
            _ => None,
        };
        JOBS.finish(&key, run_id, |_| error.map(|error| (Some(error), ())));
    });
}

pub fn frame_state(item: &VideoItem, source_position: Time) -> FrameState {
    if !eligible(item) {
        return FrameState::Disabled;
    }
    let key = match cache_key(item, source_position) {
        Ok(key) => key,
        Err(error) => return FrameState::Failed(error),
    };
    if let Some(error) = JOBS.status(&key).flatten() {
        return FrameState::Failed(error);
    }
    let Some(chunk) = cached(&key) else {
        request_at(item, source_position);
        return FrameState::Pending;
    };
    let (first_frame, num, den) = chunk.timing();
    let frame = frame_at_time(source_position, num, den);
    let Some(index) = frame.checked_sub(first_frame) else {
        return FrameState::Failed("Stabilization chunk does not cover the decoded frame".into());
    };
    let warp = match chunk.as_ref() {
        StabilizationChunk::L1(c) => c
            .source_transforms
            .get(index as usize)
            .copied()
            .map(StabilizationWarp::Affine),
        StabilizationChunk::MeshFlow(c) => {
            c.source_offsets
                .get(index as usize)
                .map(|source_offsets| StabilizationWarp::Mesh {
                    grid_width: c.grid_width,
                    grid_height: c.grid_height,
                    source_offsets: source_offsets.clone(),
                })
        }
    };
    warp.map(FrameState::Ready).unwrap_or_else(|| {
        FrameState::Failed("Stabilization chunk has no warp for the decoded frame".into())
    })
}

pub fn is_generating(item: &VideoItem) -> bool {
    cache_base(item).is_ok_and(|base| {
        JOBS.any_active(|key, job| key.base == base && !job.cancel.is_cancelled())
    })
}

pub fn is_ready(item: &VideoItem) -> bool {
    cache_key(item, initial_position(item)).is_ok_and(|key| cached(&key).is_some())
}

pub fn has_failed(item: &VideoItem) -> bool {
    cache_base(item).is_ok_and(|base| JOBS.any_terminal_key(|key| key.base == base))
}

pub fn cancel(item: &VideoItem) {
    if let Ok(base) = cache_base(item) {
        JOBS.cancel_where(|key, _| (key.base == base).then_some(()));
    }
}

pub fn rebuild(item: &VideoItem, source_position: Time) {
    let Ok(key) = cache_key(item, source_position) else {
        return;
    };
    JOBS.cancel_where(|active_key, _| (active_key == &key).then_some(()));
    lock_memory().remove(&key);
    JOBS.remove_terminal(&key);
    if let Err(error) = with_db(|conn| {
        db::run(async {
            conn.execute(
                "DELETE FROM stabilization_chunks WHERE cache_key = ?1",
                params![database_key(&key)],
            )
            .await
            .map(|_| ())
            .map_err(|e| e.to_string())
        })
    }) {
        tracing::warn!("Could not remove video stabilization cache chunk: {error}");
    }
    request_at(item, source_position);
}

pub fn ensure_project(project: &Project) -> Result<(), String> {
    let mut keys = HashMap::new();
    for item in project
        .video_tracks
        .iter()
        .flat_map(|track| track.items.iter())
        .filter(|item| matches!(item.content, VideoItemContent::Media))
    {
        if item.stabilize_video && item.alpha_mask_video.is_some() {
            return Err(format!(
                "video {} cannot be stabilized while using an alpha-mask stream",
                item.id
            ));
        }
        if !eligible(item) {
            continue;
        }
        let duration = item.source_duration.as_nanos_i128().max(1);
        let chunks = (duration + CHUNK_NANOS - 1) / CHUNK_NANOS;
        let base = cache_base(item)?;
        let opts = options(item);
        for chunk_index in 0..u64::try_from(chunks).unwrap_or(u64::MAX) {
            keys.entry(CacheKey {
                base: base.clone(),
                chunk_index,
            })
            .or_insert(opts);
        }
    }
    let cancellation = AtomicBool::new(false);
    for (key, opts) in keys {
        generate(&key, opts, &cancellation)?;
    }
    Ok(())
}

fn generate(
    key: &CacheKey,
    options: GenerationOptions,
    cancellation: &AtomicBool,
) -> Result<bool, String> {
    let _generation = GENERATION_LOCK
        .lock()
        .map_err(|_| "video stabilization generation lock died")?;
    if cancellation.load(Ordering::Relaxed) {
        return Ok(false);
    }
    if cached(key).is_some() {
        return Ok(true);
    }
    let is_cancelled = || cancellation.load(Ordering::Relaxed);
    let path = key.base.source.path();
    let (track_id, chunk_index) = (key.base.track_id, key.chunk_index);
    let chunk = match options {
        GenerationOptions::L1(opts) => shrimply_affine_l1_stabilization::analyze_chunk(
            path,
            track_id,
            chunk_index,
            CHUNK_SECONDS,
            CHUNK_OVERLAP_SECONDS,
            opts,
            is_cancelled,
        )?
        .map(StabilizationChunk::L1),
        GenerationOptions::MeshFlow(opts) => shrimply_mesh_flow_stabilization::analyze_chunk(
            path,
            track_id,
            chunk_index,
            CHUNK_SECONDS,
            CHUNK_OVERLAP_SECONDS,
            opts,
            is_cancelled,
        )?
        .map(StabilizationChunk::MeshFlow),
    };
    let Some(chunk) = chunk else {
        return Ok(false);
    };
    if is_cancelled() {
        return Ok(false);
    }
    key.base.source.ensure_current()?;
    with_db(|conn| db_store(conn, key, &chunk))?;
    lock_memory().insert(key.clone(), Arc::new(chunk));
    Ok(true)
}

fn cached(key: &CacheKey) -> Option<Arc<StabilizationChunk>> {
    if let Some(chunk) = lock_memory().get(key).cloned() {
        return Some(chunk);
    }
    let chunk = Arc::new(with_db(|conn| db_load(conn, key)).ok()??);
    lock_memory().insert(key.clone(), Arc::clone(&chunk));
    Some(chunk)
}

fn eligible(item: &VideoItem) -> bool {
    !matches!(item.stabilization_method(), VideoStabilizationMethod::Off)
        && item.alpha_mask_video.is_none()
        && matches!(item.content, VideoItemContent::Media)
        && !item.file.as_os_str().is_empty()
}

fn initial_position(item: &VideoItem) -> Time {
    shrimply_project_document::project::video_source_time_at(item, item.start)
        .unwrap_or(item.time_offset)
}

fn options(item: &VideoItem) -> GenerationOptions {
    use shrimply_mesh_flow_stabilization::AdaptiveWeights as Dst;
    match item.stabilization_method() {
        VideoStabilizationMethod::Off | VideoStabilizationMethod::L1 => {
            GenerationOptions::L1(shrimply_affine_l1_stabilization::StabilizationOptions {
                crop_ratio: f64::from(item.stabilization_crop_ratio),
                derivative_weights: [
                    f64::from(item.stabilization_first_derivative_weight),
                    f64::from(item.stabilization_second_derivative_weight),
                    f64::from(item.stabilization_third_derivative_weight),
                ],
            })
        }
        VideoStabilizationMethod::MeshFlow => {
            GenerationOptions::MeshFlow(shrimply_mesh_flow_stabilization::StabilizationOptions {
                crop_ratio: item.stabilization_crop_ratio,
                mesh_rows: item.mesh_flow_rows,
                mesh_columns: item.mesh_flow_columns,
                temporal_smoothing_radius: item.mesh_flow_smoothing_radius,
                optimization_iterations: item.mesh_flow_iterations,
                adaptive_weights: match item.mesh_flow_adaptive_weights {
                    MeshFlowAdaptiveWeights::Original => Dst::Original,
                    MeshFlowAdaptiveWeights::Flipped => Dst::Flipped,
                    MeshFlowAdaptiveWeights::ConstantHigh => Dst::ConstantHigh,
                    MeshFlowAdaptiveWeights::ConstantLow => Dst::ConstantLow,
                },
            })
        }
    }
}

fn cache_key(item: &VideoItem, source_position: Time) -> Result<CacheKey, String> {
    let chunk_index = source_position
        .as_nanos_i128()
        .max(0)
        .div_euclid(CHUNK_NANOS);
    Ok(CacheKey {
        base: cache_base(item)?,
        chunk_index: u64::try_from(chunk_index)
            .map_err(|_| "video stabilization time is too large")?,
    })
}

fn cache_base(item: &VideoItem) -> Result<CacheBase, String> {
    Ok(CacheBase {
        source: item.file.snapshot()?,
        track_id: item.track_id,
        crop_ratio: item.stabilization_crop_ratio.to_bits(),
        derivative_weights: [
            item.stabilization_first_derivative_weight.to_bits(),
            item.stabilization_second_derivative_weight.to_bits(),
            item.stabilization_third_derivative_weight.to_bits(),
        ],
        method: match item.stabilization_method() {
            VideoStabilizationMethod::Off => 0,
            VideoStabilizationMethod::L1 => 1,
            VideoStabilizationMethod::MeshFlow => 2,
        },
        mesh: [
            item.mesh_flow_rows,
            item.mesh_flow_columns,
            item.mesh_flow_smoothing_radius,
            item.mesh_flow_iterations,
            match item.mesh_flow_adaptive_weights {
                MeshFlowAdaptiveWeights::Original => 0,
                MeshFlowAdaptiveWeights::Flipped => 1,
                MeshFlowAdaptiveWeights::ConstantHigh => 2,
                MeshFlowAdaptiveWeights::ConstantLow => 3,
            },
        ],
    })
}

fn frame_at_time(position: Time, numerator: u32, denominator: u32) -> u64 {
    let frames = position
        .as_nanos_i128()
        .max(0)
        .saturating_mul(i128::from(numerator))
        .div_euclid(NANOS_PER_SECOND.saturating_mul(i128::from(denominator.max(1))));
    u64::try_from(frames).unwrap_or(u64::MAX)
}

fn with_db<R>(f: impl FnOnce(&Connection) -> Result<R, String>) -> Result<R, String> {
    let path = project_cache_directory().join("video-stabilization.sqlite");
    let mut dbs = DBS
        .lock()
        .expect("video stabilization db registry poisoned");
    let conn = match dbs.entry(path) {
        hashbrown::hash_map::Entry::Occupied(entry) => entry.into_mut(),
        hashbrown::hash_map::Entry::Vacant(entry) => {
            let conn = open_cache_db_at(entry.key(), SCHEMA)?;
            entry.insert(conn)
        }
    };
    f(conn)
}

fn source_stamp(source: &AssetSnapshot) -> (i64, i64) {
    (
        source.len().min(i64::MAX as u64) as i64,
        source.modified_ns().clamp(0, i128::from(i64::MAX)) as i64,
    )
}

fn db_load(conn: &Connection, key: &CacheKey) -> Result<Option<StabilizationChunk>, String> {
    let (file_size, modified_ns) = source_stamp(&key.base.source);
    let Some((first_frame, num, den, bytes)) = db::run(async {
        db::query_optional(
            conn,
            "SELECT first_frame, frame_rate_numerator, frame_rate_denominator, source_transforms
             FROM stabilization_chunks
             WHERE cache_key = ?1 AND file_size = ?2 AND modified_ns = ?3 AND cache_version = ?4",
            params![database_key(key), file_size, modified_ns, CACHE_VERSION],
        )
        .await
        .map_err(|e| e.to_string())?
        .map(|row| {
            Ok((
                row.get::<i64>(0).map_err(|e| e.to_string())?,
                row.get::<i64>(1).map_err(|e| e.to_string())?,
                row.get::<i64>(2).map_err(|e| e.to_string())?,
                row.get::<Vec<u8>>(3).map_err(|e| e.to_string())?,
            ))
        })
        .transpose()
    })?
    else {
        return Ok(None);
    };
    let (Ok(first_frame), Ok(num), Ok(den)) = (
        u64::try_from(first_frame),
        u32::try_from(num),
        u32::try_from(den),
    ) else {
        return Ok(None);
    };
    let read_f32 = |s: &[u8]| f32::from_le_bytes(s.try_into().expect("4-byte f32"));
    if key.base.method == 1 {
        if bytes.len() % 36 != 0 {
            return Ok(None);
        }
        let source_transforms = bytes
            .as_chunks::<36>()
            .0
            .iter()
            .map(|chunk| {
                panko::Mat3::from_cols_array(&std::array::from_fn(|i| {
                    read_f32(&chunk[i * 4..i * 4 + 4])
                }))
            })
            .collect();
        return Ok(Some(StabilizationChunk::L1(
            shrimply_affine_l1_stabilization::StabilizationChunk {
                first_frame,
                frame_rate_numerator: num,
                frame_rate_denominator: den,
                source_transforms,
            },
        )));
    }
    let grid_width = key.base.mesh[1].clamp(2, 32) + 1;
    let grid_height = key.base.mesh[0].clamp(2, 32) + 1;
    let frame_bytes = grid_width as usize * grid_height as usize * 8;
    if frame_bytes == 0 || bytes.len() % frame_bytes != 0 {
        return Ok(None);
    }
    let source_offsets = bytes
        .chunks_exact(frame_bytes)
        .map(|frame| {
            frame
                .as_chunks::<8>()
                .0
                .iter()
                .map(|o| panko::Vec2::new(read_f32(&o[..4]), read_f32(&o[4..])))
                .collect()
        })
        .collect();
    Ok(Some(StabilizationChunk::MeshFlow(
        shrimply_mesh_flow_stabilization::StabilizationChunk {
            first_frame,
            frame_rate_numerator: num,
            frame_rate_denominator: den,
            grid_width,
            grid_height,
            source_offsets,
        },
    )))
}

fn push_f32s(buf: &mut Vec<u8>, values: impl IntoIterator<Item = f32>) {
    for v in values {
        buf.extend_from_slice(&v.to_le_bytes());
    }
}

fn db_store(conn: &Connection, key: &CacheKey, chunk: &StabilizationChunk) -> Result<(), String> {
    let (first_frame, num, den) = chunk.timing();
    let bytes = match chunk {
        StabilizationChunk::L1(c) => {
            let mut buf = Vec::with_capacity(c.source_transforms.len() * 36);
            for m in &c.source_transforms {
                push_f32s(&mut buf, m.to_cols_array());
            }
            buf
        }
        StabilizationChunk::MeshFlow(c) => {
            let count: usize = c.source_offsets.iter().map(Vec::len).sum();
            let mut buf = Vec::with_capacity(count * 8);
            for o in c.source_offsets.iter().flatten() {
                push_f32s(&mut buf, [o.x, o.y]);
            }
            buf
        }
    };
    let (file_size, modified_ns) = source_stamp(&key.base.source);
    db::run(async {
        conn.execute(
            "INSERT OR REPLACE INTO stabilization_chunks
             (cache_key, file_path, track_id, file_size, modified_ns, cache_version,
              chunk_index, first_frame, frame_rate_numerator, frame_rate_denominator, source_transforms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                database_key(key),
                key.base.source.path().to_string_lossy().into_owned(),
                i64::from(key.base.track_id),
                file_size,
                modified_ns,
                CACHE_VERSION,
                key.chunk_index.min(i64::MAX as u64) as i64,
                first_frame.min(i64::MAX as u64) as i64,
                i64::from(num),
                i64::from(den),
                bytes,
            ],
        )
        .await
        .map(|_| ())
        .map_err(|e| e.to_string())
    })
}

fn database_key(key: &CacheKey) -> String {
    use std::fmt::Write;
    let b = &key.base;
    let mut out = format!(
        "v{CACHE_VERSION}:{}#{}:{}",
        b.source.path().display(),
        b.track_id,
        b.source.cache_key(),
    );
    for v in [u32::from(b.method), b.crop_ratio]
        .into_iter()
        .chain(b.derivative_weights)
        .chain(b.mesh)
    {
        let _ = write!(out, ":{v:08x}");
    }
    let _ = write!(out, ":{}", key.chunk_index);
    out
}
