//! Portable font-environment identity and event subscriptions.
use serde::{Deserialize, Serialize};
use std::sync::{
    Arc, Mutex, OnceLock, RwLock, Weak,
    atomic::{AtomicU64, Ordering},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FontEpoch {
    pub revision: u64,
    pub serial: u32,
}

pub type FontChange = Arc<dyn Fn() + Send + Sync>;
type Subscribers = Mutex<Vec<Weak<dyn Fn() + Send + Sync>>>;
static SUBSCRIBERS: OnceLock<Subscribers> = OnceLock::new();

/// Keep the returned handle alive to receive registry changes. Dropped hosts
/// disappear on the next subscription/change, with no worker thread or polling.
pub fn subscribe(callback: FontChange) -> FontChange {
    let mut subscribers = SUBSCRIBERS
        .get_or_init(Default::default)
        .lock()
        .expect("font change subscribers lock died");
    subscribers.retain(|callback| callback.strong_count() > 0);
    subscribers.push(Arc::downgrade(&callback));
    callback
}

pub fn notify_subscribers() {
    let callbacks = {
        let mut subscribers = SUBSCRIBERS
            .get_or_init(Default::default)
            .lock()
            .expect("font change subscribers lock died");
        let mut callbacks = Vec::new();
        subscribers.retain(|callback| match callback.upgrade() {
            Some(callback) => {
                callbacks.push(callback);
                true
            }
            None => false,
        });
        callbacks
    };
    for callback in callbacks {
        callback();
    }
}

/// Application font files already validated by the application's font provider.
pub(crate) static APPLICATION_FILES: RwLock<Vec<std::path::PathBuf>> = RwLock::new(Vec::new());
pub(crate) static APPLICATION_REVISION: AtomicU64 = AtomicU64::new(0);
static SYSTEM_DIRECTORIES: OnceLock<Vec<std::path::PathBuf>> = OnceLock::new();
static CACHE_DIRECTORY: OnceLock<std::path::PathBuf> = OnceLock::new();

pub fn application_font_revision() -> u64 {
    APPLICATION_REVISION.load(Ordering::Acquire)
}

pub fn application_font_files(from: usize) -> Vec<std::path::PathBuf> {
    APPLICATION_FILES
        .read()
        .expect("application font registry poisoned")[from..]
        .to_vec()
}

pub fn set_host_font_resources(
    directories: &[std::path::PathBuf],
    cache: &std::path::Path,
) {
    let mut updated = false;
    if SYSTEM_DIRECTORIES.set(directories.to_vec()).is_ok() {
        updated = true;
    }
    if CACHE_DIRECTORY.set(cache.to_path_buf()).is_ok() {
        updated = true;
    }
    if updated {
        APPLICATION_REVISION.fetch_add(1, Ordering::Release);
        notify_subscribers();
    }
}

pub fn system_font_directories() -> Option<&'static [std::path::PathBuf]> {
    SYSTEM_DIRECTORIES.get().map(Vec::as_slice)
}

pub fn font_cache_directory() -> Option<&'static std::path::Path> {
    CACHE_DIRECTORY.get().map(std::path::PathBuf::as_path)
}
