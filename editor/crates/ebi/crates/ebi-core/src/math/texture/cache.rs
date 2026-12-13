//! Pure raster memoization uses the shared byte/entry-bounded resource cache.
use super::*;
use crate::cache::SharedCache;
use std::sync::atomic::{AtomicU64, Ordering};

const MAX_ENTRIES: usize = 1024;
const ENTRY_BYTES: usize = 512;
static CACHE: SharedCache<String, super::Texture> = SharedCache::new(MAX_BYTES, MAX_ENTRIES);
static HITS: AtomicU64 = AtomicU64::new(0);
static RASTERIZATIONS: AtomicU64 = AtomicU64::new(0);

pub(super) fn key(operation: Op, args: &Arguments) -> Result<String, String> {
    let value = Value::Record(args.clone());
    let mut writer = shrimply_resource_pipeline::fingerprint::Writer::default();
    serde_json::to_writer(
        &mut writer,
        &(operation, crate::value_key::ValueKey(&value)),
    )
    .map_err(|error| format!("texture cache key: {error}"))?;
    Ok(writer.finish())
}
pub(super) fn get(key: &String) -> Option<Arc<super::Texture>> {
    let value = CACHE.get(key);
    if value.is_some() {
        HITS.fetch_add(1, Ordering::Relaxed);
    }
    value
}
pub(super) fn publish(key: String, texture: Arc<super::Texture>) -> Arc<super::Texture> {
    RASTERIZATIONS.fetch_add(1, Ordering::Relaxed);
    let bytes = texture
        .pixels()
        .len()
        .saturating_add(std::mem::size_of_val(texture.as_ref()))
        .saturating_add(ENTRY_BYTES);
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
