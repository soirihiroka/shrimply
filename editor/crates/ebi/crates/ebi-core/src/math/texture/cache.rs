//! Pure raster memoization uses the shared byte/entry-bounded resource cache.
use super::*;
use crate::cache::SharedCache;
use std::sync::atomic::{AtomicU64, Ordering};

static CACHE: SharedCache<String, Texture> = SharedCache::new(MAX_BYTES, 1024);
static HITS: AtomicU64 = AtomicU64::new(0);
static RASTERIZATIONS: AtomicU64 = AtomicU64::new(0);

pub(super) fn stream_digest(value: &impl Serialize, label: &str) -> Result<String, String> {
    let mut writer = shrimply_resource_pipeline::fingerprint::Writer::default();
    serde_json::to_writer(&mut writer, value).map_err(|e| format!("{label}: {e}"))?;
    Ok(writer.finish())
}

pub(super) fn key(operation: Op, args: &Arguments) -> Result<String, String> {
    let value = Value::Record(args.clone());
    stream_digest(
        &(operation, crate::value_key::ValueKey(&value)),
        "texture cache key",
    )
}

pub(super) fn get(key: &String) -> Option<Arc<Texture>> {
    CACHE.get(key).inspect(|_| {
        HITS.fetch_add(1, Ordering::Relaxed);
    })
}

pub(super) fn publish(key: String, texture: Arc<Texture>) -> Arc<Texture> {
    RASTERIZATIONS.fetch_add(1, Ordering::Relaxed);
    let bytes = texture
        .pixels()
        .len()
        .saturating_add(std::mem::size_of_val(texture.as_ref()))
        .saturating_add(512);
    CACHE.insert(key, texture, bytes)
}

#[derive(Clone, Copy, Debug)]
pub struct CacheStats {
    pub bytes: usize,
    pub entries: usize,
    pub hits: u64,
    pub rasterizations: u64,
}

pub fn cache_stats() -> CacheStats {
    let (bytes, entries) = CACHE.usage();
    CacheStats {
        bytes,
        entries,
        hits: HITS.load(Ordering::Relaxed),
        rasterizations: RASTERIZATIONS.load(Ordering::Relaxed),
    }
}

#[cfg(test)]
pub(super) fn clear() {
    CACHE.clear();
}
