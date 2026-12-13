//! Shared bounded resource cache; Ebi uses the same cache as native assets.
pub use shrimply_resource_pipeline::cache::Cache;
use std::{
    hash::Hash,
    sync::{Arc, Mutex, OnceLock, Weak},
};

/// Thread-safe static wrapper around a bounded `Cache<K, V>`.
pub struct SharedCache<K, V> {
    cell: OnceLock<Mutex<Cache<K, V>>>,
    max_bytes: usize,
    max_entries: usize,
}

impl<K: Eq + Hash + Clone, V> SharedCache<K, V> {
    pub const fn new(max_bytes: usize, max_entries: usize) -> Self {
        Self {
            cell: OnceLock::new(),
            max_bytes,
            max_entries,
        }
    }

    pub fn lock(&self) -> std::sync::MutexGuard<'_, Cache<K, V>> {
        self.cell
            .get_or_init(|| Mutex::new(Cache::new(self.max_bytes, self.max_entries)))
            .lock()
            .expect("resource cache poisoned")
    }

    pub fn get(&self, key: &K) -> Option<Arc<V>> {
        self.lock().get(key)
    }

    pub fn insert(&self, key: K, value: Arc<V>, bytes: usize) -> Arc<V> {
        let mut cache = self.lock();
        if let Some(existing) = cache.get(&key) {
            return existing;
        }
        cache.insert(key, value.clone(), bytes);
        value
    }

    pub fn get_or_try_insert_with<E>(
        &self,
        key: K,
        build: impl FnOnce() -> Result<(Arc<V>, usize), E>,
    ) -> Result<Arc<V>, E> {
        if let Some(existing) = self.get(&key) {
            return Ok(existing);
        }
        let (value, bytes) = build()?;
        Ok(self.insert(key, value, bytes))
    }

    pub fn usage(&self) -> (usize, usize) {
        self.lock().usage()
    }

    pub fn clear(&self) {
        self.lock().clear();
    }
}

/// Pointer-identity weak-guarded memo cache (`Arc::ptr_eq` checked on hit).
pub struct WeakCache<V> {
    cache: SharedCache<usize, V>,
}

impl<V> WeakCache<V> {
    pub const fn new(max_bytes: usize, max_entries: usize) -> Self {
        Self {
            cache: SharedCache::new(max_bytes, max_entries),
        }
    }

    pub fn get_or_try_insert<T: ?Sized, E>(
        &self,
        owner: &Arc<T>,
        matches: impl Fn(&V, &Arc<T>) -> bool,
        build: impl FnOnce() -> Result<(V, usize), E>,
    ) -> Result<Arc<V>, E> {
        let key = Arc::as_ptr(owner) as *const () as usize;
        if let Some(cached) = self.cache.get(&key)
            && matches(&cached, owner)
        {
            return Ok(cached);
        }
        let (value, bytes) = build()?;
        let value = Arc::new(value);
        self.cache.lock().insert(key, value.clone(), bytes);
        Ok(value)
    }
}

pub fn weak_matches<T: ?Sized>(weak: &Weak<T>, owner: &Arc<T>) -> bool {
    weak.upgrade().is_some_and(|live| Arc::ptr_eq(&live, owner))
}
