use crate::compositor::Compositor;
use shrimply_3dgs_core::TrackingCameraSource;
use shrimply_project_document::project::{ItemAddress, Project, Time, TrackAddress};
use shrimply_visual_core::camera_reconstruction::{self, AnalysisFrameRenderer};
use std::sync::atomic::AtomicBool;

pub fn analyze(
    project: Project,
    address: ItemAddress,
    source: TrackingCameraSource,
    server_url: String,
) {
    camera_reconstruction::analyze(project, address, source, server_url, renderer);
}

fn renderer() -> Result<Box<dyn AnalysisFrameRenderer>, String> {
    Ok(Box::new(Compositor::default()))
}

impl AnalysisFrameRenderer for Compositor {
    fn render_jpeg(
        &mut self,
        project: &Project,
        position: Time,
        track: &TrackAddress,
        cancelled: &AtomicBool,
    ) -> Result<Option<Vec<u8>>, String> {
        self.set_capture_target(shrimply_preview_render_core::CaptureTarget::Track(
            track.clone(),
        ));
        let frame =
            self.render_accurate_rgba(project, position, cancelled, "camera analysis cancelled")?;
        let stride = project.canvas_size.width as usize * size_of::<u32>();
        camera_reconstruction::encode_tracking_frame(&frame.pixels, project.canvas_size, stride)
    }
}
