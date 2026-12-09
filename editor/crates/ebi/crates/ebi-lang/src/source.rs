use ebi_core::digest;
#[cfg(not(target_arch = "wasm32"))]
pub use shrimply_asset::remote::{
    canonical_url, invalidate as invalidate_remote, is_google_font_resource, is_url as is_remote,
};
use std::{
    collections::BTreeMap,
    path::{Component, Path, PathBuf},
    sync::Arc,
};
#[cfg(not(target_arch = "wasm32"))]
use {ebi_core::cache::Cache, shrimply_asset::remote, std::sync::Mutex};

pub use ebi_core::SourceLocation;

#[cfg(target_arch = "wasm32")]
pub fn is_remote(path: &str) -> bool {
    path.starts_with("https://") || path.starts_with("http://")
}
#[cfg(target_arch = "wasm32")]
pub fn canonical_url(path: &str) -> Result<String, String> {
    let mut url = url::Url::parse(path).map_err(|error| format!("invalid asset URL: {error}"))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err("remote assets require http:// or https:// URLs".into());
    }
    url.set_fragment(None);
    Ok(url.into())
}
/// Internal Google Fonts catalog and face requests recognized by browser hosts.
#[cfg(target_arch = "wasm32")]
pub fn is_google_font_resource(path: &str) -> bool {
    let Ok(url) = url::Url::parse(path) else {
        return false;
    };
    url.scheme() == "https"
        && url.host_str() == Some("raw.githubusercontent.com")
        && url.path().starts_with("/google/fonts/main/")
        && (url.path().ends_with("/METADATA.pb")
            || url.path().ends_with(".ttf")
            || url.path().ends_with(".otf"))
}

#[cfg(any(feature = "native-text", target_arch = "wasm32"))]
pub(crate) fn generic_font(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "serif"
            | "sans-serif"
            | "monospace"
            | "system-ui"
            | "cursive"
            | "fantasy"
            | "math"
            | "emoji"
            | "fangsong"
            | "ui-serif"
            | "ui-sans-serif"
            | "ui-monospace"
            | "ui-rounded"
    )
}

pub const SOURCE_EXTENSION: &str = "ebi";
const LEGACY_SOURCE_EXTENSION: &str = "sanim";

pub fn is_source_extension(extension: &str) -> bool {
    extension.eq_ignore_ascii_case(SOURCE_EXTENSION)
        || extension.eq_ignore_ascii_case(LEGACY_SOURCE_EXTENSION)
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct ElementSource {
    pub creation: SourceLocation,
    /// Authored markup shorthand, retained separately from evaluated geometry.
    pub utilities: Option<Arc<str>>,
    /// Outer caller first, immediate caller last. Generated children share this metadata.
    pub call_sites: imbl::Vector<SourceLocation>,
}

impl ElementSource {
    /// Conservative retained size; deliberately includes shared call-site storage.
    pub(crate) fn retained_bytes(&self) -> usize {
        std::mem::size_of::<Self>()
            + self.creation.source.len()
            + self.utilities.as_deref().map_or(0, str::len)
            + self.call_sites.len() * std::mem::size_of::<SourceLocation>()
            + self
                .call_sites
                .iter()
                .map(|site| site.source.len())
                .sum::<usize>()
    }
}

impl crate::Prepared {
    /// Read the original line from this revision, without accessing the filesystem.
    pub fn source_line(&self, location: &SourceLocation) -> Option<&str> {
        let bytes = self.source_texts.get(location.source.as_ref())?;
        let offset = location.span.start;
        if offset > bytes.len() {
            return None;
        }
        let start = bytes[..offset]
            .iter()
            .rposition(|byte| matches!(*byte, b'\n' | b'\r'))
            .map_or(0, |index| index + 1);
        let end = bytes[offset..]
            .iter()
            .position(|byte| matches!(*byte, b'\n' | b'\r'))
            .map_or(bytes.len(), |index| offset + index);
        std::str::from_utf8(&bytes[start..end])
            .ok()
            .map(|line| line.trim_end_matches('\r'))
    }
}

/// Hosts supply bytes; Ebi itself has no network or ambient filesystem access.
pub trait Sources {
    fn read(&self, path: &str) -> Result<Vec<u8>, String>;
    #[cfg(not(target_arch = "wasm32"))]
    fn open_video(&self, path: &str) -> Result<shrimply_asset::AssetSnapshot, String> {
        Err(format!(
            "this source provider has no seekable video for '{path}'"
        ))
    }
    #[cfg(target_arch = "wasm32")]
    fn open_video(&self, path: &str) -> Result<ika::video::Source, String> {
        Err(format!(
            "this source provider has no seekable video for '{path}'"
        ))
    }
    /// One immutable resource revision and its content fingerprint. Event-driven
    /// hosts may retain these together until that resource is invalidated.
    /// Plain/strict providers deliberately read fresh bytes on every request.
    fn read_snapshot(&self, path: &str) -> Result<(Arc<Vec<u8>>, String), String> {
        let bytes = Arc::new(self.read(path)?);
        let fingerprint = digest(&bytes);
        Ok((bytes, fingerprint))
    }
}

#[derive(Clone, Debug, Default)]
pub struct MemorySources {
    pub files: BTreeMap<String, Vec<u8>>,
}
impl MemorySources {
    pub fn insert(&mut self, path: impl Into<String>, bytes: impl AsRef<[u8]>) {
        self.files.insert(path.into(), bytes.as_ref().to_vec());
    }
}
impl Sources for MemorySources {
    fn read(&self, path: &str) -> Result<Vec<u8>, String> {
        self.files
            .get(path)
            .or_else(|| path.strip_prefix('/').and_then(|path| self.files.get(path)))
            .cloned()
            .ok_or_else(|| format!("resource '{path}' does not exist"))
    }
}

/// A snapshot of text files supplied by a host document. Lookups use the
/// document's logical paths and cannot resolve against the local filesystem.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextSources(pub Arc<BTreeMap<String, Arc<str>>>);

impl Sources for TextSources {
    #[cfg(not(target_arch = "wasm32"))]
    fn open_video(&self, path: &str) -> Result<shrimply_asset::AssetSnapshot, String> {
        remote::open_seekable(path)
    }

    fn read(&self, path: &str) -> Result<Vec<u8>, String> {
        if let Some(text) = self.0.get(path) {
            return Ok(text.as_bytes().to_vec());
        }
        #[cfg(not(target_arch = "wasm32"))]
        if is_google_font_resource(path) {
            const MAX_BYTES: usize = 64 * 1024 * 1024;
            return remote::load(path, MAX_BYTES).map(|download| (*download.bytes).clone());
        }
        Err(format!("project text resource {path:?} does not exist"))
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn read_snapshot(&self, path: &str) -> Result<(Arc<Vec<u8>>, String), String> {
        if is_google_font_resource(path) {
            const MAX_BYTES: usize = 64 * 1024 * 1024;
            let download = remote::load(path, MAX_BYTES)?;
            return Ok((download.bytes.clone(), download.fingerprint.clone()));
        }
        let bytes = Arc::new(self.read(path)?);
        let fingerprint = digest(&bytes);
        Ok((bytes, fingerprint))
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Sources for shrimply_asset::ProjectSources {
    fn open_video(&self, path: &str) -> Result<shrimply_asset::AssetSnapshot, String> {
        if let Some(asset) = self.assets.get(path) {
            return asset.snapshot();
        }
        if is_remote(path) {
            return match &self.http {
                Some(http) => http.resolve(path)?.snapshot(),
                None => remote::open_seekable(path),
            };
        }
        Err(format!("project video {path:?} does not exist"))
    }

    fn read(&self, path: &str) -> Result<Vec<u8>, String> {
        if let Some(text) = self.text.get(path) {
            return Ok(text.as_bytes().to_vec());
        }
        const MAX_BYTES: usize = 64 * 1024 * 1024;
        if let Some(asset) = self.assets.get(path) {
            return asset.snapshot()?.read_bounded(MAX_BYTES);
        }
        if is_remote(path) {
            if is_google_font_resource(path) {
                return remote::load(path, MAX_BYTES).map(|download| (*download.bytes).clone());
            }
            return match &self.http {
                Some(http) => http.resolve(path)?.snapshot()?.read_bounded(MAX_BYTES),
                None => remote::load(path, MAX_BYTES).map(|download| (*download.bytes).clone()),
            };
        }
        Err(format!("project resource {path:?} does not exist"))
    }

    fn read_snapshot(&self, path: &str) -> Result<(Arc<Vec<u8>>, String), String> {
        const MAX_BYTES: usize = 64 * 1024 * 1024;
        if is_remote(path) && (is_google_font_resource(path) || self.http.is_none()) {
            let download = remote::load(path, MAX_BYTES)?;
            return Ok((download.bytes.clone(), download.fingerprint.clone()));
        }
        let bytes = Arc::new(self.read(path)?);
        let fingerprint = digest(&bytes);
        Ok((bytes, fingerprint))
    }
}

#[cfg(not(target_arch = "wasm32"))]
type SourceSnapshot = (Arc<Vec<u8>>, String);

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone)]
pub struct FileSources {
    root: PathBuf,
    pub max_bytes: usize,
    downloads: Arc<Mutex<Cache<String, remote::Download>>>,
    entry: Option<(String, SourceSnapshot)>,
    project_http: Option<shrimply_asset::ProjectHttpAssets>,
}
#[cfg(not(target_arch = "wasm32"))]
impl std::fmt::Debug for FileSources {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("FileSources")
            .field("root", &self.root)
            .field("max_bytes", &self.max_bytes)
            .finish_non_exhaustive()
    }
}
#[cfg(not(target_arch = "wasm32"))]
impl FileSources {
    /// Immutable canonical boundary shared with dependency watchers.
    pub fn root(&self) -> &Path {
        &self.root
    }
    pub fn new(root: impl AsRef<Path>) -> Result<Self, String> {
        Ok(Self {
            root: root.as_ref().canonicalize().map_err(|e| e.to_string())?,
            max_bytes: 64 * 1024 * 1024,
            downloads: Arc::new(Mutex::new(Cache::new(128 * 1024 * 1024, 128))),
            entry: None,
            project_http: None,
        })
    }

    /// Supply an in-memory entry while resolving its resources from the same root.
    pub fn with_entry(mut self, path: impl Into<String>, bytes: Vec<u8>) -> Self {
        let fingerprint = digest(&bytes);
        self.entry = Some((path.into(), (Arc::new(bytes), fingerprint)));
        self
    }

    pub fn with_project_http(mut self, assets: Option<shrimply_asset::ProjectHttpAssets>) -> Self {
        self.project_http = assets;
        self
    }

    pub fn clear_downloads(&self) {
        self.downloads
            .lock()
            .expect("Ebi download cache poisoned")
            .clear();
    }

    fn local_path(&self, path: &str) -> Result<PathBuf, String> {
        let resolved = self
            .root
            .join(path)
            .canonicalize()
            .map_err(|e| format!("cannot read '{path}': {e}"))?;
        if !resolved.starts_with(&self.root) {
            return Err(format!(
                "resource '{path}' escapes the source root (including symlinks)"
            ));
        }
        Ok(resolved)
    }

    fn download(&self, path: &str) -> Result<Arc<remote::Download>, String> {
        let url = canonical_url(path)?;
        let mut downloads = self.downloads.lock().expect("Ebi download cache poisoned");
        if let Some(download) = downloads.get(&url) {
            if download.bytes.len() > self.max_bytes {
                return Err("remote asset exceeds its byte budget".into());
            }
            return Ok(download);
        }
        // Revalidate on first use in this source session, then pin the bytes across edits.
        let download = remote::refresh(&url, self.max_bytes)?;
        let size = std::mem::size_of::<remote::Download>()
            + url.len()
            + download.bytes.len()
            + download.fingerprint.len();
        downloads.insert(url, download.clone(), size);
        Ok(download)
    }

    fn read_local(&self, path: &str) -> Result<Vec<u8>, String> {
        use std::io::Read;
        let resolved = self.local_path(path)?;
        let mut bytes = vec![];
        std::fs::File::open(resolved)
            .map_err(|e| e.to_string())?
            .take(self.max_bytes as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        if bytes.len() > self.max_bytes {
            return Err(format!(
                "resource '{path}' exceeds {} bytes",
                self.max_bytes
            ));
        }
        Ok(bytes)
    }

    fn pinned(&self, path: &str) -> Option<Result<SourceSnapshot, String>> {
        if let Some((entry, snapshot)) = &self.entry
            && entry == path
        {
            return Some(Ok(snapshot.clone()));
        }
        is_remote(path).then(|| {
            if let Some(assets) = &self.project_http
                && !is_google_font_resource(path)
            {
                let bytes = Arc::new(
                    assets
                        .resolve(path)?
                        .snapshot()?
                        .read_bounded(self.max_bytes)?,
                );
                return Ok((bytes.clone(), digest(&bytes)));
            }
            let download = if is_google_font_resource(path) {
                remote::load(path, self.max_bytes)?
            } else {
                self.download(path)?
            };
            Ok((download.bytes.clone(), download.fingerprint.clone()))
        })
    }
}
#[cfg(not(target_arch = "wasm32"))]
impl Sources for FileSources {
    fn open_video(&self, path: &str) -> Result<shrimply_asset::AssetSnapshot, String> {
        if is_remote(path) {
            return match &self.project_http {
                Some(assets) => assets.resolve(path)?.snapshot(),
                None => remote::open_seekable(path),
            };
        }
        let path = self.local_path(path)?;
        if !path.is_file() {
            return Err(format!(
                "video source {} is not a regular file",
                path.display()
            ));
        }
        shrimply_asset::Asset::new(path).snapshot()
    }

    fn read(&self, path: &str) -> Result<Vec<u8>, String> {
        match self.pinned(path) {
            Some(snapshot) => snapshot.map(|(bytes, _)| Arc::unwrap_or_clone(bytes)),
            None => self.read_local(path),
        }
    }

    fn read_snapshot(&self, path: &str) -> Result<(Arc<Vec<u8>>, String), String> {
        if let Some(snapshot) = self.pinned(path) {
            return snapshot;
        }
        let bytes = self.read_local(path)?;
        let fingerprint = digest(&bytes);
        Ok((Arc::new(bytes), fingerprint))
    }
}

pub fn resolve(module: &str, path: &str) -> Result<String, String> {
    if Path::new(path).is_absolute() {
        return Err("resource paths must be relative to the source root".into());
    }
    let base = Path::new(module).parent().unwrap_or(Path::new(""));
    let joined = base.join(path);
    let mut out = PathBuf::new();
    for component in joined.components() {
        match component {
            Component::Normal(p) => out.push(p),
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    return Err("resource path escapes the source root".into());
                }
            }
            _ => return Err("invalid resource path".into()),
        }
    }
    out.to_str()
        .map(|v| v.replace('\\', "/"))
        .ok_or("resource path must be UTF-8".into())
}

pub(crate) fn resolve_module(module: &str, path: &str) -> Result<String, String> {
    let mut resolved = resolve(module, path)?;
    if Path::new(&resolved).extension().is_none() {
        let legacy = Path::new(module)
            .extension()
            .and_then(|value| value.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case(LEGACY_SOURCE_EXTENSION));
        let extension = if legacy {
            LEGACY_SOURCE_EXTENSION
        } else {
            SOURCE_EXTENSION
        };
        resolved.push('.');
        resolved.push_str(extension);
    }
    Ok(resolved)
}

pub(crate) struct Snapshot<'a> {
    pub provider: &'a dyn Sources,
    pub reads: BTreeMap<String, Result<Arc<Vec<u8>>, String>>,
    pub hashes: std::cell::RefCell<BTreeMap<String, String>>,
}
impl Snapshot<'_> {
    pub fn read(&mut self, path: &str) -> Result<Arc<Vec<u8>>, String> {
        if !self.reads.contains_key(path) {
            let read = resource_snapshot(self.provider, path).map(|(bytes, fingerprint)| {
                self.hashes.borrow_mut().insert(path.into(), fingerprint);
                bytes
            });
            self.reads.insert(path.into(), read);
        }
        self.reads[path].clone()
    }

    pub fn track_video(&mut self, path: String, revision: &Result<String, String>) {
        let (result, revision) = match revision {
            Ok(revision) => (Ok(Arc::default()), revision.clone()),
            Err(error) => (Err(error.clone()), format!("error:{error}")),
        };
        self.reads.insert(path.clone(), result);
        self.hashes.borrow_mut().insert(path, revision);
    }
    pub fn fingerprints(&self) -> BTreeMap<String, String> {
        self.reads
            .keys()
            .map(|path| (path.clone(), self.fingerprint(path)))
            .collect()
    }
    pub fn fingerprint(&self, path: &str) -> String {
        if let Some(hash) = self.hashes.borrow().get(path) {
            return hash.clone();
        }
        let hash = match &self.reads[path] {
            Ok(bytes) => digest(bytes),
            Err(error) => format!("error:{error}"),
        };
        self.hashes
            .borrow_mut()
            .insert(path.to_owned(), hash.clone());
        hash
    }
}

pub(crate) fn resource_snapshot(
    provider: &dyn Sources,
    path: &str,
) -> Result<(Arc<Vec<u8>>, String), String> {
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(path) = path.strip_prefix(VIDEO_DEPENDENCY) {
        return provider
            .open_video(path)
            .map(|asset| (Arc::default(), asset.cache_key()));
    }
    #[cfg(target_arch = "wasm32")]
    if let Some(path) = path.strip_prefix(VIDEO_DEPENDENCY) {
        return provider
            .open_video(path)
            .map(|source| (Arc::default(), source.revision().to_owned()));
    }
    provider.read_snapshot(path)
}

pub(crate) const VIDEO_DEPENDENCY: &str = "\0video:";

pub fn dependency_path(path: &str) -> &str {
    path.strip_prefix(VIDEO_DEPENDENCY).unwrap_or(path)
}
