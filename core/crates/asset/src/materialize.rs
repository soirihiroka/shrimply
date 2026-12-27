//! Native files for consumers that cannot use a range reader.
use super::{Asset, AssetSnapshot, Source};
use std::{
    io,
    path::{Path, PathBuf},
    sync::{Arc, Weak},
};
use tempfile::NamedTempFile;

pub(crate) type Staging = tokio::sync::Mutex<Weak<NamedTempFile>>;

/// A read-only path lease. Keep it alive until the consumer finishes.
#[derive(Clone)]
pub enum MaterializedFile {
    Local(PathBuf),
    Temporary(Arc<NamedTempFile>),
}

impl MaterializedFile {
    pub fn path(&self) -> &Path {
        match self {
            Self::Local(path) => path,
            Self::Temporary(file) => file.path(),
        }
    }
}

impl Asset {
    /// Give synchronous codecs a seekable reader without changing the asset's identity.
    pub async fn stage_remote(&mut self, cancelled: impl FnMut() -> bool) -> Result<(), String> {
        if let Source::Remote(ranges) = &self.source {
            let MaterializedFile::Temporary(file) = self.materialize(cancelled).await? else {
                unreachable!("remote readers require a local copy");
            };
            self.bind_reader(ranges.length, move || Ok(Box::new(file.reopen()?)));
        }
        Ok(())
    }

    /// Return the current local path or share a temporary copy of an immutable source.
    /// Keep the returned handle alive until the consumer finishes.
    pub async fn materialize(
        &self,
        mut cancelled: impl FnMut() -> bool,
    ) -> Result<MaterializedFile, String> {
        let snapshot = self.snapshot_async().await?;
        let slot = match &self.source {
            Source::Reader(reader) => &reader.staged,
            Source::Remote(ranges) => &ranges.staged,
            Source::Local(_) => return Ok(MaterializedFile::Local(self.entry()?.path.clone())),
            Source::ProjectReference => unreachable!("unresolved assets cannot be snapshotted"),
        };
        let mut current = slot.lock().await;
        if cancelled() {
            return Err("Media copy cancelled".into());
        }
        if let Some(file) = current.upgrade() {
            return Ok(MaterializedFile::Temporary(file));
        }
        let mut suffix = std::ffi::OsString::new();
        if let Some(extension) = self.path().extension() {
            suffix.push(".");
            suffix.push(extension);
        }
        let (file, _) = snapshot
            .stage_copy_async(
                move || tempfile::Builder::new().suffix(&suffix).tempfile(),
                cancelled,
            )
            .await?;
        let file = Arc::new(file);
        *current = Arc::downgrade(&file);
        Ok(MaterializedFile::Temporary(file))
    }
}

impl AssetSnapshot {
    /// Destination-owned copies (sync and export) must be staged beside their target.
    pub async fn stage_copy_async(
        &self,
        create: impl FnOnce() -> io::Result<NamedTempFile> + Send + 'static,
        mut cancelled: impl FnMut() -> bool,
    ) -> Result<(NamedTempFile, String), String> {
        use tokio::io::AsyncWriteExt;
        if cancelled() {
            return Err("Media copy cancelled".into());
        }
        let Source::Remote(ranges) = &self.asset.source else {
            let snapshot = self.clone();
            let result = tokio::task::spawn_blocking(move || {
                let mut temp = create().map_err(|e| e.to_string())?;
                let (_, digest) = snapshot.copy_verified(&mut temp)?;
                Ok((temp, digest))
            })
            .await
            .map_err(|e| e.to_string())?;
            return if cancelled() {
                Err("Media copy cancelled".into())
            } else {
                result
            };
        };
        let (temp, file) = tokio::task::spawn_blocking(move || {
            let temp = create()?;
            let file = temp.reopen()?;
            Ok::<_, io::Error>((temp, file))
        })
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
        let mut destination = tokio::fs::File::from_std(file);
        let mut hash = shrimply_resource_pipeline::fingerprint::Writer::default();
        ranges
            .write_to(&mut destination, &mut hash, &mut cancelled)
            .await?;
        destination.flush().await.map_err(|e| e.to_string())?;
        Ok((temp, hash.finish()))
    }
}

/// A new project output. The producer owns it until the edit accepts it.
/// Unclaimed files (including failed or cancelled encodes) disappear on drop.
pub struct PendingFile {
    directory: tempfile::TempDir,
    path: PathBuf,
}

impl PendingFile {
    pub async fn new(parent: &Path, filename: &str) -> Result<Self, String> {
        if Path::new(filename).file_name() != Some(filename.as_ref()) {
            return Err(format!("invalid output filename {filename:?}"));
        }
        let parent = parent.to_owned();
        let directory = tokio::task::spawn_blocking(move || {
            std::fs::create_dir_all(&parent)?;
            tempfile::Builder::new().prefix("").tempdir_in(parent)
        })
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
        let path = directory.path().join(filename);
        Ok(Self { directory, path })
    }

    pub async fn create(parent: &Path, filename: &str) -> Result<(Self, tokio::fs::File), String> {
        let output = Self::new(parent, filename).await?;
        let file = tokio::fs::File::create_new(output.path())
            .await
            .map_err(|e| e.to_string())?;
        Ok((output, file))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn keep(self) {
        let _ = self.directory.keep();
    }
}
