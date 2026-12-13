pub mod encoder;
mod frames;
pub use frames::{render_and_encode, render_and_store_images};

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, MutexGuard};

use panko_core::Fraction;
use serde::{Deserialize, Serialize};
use shrimply_project_document::project::{
    CanvasSize, ItemAddress, Project, RepeatStrategy, Time, Transform, VideoItem, VideoItemContent,
    fraction_denominator, fraction_numerator,
};
use shrimply_resource_pipeline::JobContext;
use shrimply_resource_pipeline::baked_cache::BakedCache;
pub use shrimply_resource_pipeline::baked_cache::{BakeProgress as Progress, BakeStatus as Status};
use shrimply_visual_modifiers::{RasterModifierEffect, cache::CacheModifier};
use uuid::Uuid;

use crate::modifier_input::{extract_raster, find_raster_modifier, truncate_modifier_input};

const MANIFEST_NAME: &str = "manifest.json";
const CACHE_VERSION: u32 = 2;

#[derive(Clone, Copy, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Storage {
    #[default]
    Hevc,
    Images,
}

impl Storage {
    fn media_path(self, dir: &Path) -> PathBuf {
        dir.join(match self {
            Self::Hevc => "visual.mkv",
            Self::Images => "frames",
        })
    }
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
struct CacheKey {
    root: PathBuf,
    address: ItemAddress,
    modifier_id: Uuid,
}

pub struct BakeRequest {
    pub project: Project,
    pub address: ItemAddress,
    pub settings: CacheModifier,
    pub start: Time,
    pub duration: Time,
    pub first_frame: u64,
    pub total_frames: u64,
    pub width: u32,
    pub height: u32,
    pub coded_width: u32,
    pub coded_height: u32,
    pub output: PathBuf,
}

pub type BakeExecutor = fn(BakeRequest, &JobContext<Progress>) -> Result<(), String>;

struct BakeInput {
    project: Project,
    address: ItemAddress,
    start: Time,
    duration: Time,
    time_offset: Time,
    playback_speed: Fraction,
    settings: CacheModifier,
    executor: BakeExecutor,
    storage: Storage,
}

#[derive(Serialize, Deserialize)]
struct Manifest {
    version: u32,
    kind: String,
    width: u32,
    height: u32,
    coded_width: u32,
    coded_height: u32,
    duration: Time,
    time_offset: Time,
    playback_speed_numerator: i64,
    playback_speed_denominator: i64,
    fps_numerator: i64,
    fps_denominator: i64,
    #[serde(default)]
    storage: Storage,
    #[serde(default)]
    frame_origin: Time,
    #[serde(default)]
    total_frames: u64,
}

#[derive(Clone)]
struct ReadyEntry {
    path: PathBuf,
    width: u32,
    height: u32,
    duration: Time,
    time_offset: Time,
    playback_speed: Fraction,
    fps: Fraction,
    storage: Storage,
    frame_origin: Time,
    total_frames: u64,
}

static READY: LazyLock<Mutex<HashMap<CacheKey, ReadyEntry>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static CACHE: LazyLock<BakedCache<CacheKey, BakeInput>> = LazyLock::new(|| {
    BakedCache::builder("visual", cache_directory, bake_inner)
        .on_invalidate(|key| {
            lock_ready().remove(key);
        })
        .build()
});

fn lock_ready() -> MutexGuard<'static, HashMap<CacheKey, ReadyEntry>> {
    READY.lock().expect("visual modifier ready cache poisoned")
}

fn cache_effect(effect: &RasterModifierEffect) -> Option<&CacheModifier> {
    match effect {
        RasterModifierEffect::Cache(c) => Some(c),
        _ => None,
    }
}

pub fn status(address: &ItemAddress, modifier_id: Uuid) -> Status {
    CACHE.status(&cache_key(address, modifier_id), |key| {
        ready_entry(key).map(|_| ())
    })
}

pub fn bake(
    project: Project,
    address: ItemAddress,
    modifier_id: Uuid,
    executor: BakeExecutor,
) -> Result<(), String> {
    bake_with_storage(project, address, modifier_id, executor, Storage::Hevc)
}

pub fn bake_images(
    project: Project,
    address: ItemAddress,
    modifier_id: Uuid,
    executor: BakeExecutor,
) -> Result<(), String> {
    bake_with_storage(project, address, modifier_id, executor, Storage::Images)
}

fn bake_with_storage(
    project: Project,
    address: ItemAddress,
    modifier_id: Uuid,
    executor: BakeExecutor,
    storage: Storage,
) -> Result<(), String> {
    CACHE.bake(cache_key(&address, modifier_id), || {
        let input = bake_input(project, &address, modifier_id, executor, storage)?;
        let (first, end) = frame_range(input.start, input.duration, input.project.fps)?;
        Ok((input, end - first))
    })
}

pub fn invalidate(address: &ItemAddress, modifier_id: Uuid) -> Result<(), String> {
    CACHE.invalidate(&cache_key(address, modifier_id))
}

pub(crate) fn cancel_all() {
    CACHE.cancel_all();
}

pub fn effective_item_at(
    address: &ItemAddress,
    item: &VideoItem,
    canvas: CanvasSize,
    position: Time,
) -> Result<Option<VideoItem>, String> {
    if item.is_live() && !item.has_recorded_live_media() {
        return Ok(None);
    }
    let Some((index, entry)) = item.modifiers.iter().enumerate().rev().find_map(|(i, m)| {
        if !m.enabled || extract_raster(&m.effect, cache_effect).is_none() {
            return None;
        }
        let key = cache_key(address, m.id);
        cache_directory(&key)
            .exists()
            .then(|| ready_entry(&key).map(|entry| (i, entry)))
    }) else {
        return Ok(None);
    };
    let entry = entry?;
    let mut effective = item.clone();
    effective.content = VideoItemContent::Media;
    effective.track_id = 0;
    effective.alpha_mask_video = Some(1);
    effective.source_width = entry.width;
    effective.source_height = entry.height;
    effective.source_duration = entry.duration;
    effective.time_offset = entry.time_offset;
    effective.playback_speed = entry.playback_speed;
    effective.playback_fps = entry.fps;
    effective.repeat_strategy = if matches!(item.repeat_strategy, RepeatStrategy::Hold) {
        RepeatStrategy::Hold
    } else {
        RepeatStrategy::Empty
    };
    effective.file = if entry.storage == Storage::Images {
        let Some(source_time) =
            shrimply_project_document::project::video_source_time_at(&effective, position)
        else {
            return Ok(None);
        };
        let frame = panko_core::nonnegative_frame_index(
            source_time.saturating_sub(entry.frame_origin),
            entry.fps,
        )
        .ok_or("visual cache frame rate must be positive")?
        .min(entry.total_frames - 1);
        effective.content = VideoItemContent::Image;
        effective.alpha_mask_video = None;
        let path = entry.path.join(image_frame_name(frame));
        if !path.is_file() {
            return Err(format!("visual cache frame {frame} is missing"));
        }
        path.into()
    } else {
        entry.path.into()
    };
    effective.transform = Transform::fill(canvas);
    effective.default_transform = None;
    effective.motion_blur.enabled = false;
    effective.render_canvas_size = Some(canvas);
    for modifier in &mut effective.modifiers[..=index] {
        modifier.enabled = false;
    }
    Ok(Some(effective))
}

fn bake_input(
    mut project: Project,
    address: &ItemAddress,
    modifier_id: Uuid,
    executor: BakeExecutor,
    storage: Storage,
) -> Result<BakeInput, String> {
    let (start, end) = project
        .projected_item_times(address)
        .ok_or("visual cache item is outside its folded-sequence hosts")?;
    let item = project
        .video_item(address)
        .ok_or("visual cache item no longer exists")?;
    let (index, settings) = find_raster_modifier(item, modifier_id, cache_effect)
        .ok_or("selected visual modifier is not a cache")?;
    let settings = settings.clone();
    let duration = end.saturating_sub(start);
    if duration == Time::ZERO {
        return Err("cannot cache an empty visual item".into());
    }
    let item_start = item.start;
    let track = address.track();
    let timeline_start = project
        .sequence_time_to_timeline(&track, item_start)
        .ok_or("visual cache item has an invalid folded-sequence clock")?;
    let timeline_next = project
        .sequence_time_to_timeline(&track, item_start.saturating_add(Time::from_seconds(1)))
        .ok_or("visual cache item has an invalid folded-sequence clock")?;
    let playback_speed = timeline_next.signed_sub(timeline_start).seconds;
    if shrimply_project_document::project::playback_speed_is_zero(playback_speed) {
        return Err("visual cache item has a stopped folded-sequence clock".into());
    }
    let time_offset = timeline_start.signed_sub(start);
    truncate_modifier_input(&mut project, address, index)?;
    Ok(BakeInput {
        project,
        address: address.clone(),
        start,
        duration,
        time_offset,
        playback_speed,
        settings,
        executor,
        storage,
    })
}

fn bake_inner(
    key: CacheKey,
    input: BakeInput,
    context: &JobContext<Progress>,
) -> Result<(), String> {
    let _rendering = crate::workers::begin_rendering()?;
    if context.is_cancelled() {
        return Err("visual cache bake cancelled".into());
    }
    fs::create_dir_all(&key.root).map_err(|e| format!("could not create cache folder: {e}"))?;
    let temporary = tempfile::Builder::new()
        .prefix(&format!(".{}-", key.modifier_id.simple()))
        .tempdir_in(&key.root)
        .map_err(|e| format!("could not create temporary cache folder: {e}"))?;
    let width = input.project.canvas_size.width.max(1);
    let height = input.project.canvas_size.height.max(1);
    let (coded_width, coded_height) = (even(width), even(height));
    let fps = input.project.fps;
    let (first_frame, end_frame) = frame_range(input.start, input.duration, fps)?;
    let total = end_frame - first_frame;
    let output = input.storage.media_path(temporary.path());
    (input.executor)(
        BakeRequest {
            project: input.project,
            address: input.address,
            settings: input.settings,
            start: input.start,
            duration: input.duration,
            first_frame,
            total_frames: total,
            width,
            height,
            coded_width,
            coded_height,
            output: output.clone(),
        },
        context,
    )?;
    match input.storage {
        Storage::Hevc if !output.is_file() => {
            return Err("visual cache executor did not produce media".into());
        }
        Storage::Images => {
            for frame in 0..total {
                if !output.join(image_frame_name(frame)).is_file() {
                    return Err(format!(
                        "visual cache executor did not produce frame {frame}"
                    ));
                }
            }
        }
        _ => {}
    }
    let manifest = Manifest {
        version: CACHE_VERSION,
        kind: "visual".into(),
        width,
        height,
        coded_width,
        coded_height,
        duration: input.duration,
        time_offset: input.time_offset,
        playback_speed_numerator: fraction_numerator(input.playback_speed),
        playback_speed_denominator: fraction_denominator(input.playback_speed),
        fps_numerator: fraction_numerator(fps),
        fps_denominator: fraction_denominator(fps),
        storage: input.storage,
        frame_origin: panko_core::time_from_frame(first_frame, fps)
            .ok_or("cache frame rate must be positive")?
            .signed_sub(input.start),
        total_frames: total,
    };
    fs::write(
        temporary.path().join(MANIFEST_NAME),
        serde_json::to_vec(&manifest)
            .map_err(|e| format!("could not encode visual cache manifest: {e}"))?,
    )
    .map_err(|e| format!("could not write visual cache manifest: {e}"))?;
    CACHE.commit(&key, context, temporary.path())
}

fn ready_entry(key: &CacheKey) -> Result<ReadyEntry, String> {
    if let Some(entry) = lock_ready().get(key).cloned() {
        return Ok(entry);
    }
    let directory = cache_directory(key);
    let bytes = fs::read(directory.join(MANIFEST_NAME))
        .map_err(|e| format!("visual cache is missing its manifest: {e}"))?;
    let m: Manifest = serde_json::from_slice(&bytes)
        .map_err(|e| format!("visual cache manifest is invalid: {e}"))?;
    if m.version != CACHE_VERSION || m.kind != "visual" {
        return Err("visual cache version is unsupported; invalidate and rebake it".into());
    }
    if m.coded_width != even(m.width)
        || m.coded_height != even(m.height)
        || m.playback_speed_numerator == 0
        || m.playback_speed_denominator <= 0
        || m.fps_numerator <= 0
        || m.fps_denominator <= 0
    {
        return Err("visual cache manifest has an unsupported layout".into());
    }
    let path = m.storage.media_path(&directory);
    let missing = match m.storage {
        Storage::Hevc => !path.is_file(),
        Storage::Images => !path.is_dir() || m.total_frames == 0,
    };
    if missing {
        return Err("visual cache media is missing".into());
    }
    let entry = ReadyEntry {
        path,
        width: m.width,
        height: m.height,
        duration: m.duration,
        time_offset: m.time_offset,
        playback_speed: shrimply_project_document::project::fraction_new(
            m.playback_speed_numerator,
            m.playback_speed_denominator,
        ),
        fps: shrimply_project_document::project::fraction_new(m.fps_numerator, m.fps_denominator),
        storage: m.storage,
        frame_origin: m.frame_origin,
        total_frames: m.total_frames,
    };
    lock_ready().insert(key.clone(), entry.clone());
    Ok(entry)
}

fn cache_key(address: &ItemAddress, modifier_id: Uuid) -> CacheKey {
    CacheKey {
        root: shrimply_path_core::project_cache_directory(),
        address: address.clone(),
        modifier_id,
    }
}

fn cache_directory(key: &CacheKey) -> PathBuf {
    let mut dir = key.root.join(key.modifier_id.simple().to_string());
    for host in key.address.sequence_path() {
        dir.push(host.simple().to_string());
    }
    dir.push(key.address.track_id().simple().to_string());
    dir.push(key.address.item_id().simple().to_string());
    dir
}

const fn even(value: u32) -> u32 {
    value.saturating_add(value % 2)
}

fn frame_range(start: Time, duration: Time, fps: Fraction) -> Result<(u64, u64), String> {
    let first = panko_core::frame_count(start, fps).ok_or("cache frame rate must be positive")?;
    let end = panko_core::frame_count(start.saturating_add(duration), fps)
        .ok_or("cache frame rate must be positive")?;
    if first >= end {
        return Err("cannot cache an item shorter than one project frame".into());
    }
    Ok((first, end))
}

fn image_frame_name(frame: u64) -> String {
    format!("{frame}.png")
}
