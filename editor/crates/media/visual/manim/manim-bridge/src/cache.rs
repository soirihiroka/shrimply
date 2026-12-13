use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

use hashbrown::HashMap;
use shrimply_asset::{Asset, AssetSnapshot};
use shrimply_manim_ir::CompiledAnimation;

use crate::Settings;

type Cache = HashMap<ManimAnimationKey, Arc<CompiledAnimation>>;
static CACHE: LazyLock<Mutex<Cache>> = LazyLock::new(Mutex::default);

fn lock_cache() -> MutexGuard<'static, Cache> {
    CACHE.lock().expect("Manim IR cache poisoned")
}

fn prune_stale(cache: &mut Cache, snapshot: &AssetSnapshot) {
    cache.retain(|cached, _| {
        cached.source.asset() != snapshot.asset() || &cached.source == snapshot
    });
}

#[derive(Clone, Eq, Hash, PartialEq)]
pub(super) struct ManimAnimationKey {
    source: AssetSnapshot,
    scene: String,
    width: u32,
    height: u32,
    fps: String,
    parameters: Vec<u8>,
}

pub(super) fn key(
    settings: &Settings,
    source: &AssetSnapshot,
) -> Result<ManimAnimationKey, String> {
    let mut parameters: Vec<_> = settings.parameters.iter().collect();
    parameters.sort_unstable_by_key(|(k, _)| *k);
    Ok(ManimAnimationKey {
        source: source.clone(),
        scene: settings.scene.clone(),
        width: settings.width,
        height: settings.height,
        fps: settings.fps.to_string(),
        parameters: rmp_serde::to_vec_named(&parameters)
            .map_err(|error| format!("encode Manim parameter cache key: {error}"))?,
    })
}

pub(super) fn get(key: &ManimAnimationKey) -> Result<Option<Arc<CompiledAnimation>>, String> {
    key.source.verify_current()?;
    let animation = {
        let mut cache = lock_cache();
        prune_stale(&mut cache, &key.source);
        cache.get(key).cloned()
    };
    if animation.is_some() {
        key.source.verify_current()?;
    }
    Ok(animation)
}

pub(super) fn store(
    key: ManimAnimationKey,
    animation: Arc<CompiledAnimation>,
) -> Arc<CompiledAnimation> {
    if !key.source.is_current() {
        return animation;
    }
    let mut cache = lock_cache();
    prune_stale(&mut cache, &key.source);
    if key.source.is_current() {
        cache.insert(key, animation.clone());
    }
    animation
}

pub(super) fn invalidate(source: &Asset) {
    lock_cache().retain(|key, _| key.source.asset() != source);
}
