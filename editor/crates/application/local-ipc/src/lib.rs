#[cfg(unix)]
pub use std::os::unix::net::{UnixListener as Listener, UnixStream as Stream};

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{Listener, Stream};

#[cfg(not(target_arch = "wasm32"))]
pub mod rpc;

#[cfg(all(target_os = "linux", feature = "portal"))]
pub mod portal;
