use std::{path::PathBuf, sync::Arc};

use panko_core::Fraction;
use shrimply_asset::{Asset, AssetSnapshot};
use shrimply_project_document::project::{
    CanvasSize, VideoItem, VideoItemContent, generated_source_time_at,
};

pub use crate::blender::{Frame, Status};
use crate::blender::{SessionHandle, build_frame};

pub struct Source {
    file: Asset,
    snapshot: AssetSnapshot,
    binary: Option<PathBuf>,
    session: SessionHandle<shrimply_motion_canvas_core::Session>,
    frame: Option<Arc<Frame>>,
    rendered: Option<(String, CanvasSize, Fraction, u32)>,
}

impl Source {
    pub fn new(item: &VideoItem) -> Result<Self, String> {
        shrimply_motion_canvas_core::require_support()?;
        let VideoItemContent::MotionCanvas(_) = &item.content else {
            return Err("Motion Canvas source received a non-Motion Canvas visual".into());
        };
        Ok(Self {
            file: item.file.clone(),
            snapshot: item.file.snapshot()?,
            binary: shrimply_motion_canvas_core::binary(),
            session: SessionHandle::Idle,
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
        if !self.matches(item) {
            *self = Self::new(item)?;
        }
        let VideoItemContent::MotionCanvas(mc) = &item.content else {
            return Err("Motion Canvas source received a non-Motion Canvas visual".into());
        };
        let Some(source_time) = generated_source_time_at(item, position) else {
            return Ok(Status::Empty);
        };
        let project = self.snapshot.path().to_path_buf();
        let binary = self.binary.clone();
        let Some(session) = self
            .session
            .poll_ready("Open Motion Canvas", wake, move || {
                let binary =
                    binary.ok_or("Choose a compatible Chrome or Chromium binary in Preferences")?;
                Ok(Box::new(move || {
                    shrimply_motion_canvas_core::Session::open(&binary, &project)
                }))
            })?
        else {
            return Ok(Status::Loading);
        };
        let scene_name = session
            .metadata()
            .scenes
            .iter()
            .find(|s| mc.scene.is_empty() || s.name == mc.scene)
            .ok_or_else(|| format!("Motion Canvas scene {:?} was not found", mc.scene))?
            .name
            .clone();
        let downsample = if content_accurate {
            1
        } else {
            mc.preview_downsample.factor()
        };
        let key = (
            scene_name.clone(),
            canvas_size,
            source_time.seconds,
            downsample,
        );
        if self.rendered.as_ref() == Some(&key)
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
                self.session.close();
                self.frame = None;
                self.rendered = None;
                return Err(error);
            }
        };
        let frame = build_frame(
            "Motion Canvas",
            rendered.pixels,
            rendered.width,
            rendered.height,
            canvas_size,
        )?;
        self.rendered = Some(key);
        self.frame = Some(Arc::clone(&frame));
        Ok(Status::Ready(frame))
    }

    fn matches(&self, item: &VideoItem) -> bool {
        matches!(item.content, VideoItemContent::MotionCanvas(_))
            && self.file == item.file
            && self.snapshot.is_current()
            && self.binary == shrimply_motion_canvas_core::binary()
    }
}
