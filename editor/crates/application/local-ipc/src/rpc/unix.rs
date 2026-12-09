use std::{
    fs,
    os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt},
    path::PathBuf,
};

use futures_util::{Stream, stream};
use hyper_util::rt::TokioIo;
use tokio::net::{UnixListener, UnixStream};
use tower::service_fn;

use super::{CONNECT_TIMEOUT, Channel, Endpoint, Path, io};

pub async fn connect(path: &Path, _owner_pid: u32) -> Result<Channel, tonic::transport::Error> {
    let path = path.to_owned();
    Endpoint::from_static("http://localhost")
        .connect_timeout(CONNECT_TIMEOUT)
        .connect_with_connector(service_fn(move |_: http::Uri| {
            let path = path.clone();
            async { UnixStream::connect(path).await.map(TokioIo::new) }
        }))
        .await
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
            Ok(metadata) if metadata.uid() == uid && metadata.file_type().is_socket() => {
                match std::os::unix::net::UnixStream::connect(path) {
                    Ok(_) => {
                        return Err(io::Error::new(
                            io::ErrorKind::AddrInUse,
                            "editing socket is already active",
                        ));
                    }
                    Err(error) if error.kind() == io::ErrorKind::ConnectionRefused => {
                        fs::remove_file(path)?
                    }
                    Err(error) if error.kind() == io::ErrorKind::NotFound => (),
                    Err(error) => return Err(error),
                }
            }
            Ok(_) => {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "editing socket path is not an owned socket",
                ));
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => (),
            Err(error) => return Err(error),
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
            Some((
                listener.listener.accept().await.map(|(stream, _)| stream),
                listener,
            ))
        })
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}
