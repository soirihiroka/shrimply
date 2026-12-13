//! Explicit captures pin the displayed texture or the selected timeline state
//! before the file panel opens. Only the worker reads pixels and encodes PNG.
use super::*;
use shrimply_export_core::job::{Outcome, Update};
use shrimply_preview_render_core::playback::{PngCapture, PreviewFrameCapture};
use shrimply_preview_render_core::{CaptureTarget, playback::toolbar::ContextRequest};
use shrimply_project_document::project::Project;
use shrimply_timeline_nori::VideoFrameSelection;
use std::sync::atomic::Ordering;

#[derive(Clone)]
pub(super) enum Snapshot {
    Preview(PngCapture),
    Selected(Box<Project>, panko_core::Time, Vec<uuid::Uuid>),
}

impl App {
    pub(super) fn capture_frame(
        &mut self,
        selection: Option<VideoFrameSelection>,
        request: ContextRequest,
    ) -> Result<(), String> {
        if !self.can_capture() {
            return Err("A frame capture is already running.".into());
        }
        let editor = self.active_editor()?;
        let snapshot = if let Some(selection) = selection {
            let (project, time, ids) = editor.timeline.selected_video_frame(selection);
            if ids.is_empty() {
                return Err("No video is selected.".into());
            }
            Snapshot::Selected(Box::new(project), time, ids)
        } else {
            Snapshot::Preview(
                editor
                    .frame
                    .as_ref()
                    .ok_or("No preview image is available.")?
                    .png_capture(),
            )
        };
        if matches!(request, ContextRequest::CopyImage) {
            return self.start_capture(snapshot, None);
        }
        let (title, name) = if selection.is_some() {
            ("Save Selected Frame", "frame.png")
        } else {
            ("Save Preview Image", "preview.png")
        };
        let suggested = preferences::preview_image_folder(&editor.session.preferences)
            .unwrap_or_default()
            .join(name);
        self.choose_file(
            PathAction::SaveFrame(Rc::new(snapshot)),
            nori_sys::FileDialog::new()
                .set_title(shrimply_i18n::text(title))
                .add_filter(shrimply_i18n::text("PNG image"), &["png"]),
            nori_sys::Selection::Save,
            Some(&suggested),
        );
        Ok(())
    }

    pub(super) fn start_capture(
        &mut self,
        snapshot: Snapshot,
        path: Option<PathBuf>,
    ) -> Result<(), String> {
        if !self.can_capture() {
            return Err("A frame capture is already running.".into());
        }
        let editor = self.active_editor()?;
        let preview_project = if path.is_some() && matches!(snapshot, Snapshot::Preview(_)) {
            Some(editor.session.project.borrow().clone())
        } else {
            None
        };
        #[cfg(target_os = "macos")]
        let limit =
            preferences::snapshot(&editor.session.preferences).temporal_decoder_pool_size as usize;
        let proxy = self.proxy.clone();
        // Reserve the clipboard slot before rendering. An immediate paste
        // must wait for the captured PNG without blocking the event loop.
        let sender = path.is_none().then(|| {
            let (sender, receiver) = async_channel::bounded(1);
            self.submit_clipboard(clipboard::Request::Image(receiver));
            sender
        });
        self.capture = Some(Job::spawn(
            move |cancelled, _| {
                if let Some(path) = &path {
                    let project = match &snapshot {
                        Snapshot::Preview(_) => preview_project.as_ref().expect("saving preview"),
                        Snapshot::Selected(project, ..) => project,
                    };
                    shrimply_export_core::ensure_output_is_not_an_asset(project, path)?;
                }
                let png = match snapshot {
                    Snapshot::Preview(capture) => capture()?,
                    Snapshot::Selected(project, time, ids) => {
                        let target = Some(CaptureTarget::Items(ids));
                        #[cfg(target_os = "macos")]
                        let frame = shrimply_preview_render_metal::render_target_rgba(
                            &project, time, target, limit, &cancelled,
                        )?;
                        #[cfg(not(target_os = "macos"))]
                        let frame = shrimply_preview_render_vulkan::Compositor::new()?
                            .render_rgba(&project, time, target, &cancelled)?;
                        frame.png()?
                    }
                };
                if cancelled.load(Ordering::Acquire) {
                    return Err("Frame capture cancelled".into());
                }
                if let Some(path) = &path {
                    shrimply_export_core::output::save_frame(path, &png, &cancelled)?;
                } else if let Some(sender) = sender {
                    sender
                        .try_send(png)
                        .map_err(|_| "Clipboard request cancelled")?;
                }
                Ok(path)
            },
            move || {
                let _ = proxy.send_event(Event::Wake);
            },
        )?);
        Ok(())
    }

    pub(super) fn poll_capture(&mut self) -> bool {
        let Some(Update::Finished(outcome)) = self.capture.as_mut().and_then(Job::poll) else {
            return false;
        };
        self.capture = None;
        match outcome {
            Outcome::Complete(Some(path)) => {
                if let Some(folder) = path.parent()
                    && let Screen::Editor(editor) = &self.screen
                {
                    preferences::set_preview_image_folder(&editor.session.preferences, folder);
                }
            }
            Outcome::Failed(error) => self.report(error),
            Outcome::Complete(None) | Outcome::Cancelled => {}
        }
        true
    }
}
