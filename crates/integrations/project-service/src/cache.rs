use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock, Weak},
    time::SystemTime,
};

use shrimply_resource_pipeline::fingerprint;
use uuid::Uuid;

use crate::{MediaBlob, ProjectClient, RequestError};

const BLOCK_BYTES: u64 = 1024 * 1024;
const CACHE_BUDGET: u64 = 2 * 1024 * 1024 * 1024;

#[derive(Clone)]
pub struct MediaCache(Arc<DiskCache>);

struct DiskCache {
    root: PathBuf,
    fetching: Mutex<BTreeMap<PathBuf, Weak<Mutex<()>>>>,
}

impl MediaCache {
    pub fn shared() -> Result<Self, String> {
        static CACHE: OnceLock<MediaCache> = OnceLock::new();
        if let Some(cache) = CACHE.get() {
            return Ok(cache.clone());
        }
        let root = shrimply_path_core::cache_directory()?.join("shared-blob-cache");
        fs::create_dir_all(&root).map_err(|error| error.to_string())?;
        let cache = Self(Arc::new(DiskCache {
            root,
            fetching: Mutex::new(BTreeMap::new()),
        }));
        let lock = cache.lock().map_err(|error| error.to_string())?;
        if !cache.0.root.join("generation").is_file() {
            cache.rotate().map_err(|error| error.to_string())?;
        }
        drop(lock);
        Ok(CACHE.get_or_init(|| cache).clone())
    }

    pub fn cached_bytes(&self) -> io::Result<u64> {
        let _lock = self.lock()?;
        let bytes = self.entries()?.iter().map(|(_, length, _)| length).sum();
        Ok(bytes)
    }

    pub fn clear(&self) -> io::Result<()> {
        let _lock = self.lock()?;
        self.rotate()?;
        // Remove the original per-workspace range and complete media caches too.
        let legacy = self.0.root.with_file_name("shared-media");
        match fs::remove_dir_all(legacy) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error),
        }
    }

    fn lock(&self) -> io::Result<File> {
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(self.0.root.join("lock"))?;
        file.lock()?;
        Ok(file)
    }

    fn generation(&self) -> io::Result<PathBuf> {
        let generation = fs::read_to_string(self.0.root.join("generation"))?;
        let id = Uuid::parse_str(&generation).map_err(io::Error::other)?;
        Ok(self.0.root.join(id.to_string()))
    }

    fn rotate(&self) -> io::Result<()> {
        let id = Uuid::new_v4().to_string();
        fs::create_dir(self.0.root.join(&id))?;
        let mut marker = tempfile::NamedTempFile::new_in(&self.0.root)?;
        marker.write_all(id.as_bytes())?;
        marker.persist(self.0.root.join("generation"))?;
        for entry in fs::read_dir(&self.0.root)? {
            let entry = entry?;
            if entry.file_type()?.is_dir()
                && entry.file_name().to_str().is_some_and(|name| name != id)
            {
                fs::remove_dir_all(entry.path())?;
            }
        }
        Ok(())
    }

    fn entries(&self) -> io::Result<Vec<(PathBuf, u64, SystemTime)>> {
        fs::read_dir(self.generation()?)?
            .map(|entry| {
                let entry = entry?;
                let metadata = entry.metadata()?;
                Ok((entry.path(), metadata.len(), metadata.modified()?))
            })
            .collect()
    }

    fn trim(&self) -> io::Result<()> {
        let mut entries = self.entries()?;
        let mut total: u64 = entries.iter().map(|(_, length, _)| length).sum();
        if total > CACHE_BUDGET {
            entries.sort_unstable_by_key(|(_, _, used)| *used);
            for (path, length, _) in entries {
                fs::remove_file(path)?;
                total -= length;
                if total <= CACHE_BUDGET {
                    break;
                }
            }
        }
        Ok(())
    }

    fn read_block(&self, reader: &MediaReader, start: u64) -> io::Result<Vec<u8>> {
        let block = start / BLOCK_BYTES;
        let length = (reader.blob.length - start).min(BLOCK_BYTES) as usize;
        let (generation, path) = {
            let _lock = self.lock()?;
            let generation = self.generation()?;
            let path = generation.join(format!("{}-{block}.range", reader.key));
            if let Some(bytes) = read_cached(&path, length)? {
                return Ok(bytes);
            }
            (generation, path)
        };
        let fetch = {
            let mut fetching = self
                .0
                .fetching
                .lock()
                .expect("media cache fetch list poisoned");
            fetching.retain(|_, lock| lock.strong_count() > 0);
            fetching
                .get(&path)
                .and_then(Weak::upgrade)
                .unwrap_or_else(|| {
                    let lock = Arc::new(Mutex::new(()));
                    fetching.insert(path.clone(), Arc::downgrade(&lock));
                    lock
                })
        };
        let _fetch = fetch.lock().expect("media cache fetch lock poisoned");
        {
            let _lock = self.lock()?;
            if let Some(bytes) = read_cached(&path, length)? {
                return Ok(bytes);
            }
        }
        let bytes = reader
            .client
            .read_range(reader.project, &reader.blob, start, length)
            .map_err(io::Error::other)?;
        let _lock = self.lock()?;
        if generation == self.generation()? {
            let mut temporary = tempfile::NamedTempFile::new_in(generation)?;
            temporary.write_all(&bytes)?;
            temporary.persist(path)?;
            self.trim()?;
        }
        Ok(bytes)
    }
}

fn read_cached(path: &Path, length: usize) -> io::Result<Option<Vec<u8>>> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let mut bytes = Vec::with_capacity(length);
    (&file).take(length as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() != length {
        return Ok(None);
    }
    let _ = file.set_modified(SystemTime::now());
    Ok(Some(bytes))
}

/// Seekable immutable media. Only the active decoder block is held in memory.
pub struct MediaReader {
    client: ProjectClient,
    cache: MediaCache,
    project: Uuid,
    blob: MediaBlob,
    key: String,
    position: u64,
    active: Option<(u64, Vec<u8>)>,
}

impl MediaReader {
    pub(super) fn new(
        client: ProjectClient,
        endpoint: &str,
        project: Uuid,
        blob: MediaBlob,
        cache: MediaCache,
    ) -> Result<Self, RequestError> {
        if !shrimply_project_protocol::valid_digest(&blob.digest) {
            return Err(RequestError::Media(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid media digest",
            )));
        }
        let key = fingerprint::digest(format!("{endpoint}\n{}", blob.digest).as_bytes());
        Ok(Self {
            client,
            cache,
            project,
            blob,
            key,
            position: 0,
            active: None,
        })
    }
}

impl Read for MediaReader {
    fn read(&mut self, destination: &mut [u8]) -> io::Result<usize> {
        if self.position >= self.blob.length || destination.is_empty() {
            return Ok(0);
        }
        let start = self.position - self.position % BLOCK_BYTES;
        if self
            .active
            .as_ref()
            .is_none_or(|(offset, _)| *offset != start)
        {
            self.active = Some((start, self.cache.read_block(self, start)?));
        }
        let (_, block) = self.active.as_ref().expect("read initialized active block");
        let offset = (self.position - start) as usize;
        let copied = destination.len().min(block.len() - offset);
        destination[..copied].copy_from_slice(&block[offset..offset + copied]);
        self.position += copied as u64;
        Ok(copied)
    }
}

impl Seek for MediaReader {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        self.position = match position {
            SeekFrom::Start(position) => Some(position),
            SeekFrom::Current(offset) => self.position.checked_add_signed(offset),
            SeekFrom::End(offset) => self.blob.length.checked_add_signed(offset),
        }
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "invalid media seek"))?;
        Ok(self.position)
    }
}
