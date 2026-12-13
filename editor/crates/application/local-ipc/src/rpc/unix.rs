use std::{
    fs,
    os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
};

use futures_util::{Stream, stream};
use tokio::net::{UnixListener, UnixStream};

use super::io;

pub(super) async fn open_stream(path: &Path, _owner_pid: u32) -> io::Result<UnixStream> {
    UnixStream::connect(path).await
}

pub struct Listener {
    listener: UnixListener,
    path: PathBuf,
}

impl Listener {
    pub fn bind(path: &Path) -> io::Result<Self> {
        let directory = path.parent().expect("editing socket directory");
        fs::create_dir_all(directory)?;
        let owner = directory.symlink_metadata()?;
        // SAFETY: geteuid has no preconditions.
        let uid = unsafe { libc::geteuid() };
        if !owner.is_dir() || owner.uid() != uid {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "editing runtime directory is not owned by this user",
            ));
        }
        fs::set_permissions(directory, fs::Permissions::from_mode(0o700))?;
        match path.symlink_metadata() {
            Ok(meta) if meta.uid() == uid && meta.file_type().is_socket() => {
                match std::os::unix::net::UnixStream::connect(path) {
                    Ok(_) => {
                        return Err(io::Error::new(
                            io::ErrorKind::AddrInUse,
                            "editing socket is already active",
                        ));
                    }
                    Err(e) if e.kind() == io::ErrorKind::ConnectionRefused => {
                        fs::remove_file(path)?
                    }
                    Err(e) if e.kind() == io::ErrorKind::NotFound => (),
                    Err(e) => return Err(e),
                }
            }
            Ok(_) => {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "editing socket path is not an owned socket",
                ));
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(e),
        }
        let bound = Self {
            listener: UnixListener::bind(path)?,
            path: path.to_owned(),
        };
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
        Ok(bound)
    }

    pub fn incoming(self) -> impl Stream<Item = io::Result<UnixStream>> {
        stream::unfold(self, |listener| async {
            Some((listener.listener.accept().await.map(|(s, _)| s), listener))
        })
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}
