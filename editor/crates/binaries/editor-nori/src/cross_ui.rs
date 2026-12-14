#[cfg(not(target_arch = "wasm32"))]
pub mod desktop_open;
pub mod editor;
#[cfg(not(target_arch = "wasm32"))]
pub mod history;
pub mod launcher;
pub mod screen_color;
