#[cfg(not(any(target_arch = "wasm32", target_os = "macos", target_os = "android")))]
pub mod desktop_open;
pub mod editor;
#[cfg(not(target_arch = "wasm32"))]
pub mod history;
pub mod launcher;
pub mod screen_color;
