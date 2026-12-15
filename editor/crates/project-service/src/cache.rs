use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock, Weak},
    time::SystemTime,
};

use tokio::{sync::Mutex as AsyncMutex, task::spawn_blocking};
use uuid::Uuid;

use crate::{RequestError, write_atomic};

pub(super) const BLOCK_BYTES: u64 = 1024 * 1024;
const CACHE_BUDGET: u64 = 2 * 1024 * 1024 * 1024;

#[derive(Clone)]
pub struct MediaCache(Arc<DiskCache>);

struct DiskCache {
    root: PathBuf,
    fetching: Mutex<BTreeMap<String, Weak<AsyncMutex<()>>>>,
}

impl MediaCache {
    pub fn shared() -> Result<Self, String> {
        static CACHE: OnceLock<MediaCache> = OnceLock::new();
        if let Some(cache) = CACHE.get() {
            return Ok(cache.clone());
        }
        let root = shrimply_path_core::cache_directory()?.join("shared-blob-cache");
        let cache = Self(Arc::new(DiskCache {
            root,
            fetching: Mutex::default(),
        }));
        Ok(CACHE.get_or_init(|| cache).clone())
    }

    pub fn cached_bytes(&self) -> io::Result<u64> {
        self.with_generation(|generation| {
            Ok(Self::entries(generation)?
                .iter()
                .map(|(_, len, _)| len)
                .sum())
        })
    }

    pub fn clear(&self) -> io::Result<()> {
        let _lock = self.lock()?;
        self.rotate()
    }

    fn with_generation<T>(&self, f: impl FnOnce(&Path) -> io::Result<T>) -> io::Result<T> {
        let _lock = self.lock()?;
        f(&self.generation()?)
    }

    fn lock(&self) -> io::Result<File> {
        if !self.0.root.is_dir() {
            fs::create_dir_all(&self.0.root)?;
        }
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(self.0.root.join("lock"))?;
        file.lock()?;
        if !self.0.root.join("generation").is_file() {
            self.rotate()?;
        }
        Ok(file)
    }

    fn generation(&self) -> io::Result<PathBuf> {
        let id = Uuid::parse_str(&fs::read_to_string(self.0.root.join("generation"))?)
            .map_err(io::Error::other)?;
        Ok(self.0.root.join(id.to_string()))
    }

    fn rotate(&self) -> io::Result<()> {
        let id = Uuid::new_v4().to_string();
        fs::create_dir(self.0.root.join(&id))?;
        write_atomic(&self.0.root.join("generation"), false, |f| {
            f.write_all(id.as_bytes())
        })?;
        for entry in fs::read_dir(&self.0.root)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() && entry.file_name().to_str().is_some_and(|n| n != id) {
                fs::remove_dir_all(entry.path())?;
            }
        }
        Ok(())
    }

    fn entries(generation: &Path) -> io::Result<Vec<(PathBuf, u64, SystemTime)>> {
        fs::read_dir(generation)?
            .map(|entry| {
                let entry = entry?;
                let meta = entry.metadata()?;
                Ok((entry.path(), meta.len(), meta.modified()?))
            })
            .collect()
    }

    fn trim(generation: &Path) -> io::Result<()> {
        const CAPACITY: usize = (CACHE_BUDGET / BLOCK_BYTES) as usize;
        const HEADROOM: usize = 128;
        if fs::read_dir(generation)?.take(CAPACITY + 1).count() > CAPACITY {
            let mut entries = Self::entries(generation)?;
            entries.sort_unstable_by_key(|(_, _, used)| *used);
            for (path, _, _) in entries
                .iter()
                .take(entries.len().saturating_sub(CAPACITY - HEADROOM))
            {
                fs::remove_file(path)?;
            }
        }
        Ok(())
    }

    pub(super) async fn read_block(
        &self,
        key: &str,
        start: u64,
        length: usize,
        fetch: impl Future<Output = Result<Vec<u8>, RequestError>>,
    ) -> io::Result<Arc<[u8]>> {
        let name = format!("{key}-{}.range", start / BLOCK_BYTES);
        let lock = {
            let mut fetching = self
                .0
                .fetching
                .lock()
                .expect("media cache fetch list poisoned");
            fetching.retain(|_, lock| lock.strong_count() > 0);
            fetching
                .get(&name)
                .and_then(Weak::upgrade)
                .unwrap_or_else(|| {
                    let lock = Arc::new(AsyncMutex::new(()));
                    fetching.insert(name.clone(), Arc::downgrade(&lock));
                    lock
                })
        };
        let _fetch = lock.lock().await;
        // File locks and atomic renames must stay together, off the async executor.
        let cache = self.clone();
        let initial = spawn_blocking(move || {
            cache.with_generation(|generation| {
                let path = generation.join(name);
                Ok((read_cached(&path, length)?, path))
            })
        })
        .await?;
        let path = match initial {
            Ok((Some(bytes), _)) => return Ok(bytes.into()),
            Ok((None, path)) => Some(path),
            Err(error) => {
                eprintln!("Could not read project media cache: {error}");
                None
            }
        };
        let bytes: Arc<[u8]> = fetch.await.map_err(io::Error::other)?.into();
        if let Some(path) = path {
            let cache = self.clone();
            let data = bytes.clone();
            if let Err(error) = spawn_blocking(move || {
                cache.with_generation(|current| {
                    if path.parent() == Some(current) {
                        write_atomic(&path, false, |f| f.write_all(&data))?;
                        Self::trim(current)?;
                    }
                    Ok(())
                })
            })
            .await?
            {
                eprintln!("Could not write project media cache: {error}");
            }
        }
        Ok(bytes)
    }
}

fn read_cached(path: &Path, length: usize) -> io::Result<Option<Vec<u8>>> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let mut bytes = Vec::with_capacity(length);
    (&file).take(length as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() != length {
        return Ok(None);
    }
    let _ = file.set_modified(SystemTime::now());
    Ok(Some(bytes))
}
