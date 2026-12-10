use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use shrimply_asset::{Asset, AssetSnapshot};
use uuid::Uuid;

use crate::ProjectLink;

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
            path,
            status: if digest.is_some() {
                Status::Synced
            } else {
                Status::Waiting
            },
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
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error.to_string()),
        };
        let mut ids = Vec::new();
        for entry in entries {
            let entry = entry.map_err(text)?;
            let path = entry.path();
            if path
                .extension()
                .is_some_and(|extension| extension == "json")
                && let Some(id) = path.file_stem().and_then(|stem| stem.to_str())
                && let Ok(id) = Uuid::parse_str(id)
            {
                ids.push(id);
            }
        }
        Ok(ids)
    }

    pub fn read(&self, id: Uuid) -> Result<Option<Binding>, String> {
        read(&self.path(id))
    }

    pub fn lock(&self, id: Uuid) -> Result<LockedBinding, String> {
        fs::create_dir_all(&self.0).map_err(text)?;
        let path = self.path(id);
        let file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(path.with_extension("lock"))
            .map_err(text)?;
        file.try_lock()
            .map_err(|error| format!("File sync is busy: {error}"))?;
        Ok(LockedBinding { path, _lock: file })
    }

    pub fn start_import(&self, id: Uuid, path: &Path, digest: String) -> Result<(), String> {
        let slot = self.lock(id)?;
        if slot.read()?.is_none() {
            slot.write(&Binding::new(path.to_owned(), Some(digest)))?;
        }
        Ok(())
    }

    pub fn select_location(&self, id: Uuid, path: &Path) -> Result<(), String> {
        let slot = self.lock(id)?;
        let filename = path.file_name().ok_or("Choose a file name")?;
        let parent = path.parent().ok_or("Choose a folder for this file")?;
        let path = parent.canonicalize().map_err(text)?.join(filename);
        // File pickers can return an existing destination. Keep it until it has
        // been compared with the server version or explicitly chosen in a conflict.
        if slot.read()?.is_some_and(|binding| binding.path == path) {
            return Ok(());
        }
        slot.write(&Binding::new(path, None))
    }

    pub fn stop(&self, id: Uuid) -> Result<(), String> {
        let slot = self.lock(id)?;
        match fs::remove_file(slot.path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.to_string()),
        }
    }

    pub fn resolve(&self, id: Uuid, resolution: Resolution) -> Result<(), String> {
        let slot = self.lock(id)?;
        let mut binding = slot.read()?.ok_or("File sync is disabled on this device")?;
        if !matches!(binding.status, Status::Conflict { .. }) {
            return Err("The file no longer has a sync conflict".into());
        }
        binding.resolution = Some(resolution);
        slot.write(&binding)
    }
}

impl LockedBinding {
    pub fn read(&self) -> Result<Option<Binding>, String> {
        read(&self.path)
    }

    pub fn write(&self, binding: &Binding) -> Result<(), String> {
        let parent = self.path.parent().expect("sync state has a parent");
        let mut file = tempfile::NamedTempFile::new_in(parent).map_err(text)?;
        serde_json::to_writer(file.as_file_mut(), binding).map_err(text)?;
        file.as_file().sync_all().map_err(text)?;
        file.persist(&self.path).map_err(text)?;
        Ok(())
    }
}

fn read(path: &Path) -> Result<Option<Binding>, String> {
    match File::open(path) {
        Ok(file) => serde_json::from_reader(file).map(Some).map_err(text),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

pub fn local_snapshot(path: &Path) -> Result<Option<AssetSnapshot>, String> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() => Asset::new(path).snapshot().map(Some),
        Ok(_) => Err(format!("Choose a regular local file at {}", path.display())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

pub fn write_local_copy(
    asset: &Asset,
    digest: &str,
    path: &Path,
    expected: Option<&AssetSnapshot>,
) -> Result<(), String> {
    let parent = path.parent().ok_or("The local sync file needs a folder")?;
    let mut temporary = tempfile::NamedTempFile::new_in(parent).map_err(text)?;
    let (_, copied) = asset.snapshot()?.copy_verified(temporary.as_file_mut())?;
    if digest != copied {
        return Err("Downloaded media did not match the server version".into());
    }
    temporary.flush().map_err(text)?;
    if let Some(snapshot) = expected {
        let metadata = fs::symlink_metadata(path).map_err(text)?;
        temporary
            .as_file()
            .set_permissions(metadata.permissions())
            .map_err(text)?;
        snapshot.verify_current()?;
        temporary.as_file().sync_all().map_err(text)?;
        temporary.persist(path).map_err(text)?;
    } else {
        temporary.as_file().sync_all().map_err(text)?;
        temporary.persist_noclobber(path).map_err(text)?;
    }
    Ok(())
}

fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}
