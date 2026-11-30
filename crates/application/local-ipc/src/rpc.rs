//! Native local transports for the editing service.
use std::{io, path::Path, time::Duration};

use tonic::transport::{Channel, Endpoint};

#[cfg(unix)]
mod unix;
#[cfg(unix)]
pub use unix::{Listener, connect};
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{Listener, connect};

pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
