use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
};

use shrimply_project_document::project::Asset;
use shrimply_project_protocol::{UPLOAD_CHUNK_BYTES, UploadReceipt, valid_digest};
use shrimply_resource_pipeline::fingerprint::Writer;
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use uuid::Uuid;

use crate::store::Failure;

pub(super) struct BlobStore {
    directory: PathBuf,
    uploads: Vec<Mutex<()>>,
}

impl BlobStore {
    pub(super) fn new(database: &Path) -> Self {
        let mut directory = database.as_os_str().to_os_string();
        directory.push(".media");
        Self {
            directory: directory.into(),
            uploads: (0..16).map(|_| Mutex::new(())).collect(),
        }
    }

    pub(super) fn blob(&self, digest: &str) -> Result<PathBuf, Failure> {
        validate_digest(digest)?;
        Ok(self.directory.join("blobs").join(digest))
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

    pub(super) fn probe(&self, digest: &str, length: u64) -> Result<Vec<u8>, Failure> {
        let path = self.blob(digest)?;
        let _upload = self.lock(digest);
        let mut asset = Asset::new(Path::new("blobs").join(digest));
        asset.bind_reader(length, move || Ok(Box::new(fs::File::open(&path)?)));
        let info = shrimply_media_info::inspect(&asset).map_err(Failure::Storage)?;
        shrimply_rpc::encode(info.as_ref()).map_err(|error| Failure::Storage(error.to_string()))
    }

    pub(super) fn discard_partial(&self, project: Uuid, digest: &str) -> Result<(), Failure> {
        ignore_missing(fs::remove_file(self.partial(project, digest)?))
    }

    pub(super) fn migrate_project(
        &self,
        project: Uuid,
        mut register: impl FnMut(&str, u64) -> Result<(), Failure>,
    ) -> Result<(), Failure> {
        let directory = self.directory.join(project.to_string());
        let entries = match fs::read_dir(&directory) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(storage(error)),
        };
        for entry in entries {
            let entry = entry.map_err(storage)?;
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            if let Some(digest) = name
                .strip_suffix(".upload")
                .filter(|digest| valid_digest(digest))
            {
                let partial = self.partial(project, digest)?;
                fs::create_dir_all(partial.parent().expect("upload has a directory"))
                    .map_err(storage)?;
                if !partial.exists() {
                    fs::rename(entry.path(), partial).map_err(storage)?;
                }
            } else if valid_digest(name) {
                let length = verify(&entry.path(), name)?;
                self.install(&entry.path(), name, length)?;
                register(name, length)?;
                fs::remove_file(entry.path()).map_err(storage)?;
            }
        }
        Ok(())
    }

    fn install(&self, source: &Path, digest: &str, length: u64) -> Result<(), Failure> {
        let path = self.blob(digest)?;
        let parent = path.parent().expect("blob has a directory");
        fs::create_dir_all(parent).map_err(storage)?;
        match fs::hard_link(source, &path) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                if file_length(&path)? != Some(length) {
                    return Err(Failure::Storage(format!(
                        "media blob {digest} has an unexpected length"
                    )));
                }
            }
            Err(error) => return Err(storage(error)),
        }
        #[cfg(unix)]
        {
            fs::File::open(parent)
                .and_then(|directory| directory.sync_all())
                .map_err(storage)?;
            fs::File::open(&self.directory)
                .and_then(|directory| directory.sync_all())
                .map_err(storage)?;
        }
        Ok(())
    }

    pub(super) fn progress(&self, project: Uuid, digest: &str) -> Result<UploadReceipt, Failure> {
        let path = self.partial(project, digest)?;
        let _upload = self.lock(digest);
        Self::progress_at_path(&path)
    }

    fn progress_at_path(path: &Path) -> Result<UploadReceipt, Failure> {
        let offset = file_length(path)?.unwrap_or(0);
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
        let receipt = Self::progress_at_path(&partial)?;
        if receipt.offset > total {
            return Err(Failure::BadRequest("upload size changed".into()));
        }
        if receipt.offset != offset {
            return Ok(receipt);
        }
        let next = offset
            .checked_add(bytes.len() as u64)
            .filter(|next| *next <= total)
            .ok_or_else(|| Failure::BadRequest("upload chunk exceeds media length".into()))?;
        if next == offset && total != offset {
            return Err(Failure::BadRequest("upload chunk is empty".into()));
        }
        let parent = partial.parent().expect("upload has a directory");
        fs::create_dir_all(parent).map_err(storage)?;
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&partial)
            .map_err(storage)?;
        file.write_all(bytes)
            .and_then(|()| file.sync_data())
            .map_err(storage)?;
        drop(file);
        if next != total {
            return Ok(UploadReceipt {
                offset: next,
                complete: false,
            });
        }
        if let Err(error) = verify(&partial, digest) {
            if matches!(error, Failure::BadRequest(_)) {
                self.discard_partial(project, digest)?;
            }
            return Err(error);
        }
        self.install(&partial, digest, next)?;
        Ok(UploadReceipt {
            offset: next,
            complete: true,
        })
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
        let path = self.blob(digest)?;
        let mut file = tokio::fs::File::open(path).await.map_err(|error| {
            if error.kind() == io::ErrorKind::NotFound {
                Failure::Missing
            } else {
                storage(error)
            }
        })?;
        if file.metadata().await.map_err(storage)?.len() != total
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
            .map_err(storage)?;
        Ok(file.take(length))
    }
}

pub(super) fn validate_digest(digest: &str) -> Result<(), Failure> {
    if !valid_digest(digest) {
        return Err(Failure::BadRequest(
            "invalid SHA-256 media identifier".into(),
        ));
    }
    Ok(())
}

fn ignore_missing(result: io::Result<()>) -> Result<(), Failure> {
    match result {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(storage(error)),
    }
}

fn verify(path: &Path, digest: &str) -> Result<u64, Failure> {
    let mut checksum = Writer::default();
    let length =
        io::copy(&mut fs::File::open(path).map_err(storage)?, &mut checksum).map_err(storage)?;
    if checksum.finish() != digest {
        return Err(Failure::BadRequest(
            "media bytes do not match their SHA-256 identifier".into(),
        ));
    }
    Ok(length)
}

fn file_length(path: &Path) -> Result<Option<u64>, Failure> {
    match fs::metadata(path) {
        Ok(metadata) => Ok(Some(metadata.len())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(storage(error)),
    }
}

fn storage(error: io::Error) -> Failure {
    Failure::Storage(error.to_string())
}
