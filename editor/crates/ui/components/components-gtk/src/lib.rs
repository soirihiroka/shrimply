pub use shrimply_components_core::{layout, presentation};
pub use shrimply_surface_gl::gl_loader;
pub mod canvas {
    pub use shrimply_components_nori::canvas::*;
    pub use shrimply_surface_gl::TimelineRenderer;
}
pub mod about;
pub mod cursor;
pub mod desktop_open;
pub mod drag_drop;
pub mod export_feedback;
pub mod file_picker;
pub mod icons;
pub mod i18n {
    pub use shrimply_i18n::{init_system_locale, text, text_args};
}
pub mod pinch_zoom;
pub mod playback_shortcuts;
pub mod project_open;
pub mod project_save;
pub mod project_settings;
pub mod resource_pipeline;
pub mod shortcuts;
pub mod toast;
pub mod touch;
pub mod ui;

#[macro_export]
macro_rules! tr {
    ($key:expr) => {
        $crate::i18n::text($key)
    };
}

pub mod trust;
