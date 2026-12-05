pub use panko::Color;
pub use shrimply_audio_engine as audio;
pub use shrimply_editor_state::player_state;
pub use shrimply_project_document::{caption, project, time_format};
pub use shrimply_surface_gl::gl_loader;
pub use shrimply_visual_cuda as video;

use project::Time;

pub use shrimply_preview_interaction_nori::captions;
mod cuda_gl;
#[cfg(target_os = "linux")]
mod intel_gl;
pub use shrimply_preview_interaction_nori::surface::background_color;
pub use shrimply_preview_interaction_nori::{geometry, guides, navigation, provider, surface};
mod media;
pub mod renderer;

pub use media::{PreviewMedia, PreviewMediaUpdate};
pub use shrimply_preview_render_core::playback::toolbar;

pub mod preferences {
    pub use shrimply_editor_state::preferences as store;
}

pub mod timeline {
    pub use shrimply_components_nori::canvas as renderer;
}

pub fn playback_time_label(position: Time, duration: Time) -> String {
    format!(
        "{} / {}",
        time_format::playback_time(position),
        time_format::playback_time(duration)
    )
}

pub use shrimply_preview_interaction_nori::controller;
pub use shrimply_preview_provider_nori::playback::{
    playback_speed_label, rendered_frame_rate_label,
};
