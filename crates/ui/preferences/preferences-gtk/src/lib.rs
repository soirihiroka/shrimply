mod copilot;
mod editor;
pub mod page;
mod render;

#[cfg(target_os = "linux")]
pub use ika_video_render::device::warm_up_adapters;
pub use shrimply_preferences_core as store;
pub use shrimply_settings_ffi::copilot::poll as poll_copilot;

pub use shrimply_settings_ffi::project_navigation;
