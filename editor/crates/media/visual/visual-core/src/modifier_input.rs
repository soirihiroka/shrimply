use std::{
    borrow::Cow,
    collections::{HashMap, HashSet, hash_map::DefaultHasher},
    fs,
    hash::{Hash, Hasher},
    io,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex},
    thread,
    time::Duration,
};

use cached::{Cached, stores::LruCache};
use panko_core::Fraction;
use rusqlite::{Connection, params};
use shrimply_path_core::project_cache_directory;
use shrimply_project_document::project::{ItemAddress, Project, Time, TrackMut, VideoItem};
use shrimply_visual_modifiers::{ModifierEffect, RasterModifierEffect};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CaptureBranch {
    #[default]
    Normal,
    Item,
    Host,
}

pub fn capture_branch(target: &ItemAddress, address: &ItemAddress) -> CaptureBranch {
    if target == address {
        CaptureBranch::Item
    } else if target.sequence_path().starts_with(address.sequence_path())
        && target.sequence_path().get(address.sequence_path().len()) == Some(&address.item_id())
    {
        CaptureBranch::Host
    } else {
        CaptureBranch::Normal
    }
}

/// Modifier inputs include the source transform and preceding modifiers, but
/// exclude clip compositing and transitions. Ancestor hosts only carry timing.
pub fn capture_item(mut item: Cow<'_, VideoItem>, branch: CaptureBranch) -> Cow<'_, VideoItem> {
    if branch == CaptureBranch::Normal {
        return item;
    }
    use shrimply_property_model::timeline_value::TimelineBase;
    let value = item.to_mut();
    value.compositing.opacity.base = TimelineBase::Const(1.0);
    value.compositing.opacity.expression = None;
    value.compositing.blend_mode.base = TimelineBase::Const(Default::default());
    value.compositing.blend_mode.expression = None;
    value.compositing.alpha_mask = None;
    value.motion_blur.enabled = false;
    value.transitions = Default::default();
    if branch == CaptureBranch::Host {
        value.modifiers.clear();
        value.alpha_mask_video = None;
    }
    item
}

pub(crate) fn truncate_modifier_input(
    project: &mut Project,
    address: &ItemAddress,
    modifier_index: usize,
) -> Result<(), String> {
    let target_item_id = address.item_id();
    let TrackMut::Video(track) = project
        .track_mut(&address.track())
        .ok_or_else(|| "modifier input track no longer exists".to_string())?
    else {
        return Err("modifier input requires a video track".to_string());
    };
    for item in &mut track.items {
        if item
            .transitions
            .to_next
            .as_ref()
            .is_some_and(|transition| transition.target_item_id == target_item_id)
        {
            item.transitions.to_next = None;
        }
    }
    project
        .video_item_mut(address)
        .ok_or_else(|| "modifier input item no longer exists".to_string())?
        .modifiers
        .truncate(modifier_index);
    Ok(())
}

pub fn render_input_project(
    project: &Project,
    address: &ItemAddress,
    modifier_index: usize,
) -> Result<Project, String> {
    let mut render_project = project.clone();
    render_project.format_version = 0;
    render_project.name.clear();
    render_project.expanded_sequence_paths.clear();
    render_project.cursor_position = None;
    render_project.timeline_zoom = None;
    render_project.preview_guides = Box::default();
    truncate_modifier_input(&mut render_project, address, modifier_index)?;
    Ok(render_project)
}

struct HashWriter<'a>(&'a mut DefaultHasher);

impl io::Write for HashWriter<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.write(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub(crate) fn render_input_hash(
    render_project: &Project,
    address: &ItemAddress,
    prompt_signature: u64,
) -> u64 {
    let mut hasher = DefaultHasher::new();
    serde_json::to_writer(HashWriter(&mut hasher), render_project)
        .expect("serialize modifier render input project");
    let mut assets: Vec<_> = render_project
        .assets()
        .into_iter()
        .map(|asset| (asset.path().to_path_buf(), asset.snapshot().ok()))
        .collect();
    assets.sort_unstable_by(|left, right| left.0.cmp(&right.0));
    assets.hash(&mut hasher);
    address.hash(&mut hasher);
    prompt_signature.hash(&mut hasher);
    hasher.finish()
}

pub(crate) fn open_cache_db(filename: &str, wal: bool, schema: &str) -> Result<Connection, String> {
    open_cache_db_at(&project_cache_directory().join(filename), wal, schema)
}

pub(crate) fn open_cache_db_at(path: &Path, wal: bool, schema: &str) -> Result<Connection, String> {
    fs::create_dir_all(path.parent().unwrap_or_else(|| Path::new(".")))
        .map_err(|e| format!("create cache directory: {e}"))?;
    let conn = Connection::open(path).map_err(|e| format!("open cache {}: {e}", path.display()))?;
    conn.busy_timeout(Duration::from_secs(5))
        .map_err(|e| format!("configure cache timeout: {e}"))?;
    if wal {
        conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;")
            .map_err(|e| format!("configure cache WAL: {e}"))?;
    }
    if !schema.is_empty() {
        conn.execute_batch(schema)
            .map_err(|e| format!("initialize cache schema: {e}"))?;
    }
    Ok(conn)
}

pub(crate) fn rgba_byte_len(width: u32, height: u32) -> Result<usize, String> {
    usize::try_from(width)
        .ok()
        .and_then(|w| usize::try_from(height).ok().and_then(|h| w.checked_mul(h)))
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or_else(|| "RGBA frame dimensions overflow".to_string())
}

pub(crate) fn display_compute_error(error: String) -> String {
    if error.starts_with("Compute server connection failed") {
        "Compute server connection failed".to_string()
    } else {
        error
    }
}

pub(crate) fn poll_frame<T>(
    mut is_cancelled: impl FnMut() -> bool,
    mut poll: impl FnMut() -> Result<Option<T>, String>,
) -> Result<Option<T>, String> {
    loop {
        if is_cancelled() {
            return Ok(None);
        }
        if let Some(frame) = poll()? {
            return Ok(Some(frame));
        }
        thread::sleep(Duration::from_millis(1));
    }
}

pub(crate) fn collect_analysis_frames(
    fps: Fraction,
    start: Time,
    end: Time,
    clamp_start: bool,
    mut map: impl FnMut(Time) -> Result<Option<(Time, i64)>, String>,
) -> Result<Vec<(Time, Time, i64)>, String> {
    let timeline_frames =
        panko_core::frame_range(start, end, fps).ok_or("project frame rate must be positive")?;
    let mut seen = HashSet::new();
    let mut frames = Vec::new();
    for timeline_frame in timeline_frames {
        let mut timeline_position =
            panko_core::time_from_frame(timeline_frame, fps).ok_or("invalid project frame rate")?;
        if clamp_start {
            timeline_position = timeline_position.max(start);
        }
        let Some((sequence_position, cache_frame)) = map(timeline_position)? else {
            continue;
        };
        if seen.insert(cache_frame) {
            frames.push((timeline_position, sequence_position, cache_frame));
        }
    }
    if frames.is_empty() {
        return Err("cannot analyze an item shorter than one visible project frame".into());
    }
    Ok(frames)
}

pub(crate) fn extract_raster<'a, T>(
    effect: &'a ModifierEffect,
    extract: fn(&RasterModifierEffect) -> Option<&T>,
) -> Option<&'a T> {
    let ModifierEffect::Raster(raster) = effect else {
        return None;
    };
    extract(raster)
}

pub(crate) fn find_raster_modifier<'a, T>(
    item: &'a VideoItem,
    modifier_id: Uuid,
    extract: fn(&RasterModifierEffect) -> Option<&T>,
) -> Option<(usize, &'a T)> {
    item.modifiers
        .iter()
        .enumerate()
        .find(|(_, m)| m.id == modifier_id)
        .and_then(|(index, m)| Some((index, extract_raster(&m.effect, extract)?)))
}

pub(crate) fn for_each_raster_modifier<T>(
    project: &Project,
    extract: fn(&RasterModifierEffect) -> Option<&T>,
    mut visit: impl FnMut(&ItemAddress, &VideoItem, usize, Uuid, &T) -> Result<bool, String>,
) -> Result<(), String> {
    for address in crate::sequence::video_item_addresses(project)? {
        let item = project
            .video_item(&address)
            .ok_or_else(|| format!("modifier item {} no longer exists", address.item_id()))?;
        for (index, modifier) in item.modifiers.iter().enumerate() {
            if !modifier.enabled {
                continue;
            }
            let Some(data) = extract_raster(&modifier.effect, extract) else {
                continue;
            };
            if !visit(&address, item, index, modifier.id, data)? {
                return Ok(());
            }
        }
    }
    Ok(())
}

pub(crate) struct MaskStore<T> {
    pub memory: LruCache<(String, i64), Arc<[T]>>,
    pub connection: Connection,
}

impl<T> MaskStore<T> {
    pub fn open(path: &Path, memory_frames: usize, schema: &str) -> Result<Self, String> {
        Ok(Self {
            memory: LruCache::builder()
                .max_size(memory_frames)
                .build()
                .expect("valid mask memory cache size"),
            connection: open_cache_db_at(path, true, schema)?,
        })
    }

    pub fn clear_key(&mut self, key: &str, label: &str) -> Result<(), String> {
        self.memory.retain(|(stored, _), _| stored != key);
        let tx = self
            .connection
            .transaction()
            .map_err(|e| format!("begin {label} cache reset: {e}"))?;
        tx.execute("DELETE FROM analyses WHERE cache_key = ?1", params![key])
            .and_then(|_| tx.execute("DELETE FROM masks WHERE cache_key = ?1", params![key]))
            .map_err(|e| format!("reset {label} mask cache: {e}"))?;
        tx.commit()
            .map_err(|e| format!("commit {label} cache reset: {e}"))
    }
}

pub(crate) struct MaskCache<T> {
    store: Arc<Mutex<MaskStore<T>>>,
}

impl<T> Clone for MaskCache<T> {
    fn clone(&self) -> Self {
        Self {
            store: Arc::clone(&self.store),
        }
    }
}

impl<T> MaskCache<T> {
    pub fn shared_in(
        registry: &'static LazyLock<Mutex<HashMap<PathBuf, Self>>>,
        filename: &str,
        memory_frames: usize,
        schema: &str,
    ) -> Self {
        let path = project_cache_directory().join(filename);
        registry
            .lock()
            .expect("mask cache registry lock poisoned")
            .entry(path.clone())
            .or_insert_with(|| Self::open(&path, memory_frames, schema).expect("open mask cache"))
            .clone()
    }

    pub fn open(path: &Path, memory_frames: usize, schema: &str) -> Result<Self, String> {
        Ok(Self {
            store: Arc::new(Mutex::new(MaskStore::open(path, memory_frames, schema)?)),
        })
    }

    pub fn with_store<R>(&self, f: impl FnOnce(&mut MaskStore<T>) -> R) -> R {
        f(&mut self.store.lock().expect("mask cache lock poisoned"))
    }

    pub fn get_or_load(
        &self,
        key: &str,
        frame: i64,
        load: impl FnOnce(&Connection) -> Result<Option<Arc<[T]>>, String>,
    ) -> Result<Option<Arc<[T]>>, String> {
        let mut store = self.store.lock().expect("mask cache lock poisoned");
        let lookup = (key.to_string(), frame);
        if let Some(mask) = store.memory.cache_get(&lookup).cloned() {
            return Ok(Some(mask));
        }
        let Some(mask) = load(&store.connection)? else {
            return Ok(None);
        };
        store.memory.cache_set(lookup, mask.clone());
        Ok(Some(mask))
    }

    pub fn clear_key(&self, key: &str, label: &str) -> Result<(), String> {
        self.with_store(|s| s.clear_key(key, label))
    }

    pub fn insert_batch(
        &self,
        key: &str,
        version: u32,
        sql: &str,
        label: &str,
        batch: &[(i64, Vec<u8>)],
    ) -> Result<(), String> {
        if batch.is_empty() {
            return Ok(());
        }
        self.with_store(|store| {
            let tx = store
                .connection
                .transaction()
                .map_err(|e| format!("begin {label} write: {e}"))?;
            {
                let mut stmt = tx
                    .prepare_cached(sql)
                    .map_err(|e| format!("prepare {label} write: {e}"))?;
                for (frame, data) in batch {
                    stmt.execute(params![key, frame, data, version])
                        .map_err(|e| format!("write {label} cache: {e}"))?;
                }
            }
            tx.commit()
                .map_err(|e| format!("commit {label} write: {e}"))
        })
    }
}
