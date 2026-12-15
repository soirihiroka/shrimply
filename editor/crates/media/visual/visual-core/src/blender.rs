use shrimply_resource_pipeline::process::ProcessTask;
use std::{path::PathBuf, sync::Arc, task::Poll};

use panko::Vec2;
use panko_core::Fraction;
use shrimply_asset::{Asset, AssetSnapshot};
use shrimply_project_document::project::{
    BlenderItem, BlenderRenderMethod, CanvasSize, VideoItem, VideoItemContent,
    generated_source_time_at,
};

use crate::modifier_input::rgba_byte_len;

pub struct Frame {
    pub pixels: Arc<[u8]>,
    pub width: u32,
    pub height: u32,
    pub display_scale: Vec2,
}

pub enum Status {
    Empty,
    Loading,
    Ready(Arc<Frame>),
}

pub struct Source {
    file: Asset,
    snapshot: AssetSnapshot,
    settings: BlenderItem,
    canvas_size: CanvasSize,
    binary: Option<PathBuf>,
    session: SessionState,
    frame: Option<Arc<Frame>>,
    rendered: Option<(Fraction, shrimply_blender_core::RenderMethod, CanvasSize)>,
}

enum SessionState {
    Idle,
    Opening(ProcessTask<shrimply_blender_core::Session>),
    Ready(shrimply_blender_core::Session),
    Failed(String),
}

fn pick<'a>(preferred: &'a str, fallback: &'a str) -> &'a str {
    if preferred.is_empty() {
        fallback
    } else {
        preferred
    }
}

impl Drop for Source {
    fn drop(&mut self) {
        self.close_session();
    }
}

impl Source {
    fn close_session(&mut self) {
        let session = std::mem::replace(&mut self.session, SessionState::Idle);
        // Session teardown terminates and reaps the child process.
        if matches!(session, SessionState::Ready(_) | SessionState::Opening(_)) {
            shrimply_rpc::spawn_blocking(move || drop(session));
        }
    }

    pub fn new(item: &VideoItem, canvas_size: CanvasSize) -> Result<Self, String> {
        shrimply_blender_core::require_support()?;
        let VideoItemContent::Blender(blender) = &item.content else {
            return Err("Blender source received a non-Blender visual".into());
        };
        Ok(Self {
            file: item.file.clone(),
            snapshot: item.file.snapshot()?,
            settings: (**blender).clone(),
            canvas_size,
            binary: shrimply_blender_core::binary(),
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
        let VideoItemContent::Blender(blender) = &item.content else {
            return Err("Blender source received a non-Blender visual".into());
        };
        let Some(source_time) = generated_source_time_at(item, position) else {
            return Ok(Status::Empty);
        };
        let session = loop {
            match &mut self.session {
                SessionState::Idle => {
                    let blend = self.snapshot.path().to_path_buf();
                    let binary = self
                        .binary
                        .clone()
                        .ok_or("Choose a compatible Blender binary in Preferences")?;
                    self.session = SessionState::Opening(shrimply_dependency_queue::enqueue_cpu(
                        "Open Blender",
                        move |_| shrimply_blender_core::Session::open(&binary, &blend),
                    ));
                }
                SessionState::Opening(task) => match task.poll_with_wake(wake) {
                    Poll::Ready(Ok(s)) => self.session = SessionState::Ready(s),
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
            .find(|s| blender.scene.is_empty() || s.name == blender.scene)
            .ok_or_else(|| format!("Blender scene {:?} was not found", blender.scene))?;
        let scene_name = pick(&blender.scene, &scene.name).to_owned();
        let view_layer = pick(&blender.view_layer, &scene.active_view_layer).to_owned();
        let camera = pick(&blender.camera, &scene.active_camera).to_owned();
        if view_layer.is_empty() || camera.is_empty() {
            return Err(format!(
                "Blender scene {scene_name:?} has no view layer or camera"
            ));
        }
        use shrimply_blender_core::RenderMethod as Dst;
        let method = match if content_accurate {
            blender.render_method
        } else {
            blender.preview_render_method
        } {
            BlenderRenderMethod::Solid => Dst::Solid,
            BlenderRenderMethod::MaterialPreview => Dst::MaterialPreview,
            BlenderRenderMethod::SceneRenderer => Dst::SceneRenderer,
        };
        let downsample = if content_accurate {
            1
        } else {
            blender.preview_downsample.factor()
        };
        let render_size = CanvasSize {
            width: (canvas_size.width / downsample).max(1),
            height: (canvas_size.height / downsample).max(1),
        };
        if self.rendered == Some((source_time.seconds, method, render_size))
            && let Some(frame) = &self.frame
        {
            return Ok(Status::Ready(Arc::clone(frame)));
        }
        let rendered = match session.render(shrimply_blender_core::RenderRequest {
            scene: &scene_name,
            view_layer: &view_layer,
            camera: &camera,
            method,
            width: render_size.width,
            height: render_size.height,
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
        if rendered.width != render_size.width || rendered.height != render_size.height {
            return Err("Blender returned a frame with the wrong dimensions".into());
        }
        if rendered.pixels.len() != rgba_byte_len(rendered.width, rendered.height)? {
            return Err("Blender returned a frame with the wrong byte length".into());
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
        self.rendered = Some((source_time.seconds, method, render_size));
        self.frame = Some(Arc::clone(&frame));
        Ok(Status::Ready(frame))
    }

    fn matches(&self, item: &VideoItem, canvas_size: CanvasSize) -> bool {
        let VideoItemContent::Blender(blender) = &item.content else {
            return false;
        };
        self.file == item.file
            && self.snapshot.is_current()
            && self.settings == **blender
            && self.canvas_size == canvas_size
            && self.binary == shrimply_blender_core::binary()
    }
}
