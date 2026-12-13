//! Native local transports for the editing service.
use std::{io, path::Path, time::Duration};

use hyper_util::rt::TokioIo;
use tonic::transport::{Channel, Endpoint};
use tower::service_fn;

#[cfg(unix)]
mod unix;
#[cfg(unix)]
pub use unix::Listener;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::Listener;

pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

pub async fn connect(path: &Path, owner_pid: u32) -> Result<Channel, tonic::transport::Error> {
    #[cfg(unix)]
    let target = path.to_owned();
    #[cfg(windows)]
    let target = windows::pipe_name(path);
    Endpoint::from_static("http://localhost")
        .connect_timeout(CONNECT_TIMEOUT)
        .connect_with_connector(service_fn(move |_: http::Uri| {
            let target = target.clone();
            async move {
                #[cfg(unix)]
                let stream = unix::open_stream(&target, owner_pid).await?;
                #[cfg(windows)]
                let stream = windows::open_stream(&target, owner_pid).await?;
                Ok::<_, io::Error>(TokioIo::new(stream))
            }
        }))
        .await
}
