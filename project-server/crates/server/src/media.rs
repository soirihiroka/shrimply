use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
};

use shrimply_project_document::project::Asset;
use shrimply_project_protocol::{UPLOAD_CHUNK_BYTES, UploadReceipt, valid_digest};
use shrimply_resource_pipeline::fingerprint::Writer;
use shrimply_rpc::project::StorageInfoReply;
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use uuid::Uuid;

use crate::store::Failure;

pub(super) struct BlobStore {
    directory: PathBuf,
    uploads: [Mutex<()>; 16],
}

impl BlobStore {
    pub(super) fn new(database: &Path) -> Self {
        Self {
            directory: with_suffix(database, ".blobs"),
            uploads: std::array::from_fn(|_| Mutex::new(())),
        }
    }

    pub(super) fn blob(&self, digest: &str) -> Result<PathBuf, Failure> {
        validate_digest(digest)?;
        Ok(self.directory.join(digest))
    }

    pub(super) fn storage_info(&self, database: &Path) -> Result<StorageInfoReply, Failure> {
        let database_bytes = fs::metadata(database).map_err(Failure::storage)?.len()
            + file_length(&with_suffix(database, "-wal"))?.unwrap_or(0);
        let mut blob_bytes = 0;
        let volume = match fs::read_dir(&self.directory) {
            Ok(entries) => {
                for entry in entries {
                    let entry = entry.map_err(Failure::storage)?;
                    if entry.file_name().to_str().is_some_and(valid_digest) {
                        blob_bytes += file_length(&entry.path())?.unwrap_or(0);
                    }
                }
                self.directory.as_path()
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => database
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or_else(|| Path::new(".")),
            Err(e) => return Err(Failure::storage(e)),
        };
        let (disk_available_bytes, disk_total_bytes) =
            disk_space(volume).map_err(Failure::storage)?;
        Ok(StorageInfoReply {
            database_bytes,
            blob_bytes,
            disk_available_bytes,
            disk_total_bytes,
        })
    }

    fn partial(&self, project: Uuid, digest: &str) -> Result<PathBuf, Failure> {
        validate_digest(digest)?;
        Ok(self
            .directory
            .join("uploads")
            .join(project.to_string())
            .join(digest))
    }

    pub(super) fn remove_uploads(&self, project: Uuid) -> Result<(), Failure> {
        ignore_missing(fs::remove_dir_all(
            self.directory.join("uploads").join(project.to_string()),
        ))
    }

    pub(super) fn remove_blob(&self, digest: &str) -> Result<(), Failure> {
        ignore_missing(fs::remove_file(self.blob(digest)?))
    }

    pub(super) async fn has_blob(&self, digest: &str, length: u64) -> Result<bool, Failure> {
        let path = self.blob(digest)?;
        match tokio::fs::metadata(&path).await {
            Ok(meta) => Ok(meta.len() == length),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(Failure::storage(error)),
        }
    }

    pub(super) fn probe(&self, digest: &str, length: u64) -> Result<Vec<u8>, Failure> {
        let path = self.blob(digest)?;
        let _upload = self.lock(digest);
        let mut asset = Asset::new(Path::new("blobs").join(digest));
        asset.bind_reader(length, move || Ok(Box::new(fs::File::open(&path)?)));
        let info = shrimply_media_info::inspect(&asset).map_err(Failure::Storage)?;
        shrimply_rpc::encode(info.as_ref()).map_err(Failure::storage)
    }

    pub(super) fn discard_completed(&self, project: Uuid, digest: &str) -> Result<(), Failure> {
        ignore_missing(fs::remove_file(
            self.partial(project, digest)?.with_extension("verified"),
        ))
    }

    fn install_verified(
        &self,
        verified: &Path,
        digest: &str,
        length: u64,
    ) -> Result<UploadReceipt, Failure> {
        let path = self.blob(digest)?;
        let parent = path.parent().expect("blob has a directory");
        fs::create_dir_all(parent).map_err(Failure::storage)?;
        match fs::hard_link(verified, &path) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                if file_length(&path)? != Some(length) {
                    return Err(Failure::Storage(format!(
                        "media blob {digest} has an unexpected length"
                    )));
                }
            }
            Err(e) => return Err(Failure::storage(e)),
        }
        #[cfg(unix)]
        fs::File::open(parent)
            .and_then(|dir| dir.sync_all())
            .map_err(Failure::storage)?;
        Ok(UploadReceipt {
            offset: length,
            complete: true,
        })
    }

    pub(super) fn progress(&self, project: Uuid, digest: &str) -> Result<UploadReceipt, Failure> {
        let path = self.partial(project, digest)?;
        let _upload = self.lock(digest);
        let offset = match file_length(&path.with_extension("verified"))? {
            Some(length) => length,
            None => file_length(&path)?.unwrap_or(0),
        };
        Ok(UploadReceipt {
            offset,
            complete: false,
        })
    }

    pub(super) fn append(
        &self,
        project: Uuid,
        digest: &str,
        offset: u64,
        total: u64,
        bytes: &[u8],
    ) -> Result<UploadReceipt, Failure> {
        let partial = self.partial(project, digest)?;
        let _upload = self.lock(digest);
        let verified = partial.with_extension("verified");
        if let Some(length) = file_length(&verified)? {
            if length != total {
                return Err(Failure::BadRequest("upload size changed".into()));
            }
            return self.install_verified(&verified, digest, length);
        }
        let current = file_length(&partial)?.unwrap_or(0);
        if current > total {
            return Err(Failure::BadRequest("upload size changed".into()));
        }
        if current != offset {
            return Ok(UploadReceipt {
                offset: current,
                complete: false,
            });
        }
        let next = offset
            .checked_add(bytes.len() as u64)
            .filter(|&n| n <= total)
            .ok_or_else(|| Failure::BadRequest("upload chunk exceeds media length".into()))?;
        if next == offset && total != offset {
            return Err(Failure::BadRequest("upload chunk is empty".into()));
        }
        fs::create_dir_all(partial.parent().expect("upload has a directory"))
            .map_err(Failure::storage)?;
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&partial)
            .map_err(Failure::storage)?;
        file.write_all(bytes)
            .and_then(|()| file.sync_data())
            .map_err(Failure::storage)?;
        drop(file);
        if next != total {
            return Ok(UploadReceipt {
                offset: next,
                complete: false,
            });
        }
        if let Err(error) = verify(&partial, digest) {
            if matches!(error, Failure::BadRequest(_)) {
                ignore_missing(fs::remove_file(&partial))?;
            }
            return Err(error);
        }
        fs::rename(&partial, &verified).map_err(Failure::storage)?;
        self.install_verified(&verified, digest, next)
    }

    fn lock(&self, digest: &str) -> MutexGuard<'_, ()> {
        let index = usize::from_str_radix(&digest[..1], 16).expect("validated digest");
        self.uploads[index]
            .lock()
            .expect("project upload lock poisoned")
    }

    pub(super) async fn read(
        &self,
        digest: &str,
        offset: u64,
        length: u64,
        total: u64,
    ) -> Result<impl tokio::io::AsyncRead + use<>, Failure> {
        let mut file = tokio::fs::File::open(self.blob(digest)?)
            .await
            .map_err(|e| {
                if e.kind() == io::ErrorKind::NotFound {
                    Failure::Missing
                } else {
                    Failure::storage(e)
                }
            })?;
        if file.metadata().await.map_err(Failure::storage)?.len() != total
            || length == 0
            || length > UPLOAD_CHUNK_BYTES as u64
            || offset.checked_add(length).is_none_or(|end| end > total)
        {
            return Err(Failure::BadRequest(
                "invalid media range or revision".into(),
            ));
        }
        file.seek(io::SeekFrom::Start(offset))
            .await
            .map_err(Failure::storage)?;
        Ok(file.take(length))
    }
}

pub(super) fn validate_digest(digest: &str) -> Result<(), Failure> {
    valid_digest(digest)
        .then_some(())
        .ok_or_else(|| Failure::BadRequest("invalid SHA-256 media identifier".into()))
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut out = path.as_os_str().to_os_string();
    out.push(suffix);
    out.into()
}

fn ignore_missing(result: io::Result<()>) -> Result<(), Failure> {
    match result {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(Failure::storage(e)),
    }
}

fn verify(path: &Path, digest: &str) -> Result<(), Failure> {
    let mut checksum = Writer::default();
    io::copy(
        &mut fs::File::open(path).map_err(Failure::storage)?,
        &mut checksum,
    )
    .map_err(Failure::storage)?;
    if checksum.finish() != digest {
        return Err(Failure::BadRequest(
            "media bytes do not match their SHA-256 identifier".into(),
        ));
    }
    Ok(())
}

fn file_length(path: &Path) -> Result<Option<u64>, Failure> {
    match fs::metadata(path) {
        Ok(meta) => Ok(Some(meta.len())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Failure::storage(e)),
    }
}

#[cfg(unix)]
fn disk_space(path: &Path) -> io::Result<(u64, u64)> {
    let stats =
        nix::sys::statvfs::statvfs(path).map_err(|e| io::Error::from_raw_os_error(e as i32))?;
    let bytes = |blocks: u128| {
        u64::try_from(blocks * u128::from(stats.fragment_size())).unwrap_or(u64::MAX)
    };
    Ok((
        bytes(stats.blocks_available().into()),
        bytes(stats.blocks().into()),
    ))
}

#[cfg(windows)]
fn disk_space(path: &Path) -> io::Result<(u64, u64)> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

    let path: Vec<u16> = path
        .canonicalize()?
        .as_os_str()
        .encode_wide()
        .chain([0])
        .collect();
    let (mut available, mut total) = (0, 0);
    if unsafe {
        GetDiskFreeSpaceExW(
            path.as_ptr(),
            &mut available,
            &mut total,
            std::ptr::null_mut(),
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok((available, total))
}
