#![cfg(any(target_os = "linux", windows, target_os = "android"))]

pub mod device;
#[cfg(all(any(target_os = "linux", windows), feature = "preview"))]
pub mod opengl;
#[cfg(all(any(target_os = "linux", windows), feature = "preview"))]
pub mod preview;
#[cfg(feature = "renderer")]
mod renderer;
#[cfg(feature = "renderer")]
pub mod surface;
#[cfg(feature = "renderer")]
pub use renderer::*;
