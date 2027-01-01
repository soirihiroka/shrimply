#[cfg(not(target_arch = "wasm32"))]
mod materialize;
pub mod remote;
#[cfg(not(target_arch = "wasm32"))]
pub use materialize::{MaterializedFile, PendingFile};

use std::collections::{BTreeMap, HashMap, HashSet, hash_map::DefaultHasher};
use std::fmt;
use std::fs;
use std::hash::{Hash, Hasher};
use std::io::{self, Read, Seek, Write};
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, RwLock, Weak, mpsc};
use std::thread;
use std::time::{Duration, UNIX_EPOCH};

use async_channel::{Receiver, Sender, TrySendError};
use notify::{Config, Event, PollWatcher, RecursiveMode, Watcher};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Keep compound media suffixes intact even for partially downloaded files.
pub fn media_extension(path: &Path) -> Option<&str> {
    let mut path = path;
    if path.extension()?.eq_ignore_ascii_case("part") {
        path = Path::new(path.file_stem()?);
    }
    let ext = path.extension()?.to_str()?;
    if ext.eq_ignore_ascii_case("gz")
        && Path::new(path.file_stem()?)
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("xcf"))
    {
        return Some("xcf.gz");
    }
    Some(ext)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayeredFormat {
    Psd,
    Krita,
    Ora,
    Xcf,
    Aseprite,
    Pdn,
    Clip,
    Procreate,
    Sai,
    Exr,
    Tiff,
}

impl LayeredFormat {
    pub fn from_extension(ext: &str) -> Option<Self> {
        Some(match ext {
            "psd" | "psb" => Self::Psd,
            "kra" => Self::Krita,
            "ora" => Self::Ora,
            "xcf" | "xcfgz" | "xcf.gz" => Self::Xcf,
            "ase" | "aseprite" => Self::Aseprite,
            "pdn" => Self::Pdn,
            "clip" => Self::Clip,
            "procreate" => Self::Procreate,
            "sai" | "sai2" => Self::Sai,
            "exr" => Self::Exr,
            "tif" | "tiff" => Self::Tiff,
            _ => return None,
        })
    }
}

const WATCH_COALESCE_WINDOW: Duration = Duration::from_millis(50);
const WATCH_POLL_INTERVAL: Duration = Duration::from_secs(2);

#[derive(Clone, Default)]
pub struct Asset {
    path: PathBuf,
    project_path: Option<Arc<str>>,
    source: Source,
    #[cfg(target_arch = "wasm32")]
    browser_length: Option<u64>,
    #[cfg(target_arch = "wasm32")]
    browser_media: Option<Arc<dyn std::any::Any + Send + Sync>>,
    #[cfg(target_arch = "wasm32")]
    pub browser_mime: Option<Arc<str>>,
    metadata: Option<Arc<MetadataSource>>,
}

/// External input paths are filesystem paths unless they explicitly name a
/// project file. A project key never identifies a host filesystem location.
#[derive(Clone, Copy, Debug)]
pub enum FileReference<'a> {
    Local(&'a Path),
    Project(&'a str),
}

impl<'a> FileReference<'a> {
    pub fn parse(input: &'a str) -> Self {
        match input.strip_prefix("project:/") {
            Some(path) => Self::Project(path),
            None => Self::Local(Path::new(input)),
        }
    }
    /// Resolve a media input without touching the filesystem or starting a download.
    pub fn resolve(self, files: &BTreeMap<String, Asset>) -> Result<Asset, String> {
        match self {
            Self::Local(path) => Ok(Asset::new(path)),
            Self::Project(path) => Asset::from_project(files, path)
                .ok_or_else(|| format!("unknown project asset {path:?}")),
        }
    }
}

/// A read-only view for resource loaders. Text and media keep their own storage.
#[derive(Clone, Debug, Default, Eq)]
pub struct ProjectSources {
    pub text: Arc<BTreeMap<String, Arc<str>>>,
    pub assets: Arc<BTreeMap<String, Asset>>,
    pub asset_revision: u64,
    pub http: Option<ProjectHttpAssets>,
}

impl ProjectSources {
    pub fn project_file(&self, path: &str) -> Result<Asset, String> {
        Asset::from_project(&self.assets, path)
            .or_else(|| {
                self.text.get(path).map(|text| {
                    Asset::from_bytes(path, text.as_bytes().to_vec()).with_project_path(path)
                })
            })
            .ok_or_else(|| format!("unknown project file {path:?}"))
    }
}

impl PartialEq for ProjectSources {
    fn eq(&self, other: &Self) -> bool {
        self.asset_revision == other.asset_revision
            && self.http == other.http
            && (Arc::ptr_eq(&self.text, &other.text) || self.text == other.text)
            && (Arc::ptr_eq(&self.assets, &other.assets) || self.assets == other.assets)
    }
}

type Load<T> = std::pin::Pin<Box<dyn Future<Output = Result<T, String>> + Send>>;
type HttpResolver = dyn Fn(&str) -> Load<Asset> + Send + Sync;

#[derive(Clone)]
pub struct ProjectHttpAssets {
    identity: Arc<str>,
    resolve: Arc<HttpResolver>,
}

impl ProjectHttpAssets {
    pub fn new<F: Future<Output = Result<Asset, String>> + Send + 'static>(
        identity: impl Into<Arc<str>>,
        resolve: impl Fn(&str) -> F + Send + Sync + 'static,
    ) -> Self {
        Self {
            identity: identity.into(),
            resolve: Arc::new(move |url| Box::pin(resolve(url))),
        }
    }

    pub async fn resolve(&self, url: &str) -> Result<Asset, String> {
        (self.resolve)(url).await
    }
}

impl fmt::Debug for ProjectHttpAssets {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.identity.fmt(f)
    }
}

impl PartialEq for ProjectHttpAssets {
    fn eq(&self, other: &Self) -> bool {
        self.identity == other.identity
    }
}

impl Eq for ProjectHttpAssets {}

struct MetadataSource {
    #[cfg(not(target_arch = "wasm32"))]
    load: Box<dyn Fn() -> Load<Vec<u8>> + Send + Sync>,
    #[cfg(not(target_arch = "wasm32"))]
    loaded: shrimply_dependency_queue::Deferred<Arc<Vec<u8>>>,
}

/// A random-access asset input, independent of the local filesystem.
pub trait ReadSeek: Read + Seek + Send {}
impl<T: Read + Seek + Send> ReadSeek for T {}

// A manifest key must never fall back to a file in the working directory.
#[derive(Clone)]
enum Source {
    ProjectReference,
    Local(Arc<OnceLock<Arc<Entry>>>),
    Reader(Arc<ReaderSource>),
    #[cfg(not(target_arch = "wasm32"))]
    Remote(Arc<remote::Ranges>),
}

impl Default for Source {
    fn default() -> Self {
        Self::Local(Arc::default())
    }
}

struct ReaderSource {
    #[cfg(not(target_arch = "wasm32"))]
    staged: materialize::Staging,
    length: u64,
    open: Box<dyn Fn() -> io::Result<Box<dyn ReadSeek>> + Send + Sync>,
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct AssetSnapshot {
    asset: Asset,
    version: Version,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
struct Version {
    revision: u64,
    fingerprint: Fingerprint,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
enum Fingerprint {
    Missing,
    Immutable {
        len: u64,
    },
    Present {
        len: u64,
        modified_ns: i128,
        #[cfg(unix)]
        identity: (u64, u64, i64, i64),
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AssetChange {
    pub path: PathBuf,
    pub revision: u64,
}

struct Entry {
    id: u64,
    path: PathBuf,
    watched_directory: PathBuf,
    version: RwLock<Version>,
}

enum WatchOp {
    Watch(PathBuf),
    Unwatch(PathBuf),
}

struct Registry {
    watch_tx: mpsc::Sender<WatchOp>,
    entries: HashMap<PathBuf, Weak<Entry>>,
    watched_directories: HashMap<PathBuf, usize>,
    next_id: u64,
}

static REGISTRY: OnceLock<Result<Mutex<Registry>, String>> = OnceLock::new();
static SUBSCRIBERS: Mutex<Vec<Sender<AssetChange>>> = Mutex::new(Vec::new());

pub(crate) fn read_limited(
    reader: impl Read,
    max_bytes: usize,
    capacity: usize,
) -> io::Result<Option<Vec<u8>>> {
    let mut bytes = Vec::with_capacity(capacity);
    reader
        .take((max_bytes as u64).saturating_add(1))
        .read_to_end(&mut bytes)?;
    Ok((bytes.len() <= max_bytes).then_some(bytes))
}

pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let mut tmp = tempfile::Builder::new()
        .prefix(".shrimply-asset-")
        .tempfile_in(dir)
        .map_err(|e| {
            format!(
                "could not create temporary file for {}: {e}",
                path.display()
            )
        })?;
    tmp.write_all(bytes)
        .and_then(|()| tmp.flush())
        .map_err(|e| format!("could not write {}: {e}", path.display()))?;
    tmp.persist(path)
        .map_err(|e| format!("could not replace {}: {}", path.display(), e.error))?;
    Ok(())
}

impl Asset {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            ..Self::default()
        }
    }

    pub fn from_bytes(path: impl Into<PathBuf>, bytes: Vec<u8>) -> Self {
        let mut asset = Self::new(path);
        let data: Arc<[u8]> = bytes.into();
        asset.bind_reader(data.len() as u64, move || {
            Ok(Box::new(io::Cursor::new(data.clone())))
        });
        asset
    }

    pub fn bind_reader(
        &mut self,
        length: u64,
        open: impl Fn() -> io::Result<Box<dyn ReadSeek>> + Send + Sync + 'static,
    ) {
        self.source = Source::Reader(Arc::new(ReaderSource {
            #[cfg(not(target_arch = "wasm32"))]
            staged: Default::default(),
            length,
            open: Box::new(open),
        }));
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn bind_remote_reader<F>(
        &mut self,
        length: u64,
        block_bytes: u64,
        fetch: impl Fn(u64, usize) -> F + Send + Sync + 'static,
    ) where
        F: Future<Output = io::Result<Arc<[u8]>>> + Send + 'static,
    {
        self.source = Source::Remote(Arc::new(remote::Ranges::new(length, block_bytes, fetch)));
    }

    /// Reuse an already-bound remote reader and metadata source so repeated snapshot
    /// syncs share one `remote::Ranges` cache and stable `bound_reader_identity()`.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn share_remote_binding_from(&mut self, other: &Self) {
        self.source = other.source.clone();
        self.metadata = other.metadata.clone();
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn remote(&self) -> bool {
        matches!(self.source, Source::Remote(_))
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn retry_failed_inputs(&self) {
        if let Some(source) = &self.metadata {
            source.loaded.retry_failed();
        }
        if let Source::Remote(ranges) = &self.source {
            ranges.retry_failed();
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn bind_metadata<F: Future<Output = Result<Vec<u8>, String>> + Send + 'static>(
        &mut self,
        load: impl Fn() -> F + Send + Sync + 'static,
    ) {
        self.metadata = Some(Arc::new(MetadataSource {
            load: Box::new(move || Box::pin(load())),
            loaded: Default::default(),
        }));
    }

    pub fn bound_metadata(&self) -> Result<Option<Arc<Vec<u8>>>, String> {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(source) = &self.metadata {
            let metadata = source.loaded.get_or_start(|| {
                let future = (source.load)();
                async move { future.await.map(Arc::new) }
            })?;
            return metadata
                .map(Some)
                .ok_or_else(|| "remote metadata is loading".into());
        }
        Ok(None)
    }

    pub fn has_bound_metadata(&self) -> bool {
        self.metadata.is_some()
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn project_path(&self) -> Option<&str> {
        self.project_path.as_deref()
    }

    /// Keep the persisted name and share the manifest's file reader and revision.
    pub fn from_project(files: &BTreeMap<String, Self>, path: &str) -> Option<Self> {
        Some(files.get(path)?.clone().with_project_path(path))
    }

    pub fn with_project_path(mut self, path: impl Into<Arc<str>>) -> Self {
        self.project_path = Some(path.into());
        self
    }

    #[cfg(target_arch = "wasm32")]
    pub fn browser_file(path: impl Into<PathBuf>, length: u64) -> Self {
        Self {
            browser_length: Some(length),
            ..Self::new(path)
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub fn bind_browser_media(&mut self, media: impl std::any::Any + Send + Sync) {
        self.browser_media = Some(Arc::new(media));
    }

    #[cfg(target_arch = "wasm32")]
    pub fn browser_media<T: std::any::Any>(&self) -> Option<&T> {
        self.browser_media.as_ref()?.downcast_ref()
    }

    fn bound_length(&self) -> Option<u64> {
        let len = match &self.source {
            Source::Reader(reader) => Some(reader.length),
            #[cfg(not(target_arch = "wasm32"))]
            Source::Remote(ranges) => Some(ranges.length),
            _ => None,
        };
        #[cfg(target_arch = "wasm32")]
        let len = len.or(self.browser_length);
        len
    }

    fn is_local_file(&self) -> bool {
        matches!(self.source, Source::Local(_)) && !self.is_bound()
    }

    pub fn is_available(&self) -> bool {
        self.is_bound() || self.is_local_file() && self.path.is_file()
    }

    pub fn is_bound(&self) -> bool {
        self.bound_length().is_some()
    }

    pub fn has_bound_reader(&self) -> bool {
        self.bound_reader_identity().is_some()
    }

    pub fn bound_reader_identity(&self) -> Option<usize> {
        match &self.source {
            Source::Reader(reader) => Some(Arc::as_ptr(reader) as usize),
            #[cfg(not(target_arch = "wasm32"))]
            Source::Remote(ranges) => Some(Arc::as_ptr(ranges) as usize),
            _ => None,
        }
    }

    pub fn resolve_against(&self, directory: &Path) -> Self {
        if self.is_local_file() && self.path.is_relative() {
            let mut resolved = Self::new(directory.join(&self.path));
            resolved.project_path.clone_from(&self.project_path);
            resolved
        } else {
            self.clone()
        }
    }

    pub fn watch(&self) -> Result<(), String> {
        if self.is_local_file()
            && let Err(error) = self.entry()
            && self.path.is_file()
        {
            return Err(error);
        }
        Ok(())
    }

    fn refresh(&self, force: bool) -> Result<(), String> {
        if !self.is_bound() {
            self.entry()?.refresh_from_disk(force)?;
        }
        Ok(())
    }

    pub fn snapshot(&self) -> Result<AssetSnapshot, String> {
        let snapshot = self.watch_snapshot()?;
        if snapshot.version.fingerprint == Fingerprint::Missing {
            return Err(format!("asset does not exist: {}", self.path.display()));
        }
        Ok(snapshot)
    }

    /// Record the current version of an optional input, including an absent file.
    /// A later creation in a watched directory invalidates the returned snapshot.
    pub fn watch_snapshot(&self) -> Result<AssetSnapshot, String> {
        let version = if let Some(len) = self.bound_length() {
            Version {
                revision: 0,
                fingerprint: Fingerprint::Immutable { len },
            }
        } else {
            self.entry()?
                .version
                .read()
                .map_err(|_| format!("asset version lock poisoned for {}", self.path.display()))?
                .clone()
        };
        Ok(AssetSnapshot {
            asset: self.clone(),
            version,
        })
    }

    pub fn snapshot_current(&self) -> Result<AssetSnapshot, String> {
        self.refresh(false)?;
        self.snapshot()
    }

    pub fn read(&self) -> Result<Vec<u8>, String> {
        self.snapshot()?.read()
    }

    /// Snapshot a watched file off the executor. Bound readers are immutable.
    pub async fn snapshot_async(&self) -> Result<AssetSnapshot, String> {
        #[cfg(not(target_arch = "wasm32"))]
        if self.is_local_file() {
            let asset = self.clone();
            return tokio::task::spawn_blocking(move || asset.snapshot_current())
                .await
                .map_err(|e| e.to_string())?;
        }
        self.snapshot()
    }

    /// Read the complete input, waiting for missing ranges without blocking the executor.
    pub async fn read_bounded_async(&self, max_bytes: usize) -> Result<Vec<u8>, String> {
        self.snapshot_async()
            .await?
            .read_bounded_async(max_bytes)
            .await
    }

    pub fn read_to_string(&self) -> Result<String, String> {
        self.snapshot()?.read_to_string()
    }

    pub fn write(&self, bytes: &[u8]) -> Result<(), String> {
        if self.is_bound() {
            return Err("an immutable shared asset must be replaced by a new version".into());
        }
        let entry = self.entry()?;
        write_atomic(&self.path, bytes)?;
        entry.refresh_from_disk(false)?;
        Ok(())
    }

    pub fn mark_dirty(&self) -> Result<(), String> {
        self.refresh(true)
    }

    fn entry(&self) -> Result<Arc<Entry>, String> {
        #[cfg(target_arch = "wasm32")]
        if self.browser_length.is_some() {
            return Err("Browser files require asynchronous access".into());
        }
        let Source::Local(slot) = &self.source else {
            return Err(format!("unresolved project asset {}", self.path.display()));
        };
        if let Some(entry) = slot.get() {
            return Ok(Arc::clone(entry));
        }
        let path = normalize_path(&self.path)?;
        let entry = registry()?.register(path)?;
        let _ = slot.set(Arc::clone(&entry));
        Ok(slot.get().map_or(entry, Arc::clone))
    }
}

impl AssetSnapshot {
    pub fn path(&self) -> &Path {
        self.asset.path()
    }

    pub fn asset(&self) -> &Asset {
        &self.asset
    }

    pub fn bound_reader_identity(&self) -> Option<usize> {
        self.asset.bound_reader_identity()
    }

    pub fn revision(&self) -> u64 {
        self.version.revision
    }

    pub fn len(&self) -> u64 {
        match self.version.fingerprint {
            Fingerprint::Present { len, .. } | Fingerprint::Immutable { len } => len,
            Fingerprint::Missing => 0,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn modified_ns(&self) -> i128 {
        match self.version.fingerprint {
            Fingerprint::Present { modified_ns, .. } => modified_ns,
            Fingerprint::Missing | Fingerprint::Immutable { .. } => 0,
        }
    }

    pub fn seekable_reader(&self) -> io::Result<Option<Box<dyn ReadSeek>>> {
        match &self.asset.source {
            Source::Reader(reader) => (reader.open)().map(Some),
            #[cfg(not(target_arch = "wasm32"))]
            Source::Remote(ranges) => Ok(Some(ranges.reader())),
            _ => Ok(None),
        }
    }

    pub fn open_reader(&self) -> io::Result<Box<dyn ReadSeek>> {
        match self.seekable_reader()? {
            Some(reader) => Ok(reader),
            None => Ok(Box::new(fs::File::open(self.path())?)),
        }
    }

    pub fn copy_verified(&self, destination: impl Write) -> Result<(u64, String), String> {
        let source = self.open_reader().map_err(|e| e.to_string())?;
        let (length, digest) = shrimply_resource_pipeline::fingerprint::copy(source, destination)
            .map_err(|e| e.to_string())?;
        self.verify_current()?;
        if length != self.len() {
            return Err(format!(
                "{} changed while copying media",
                self.path().display()
            ));
        }
        Ok((length, digest))
    }

    pub fn read(&self) -> Result<Vec<u8>, String> {
        self.read_bounded(usize::MAX)
    }

    #[cfg(target_arch = "wasm32")]
    pub async fn read_bounded_async(&self, max_bytes: usize) -> Result<Vec<u8>, String> {
        self.read_bounded(max_bytes)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub async fn read_bounded_async(&self, max_bytes: usize) -> Result<Vec<u8>, String> {
        if let Source::Remote(ranges) = &self.asset.source {
            if self.len() > max_bytes as u64 {
                return Err(format!("{} exceeds its byte budget", self.path().display()));
            }
            let mut bytes = Vec::new();
            bytes
                .try_reserve_exact(self.len() as usize)
                .map_err(|e| e.to_string())?;
            ranges.write_to(&mut bytes, io::sink(), || false).await?;
            return Ok(bytes);
        }
        let snapshot = self.clone();
        tokio::task::spawn_blocking(move || snapshot.read_bounded(max_bytes))
            .await
            .map_err(|e| e.to_string())?
    }

    /// Enforce the limit while reading, including when a watched file grows after the snapshot.
    pub fn read_bounded(&self, max_bytes: usize) -> Result<Vec<u8>, String> {
        let too_large = || format!("{} exceeds its byte budget", self.path().display());
        let read_err = |e| format!("could not read {}: {e}", self.path().display());
        let len = usize::try_from(self.len())
            .ok()
            .filter(|len| *len <= max_bytes)
            .ok_or_else(too_large)?;
        let reader = self.open_reader().map_err(read_err)?;
        let bytes = read_limited(reader, max_bytes, len)
            .map_err(read_err)?
            .ok_or_else(too_large)?;
        self.verify_current()?;
        Ok(bytes)
    }

    pub fn read_to_string(&self) -> Result<String, String> {
        String::from_utf8(self.read()?)
            .map_err(|e| format!("could not read {}: {e}", self.path().display()))
    }

    pub fn cache_key(&self) -> String {
        let mut hasher = DefaultHasher::new();
        self.hash(&mut hasher);
        format!("{:016x}", hasher.finish())
    }

    pub fn is_current(&self) -> bool {
        self.asset.is_bound()
            || self
                .asset
                .entry()
                .ok()
                .is_some_and(|entry| entry.version.read().is_ok_and(|v| *v == self.version))
    }

    pub fn ensure_current(&self) -> Result<(), String> {
        self.is_current().then_some(()).ok_or_else(|| {
            format!(
                "asset changed while it was in use: {}",
                self.path().display()
            )
        })
    }

    pub fn verify_current(&self) -> Result<(), String> {
        self.asset.refresh(false)?;
        self.ensure_current()
    }
}

impl Entry {
    fn refresh_from_disk(&self, force: bool) -> Result<bool, String> {
        let fp = fingerprint(&self.path)?;
        let revision = {
            let mut version = self
                .version
                .write()
                .map_err(|_| format!("asset version lock poisoned for {}", self.path.display()))?;
            if !force && version.fingerprint == fp {
                return Ok(false);
            }
            version.revision = version.revision.wrapping_add(1);
            version.fingerprint = fp;
            version.revision
        };
        let change = AssetChange {
            path: self.path.clone(),
            revision,
        };
        SUBSCRIBERS
            .lock()
            .expect("asset subscriber lock poisoned")
            .retain(|sub| !matches!(sub.try_send(change.clone()), Err(TrySendError::Closed(_))));
        Ok(true)
    }
}

impl Drop for Entry {
    fn drop(&mut self) {
        if let Ok(mut reg) = registry() {
            reg.unregister(&self.path, &self.watched_directory, self.id);
        }
    }
}

fn registry() -> Result<std::sync::MutexGuard<'static, Registry>, String> {
    Ok(REGISTRY
        .get_or_init(start_registry)
        .as_ref()
        .map_err(Clone::clone)?
        .lock()
        .expect("asset registry lock poisoned"))
}

fn start_registry() -> Result<Mutex<Registry>, String> {
    if cfg!(target_arch = "wasm32") {
        return Err("Browser assets require a bound reader".into());
    }
    let (tx, rx) = mpsc::channel();
    let forward = |tx: mpsc::Sender<_>| {
        move |event| {
            let _ = tx.send(event);
        }
    };
    let watcher: Box<dyn Watcher + Send> = match notify::recommended_watcher(forward(tx.clone())) {
        Ok(watcher) => Box::new(watcher),
        Err(error) => {
            tracing::warn!(%error, "native asset watcher unavailable; polling for changes");
            Box::new(
                PollWatcher::new(
                    forward(tx),
                    Config::default().with_poll_interval(WATCH_POLL_INTERVAL),
                )
                .map_err(|poll_error| {
                    format!(
                        "could not start native asset watcher ({error}) or polling fallback ({poll_error})"
                    )
                })?,
            )
        }
    };
    let (watch_tx, watch_rx) = mpsc::channel::<WatchOp>();
    thread::Builder::new()
        .name("asset-watch-ops".into())
        .spawn(move || {
            let mut watcher = watcher;
            while let Ok(op) = watch_rx.recv() {
                match op {
                    WatchOp::Watch(directory) => {
                        if let Err(error) = watcher.watch(&directory, RecursiveMode::Recursive) {
                            tracing::warn!(
                                path = %directory.display(),
                                %error,
                                "could not watch asset directory"
                            );
                        }
                    }
                    WatchOp::Unwatch(directory) => {
                        if let Err(error) = watcher.unwatch(&directory) {
                            tracing::warn!(
                                path = %directory.display(),
                                %error,
                                "could not stop watching asset directory"
                            );
                        }
                    }
                }
            }
        })
        .map_err(|e| format!("could not start asset watch control thread: {e}"))?;
    thread::Builder::new()
        .name("asset-watcher".into())
        .spawn(move || watch_loop(rx))
        .map_err(|e| format!("could not start asset watcher thread: {e}"))?;
    Ok(Mutex::new(Registry {
        watch_tx,
        entries: HashMap::new(),
        watched_directories: HashMap::new(),
        next_id: 0,
    }))
}

fn watch_loop(rx: mpsc::Receiver<notify::Result<Event>>) {
    while let Ok(first) = rx.recv() {
        let (mut paths, mut refresh_all) = (HashSet::new(), false);
        let mut ingest = |event: notify::Result<Event>| match event {
            Ok(event) => {
                refresh_all |= event.need_rescan();
                paths.extend(
                    event
                        .paths
                        .into_iter()
                        .filter_map(|p| normalize_path(&p).ok()),
                );
            }
            Err(error) => {
                tracing::warn!(%error, "native asset watcher reported an error");
                refresh_all = true;
            }
        };
        ingest(first);
        while let Ok(event) = rx.recv_timeout(WATCH_COALESCE_WINDOW) {
            ingest(event);
        }
        let Ok(reg) = registry() else {
            return;
        };
        let affected: Vec<_> = reg
            .entries
            .iter()
            .filter(|(path, _)| {
                refresh_all
                    || paths
                        .iter()
                        .any(|p| *path == p || path.starts_with(p) || p.starts_with(path))
            })
            .filter_map(|(_, entry)| entry.upgrade())
            .collect();
        drop(reg);
        for entry in affected {
            if let Err(error) = entry.refresh_from_disk(false) {
                tracing::warn!(path = %entry.path.display(), %error, "could not refresh asset state");
            }
        }
    }
}

impl Registry {
    fn register(&mut self, path: PathBuf) -> Result<Arc<Entry>, String> {
        if let Some(entry) = self.entries.get(&path).and_then(Weak::upgrade) {
            return Ok(entry);
        }
        let fp = fingerprint(&path)?;
        // An offline volume might have only the filesystem root as an
        // existing ancestor. Never recursively watch it for a missing folder.
        let directory = path
            .parent()
            .filter(|dir| dir.is_dir())
            .ok_or_else(|| format!("asset directory is missing: {}", path.display()))?
            .to_path_buf();
        if let Some(count) = self.watched_directories.get_mut(&directory) {
            *count += 1;
        } else {
            self.watched_directories.insert(directory.clone(), 1);
            let _ = self.watch_tx.send(WatchOp::Watch(directory.clone()));
        }
        self.next_id = self.next_id.wrapping_add(1);
        let entry = Arc::new(Entry {
            id: self.next_id,
            version: RwLock::new(Version {
                revision: 0,
                fingerprint: fp,
            }),
            path: path.clone(),
            watched_directory: directory,
        });
        self.entries.insert(path, Arc::downgrade(&entry));
        Ok(entry)
    }

    fn unregister(&mut self, path: &Path, watched_directory: &Path, id: u64) {
        if !self
            .entries
            .get(path)
            .is_some_and(|e| e.upgrade().is_none_or(|e| e.id == id))
        {
            return;
        }
        self.entries.remove(path);
        let Some(count) = self.watched_directories.get_mut(watched_directory) else {
            return;
        };
        *count = count.saturating_sub(1);
        if *count == 0 {
            self.watched_directories.remove(watched_directory);
            let _ = self
                .watch_tx
                .send(WatchOp::Unwatch(watched_directory.to_path_buf()));
        }
    }
}

pub fn subscribe() -> Receiver<AssetChange> {
    let (sender, receiver) = async_channel::bounded(1);
    SUBSCRIBERS
        .lock()
        .expect("asset subscriber lock poisoned")
        .push(sender);
    receiver
}

fn normalize_path(path: &Path) -> Result<PathBuf, String> {
    std::path::absolute(path)
        .map_err(|e| format!("could not resolve asset path {}: {e}", path.display()))
}

fn fingerprint(path: &Path) -> Result<Fingerprint, String> {
    let metadata = match fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Fingerprint::Missing),
        Err(e) => return Err(format!("could not inspect asset {}: {e}", path.display())),
    };
    if !metadata.is_file() {
        return Err(format!("asset is not a regular file: {}", path.display()));
    }
    let modified_ns = metadata
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos().min(i128::MAX as u128) as i128)
        .unwrap_or_default();
    #[cfg(unix)]
    let identity = {
        use std::os::unix::fs::MetadataExt;
        // macOS ctime changes on File Provider / Powerbox metadata updates; birth time stays stable.
        #[cfg(target_os = "macos")]
        let (sec, nsec) = (
            std::os::macos::fs::MetadataExt::st_birthtime(&metadata),
            std::os::macos::fs::MetadataExt::st_birthtime_nsec(&metadata),
        );
        #[cfg(not(target_os = "macos"))]
        let (sec, nsec) = (metadata.ctime(), metadata.ctime_nsec());
        (metadata.dev(), metadata.ino(), sec, nsec)
    };
    Ok(Fingerprint::Present {
        len: metadata.len(),
        modified_ns,
        #[cfg(unix)]
        identity,
    })
}

macro_rules! impl_asset_from {
    ($($t:ty),+) => {$(
        impl From<$t> for Asset {
            fn from(path: $t) -> Self { Self::new(path) }
        }
    )+};
}
impl_asset_from!(PathBuf, &Path, &PathBuf);

impl From<&Asset> for Asset {
    fn from(asset: &Asset) -> Self {
        asset.clone()
    }
}

impl AsRef<Path> for Asset {
    fn as_ref(&self) -> &Path {
        self.path()
    }
}

impl Deref for Asset {
    type Target = Path;

    fn deref(&self) -> &Self::Target {
        self.path()
    }
}

impl AsRef<Path> for AssetSnapshot {
    fn as_ref(&self) -> &Path {
        self.path()
    }
}

impl fmt::Debug for Asset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Asset").field(&self.path).finish()
    }
}

impl fmt::Debug for AssetSnapshot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AssetSnapshot")
            .field("path", &self.path())
            .field("revision", &self.revision())
            .finish()
    }
}

impl PartialEq for Asset {
    fn eq(&self, other: &Self) -> bool {
        self.path == other.path
    }
}

impl Eq for Asset {}

impl Hash for Asset {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.path.hash(state);
    }
}

impl Serialize for Asset {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct AssetReference<'a> {
            project_path: &'a str,
        }
        match self.project_path() {
            Some(project_path) => AssetReference { project_path }.serialize(serializer),
            None => self.path.serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for Asset {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum StoredAsset {
            Reference { project_path: String },
            Path(PathBuf),
        }
        Ok(match StoredAsset::deserialize(deserializer)? {
            StoredAsset::Reference { project_path } => Self {
                path: PathBuf::from(&project_path),
                project_path: Some(project_path.into()),
                source: Source::ProjectReference,
                ..Self::default()
            },
            StoredAsset::Path(path) => Self::new(path),
        })
    }
}
