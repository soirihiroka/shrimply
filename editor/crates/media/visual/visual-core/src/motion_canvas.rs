use shrimply_resource_pipeline::process::ProcessTask;
use std::{path::PathBuf, sync::Arc, task::Poll};

use panko::Vec2;
use panko_core::Fraction;
use shrimply_asset::{Asset, AssetSnapshot};
use shrimply_project_document::project::{
    CanvasSize, MotionCanvasItem, VideoItem, VideoItemContent, generated_source_time_at,
};

pub use crate::blender::{Frame, Status};
use crate::modifier_input::rgba_byte_len;

pub struct Source {
    file: Asset,
    snapshot: AssetSnapshot,
    settings: MotionCanvasItem,
    canvas_size: CanvasSize,
    binary: Option<PathBuf>,
    session: SessionState,
    frame: Option<Arc<Frame>>,
    rendered: Option<(Fraction, u32)>,
}

enum SessionState {
    Idle,
    Opening(ProcessTask<shrimply_motion_canvas_core::Session>),
    Ready(Box<shrimply_motion_canvas_core::Session>),
    Failed(String),
}

impl Drop for Source {
    fn drop(&mut self) {
        self.close_session();
    }
}

impl Source {
    fn close_session(&mut self) {
        let session = std::mem::replace(&mut self.session, SessionState::Idle);
        if matches!(session, SessionState::Ready(_) | SessionState::Opening(_)) {
            shrimply_rpc::spawn_blocking(move || drop(session));
        }
    }

    pub fn new(item: &VideoItem, canvas_size: CanvasSize) -> Result<Self, String> {
        shrimply_motion_canvas_core::require_support()?;
        let VideoItemContent::MotionCanvas(mc) = &item.content else {
            return Err("Motion Canvas source received a non-Motion Canvas visual".into());
        };
        Ok(Self {
            file: item.file.clone(),
            snapshot: item.file.snapshot()?,
            settings: (**mc).clone(),
            canvas_size,
            binary: shrimply_motion_canvas_core::binary(),
            session: SessionState::Idle,
            frame: None,
            rendered: None,
        })
    }

    pub fn poll(
        &mut self,
        item: &VideoItem,
        canvas_size: CanvasSize,
        position: panko_core::Time,
        content_accurate: bool,
        wake: Option<&crate::generated::SourceWake>,
    ) -> Result<Status, String> {
        if !self.matches(item, canvas_size) {
            *self = Self::new(item, canvas_size)?;
        }
        let VideoItemContent::MotionCanvas(mc) = &item.content else {
            return Err("Motion Canvas source received a non-Motion Canvas visual".into());
        };
        let Some(source_time) = generated_source_time_at(item, position) else {
            return Ok(Status::Empty);
        };
        let session = loop {
            match &mut self.session {
                SessionState::Idle => {
                    let project = self.snapshot.path().to_path_buf();
                    let binary = self
                        .binary
                        .clone()
                        .ok_or("Choose a compatible Chrome or Chromium binary in Preferences")?;
                    self.session = SessionState::Opening(shrimply_dependency_queue::enqueue_cpu(
                        "Open Motion Canvas",
                        move |_| shrimply_motion_canvas_core::Session::open(&binary, &project),
                    ));
                }
                SessionState::Opening(task) => match task.poll_with_wake(wake) {
                    Poll::Ready(Ok(s)) => self.session = SessionState::Ready(Box::new(s)),
                    Poll::Ready(Err(e)) => self.session = SessionState::Failed(e),
                    Poll::Pending => return Ok(Status::Loading),
                },
                SessionState::Failed(e) => return Err(e.clone()),
                SessionState::Ready(session) => break session,
            }
        };
        let scene = session
            .metadata()
            .scenes
            .iter()
            .find(|s| mc.scene.is_empty() || s.name == mc.scene)
            .ok_or_else(|| format!("Motion Canvas scene {:?} was not found", mc.scene))?;
        let scene_name = if mc.scene.is_empty() {
            scene.name.clone()
        } else {
            mc.scene.clone()
        };
        let downsample = if content_accurate {
            1
        } else {
            mc.preview_downsample.factor()
        };
        if self.rendered == Some((source_time.seconds, downsample))
            && let Some(frame) = &self.frame
        {
            return Ok(Status::Ready(Arc::clone(frame)));
        }
        let rendered = match session.render(shrimply_motion_canvas_core::RenderRequest {
            scene: &scene_name,
            canvas_width: canvas_size.width.max(1),
            canvas_height: canvas_size.height.max(1),
            downsample,
            time: source_time.seconds,
        }) {
            Ok(rendered) => rendered,
            Err(error) => {
                self.close_session();
                self.frame = None;
                self.rendered = None;
                return Err(error);
            }
        };
        if rendered.width == 0 || rendered.height == 0 {
            return Err("Motion Canvas returned an empty frame".into());
        }
        if rendered.pixels.len() != rgba_byte_len(rendered.width, rendered.height)? {
            return Err("Motion Canvas returned a frame with the wrong byte length".into());
        }
        let frame = Arc::new(Frame {
            pixels: rendered.pixels.into(),
            width: rendered.width,
            height: rendered.height,
            display_scale: Vec2::new(
                canvas_size.width as f32 / rendered.width as f32,
                canvas_size.height as f32 / rendered.height as f32,
            ),
        });
        self.rendered = Some((source_time.seconds, downsample));
        self.frame = Some(Arc::clone(&frame));
        Ok(Status::Ready(frame))
    }

    fn matches(&self, item: &VideoItem, canvas_size: CanvasSize) -> bool {
        let VideoItemContent::MotionCanvas(mc) = &item.content else {
            return false;
        };
        self.file == item.file
            && self.snapshot.is_current()
            && self.settings == **mc
            && self.canvas_size == canvas_size
            && self.binary == shrimply_motion_canvas_core::binary()
    }
}
