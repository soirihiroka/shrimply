//! Native image services capture the completed shared GPU preview asynchronously.
use super::Runtime;
use crate::bridge::export::write_document;
use serde_json::{Value, json};
use shrimply_export_core::job::{Job, Outcome, Update};
use shrimply_export_core::video::ExportProgress;
use shrimply_preview_render_core::playback::toolbar::ContextRequest;
use shrimply_preview_render_core::{
    CaptureTarget,
    capture::{PresentedFrame, RgbaFrame},
};
use std::{
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
};

pub(super) struct PreviewImage {
    job: Option<Job<PathBuf>>,
    pending: Option<Capture>,
    state: Value,
}

enum Capture {
    Preview(PresentedFrame<shrimply_preview_render_vulkan::worker::Frame>),
    Render {
        project: Box<shrimply_project_document::Project>,
        position: panko_core::Time,
        target: Option<CaptureTarget>,
        decoder_limit: usize,
    },
}

impl Capture {
    fn is_preview(&self) -> bool {
        matches!(self, Self::Preview(_) | Self::Render { target: None, .. })
    }

    fn png(self, cancelled: &AtomicBool) -> Result<Vec<u8>, String> {
        let png = match self {
            Self::Preview(PresentedFrame::Image(frame)) => frame.png()?,
            Self::Preview(PresentedFrame::Clear(size)) => RgbaFrame::transparent(size).png()?,
            Self::Render {
                project,
                position,
                target,
                decoder_limit,
            } => {
                let mut compositor = shrimply_preview_render_vulkan::Compositor::new()?;
                compositor.set_decoder_limit(decoder_limit);
                compositor
                    .render_rgba(&project, position, target, cancelled)?
                    .png()?
            }
        };
        if cancelled.load(Ordering::Acquire) {
            return Err("Preview image capture cancelled".into());
        }
        Ok(png)
    }
}

impl Runtime {
    pub(super) fn capture_preview_image(&mut self, request: ContextRequest) -> Result<(), String> {
        let frame = self
            .preview_frame
            .clone()
            .ok_or("The preview has no rendered image")?;
        let capture = if frame.image().is_some_and(|image| image.scaled_preview) {
            // Keep the authored capture extent while live playback uses the
            // display-sized texture. Only the requested capture reads pixels.
            let project = self
                .backend
                .project()
                .ok_or("Open a project first")?
                .clone();
            let position = self
                .presented_capture_position()
                .ok_or("The preview is updating. Capture again when it is ready.")?;
            self.render_image_capture(project, position, None)
        } else {
            Capture::Preview(frame)
        };
        self.capture_image(request, capture)
    }

    pub(super) fn capture_selected_frame(
        &mut self,
        selection: shrimply_timeline_nori::VideoFrameSelection,
        request: ContextRequest,
    ) -> Result<(), String> {
        let (project, position, items) = self
            .timeline
            .as_ref()
            .ok_or("Open a project first")?
            .selected_video_frame(selection);
        if items.is_empty() {
            return Err("No video is selected.".into());
        }
        let capture =
            self.render_image_capture(project, position, Some(CaptureTarget::Items(items)));
        self.capture_image(request, capture)
    }

    fn render_image_capture(
        &self,
        project: shrimply_project_document::Project,
        position: panko_core::Time,
        target: Option<CaptureTarget>,
    ) -> Capture {
        Capture::Render {
            project: Box::new(project),
            position,
            target,
            decoder_limit: shrimply_preferences_core::snapshot(&self.backend.preferences)
                .temporal_decoder_pool_size as usize,
        }
    }

    fn capture_image(&mut self, request: ContextRequest, capture: Capture) -> Result<(), String> {
        if self.preview_image.is_some() {
            return Err("An image capture is already pending".into());
        }
        let id = uuid::Uuid::new_v4().to_string();
        let preview = capture.is_preview();
        let saving = matches!(request, ContextRequest::SaveImage);
        let error_title = match (preview, saving) {
            (true, true) => "Could not save preview image",
            (false, true) => "Could not save selected frame",
            (true, false) => "Could not copy preview image",
            (false, false) => "Could not copy selected frame",
        };
        let mut state = json!({
            "id":id, "error_title":shrimply_i18n::text(error_title),
            "close_label":shrimply_i18n::text("Close"),
        });
        let (job, pending) = if saving {
            state["status"] = json!("choose");
            state["filename"] = json!(if preview { "preview.png" } else { "frame.png" });
            state["mime"] = json!("image/png");
            (None, Some(capture))
        } else {
            state["status"] = json!("running");
            state["label"] = json!(shrimply_i18n::text(if preview {
                "Copy Preview Image"
            } else {
                "Copy Selected Frame"
            }));
            let path = shrimply_path_core::cache_directory()?
                .join("exports/preview-images")
                .join(format!("{id}.png"));
            let wake = self.wake.clone();
            let job = Job::spawn(
                move |cancelled, _| {
                    let png = capture.png(&cancelled)?;
                    std::fs::create_dir_all(path.parent().expect("preview image directory"))
                        .map_err(|error| error.to_string())?;
                    std::fs::write(&path, png).map_err(|error| error.to_string())?;
                    Ok(path)
                },
                move || wake(),
            )?;
            (Some(job), None)
        };
        self.preview_image = Some(PreviewImage {
            job,
            pending,
            state,
        });
        Ok(())
    }

    pub(super) fn save_preview_image(&mut self, request: &Value) -> Result<Value, String> {
        let uri = super::export::destination(request)?;
        let image = self
            .preview_image
            .as_mut()
            .filter(|image| image.state["id"] == request["id"])
            .ok_or("The preview image changed")?;
        let capture = image
            .pending
            .take()
            .ok_or("No preview image is waiting to be saved")?;
        let kind = if capture.is_preview() {
            "preview_image"
        } else {
            "selected_frame"
        };
        self.begin_export(kind, uri, move |uri, cancelled, progress| {
            let png = capture.png(&cancelled)?;
            progress(ExportProgress::Finalizing);
            let name = write_document(uri, "image/png", None, |open| {
                shrimply_export_core::android::write_document(open()?, &png, cancelled)
                    .map_err(|error| error.to_string())
            })?;
            Ok(vec![name])
        })?;
        self.preview_image = None;
        Ok(json!({}))
    }

    pub fn poll_preview_image(&mut self) -> bool {
        let Some(image) = &mut self.preview_image else {
            return false;
        };
        let Some(job) = &mut image.job else {
            return false;
        };
        let Some(Update::Finished(result)) = job.poll() else {
            return false;
        };
        match result {
            Outcome::Complete(path) => {
                image.state["path"] = json!(path);
                image.state["status"] = json!("ready");
            }
            Outcome::Failed(error) => {
                image.state["status"] = json!("failed");
                image.state["error"] = json!(error);
            }
            Outcome::Cancelled => image.state["status"] = json!("cancelled"),
        }
        image.job = None;
        true
    }

    pub(super) fn dismiss_preview_image(&mut self, request: &Value) -> Result<Value, String> {
        if self
            .preview_image
            .as_ref()
            .is_some_and(|image| image.state["id"] == request["id"] && image.job.is_none())
        {
            self.preview_image = None;
        }
        Ok(json!({}))
    }

    pub(super) fn preview_image_snapshot(&self) -> Value {
        self.preview_image
            .as_ref()
            .map_or(Value::Null, |image| image.state.clone())
    }

    pub(super) fn preview_image_available(&self) -> bool {
        self.preview_image.is_none()
            && self.preview_frame.as_ref().is_some_and(|frame| {
                frame.image().is_none_or(|image| {
                    !image.scaled_preview || self.presented_capture_position().is_some()
                })
            })
    }

    fn presented_capture_position(&self) -> Option<panko_core::Time> {
        self.preview_interaction
            .presented_position(super::player::snapshot(&self.player).revision)
    }
}
