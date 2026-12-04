mod canvas_presenter;
pub mod gl_loader;
mod renderer;

pub use canvas_presenter::CanvasPresenter;
pub use renderer::TimelineRenderer;

use shrimply_components_nori::{audio_meter::AudioMeter, canvas::UVec2};
use std::time::Instant;

#[derive(Default)]
pub struct GlAudioMeter {
    renderer: TimelineRenderer,
    meter: AudioMeter,
}

impl GlAudioMeter {
    pub fn render(&mut self, peaks: [f32; 2], size: UVec2, scale: f32) -> Result<(), String> {
        self.meter.update(peaks, Instant::now());
        self.renderer.draw(
            size,
            scale,
            shrimply_cross_ui_theme::current().view_bg,
            |painter| {
                self.meter.draw(
                    painter.canvas(),
                    size.x as f32 / scale,
                    size.y as f32 / scale,
                )
            },
        )
    }

    pub fn destroy(&mut self) {
        self.renderer.destroy();
    }
}
