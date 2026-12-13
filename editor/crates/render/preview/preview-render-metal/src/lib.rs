#![cfg(target_os = "macos")]

use shrimply_render_metal as gpu;
#[path = "../../preview-render-core/src/gpu_alpha_mask.rs"]
mod alpha_mask;
pub mod camera_reconstruction;
mod capture;
mod compositor;
#[path = "../../preview-render-core/src/gpu_effects.rs"]
mod effects;
#[path = "../../preview-render-core/src/gpu_layered_image.rs"]
mod layered_image;
pub mod modifier_cache;
#[path = "../../preview-render-core/src/gpu_sources.rs"]
mod sources;
pub mod transparent_fill_analysis;
pub use compositor::render_target_rgba;

use objc2::{rc::Retained, runtime::ProtocolObject};
use objc2_metal::MTLTexture;
use panko_core::Time;
use shrimply_preview_render_core::{
    CaptureTarget, CompositeAccuracy, FrameAudioAnalysis, Scene,
    capture::{PresentedFrame, RgbaFrame},
    worker::*,
};
use shrimply_project_document::project::{CanvasSize, ItemAddress, Project};
use std::{
    sync::{Arc, Mutex, atomic::AtomicBool},
    thread,
};

pub type PreviewTexture = Retained<ProtocolObject<dyn MTLTexture>>;

pub struct ExportRenderer {
    compositor: compositor::Compositor,
}

impl ExportRenderer {
    pub fn new(background_alpha: u8, maximum_decoders: usize) -> Self {
        let mut compositor = compositor::Compositor::default();
        compositor.set_background_alpha(background_alpha);
        compositor.set_decoder_limit(maximum_decoders);
        Self { compositor }
    }

    pub fn render_rgba(
        &mut self,
        project: &Project,
        time: Time,
        cancelled: &AtomicBool,
    ) -> Result<Vec<u8>, String> {
        self.compositor
            .render_accurate_rgba(project, time, cancelled, "Export cancelled")
            .map(|frame| frame.pixels)
    }

    pub fn render_to_video_frame(
        &mut self,
        project: &Project,
        time: Time,
        cancelled: &AtomicBool,
        output: &ffmpeg_next::frame::Video,
    ) -> Result<(), String> {
        self.compositor
            .render_to_video_frame(project, time, cancelled, output)
    }
}

#[derive(Clone)]
pub struct Frame {
    pub(crate) buffer: shrimply_render_metal::Buffer,
    pub(crate) texture: PreviewTexture,
    scope: Option<(Arc<ItemAddress>, PreviewTexture)>,
    pub ebi_sources: Arc<shrimply_visual_core::ebi::inspection::FrameSources>,
    pub size: (u32, u32),
    pub content: shrimply_preview_render_core::FrameContent,
}

// SAFETY: Constructed only after the composite, effects, and presentation blit
// (including mipmap generation) have completed. Resources are immutable from
// publication on; no command encoder or drawing context crosses threads.
unsafe impl Send for Frame {}

impl Frame {
    pub fn capture_rgba(&self) -> Result<RgbaFrame, String> {
        capture::rgba(&self.buffer, self.size)
    }

    pub fn scope_texture(&self, target: &ItemAddress) -> Option<&PreviewTexture> {
        let (item, texture) = self.scope.as_ref()?;
        (item.as_ref() == target).then_some(texture)
    }

    /// Completed, immutable texture ready for GPU presentation.
    pub fn texture(&self) -> &PreviewTexture {
        &self.texture
    }
}

impl shrimply_preview_render_core::playback::PreviewFrameCapture for Frame {
    fn contains_live_input(&self) -> bool {
        self.content == shrimply_preview_render_core::FrameContent::Live
    }

    fn png_capture(&self) -> shrimply_preview_render_core::playback::PngCapture {
        let frame = Mutex::new(self.clone());
        Arc::new(move || {
            let frame = frame.lock().expect("Metal preview capture poisoned");
            frame.capture_rgba()?.png()
        })
    }
}

/// UI-thread presentation cache for the latest completed Metal preview frame.
#[derive(Default)]
pub struct Presenter {
    frame: Option<PresentedFrame<Frame>>,
}

impl Presenter {
    pub fn set_frame(&mut self, frame: Frame) {
        self.frame = Some(PresentedFrame::Image(frame));
    }

    pub fn clear(&mut self, size: CanvasSize) {
        self.frame = Some(PresentedFrame::Clear(size));
    }

    pub fn has_frame(&self) -> bool {
        self.frame.is_some()
    }

    pub fn ebi_sources(&self) -> Option<&Arc<shrimply_visual_core::ebi::inspection::FrameSources>> {
        self.frame
            .as_ref()
            .and_then(PresentedFrame::image)
            .map(|frame| &frame.ebi_sources)
    }

    /// Read CPU pixels only when the user explicitly captures the displayed frame.
    pub fn capture_rgba(&self) -> Result<Option<RgbaFrame>, String> {
        match &self.frame {
            Some(PresentedFrame::Image(frame)) => frame.capture_rgba().map(Some),
            Some(PresentedFrame::Clear(size)) => Ok(Some(RgbaFrame::transparent(*size))),
            None => Ok(None),
        }
    }

    /// The latest immutable playback texture, after all producer command buffers completed.
    pub fn texture(&self) -> Option<&PreviewTexture> {
        self.frame
            .as_ref()
            .and_then(PresentedFrame::image)
            .map(|frame| &frame.texture)
    }

    pub fn scope_texture(&self, target: &ItemAddress) -> Option<&PreviewTexture> {
        self.frame.as_ref()?.image()?.scope_texture(target)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum StartupStatus {
    CompilingShaders,
    PreparingPreview,
    Ready,
}

#[derive(Clone, Default)]
pub struct Startup {
    warmup: Arc<Mutex<Option<Result<(), String>>>>,
}

impl Startup {
    pub fn shaders_ready(&self) -> Result<bool, String> {
        match self
            .warmup
            .lock()
            .expect("Metal preview warmup state poisoned")
            .as_ref()
        {
            None => Ok(false),
            Some(Ok(())) => Ok(true),
            Some(Err(error)) => Err(error.clone()),
        }
    }
}

impl PendingGpuFrame for compositor::Pending {
    type Frame = Frame;

    fn completed(&self) -> Result<bool, String> {
        compositor::Pending::completed(self)
    }

    fn loading(&self) -> bool {
        compositor::Pending::loading(self)
    }

    fn settled(&self) -> bool {
        compositor::Pending::settled(self)
    }

    fn into_frame(self) -> (Frame, FrameAudioAnalysis) {
        compositor::Pending::into_frame(self)
    }
}

impl GpuCompositor for compositor::Compositor {
    type Pending = compositor::Pending;

    fn scene(&mut self) -> &mut Scene {
        &mut self.scene
    }

    fn set_decoder_limit(&mut self, maximum: usize) {
        compositor::Compositor::set_decoder_limit(self, maximum);
    }

    fn invalidate(&mut self) {
        compositor::Compositor::invalidate(self);
    }

    fn request_project_frame(&mut self, audio_changed: bool) {
        compositor::Compositor::request_project_frame(self, audio_changed);
    }

    fn needs_update(&mut self) -> bool {
        compositor::Compositor::needs_update(self)
    }

    fn take_manim_updates(&mut self) -> Vec<shrimply_manim_state::Update> {
        compositor::Compositor::take_manim_updates(self)
    }

    fn poll_deferred(&mut self) -> Result<(), String> {
        compositor::Compositor::poll_deferred(self)
    }

    fn schedule_analysis<F: Send + 'static>(
        &self,
        project: &Project,
        channels: &mut VideoWorkerChannels<F>,
    ) {
        schedule_sam2_analysis(project, channels, compositor::Sam2ProxyFrameSource::new);
    }

    fn render(
        &mut self,
        project: &Project,
        position: Time,
        accuracy: CompositeAccuracy,
    ) -> Result<Option<PreviewSubmission<compositor::Pending>>, String> {
        compositor::Compositor::render_preview(self, project, position, accuracy)
    }
}

pub fn spawn_worker(
    project: Project,
    config: RenderResourceConfig,
    observer: Option<PlaybackRenderObserver>,
    wake: Option<Wake>,
) -> (
    VideoCommandSender,
    EventReceiver<VideoEvent<Frame>>,
    Startup,
) {
    spawn(project, config, observer, wake, true, None)
}

pub fn spawn_snapshot_worker(
    project: Project,
    config: RenderResourceConfig,
    observer: Option<PlaybackRenderObserver>,
) -> (VideoCommandSender, EventReceiver<VideoEvent<Frame>>) {
    let (sender, events, _) = spawn(project, config, observer, None, false, None);
    (sender, events)
}

pub fn spawn_inspection_worker(
    project: Project,
    config: RenderResourceConfig,
    target: CaptureTarget,
) -> (VideoCommandSender, EventReceiver<VideoEvent<Frame>>) {
    let (sender, events, _) = spawn(project, config, None, None, false, Some(target));
    (sender, events)
}

fn spawn(
    project: Project,
    config: RenderResourceConfig,
    observer: Option<PlaybackRenderObserver>,
    wake: Option<Wake>,
    editable: bool,
    target: Option<CaptureTarget>,
) -> (
    VideoCommandSender,
    EventReceiver<VideoEvent<Frame>>,
    Startup,
) {
    let (sender, events, mut channels) = channels(observer, wake);
    channels.editable = editable;
    let startup = Startup::default();
    let warmup = startup.warmup.clone();
    thread::Builder::new()
        .name("preview-metal".into())
        .spawn(move || {
            let mut compositor = compositor::Compositor::default();
            if let Some(target) = target {
                compositor.set_capture_target(target);
            }
            let result = objc2::rc::autoreleasepool(|_| compositor.warmup());
            *warmup.lock().expect("Metal preview warmup state poisoned") = Some(result.clone());
            if let Err(error) = result {
                let _ = channels.event_tx.send(VideoEvent::Error(error));
                return;
            }
            run_gpu_worker(compositor, project, config, channels);
        })
        .expect("start Metal preview worker");
    (sender, events, startup)
}
