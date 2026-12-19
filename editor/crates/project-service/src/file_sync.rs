use std::{
    fs::{self, File, OpenOptions},
    io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use shrimply_asset::{Asset, AssetSnapshot};
use uuid::Uuid;

use crate::{ProjectLink, remove_if_exists, text, write_atomic};

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum Resolution {
    KeepLocal,
    UseServer,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub enum Status {
    #[default]
    Waiting,
    Synced,
    Uploading,
    Downloading,
    Missing,
    Conflict {
        local: String,
        server: String,
    },
    Error(String),
}

impl Status {
    pub const fn label(&self) -> &'static str {
        match self {
            Self::Waiting => "Waiting to sync",
            Self::Synced => "Synced on this device",
            Self::Uploading => "Uploading",
            Self::Downloading => "Downloading",
            Self::Missing => "Local file missing",
            Self::Conflict { .. } => "Sync conflict",
            Self::Error(_) => "Sync error",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Binding {
    pub path: PathBuf,
    pub digest: Option<String>,
    #[serde(default)]
    pub status: Status,
    #[serde(default)]
    pub resolution: Option<Resolution>,
    #[serde(default)]
    pub downloading: Option<String>,
    #[serde(default)]
    pub uploading: Option<String>,
}

impl Binding {
    fn new(path: PathBuf, digest: Option<String>) -> Self {
        Self {
            status: if digest.is_some() {
                Status::Synced
            } else {
                Status::Waiting
            },
            path,
            digest,
            resolution: None,
            downloading: None,
            uploading: None,
        }
    }
}

#[derive(Clone)]
pub struct Store(PathBuf);

pub struct LockedBinding {
    path: PathBuf,
    _lock: File,
}

impl Store {
    pub fn new(link: &ProjectLink) -> Self {
        Self(link.session_path().with_extension("asset-sync"))
    }

    fn path(&self, id: Uuid) -> PathBuf {
        self.0.join(format!("{id}.json"))
    }

    pub fn modified(&self) -> Option<std::time::SystemTime> {
        fs::metadata(&self.0).ok()?.modified().ok()
    }

    pub fn ids(&self) -> Result<Vec<Uuid>, String> {
        let entries = match fs::read_dir(&self.0) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(text(e)),
        };
        let mut ids = Vec::new();
        for entry in entries {
            let path = entry.map_err(text)?.path();
            if path.extension().is_some_and(|e| e == "json")
                && let Some(id) = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .and_then(|s| Uuid::parse_str(s).ok())
            {
                ids.push(id);
            }
        }
        Ok(ids)
    }

    pub fn read(&self, id: Uuid) -> Result<Option<Binding>, String> {
        read_binding(&self.path(id))
    }

    pub fn lock(&self, id: Uuid) -> Result<LockedBinding, String> {
        fs::create_dir_all(&self.0).map_err(text)?;
        let path = self.path(id);
        let lock = try_lock(&path.with_extension("lock"))?;
        Ok(LockedBinding { path, _lock: lock })
    }

    fn lock_locations() -> Result<(PathBuf, File), String> {
        let root = shrimply_path_core::remote_sessions_directory();
        fs::create_dir_all(&root).map_err(text)?;
        let locations = try_lock(&root.join("file-sync-locations.lock"))?;
        Ok((root, locations))
    }

    pub fn start_import(&self, id: Uuid, path: &Path, digest: String) -> Result<(), String> {
        let (root, _locations) = Self::lock_locations()?;
        let slot = self.lock(id)?;
        if slot.read()?.is_none() && !Self::location_in_use(path, &root)? {
            slot.write(&Binding::new(path.to_owned(), Some(digest)))?;
        }
        Ok(())
    }

    pub fn select_location(&self, id: Uuid, path: &Path) -> Result<(), String> {
        let path = destination(path)?;
        let (root, _locations) = Self::lock_locations()?;
        let slot = self.lock(id)?;
        if slot.read()?.is_some_and(|b| b.path == path) {
            if path.try_exists().map_err(text)? {
                return Ok(());
            }
        } else if Self::location_in_use(&path, &root)? {
            return Err("This location is already synced to another project file".into());
        }
        slot.write(&Binding::new(path, None))
    }

    fn location_in_use(path: &Path, root: &Path) -> Result<bool, String> {
        for server in fs::read_dir(root).map_err(text)? {
            let server = server.map_err(text)?;
            if !server.file_type().map_err(text)?.is_dir() {
                continue;
            }
            for entry in fs::read_dir(server.path()).map_err(text)? {
                let dir = entry.map_err(text)?.path();
                if dir.extension().is_none_or(|ext| ext != "asset-sync") {
                    continue;
                }
                let store = Self(dir);
                for id in store.ids()? {
                    if store.read(id)?.is_some_and(|b| b.path == path) {
                        return Ok(true);
                    }
                }
            }
        }
        Ok(false)
    }

    pub fn stop(&self, id: Uuid) -> Result<(), String> {
        remove_if_exists(&self.lock(id)?.path).map_err(text)
    }

    pub fn resolve(
        &self,
        id: Uuid,
        expected: &Status,
        resolution: Resolution,
    ) -> Result<(), String> {
        let slot = self.lock(id)?;
        let mut binding = slot.read()?.ok_or("File sync is disabled on this device")?;
        if !matches!(expected, Status::Conflict { .. }) || &binding.status != expected {
            return Err("The sync conflict changed. Open the file menu again.".into());
        }
        binding.resolution = Some(resolution);
        slot.write(&binding)
    }
}

fn destination(path: &Path) -> Result<PathBuf, String> {
    let filename = path.file_name().ok_or("Choose a file name")?;
    let parent = path.parent().ok_or("Choose a folder for this file")?;
    Ok(parent.canonicalize().map_err(text)?.join(filename))
}

fn try_lock(path: &Path) -> Result<File, String> {
    let file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .map_err(text)?;
    file.try_lock()
        .map_err(|e| format!("File sync is busy: {e}"))?;
    Ok(file)
}

impl LockedBinding {
    pub fn read(&self) -> Result<Option<Binding>, String> {
        read_binding(&self.path)
    }

    pub fn write(&self, binding: &Binding) -> Result<(), String> {
        write_atomic(&self.path, true, |file| {
            serde_json::to_writer(file, binding).map_err(io::Error::other)
        })
        .map_err(text)
    }
}

fn read_binding(path: &Path) -> Result<Option<Binding>, String> {
    match File::open(path) {
        Ok(file) => serde_json::from_reader(file).map(Some).map_err(text),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(text(e)),
    }
}

pub fn local_snapshot(path: &Path) -> Result<Option<AssetSnapshot>, String> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() => Asset::new(path).snapshot_current().map(Some),
        Ok(_) => Err(format!("Choose a regular local file at {}", path.display())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(text(e)),
    }
}

pub fn same_extension(left: &Path, right: &Path) -> bool {
    let ext = |p: &Path| p.extension().map(|e| e.to_ascii_lowercase());
    ext(left) == ext(right)
}

pub async fn write_local_copy(
    asset: &Asset,
    digest: &str,
    path: &Path,
    expected: Option<&AssetSnapshot>,
) -> Result<(), String> {
    let temp = prepare_copy(asset, digest, path).await?;
    let (path, expected) = (path.to_owned(), expected.cloned());
    tokio::task::spawn_blocking(move || persist_copy(temp, &path, expected.as_ref()))
        .await
        .map_err(text)?
}

pub async fn download(asset: &Asset, path: &Path) -> Result<(), String> {
    let digest =
        crate::blob_digest(asset.path()).ok_or("The project file has no uploaded source")?;
    let path = path.to_owned();
    let (path, existing) = tokio::task::spawn_blocking(move || {
        let path = destination(&path)?;
        let existing = local_snapshot(&path)?;
        Ok::<_, String>((path, existing))
    })
    .await
    .map_err(text)??;
    let temp = prepare_copy(asset, digest, &path).await?;
    tokio::task::spawn_blocking(move || {
        // Never hold the locations lock across the network transfer.
        let (root, _locations) = Store::lock_locations()?;
        if Store::location_in_use(&path, &root)? {
            return Err("Choose a download location that is not synced to a project file".into());
        }
        persist_copy(temp, &path, existing.as_ref())
    })
    .await
    .map_err(text)?
}

async fn prepare_copy(
    asset: &Asset,
    digest: &str,
    path: &Path,
) -> Result<tempfile::NamedTempFile, String> {
    let parent = path.parent().ok_or("The local sync file needs a folder")?;
    let (temp, blob) = stage_copy(asset, parent).await?;
    if digest != blob.digest {
        return Err("Downloaded media did not match the server version".into());
    }
    Ok(temp)
}

pub async fn stage_copy(
    asset: &Asset,
    parent: &Path,
) -> Result<(tempfile::NamedTempFile, crate::MediaBlob), String> {
    let (asset, parent) = (asset.clone(), parent.to_owned());
    let snapshot = tokio::task::spawn_blocking(move || asset.snapshot())
        .await
        .map_err(text)??;
    let (temp, digest) = snapshot
        .stage_copy_async(move || tempfile::NamedTempFile::new_in(parent), || false)
        .await?;
    let temp = tokio::task::spawn_blocking(move || {
        temp.as_file().sync_all().map_err(text)?;
        Ok::<_, String>(temp)
    })
    .await
    .map_err(text)??;
    Ok((
        temp,
        crate::MediaBlob {
            length: snapshot.len(),
            digest,
        },
    ))
}

fn persist_copy(
    temp: tempfile::NamedTempFile,
    path: &Path,
    expected: Option<&AssetSnapshot>,
) -> Result<(), String> {
    if let Some(snapshot) = expected {
        let meta = fs::symlink_metadata(path).map_err(text)?;
        if !meta.is_file() {
            return Err("The local sync location is no longer a regular file".into());
        }
        temp.as_file()
            .set_permissions(meta.permissions())
            .map_err(text)?;
        snapshot.verify_current()?;
        temp.persist(path).map_err(text)?;
    } else {
        temp.persist_noclobber(path).map_err(text)?;
    }
    #[cfg(target_os = "android")]
    shrimply_project_document::project::publish_document(path)?;
    Ok(())
}
