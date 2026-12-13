use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, LazyLock, Mutex},
};

use rusqlite::{OptionalExtension, params};
use shrimply_project_document::project::{ItemAddress, Project, Time, VideoItem};
use shrimply_visual_modifiers::{RasterModifierEffect, sam2::Sam2Modifier};
use uuid::Uuid;

use crate::modifier_input::{
    MaskCache, extract_raster, find_raster_modifier, for_each_raster_modifier, render_input_hash,
    render_input_project,
};

pub mod analysis;

pub const MASK_SIZE: u32 = 256;
pub const MODEL_SIZE: u32 = 1024;
pub const MASK_LOGIT_QUANTIZATION_SCALE: f32 = 16.0;
const MASK_PIXELS: usize = MASK_SIZE as usize * MASK_SIZE as usize;
const MASK_CACHE_VERSION: i64 = 6;
const MASK_MEMORY_FRAMES: usize = 64;
const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS masks (
    cache_key TEXT NOT NULL,
    frame INTEGER NOT NULL,
    mask BLOB NOT NULL,
    cache_version INTEGER NOT NULL,
    updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY (cache_key, frame)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS analyses (
    cache_key TEXT PRIMARY KEY,
    completed_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
) WITHOUT ROWID;";

pub struct ResolvedMask {
    pub target: analysis::AnalysisTarget,
    pub modifier_id: Uuid,
    pub cache_key: String,
    pub frame: i64,
    pub threshold: f32,
    pub softness: f32,
    pub invert: bool,
    pub mask: Option<Arc<[i8]>>,
}

pub(super) fn sam2_effect(effect: &RasterModifierEffect) -> Option<&Sam2Modifier> {
    match effect {
        RasterModifierEffect::Sam2(m) => Some(m),
        _ => None,
    }
}

pub fn resolve(
    project: &Project,
    address: &ItemAddress,
    item: &VideoItem,
    position: Time,
    modifier_id: Uuid,
    modifier_index: usize,
    require_mask: bool,
) -> Result<Option<ResolvedMask>, String> {
    let modifier = item
        .modifiers
        .get(modifier_index)
        .ok_or("SAM2 modifier no longer exists")?;
    let Some(modifier) = extract_raster(&modifier.effect, sam2_effect) else {
        return Ok(None);
    };
    if modifier.points.is_empty() && modifier.box_prompt.is_none() {
        return Ok(None);
    }
    let frame = panko_core::frame_index(position, project.fps)
        .ok_or("project frame rate must be positive for SAM2 video tracking")?;
    let frame_position = panko_core::time_from_frame(frame as u64, project.fps)
        .ok_or("project frame rate must be positive for SAM2 video tracking")?;
    let prompt_time = shrimply_project_document::project::generated_item_time(item, frame_position)
        .unwrap_or(Time::ZERO);
    let cache_key = cache_key(project, address, modifier_id, modifier_index, modifier)?;
    let mask = Sam2MaskCache::shared().get(&cache_key, frame);
    if mask.is_none() && require_mask {
        return Err("Segment Anything 2 mask is unavailable; analyze it again".into());
    }
    Ok(Some(ResolvedMask {
        target: analysis::AnalysisTarget {
            address: address.clone(),
            modifier_id,
        },
        modifier_id,
        cache_key,
        frame,
        threshold: modifier.threshold.value_at(prompt_time),
        softness: modifier.softness.value_at(prompt_time).max(0.0),
        invert: modifier.invert,
        mask,
    }))
}

pub fn invalidate_item_analysis(
    address: &ItemAddress,
    item: &VideoItem,
    modifier_id: Uuid,
) -> bool {
    let Some((_, modifier)) = find_raster_modifier(item, modifier_id, sam2_effect) else {
        return false;
    };
    analysis::invalidate_if_stale(
        &analysis::AnalysisTarget {
            address: address.clone(),
            modifier_id,
        },
        modifier.analysis_generation,
        modifier.prompt_signature(),
    )
}

#[derive(Clone)]
pub(crate) struct Sam2MaskCache(MaskCache<i8>);

impl Sam2MaskCache {
    pub fn shared() -> Self {
        static CACHES: LazyLock<Mutex<HashMap<PathBuf, MaskCache<i8>>>> =
            LazyLock::new(|| Mutex::new(HashMap::new()));
        Self(MaskCache::shared_in(
            &CACHES,
            "sam2-masks.sqlite",
            MASK_MEMORY_FRAMES,
            SCHEMA,
        ))
    }

    pub fn get(&self, key: &str, frame: i64) -> Option<Arc<[i8]>> {
        self.0
            .get_or_load(key, frame, |conn| {
                let bytes = conn
                    .query_row(
                        "SELECT masks.mask FROM masks INNER JOIN analyses USING (cache_key)
                         WHERE masks.cache_key = ?1 AND frame = ?2 AND cache_version = ?3",
                        params![key, frame, MASK_CACHE_VERSION],
                        |row| row.get::<_, Vec<u8>>(0),
                    )
                    .optional()
                    .expect("read SAM2 mask cache");
                Ok(bytes
                    .filter(|b| b.len() == MASK_PIXELS)
                    .map(|b| b.into_iter().map(|v| v as i8).collect::<Arc<[i8]>>()))
            })
            .expect("read SAM2 mask cache")
    }

    pub fn clear_key(&self, key: &str) {
        self.0
            .clear_key(key, "SAM2")
            .expect("reset SAM2 analysis cache");
    }

    pub fn insert_batch(&self, key: &str, batch: &[(i64, Vec<u8>)]) -> Result<(), String> {
        if batch.is_empty() {
            return Ok(());
        }
        for (_, mask) in batch {
            if mask.len() != MASK_PIXELS {
                return Err(format!(
                    "invalid SAM2 mask length {}; expected {MASK_PIXELS}",
                    mask.len()
                ));
            }
        }
        self.0.with_store(|store| {
            let tx = store
                .connection
                .transaction()
                .map_err(|e| format!("begin SAM2 mask write: {e}"))?;
            {
                let mut stmt = tx
                    .prepare_cached(
                        "INSERT INTO masks (cache_key, frame, mask, cache_version, updated_at)
                         VALUES (?1, ?2, ?3, ?4, CURRENT_TIMESTAMP)
                         ON CONFLICT(cache_key, frame) DO UPDATE SET
                             mask = excluded.mask, cache_version = excluded.cache_version,
                             updated_at = CURRENT_TIMESTAMP",
                    )
                    .map_err(|e| format!("prepare SAM2 mask write: {e}"))?;
                for (frame, mask) in batch {
                    stmt.execute(params![key, frame, mask, MASK_CACHE_VERSION])
                        .map_err(|e| format!("write SAM2 mask cache: {e}"))?;
                }
            }
            tx.commit()
                .map_err(|e| format!("commit SAM2 mask write: {e}"))
        })
    }

    pub fn complete_analysis(&self, key: &str) {
        self.0.with_store(|store| {
            store
                .connection
                .execute(
                    "INSERT OR REPLACE INTO analyses (cache_key, completed_at) VALUES (?1, CURRENT_TIMESTAMP)",
                    params![key],
                )
                .expect("write SAM2 analysis completion");
        });
    }

    pub fn analysis_complete(&self, key: &str, frame_count: usize) -> bool {
        let Ok(frame_count) = i64::try_from(frame_count) else {
            return false;
        };
        self.0.with_store(|store| {
            store
                .connection
                .query_row(
                    "SELECT 1 FROM analyses WHERE cache_key = ?1
                       AND (SELECT COUNT(*) FROM masks WHERE masks.cache_key = analyses.cache_key) = ?3
                       AND (SELECT COUNT(*) FROM masks WHERE masks.cache_key = analyses.cache_key AND masks.cache_version = ?2) = ?3",
                    params![key, MASK_CACHE_VERSION, frame_count],
                    |_| Ok(()),
                )
                .optional()
                .expect("read SAM2 analysis completion")
                .is_some()
        })
    }
}

pub(crate) fn cache_key(
    project: &Project,
    address: &ItemAddress,
    modifier_id: Uuid,
    modifier_index: usize,
    modifier: &Sam2Modifier,
) -> Result<String, String> {
    let render_project = render_input_project(project, address, modifier_index)?;
    let hash = render_input_hash(&render_project, address, modifier.prompt_signature());
    Ok(format!(
        "{MASK_CACHE_VERSION}:{modifier_id}:{}:{hash:016x}:{}:{}",
        modifier.analysis_generation, project.canvas_size.width, project.canvas_size.height,
    ))
}

pub fn validate_cache(project: &Project) -> Result<(), String> {
    let cache = Sam2MaskCache::shared();
    for_each_raster_modifier(project, sam2_effect, |address, item, idx, id, sam2| {
        if sam2.points.is_empty() && sam2.box_prompt.is_none() {
            return Ok(true);
        }
        let key = cache_key(project, address, id, idx, sam2)?;
        let count = analysis::analysis_frame_count(project, address)?;
        if sam2.analysis_generation == 0 || !cache.analysis_complete(&key, count) {
            return Err(format!(
                "Segment Anything 2 on item {} must be analyzed before export",
                item.id
            ));
        }
        Ok(true)
    })
}
