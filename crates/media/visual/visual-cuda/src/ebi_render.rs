use crate::{
    gpu::CudaVideoCompositor,
    layer::{VectorVisual, Visual, VisualData},
    visual_source::{VisualElement, VisualRender, VisualRenderRequest, VisualSourceCache},
};
use shrimply_project_document::project::{CanvasSize, VideoItem, VideoItemContent};
use std::{rc::Rc, sync::Arc};

pub struct EbiElement {
    source: shrimply_visual_core::ebi::Source,
}
impl EbiElement {
    pub fn new(item: &VideoItem, canvas: CanvasSize) -> Result<Self, String> {
        use shrimply_visual_core::ebi::{Source, VideoBackend, Viewport};

        let mut source = Source::with_viewport(
            item,
            Viewport {
                width: canvas.width,
                height: canvas.height,
                ..Default::default()
            },
        )?;
        if let Ok(backend) = VideoBackend::cuda() {
            source.set_video_backend(backend);
        }
        Ok(Self { source })
    }
}
impl VisualElement for EbiElement {
    fn ebi_source(&self) -> Option<Arc<shrimply_visual_core::ebi::inspection::FrameSource>> {
        self.source.inspection()
    }

    fn set_waker(&mut self, wake: Option<shrimply_visual_core::generated::SourceWake>) {
        self.source.set_waker(wake);
    }
    fn matches(&self, item: &VideoItem, _canvas: CanvasSize) -> bool {
        matches!(item.content, VideoItemContent::Ebi(_))
    }
    fn needs_update(&self) -> bool {
        self.source.needs_update()
    }
    fn draw(
        &mut self,
        request: VisualRenderRequest<'_>,
        _compositor: &mut CudaVideoCompositor,
        _track: uuid::Uuid,
        _cache: &mut VisualSourceCache,
    ) -> Result<VisualRender, String> {
        use shrimply_visual_core::ebi::VideoMode;
        self.source
            .set_video_mode(if request.accuracy.continuous_playback() {
                VideoMode::Playback
            } else {
                VideoMode::Scrub
            });
        let status = self.source.poll(
            request.item,
            request.position,
            request.project.canvas_size,
            request.project.fps,
            request.decode_control.is_none(),
        )?;
        if let Some(error) = self.source.take_error() {
            tracing::warn!(%error,"Ebi source preparation failed");
        }
        let (recording, loading) = match status {
            shrimply_visual_core::ebi::Status::Empty => return Ok(VisualRender::Empty),
            shrimply_visual_core::ebi::Status::Loading(recording) => (recording, true),
            shrimply_visual_core::ebi::Status::Failed(recording)
            | shrimply_visual_core::ebi::Status::Ready(recording) => (recording, false),
        };
        let prepared = DeferredEbi {
            recording,
            canvas: request.project.canvas_size,
        };
        let visual = Visual::Vector(VectorVisual::prepared(Box::new(prepared), request.state));
        Ok(if loading {
            VisualRender::LoadingPlaceholder(visual)
        } else {
            VisualRender::Ready(visual)
        })
    }
}
struct DeferredEbi {
    recording: Arc<ebi_runtime::ebi_render::Recording>,
    canvas: CanvasSize,
}
impl VisualData for DeferredEbi {
    fn rasterize(
        &self,
        compositor: &mut CudaVideoCompositor,
        operations: &[crate::layer::VectorOperation],
        _bounded: bool,
    ) -> Result<crate::layer::RasterizedVisual, String> {
        compositor
            .render_ebi(
                self.canvas,
                self.canvas,
                &shrimply_visual_core::ebi::RecordedVisual::new(self.recording.clone()),
                operations,
            )
            .map(|frame| {
                let region = ika::gpu::scene::Region::full([frame.width(), frame.height()]);
                (Rc::new(frame), region)
            })
    }
}
