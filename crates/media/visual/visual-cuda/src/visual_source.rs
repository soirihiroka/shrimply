use std::path::Path;

use hashbrown::{HashMap, hash_map::Entry};
use shrimply_asset::Asset;
use uuid::Uuid;

use crate::background_render::BackgroundElement;
use crate::blender_render::BlenderElement;
use crate::decode::DecodeControl;
use crate::gaussian_render::GaussianElement;
use crate::gpu::{CudaVideoCompositor, VisualFrame};
use crate::image_decode::ImageDecodeSession;
use crate::layer::{Visual, VisualState};
use crate::layered_image_render::{LayeredImageAsset, LayeredImageRenderSession};
use crate::manim_render::ManimElement;
use crate::obj_render::ObjElement;
use crate::paint_render::PaintElement;
use crate::pdf_render::PdfRenderSession;
use crate::shape_render::ShapeElement;
use crate::svg_render::SvgRenderSession;
use crate::text_render::TextElement;
use shrimply_project_document::project::{CanvasSize, Project, Time, VideoItem, VideoItemContent};
use shrimply_project_evaluation::{FrameAudioAnalysis, TransformExpressionCache, VisualEvaluation};

pub use shrimply_preview_provider_skia::accuracy::{Accuracy, CompositeAccuracy};

#[derive(Clone, Copy)]
pub struct VisualRenderRequest<'a> {
    pub project: &'a Project,
    pub sequence_path: &'a [Uuid],
    pub item: &'a VideoItem,
    pub position: Time,
    pub audio_analysis: &'a FrameAudioAnalysis,
    pub state: VisualState,
    pub render_canvas: CanvasSize,
    pub generated_transition: Option<GeneratedTransition>,
    pub accuracy: CompositeAccuracy,
    pub transmission_background: Option<&'a VisualFrame>,
    pub decode_control: Option<&'a DecodeControl>,
}

#[derive(Clone, Copy)]
pub struct VisualPrepareRequest<'a> {
    pub item: &'a VideoItem,
    pub position: Time,
    pub accuracy: CompositeAccuracy,
    pub decode_control: Option<&'a DecodeControl>,
    pub prefetch: bool,
}

pub enum VisualRender {
    Ready(Visual),
    Loading(CanvasSize),
    LoadingPlaceholder(Visual),
    Empty,
    Superseded,
}

pub use shrimply_visual_core::generated::GeneratedTransition;

pub struct VisualSourceCache {
    layered_image_files: HashMap<Asset, LayeredImageAsset>,
}

impl Default for VisualSourceCache {
    fn default() -> Self {
        Self {
            layered_image_files: HashMap::new(),
        }
    }
}

impl VisualSourceCache {
    pub(crate) fn layered_image(&mut self, file: &Asset) -> &mut LayeredImageAsset {
        match self.layered_image_files.entry(file.clone()) {
            Entry::Occupied(entry) => {
                shrimply_profiling::increment("Layered image source residency / Session hit");
                entry.into_mut()
            }
            Entry::Vacant(entry) => {
                shrimply_profiling::increment("Layered image source residency / Session miss");
                entry.insert(LayeredImageAsset::new(file.clone()))
            }
        }
    }

    pub fn retain(
        &mut self,
        _retain_video: impl FnMut(&[Uuid], Uuid, Uuid, u32) -> bool,
        _retain_vector: impl FnMut(&[Uuid], Uuid, Uuid) -> bool,
        mut retain_layered_image: impl FnMut(&Path) -> bool,
    ) {
        self.layered_image_files
            .retain(|file, _| retain_layered_image(file.path()));
    }

    pub fn clear(&mut self) {
        self.layered_image_files.clear();
    }
}

/// A stateful renderer for one visual source. Source selection belongs exclusively to
/// `create_renderer`; the compositor only retains and invokes this interface.
pub trait VisualElement {
    fn sanim_source(
        &self,
    ) -> Option<std::sync::Arc<shrimply_visual_core::sanim::inspection::FrameSource>> {
        None
    }

    fn set_waker(&mut self, _wake: Option<shrimply_visual_core::generated::SourceWake>) {}
    fn needs_update(&self) -> bool {
        false
    }
    fn matches(&self, item: &VideoItem, canvas_size: CanvasSize) -> bool;

    fn prepare(
        &mut self,
        _request: VisualPrepareRequest<'_>,
        _track_id: Uuid,
        _cache: &mut VisualSourceCache,
    ) -> Result<(), String> {
        Ok(())
    }

    fn take_manim_updates(&mut self) -> Vec<shrimply_manim_state::Update> {
        Vec::new()
    }

    fn manim_status(&self, _error: Option<String>) -> Option<shrimply_manim_state::Update> {
        None
    }

    fn draw(
        &mut self,
        request: VisualRenderRequest<'_>,
        compositor: &mut CudaVideoCompositor,
        track_id: Uuid,
        cache: &mut VisualSourceCache,
    ) -> Result<VisualRender, String>;
}

pub fn create_renderer(
    item: &VideoItem,
    canvas_size: CanvasSize,
) -> Result<Box<dyn VisualElement>, String> {
    match &item.content {
        VideoItemContent::Media => Err("media renderer requires a per-track decoder".to_string()),
        VideoItemContent::Image | VideoItemContent::Gif | VideoItemContent::AnimatedImage => {
            Ok(Box::new(ImageDecodeSession::new(item)?))
        }
        VideoItemContent::Svg => Ok(Box::new(SvgRenderSession::new(item, canvas_size)?)),
        VideoItemContent::Pdf(_) => Ok(Box::new(PdfRenderSession::new(item)?)),
        VideoItemContent::Manim(_) => Ok(Box::new(ManimElement::new(item, canvas_size)?)),
        VideoItemContent::Sanim(_) => Ok(Box::new(crate::sanim_render::SanimElement::new(
            item,
            canvas_size,
        )?)),
        VideoItemContent::Blender(_) => Ok(Box::new(BlenderElement::new(item, canvas_size)?)),
        VideoItemContent::LayeredImage(_) => Ok(Box::new(LayeredImageRenderSession::new(item)?)),
        VideoItemContent::Text(_) => Ok(Box::new(TextElement::new(canvas_size))),
        VideoItemContent::Shape(_) => Ok(Box::new(ShapeElement::new(canvas_size))),
        VideoItemContent::Paint(_) => Ok(Box::new(PaintElement::new(item))),
        VideoItemContent::Background(_) => Ok(Box::new(BackgroundElement::new(canvas_size))),
        VideoItemContent::Obj(_) => Ok(Box::new(ObjElement::new(item)?)),
        VideoItemContent::Gaussian(_) => Ok(Box::new(GaussianElement::new(item)?)),
        VideoItemContent::Live(_) => Ok(Box::new(LivePreviewElement::new(item.id))),
        VideoItemContent::FoldedSequence(_) => {
            Err("folded sequences are rendered by the compositor".to_string())
        }
    }
}

struct LivePreviewElement {
    item_id: Uuid,
    cached: Option<(u64, std::rc::Rc<VisualFrame>)>,
}

impl LivePreviewElement {
    fn new(item_id: Uuid) -> Self {
        Self {
            item_id,
            cached: None,
        }
    }
}

impl VisualElement for LivePreviewElement {
    fn matches(&self, item: &VideoItem, _canvas_size: CanvasSize) -> bool {
        item.id == self.item_id && item.is_live() && !item.has_recorded_live_media()
    }

    fn needs_update(&self) -> bool {
        let Some(frame) = shrimply_video_recording::live_preview::item_frame(self.item_id) else {
            return self.cached.is_some();
        };
        self.cached
            .as_ref()
            .is_none_or(|(serial, _)| *serial != frame.serial)
    }

    fn draw(
        &mut self,
        mut request: VisualRenderRequest<'_>,
        compositor: &mut CudaVideoCompositor,
        _track_id: Uuid,
        _cache: &mut VisualSourceCache,
    ) -> Result<VisualRender, String> {
        let Some(frame) = shrimply_video_recording::live_preview::item_frame(self.item_id) else {
            self.cached = None;
            return Ok(VisualRender::Empty);
        };
        let reuse = self
            .cached
            .as_ref()
            .is_some_and(|(serial, _)| *serial == frame.serial);
        if !reuse {
            let shrimply_video_recording::live_preview::LivePreviewPixels::Rgba(rgba) =
                &frame.pixels
            else {
                return Err("Live preview native frame is unsupported on CUDA".into());
            };
            let gpu_frame = match self.cached.take().map(|(_, existing)| existing) {
                Some(existing)
                    if existing.width() == frame.width
                        && existing.height() == frame.height
                        && std::rc::Rc::strong_count(&existing) == 1 =>
                {
                    existing
                }
                _ => std::rc::Rc::new(compositor.allocate_cached_rgba_layer(
                    frame.width,
                    frame.height,
                    "live clip preview",
                )?),
            };
            compositor.upload_rgba_frame(&gpu_frame, rgba, "live clip preview")?;
            self.cached = Some((frame.serial, gpu_frame));
        }
        let gpu_frame = self
            .cached
            .as_ref()
            .expect("live clip preview frame was uploaded")
            .1
            .clone();
        compositor.prepare_host_backed_frame(&gpu_frame, "live clip preview")?;
        if request.item.source_width > 0
            && request.item.source_height > 0
            && (frame.width != request.item.source_width
                || frame.height != request.item.source_height)
        {
            let scale = glam::Vec2::new(
                request.item.source_width as f32 / frame.width.max(1) as f32,
                request.item.source_height as f32 / frame.height.max(1) as f32,
            );
            request.state.transform.matrix *= glam::Mat3::from_scale(scale);
        }
        Ok(VisualRender::Ready(Visual::Raster(
            crate::layer::RasterVisual::materialized(
                crate::layer::GpuFrame::Rgba(gpu_frame),
                request.state,
            ),
        )))
    }
}

/// Read-only frame evaluation services available while a modifier appends its lazy operation.
pub struct VisualModifierContext<'a> {
    pub item: &'a VideoItem,
    pub accuracy: CompositeAccuracy,
    pub evaluation: &'a VisualEvaluation,
    pub expressions: &'a mut TransformExpressionCache,
}

impl<'a> VisualModifierContext<'a> {
    pub fn new(
        item: &'a VideoItem,
        evaluation: &'a VisualEvaluation,
        expressions: &'a mut TransformExpressionCache,
    ) -> Self {
        Self {
            item,
            accuracy: CompositeAccuracy::default(),
            evaluation,
            expressions,
        }
    }
}
