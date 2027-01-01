//! Caption and editable timeline formats.
pub mod captions;
#[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
pub mod timeline;
mod xml;
