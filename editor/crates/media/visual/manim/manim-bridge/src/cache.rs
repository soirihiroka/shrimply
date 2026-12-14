use std::hash::Hash;
use std::sync::{Arc, LazyLock, Mutex};

use hashbrown::HashMap;
use panko_core::Fraction;
use shrimply_asset::{Asset, AssetSnapshot};
use shrimply_manim_ir::CompiledAnimation;

use crate::Settings;

pub(super) static SCENES: LazyLock<SnapshotCache<AssetSnapshot, Vec<String>>> =
    LazyLock::new(|| SnapshotCache(Mutex::new(HashMap::new())));
pub(super) static ANIMATIONS: LazyLock<SnapshotCache<ManimAnimationKey, Arc<CompiledAnimation>>> =
    LazyLock::new(|| SnapshotCache(Mutex::new(HashMap::new())));

pub(super) trait SnapshotKey: Eq + Hash {
    fn snapshot(&self) -> &AssetSnapshot;
}

impl SnapshotKey for AssetSnapshot {
    fn snapshot(&self) -> &AssetSnapshot {
        self
    }
}

#[derive(Clone, Eq, Hash, PartialEq)]
pub(super) struct ManimAnimationKey {
    source: AssetSnapshot,
    scene: String,
    width: u32,
    height: u32,
    fps: Fraction,
    parameters: Vec<u8>,
}

impl ManimAnimationKey {
    pub(super) fn new(settings: &Settings, source: &AssetSnapshot) -> Result<Self, String> {
        let mut parameters: Vec<_> = settings.parameters.iter().collect();
        parameters.sort_unstable_by_key(|(k, _)| *k);
        Ok(Self {
            source: source.clone(),
            scene: settings.scene.clone(),
            width: settings.width,
            height: settings.height,
            fps: settings.fps,
            parameters: rmp_serde::to_vec_named(&parameters)
                .map_err(|e| format!("encode Manim parameter cache key: {e}"))?,
        })
    }
}

impl SnapshotKey for ManimAnimationKey {
    fn snapshot(&self) -> &AssetSnapshot {
        &self.source
    }
}

pub(super) struct SnapshotCache<K, V>(Mutex<HashMap<K, V>>);

impl<K: SnapshotKey, V: Clone> SnapshotCache<K, V> {
    fn prune(cache: &mut HashMap<K, V>, snapshot: &AssetSnapshot) {
        cache.retain(|k, _| {
            let s = k.snapshot();
            s.asset() != snapshot.asset() || s == snapshot
        });
    }

    pub(super) fn get(&self, key: &K) -> Option<V> {
        let mut cache = self.0.lock().expect("Manim cache poisoned");
        Self::prune(&mut cache, key.snapshot());
        cache.get(key).cloned()
    }

    pub(super) fn get_verified(&self, key: &K) -> Result<Option<V>, String> {
        key.snapshot().verify_current()?;
        let value = self.get(key);
        if value.is_some() {
            key.snapshot().verify_current()?;
        }
        Ok(value)
    }

    pub(super) fn store(&self, key: K, value: V) -> V {
        if key.snapshot().is_current() {
            let mut cache = self.0.lock().expect("Manim cache poisoned");
            Self::prune(&mut cache, key.snapshot());
            if key.snapshot().is_current() {
                cache.insert(key, value.clone());
            }
        }
        value
    }

    pub(super) fn invalidate(&self, source: &Asset) {
        self.0
            .lock()
            .expect("Manim cache poisoned")
            .retain(|k, _| k.snapshot().asset() != source);
    }
}
