use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, LazyLock, Mutex},
};

use shrimply_project_document::project::{ItemAddress, Project, Time, VideoItem};
use shrimply_rpc::db::{self, params};
use shrimply_visual_modifiers::{RasterModifierEffect, sam2::Sam2Modifier};
use uuid::Uuid;

use crate::modifier_input::{
    MaskCache, find_raster_modifier, for_each_raster_modifier, render_input_hash,
    render_input_project,
};

pub mod analysis;

pub use crate::masks::{MASK_LOGIT_QUANTIZATION_SCALE, MASK_SIZE};
pub const MODEL_SIZE: u32 = 1024;
const MASK_PIXELS: usize = MASK_SIZE as usize * MASK_SIZE as usize;
use crate::masks::MASK_CACHE_VERSION;
const MASK_MEMORY_FRAMES: usize = 64;
const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS masks (
    cache_key TEXT NOT NULL,
    frame INTEGER NOT NULL,
    mask BLOB NOT NULL,
    cache_version INTEGER NOT NULL,
    updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY (cache_key, frame)
);
CREATE TABLE IF NOT EXISTS analyses (
    cache_key TEXT PRIMARY KEY,
    completed_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);";

pub use crate::masks::{Sam2Mask as ResolvedMask, sam2 as resolve};

pub(super) fn sam2_effect(effect: &RasterModifierEffect) -> Option<&Sam2Modifier> {
    match effect {
        RasterModifierEffect::Sam2(m) => Some(m),
        _ => None,
    }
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
                let bytes = db::run(async {
                    db::query_optional(
                        conn,
                        "SELECT masks.mask FROM masks INNER JOIN analyses USING (cache_key)
                         WHERE masks.cache_key = ?1 AND frame = ?2 AND cache_version = ?3",
                        params![key, frame, MASK_CACHE_VERSION],
                    )
                    .await
                    .map_err(|e| e.to_string())?
                    .map(|row| row.get::<Vec<u8>>(0).map_err(|e| e.to_string()))
                    .transpose()
                })?;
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
        for (_, mask) in batch {
            if mask.len() != MASK_PIXELS {
                return Err(format!(
                    "invalid SAM2 mask length {}; expected {MASK_PIXELS}",
                    mask.len()
                ));
            }
        }
        self.0.insert_batch(
            key,
            MASK_CACHE_VERSION,
            "INSERT INTO masks (cache_key, frame, mask, cache_version, updated_at)
             VALUES (?1, ?2, ?3, ?4, CURRENT_TIMESTAMP)
             ON CONFLICT(cache_key, frame) DO UPDATE SET
                 mask = excluded.mask, cache_version = excluded.cache_version,
                 updated_at = CURRENT_TIMESTAMP",
            "SAM2 mask",
            batch,
        )
    }

    pub fn complete_analysis(&self, key: &str) {
        self.0.with_store(|store| {
            db::run(async {
                store
                    .connection
                    .execute(
                        "INSERT OR REPLACE INTO analyses (cache_key, completed_at) VALUES (?1, CURRENT_TIMESTAMP)",
                        params![key],
                    )
                    .await
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            })
            .expect("write SAM2 analysis completion");
        });
    }

    pub fn analysis_complete(&self, key: &str, frame_count: usize) -> bool {
        let Ok(frame_count) = i64::try_from(frame_count) else {
            return false;
        };
        self.0.with_store(|store| {
            db::run(async {
                db::query_optional(
                    &store.connection,
                    "SELECT 1 FROM analyses WHERE cache_key = ?1
                       AND (SELECT COUNT(*) FROM masks WHERE masks.cache_key = analyses.cache_key) = ?3
                       AND (SELECT COUNT(*) FROM masks WHERE masks.cache_key = analyses.cache_key AND masks.cache_version = ?2) = ?3",
                    params![key, MASK_CACHE_VERSION, frame_count],
                )
                .await
                .map(|row| row.is_some())
                .map_err(|e| e.to_string())
            })
            .expect("read SAM2 analysis completion")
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
