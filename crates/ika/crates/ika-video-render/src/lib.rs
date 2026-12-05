#![cfg(any(target_os = "linux", target_os = "android"))]

pub mod device;
#[cfg(all(target_os = "linux", feature = "opengl"))]
pub mod opengl;
#[cfg(feature = "renderer")]
mod renderer;
#[cfg(feature = "renderer")]
pub mod surface;
#[cfg(feature = "renderer")]
pub use renderer::*;
