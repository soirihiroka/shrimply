#![cfg(any(target_os = "linux", windows))]

pub use panko::Color;
pub use shrimply_audio_engine as audio;
pub use shrimply_editor_state::player_state;
pub use shrimply_project_document::{caption, project, time_format};
pub use shrimply_surface_gl::gl_loader;

use project::{Project, Time};

pub use shrimply_preview_interaction_nori::captions;
pub use shrimply_preview_interaction_nori::surface::background_color;
pub use shrimply_preview_interaction_nori::{geometry, guides, navigation, provider, surface};
#[cfg(target_os = "linux")]
pub mod gtk;
pub mod renderer;

pub use shrimply_preview_render_vulkan::worker::{
    Frame, spawn_inspection_worker, spawn_snapshot_worker,
};
pub type VideoEvent = shrimply_preview_render_core::worker::VideoEvent<Frame>;
pub type PreviewMedia = shrimply_preview_render_core::playback::PreviewMedia<Frame>;
pub type PreviewMediaUpdate = shrimply_preview_render_core::playback::PreviewMediaUpdate<Frame>;

pub fn spawn_worker(
    project: Project,
    config: shrimply_preview_render_core::worker::RenderResourceConfig,
    observer: Option<shrimply_preview_render_core::worker::PlaybackRenderObserver>,
) -> (
    shrimply_preview_render_core::worker::VideoCommandSender,
    shrimply_preview_render_core::worker::EventReceiver<VideoEvent>,
) {
    shrimply_preview_render_vulkan::worker::spawn_worker(project, config, observer, None)
}

pub use shrimply_preview_render_core::playback::toolbar;
pub use shrimply_preview_render_core::scopes;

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
