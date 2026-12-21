use shrimply_resource_pipeline::process::ProcessTask;
use std::{path::PathBuf, task::Poll};

use ika::image::Raster;
use panko_core::Fraction;
use shrimply_asset::{Asset, AssetSnapshot};
use shrimply_project_document::project::{
    BlenderItem, BlenderRenderMethod, CanvasSize, VideoItem, VideoItemContent,
    generated_source_time_at,
};

pub enum Status {
    Empty,
    Loading,
    Ready(Raster),
}

#[derive(Default)]
enum State<S: Send + 'static> {
    #[default]
    Idle,
    Opening(ProcessTask<S>),
    Ready(Box<S>),
    Failed(String),
}

// Only the owner schedules cleanup. The detached state must drop normally
// when the background task releases it.
pub(crate) struct SessionHandle<S: Send + 'static>(State<S>);

impl<S: Send + 'static> Default for SessionHandle<S> {
    fn default() -> Self {
        Self(State::Idle)
    }
}

impl<S: Send + 'static> SessionHandle<S> {
    pub(crate) fn ready(&self) -> Option<&S> {
        match &self.0 {
            State::Ready(session) => Some(session),
            _ => None,
        }
    }

    pub(crate) fn close(&mut self) {
        let session = std::mem::take(&mut self.0);
        // Session teardown terminates and reaps the child process.
        if matches!(session, State::Ready(_) | State::Opening(_)) {
            shrimply_rpc::spawn_blocking(move || drop(session));
        }
    }

    pub(crate) fn poll_ready(
        &mut self,
        label: &'static str,
        wake: Option<&crate::generated::SourceWake>,
        open: impl FnOnce() -> Result<Box<dyn FnOnce() -> Result<S, String> + Send>, String>,
    ) -> Result<Option<&mut S>, String> {
        let mut open = Some(open);
        loop {
            match &mut self.0 {
                State::Idle => {
                    let task_fn = open.take().expect("open closure used once")()?;
                    self.0 =
                        State::Opening(shrimply_dependency_queue::enqueue_cpu(label, move |_| {
                            task_fn()
                        }));
                }
                State::Opening(task) => match task.poll_with_wake(wake) {
                    Poll::Ready(Ok(s)) => self.0 = State::Ready(Box::new(s)),
                    Poll::Ready(Err(e)) => self.0 = State::Failed(e),
                    Poll::Pending => return Ok(None),
                },
                State::Failed(e) => return Err(e.clone()),
                State::Ready(session) => return Ok(Some(session)),
            }
        }
    }
}

impl<S: Send + 'static> Drop for SessionHandle<S> {
    fn drop(&mut self) {
        self.close();
    }
}

pub struct Source {
    file: Asset,
    snapshot: AssetSnapshot,
    settings: BlenderItem,
    canvas_size: CanvasSize,
    binary: Option<PathBuf>,
    session: SessionHandle<shrimply_blender_core::Session>,
    frame: Option<Raster>,
    rendered: Option<(Fraction, shrimply_blender_core::RenderMethod, CanvasSize)>,
}

fn pick<'a>(preferred: &'a str, fallback: &'a str) -> &'a str {
    if preferred.is_empty() {
        fallback
    } else {
        preferred
    }
}

impl Source {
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
            session: SessionHandle::default(),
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
        let blend = self.snapshot.path().to_path_buf();
        let binary = self.binary.clone();
        let Some(session) = self.session.poll_ready("Open Blender", wake, move || {
            let binary = binary.ok_or("Choose a compatible Blender binary in Preferences")?;
            Ok(Box::new(move || {
                shrimply_blender_core::Session::open(&binary, &blend)
            }))
        })?
        else {
            return Ok(Status::Loading);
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
            return Ok(Status::Ready(frame.clone()));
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
                self.session.close();
                self.frame = None;
                self.rendered = None;
                return Err(error);
            }
        };
        if rendered.width != render_size.width || rendered.height != render_size.height {
            return Err("Blender returned a frame with the wrong dimensions".into());
        }
        let frame = Raster::from_rgba8([rendered.width, rendered.height], rendered.pixels)?;
        self.rendered = Some((source_time.seconds, method, render_size));
        self.frame = Some(frame.clone());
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
