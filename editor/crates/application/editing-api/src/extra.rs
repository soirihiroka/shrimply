use crate::{edit::MutationResult, protocol::*};
use shrimply_project_document::project::{self, Project};

pub fn settings(
    project: &mut Project,
    request: &ProjectSettingsRequest,
) -> Result<MutationResult, String> {
    if let Some(name) = &request.name {
        if name.trim().is_empty() {
            return Err("project name must not be empty".into());
        }
        project.name = name.clone();
    }
    let mut canvas_size = project.canvas_size;
    if let Some(w) = request.width {
        canvas_size.width = w;
    }
    if let Some(h) = request.height {
        canvas_size.height = h;
    }
    let frame_rate = match &request.fps {
        Some(fps) => {
            let fps = crate::edit::positive_fraction(fps, "frame rate")?;
            if !project::COMMON_FRAME_RATES.iter().any(|r| r.value == fps) {
                return Err("unsupported project frame rate".into());
            }
            if fps != project.fps && project.has_timeline_items() {
                return Err("frame rate can only be changed on an empty timeline".into());
            }
            fps
        }
        None => project.fps,
    };
    project.set_video_settings(canvas_size, frame_rate)?;
    project.validate()?;
    Ok(MutationResult::default())
}
